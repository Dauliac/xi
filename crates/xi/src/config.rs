use std::{
  collections::{BTreeMap, HashSet},
  env,
  fs,
  io::{self, Write},
  os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
  path::{Path, PathBuf},
};

use color_eyre::{
  Result,
  eyre::{Context, bail},
};
use toml_edit::DocumentMut;
use tracing::{debug, warn};

/// Maximum `!include`/`!include_try` nesting depth before erroring out.
///
/// Bounds the recursive include walk the same way
/// `devshell-flake-discovery` bounds its own filesystem walk  -  a
/// generous ceiling that only ever fires on a real cycle or a
/// pathological include chain, never on realistic configuration.
const MAX_INCLUDE_DEPTH: usize = 16;

const CONFIG_ENV: &str = "XI_CONFIG";
const CONFIG_FILE: &str = "config.toml";

#[derive(Debug)]
pub struct ConfigStore {
  path:     PathBuf,
  document: DocumentMut,
}

/// Typed configuration loaded from `config.toml`.
#[derive(Debug, Clone, Default)]
pub struct Config {
  pub cache:   CacheConfig,
  pub develop: DevelopConfig,
  pub build:   BuildConfig,
  pub locate:  LocateConfig,
  pub repl:    ReplConfig,
}

/// Development shell settings from the `[develop]` section.
#[derive(Debug, Clone)]
pub struct DevelopConfig {
  /// Seconds between eval attempts (default: 5).
  pub eval_interval: u64,
  /// Extra file patterns to watch beyond `*.nix` and `flake.lock`.
  /// Example: `["*.yaml", "version.txt"]`
  pub watch_extra:   Vec<String>,
}

impl Default for DevelopConfig {
  fn default() -> Self {
    Self {
      eval_interval: 5,
      watch_extra:   Vec::new(),
    }
  }
}

/// Build settings from the `[build]` section.
#[derive(Debug, Clone)]
pub struct BuildConfig {
  /// Use nix-output-monitor (default: true).
  /// Set to false to globally disable nom (same as `--no-nom` /
  /// `XI_NO_NOM=1`).
  pub nom:                 bool,
  /// CI/build-all backend: "auto", "devour-flake", or "nix-fast-build".
  /// Defaults to devour-flake (always available). The xi Nix modules
  /// override this to "nix-fast-build" when `nixFastBuild.enable = true`.
  /// Same as `--backend` / `XI_CI_BACKEND`.
  pub ci_backend:          String,
  /// Display tracebacks on errors (same as `--show-trace` / `XI_SHOW_TRACE`).
  pub show_trace:          bool,
  /// Continue building despite errors (same as `--keep-going` /
  /// `XI_KEEP_GOING`).
  pub keep_going:          bool,
  /// Allow impure builds (same as `--impure` / `XI_IMPURE`).
  pub impure:              bool,
  /// Accept configuration from flakes (same as `--accept-flake-config` /
  /// `XI_ACCEPT_FLAKE_CONFIG`).
  pub accept_flake_config: bool,
  /// Build without internet access (same as `--offline` / `XI_OFFLINE`).
  pub offline:             bool,
  /// Number of concurrent Nix jobs (same as `--max-jobs` / `XI_MAX_JOBS`).
  pub max_jobs:            Option<usize>,
  /// Timeout in seconds for substituter connections (same as nix
  /// `connect-timeout` option). Prevents long hangs when substituters are
  /// unreachable. Default: 5. Set to 0 to use nix's default (no timeout).
  pub connect_timeout:     Option<u64>,
  /// Flake input overrides, input name to flakeref (same as
  /// `--override-input` / `XI_OVERRIDE_INPUT`).
  ///
  /// Written as a TOML inline table, deliberately: TOML forbids adding
  /// scalar keys to `[build]` after a sub-table of `[build]` has been
  /// opened, so a `[build.override_input]` section form would make any key
  /// written below it silently land in the wrong table.
  ///
  /// A map rather than a list of pairs, because TOML forbids duplicate keys,
  /// which makes the CLI's silent last-wins ambiguity impossible here.
  pub override_input:      BTreeMap<String, String>,
}

impl Default for BuildConfig {
  fn default() -> Self {
    Self {
      nom:                 true,
      ci_backend:          "devour-flake".to_string(),
      show_trace:          false,
      keep_going:          false,
      impure:              false,
      accept_flake_config: false,
      offline:             false,
      max_jobs:            None,
      connect_timeout:     Some(5),
      override_input:      BTreeMap::new(),
    }
  }
}

/// Locate mode settings from the `[locate]` section.
///
/// ```toml
/// [locate]
/// cache_level = 2
/// ```
#[derive(Debug, Clone)]
pub struct LocateConfig {
  /// Cache level: 0=disabled, 1=choice only, 2=full (default).
  pub cache_level: u8,
}

impl Default for LocateConfig {
  fn default() -> Self {
    Self { cache_level: 2 }
  }
}

/// `xi repl` settings from the `[repl]` section.
///
/// ```toml
/// [repl]
/// theme = "dracula"
/// ```
#[derive(Debug, Clone, Default)]
pub struct ReplConfig {
  /// Color theme name: one of `xi_repl::theme::ALL` (default: "default").
  pub theme: xi_repl::theme::ThemeName,
}

/// Binary cache push settings from the `[cache]` section.
///
/// ```toml
/// [cache]
/// async_push = true
/// queue_max_size = 100
/// queue_expiry_days = 7
/// queue_drain_interval = 300
///
/// [cache.my-s3]
/// push_url = "s3://bucket?region=eu-west-3"
/// signing_key = "/path/to/key"
///
/// [cache.cachix]
/// push_command = ["cachix", "push", "mycache"]
/// ```
#[derive(Debug, Clone, Default)]
pub struct CacheConfig {
  /// Named cache targets from `[cache.<name>]` sub-tables.
  pub targets:           Vec<xi_core::args::CacheTarget>,
  /// Whether to push asynchronously in the background.
  pub async_push:        bool,
  /// Queue configuration.
  pub queue:             xi_core::cache_queue::QueueConfig,
  /// Bound on concurrent `nix copy` child processes a single push cycle
  /// may run. `None` defers to the CLI flag / env var / built-in
  /// default ladder in [`xi_core::cache::resolve_max_parallel_jobs`].
  pub max_parallel_jobs: Option<usize>,
}

impl ConfigStore {
  /// Load xi configuration from the full cascade, not just one file:
  /// system `/etc/xi/config.toml`, the user's XDG config, this
  /// project's `xi.toml`/`.xi.toml` and `.xi.local.toml` (at the
  /// flake root discovered from cwd), and finally `XI_CONFIG`/
  /// `--config` - each rung merged over the previous via the same
  /// `!include`-capable merge [`Self::load_from`] already uses
  /// internally, ascending precedence, later wins per key. See
  /// [`cascade_sources`] for the exact order and rationale.
  ///
  /// [`Self::save`] still writes to [`default_config_path`] (the
  /// `XI_CONFIG`-or-XDG rung) regardless of which other rungs
  /// contributed to this read: a `xi config set` silently landing in
  /// a Nix-managed `/etc` file or a git-tracked project file would be
  /// a surprise, not a convenience.
  ///
  /// # Errors
  ///
  /// Returns an error when the default path cannot be determined, or
  /// a present rung cannot be parsed. A missing rung is not an error,
  /// same contract as [`Self::load_from`]. A rung that exists but
  /// this user cannot read is warned about and skipped, so one
  /// root-only file cannot silently cost the operator every setting
  /// in the readable ones.
  pub fn load_default() -> Result<Self> {
    let write_path = default_config_path()?;
    let project_dir = xi_core::override_input::discover_flake_dir(
      &xi_core::util::original_or_current_dir(),
    );

    let mut merged = DocumentMut::new();
    for path in cascade_sources(project_dir.as_deref()) {
      let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
        // A rung this user cannot read must not take the readable
        // rungs down with it. Returning here used to discard the
        // WHOLE cascade, and every caller logs that failure at debug
        // or swallows it outright, so a root-only /etc/xi/config.toml
        // silently left the operator with no cache targets at all and
        // a build that pushed nowhere.
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
          warn!(
            "skipping unreadable config {}: {err}. xi runs unprivileged here, \
             so a root-only config is invisible to it. Either make the file \
             readable by this user (only safe if it holds no inline secrets) \
             or keep the secrets in separate files it references, via \
             push-url-file or [cache.<name>.credentials].",
            path.display()
          );
          continue;
        },
        Err(err) => {
          return Err(err)
            .with_context(|| format!("failed to read {}", path.display()));
        },
      };
      let mut seen = HashSet::new();
      seen.insert(canonical_or_self(&path));
      let doc = parse_with_includes(&path, &raw, 0, &mut seen)?;
      merge_table_into(merged.as_table_mut(), doc.as_table());
    }

    Ok(Self {
      path:     write_path,
      document: merged,
    })
  }

  /// Load xi configuration from a specific path.
  ///
  /// Missing files are treated as an empty configuration and are only created
  /// when [`Self::save`] is called.
  ///
  /// # Errors
  ///
  /// Returns an error when the file cannot be read or parsed.
  pub fn load_from(path: impl Into<PathBuf>) -> Result<Self> {
    let path = path.into();
    let document = match fs::read_to_string(&path) {
      Ok(raw) => {
        let mut seen = HashSet::new();
        seen.insert(canonical_or_self(&path));
        parse_with_includes(&path, &raw, 0, &mut seen)?
      },
      Err(err) if err.kind() == io::ErrorKind::NotFound => DocumentMut::new(),
      Err(err) => {
        return Err(err)
          .with_context(|| format!("failed to read {}", path.display()));
      },
    };

    Ok(Self { path, document })
  }

  #[must_use]
  pub fn path(&self) -> &Path {
    &self.path
  }

  /// Return the typed view of the known xi configuration fields.
  ///
  /// # Errors
  ///
  /// Returns an error when a known field is present with the wrong type or
  /// when unknown keys are found in the configuration.
  pub fn config(&self) -> Result<Config> {
    self.validate_unknown_keys()?;
    let cache = self.read_cache_config()?;
    let develop = self.read_develop_config();
    let build = self.read_build_config();
    let locate = self.read_locate_config();
    let repl = self.read_repl_config()?;
    Ok(Config {
      cache,
      develop,
      build,
      locate,
      repl,
    })
  }

  /// Reject unknown keys at every level of the configuration.
  fn validate_unknown_keys(&self) -> Result<()> {
    const TOP_LEVEL: &[&str] = &["cache", "develop", "build", "locate", "repl"];
    const CACHE_SCALAR: &[&str] = &[
      "async_push",
      "queue_max_size",
      "queue_expiry_days",
      "queue_drain_interval",
      "max_parallel_jobs",
    ];
    const CACHE_TARGET: &[&str] = &[
      "push_url",
      "push-url-file",
      "signing_key",
      "push_command",
      "provider",
      "account_id",
      "bucket",
      "region",
      "endpoint",
      "pull_url",
      "pull_public_key",
      "preset",
      "match",
      "default",
      "required",
      "credentials",
    ];
    const CACHE_CREDENTIALS: &[&str] =
      &["access-key-id-file", "secret-access-key-file"];
    const DEVELOP: &[&str] = &["eval_interval", "watch_extra"];
    const BUILD: &[&str] = &[
      "nom",
      "ci_backend",
      "show_trace",
      "keep_going",
      "impure",
      "accept_flake_config",
      "offline",
      "max_jobs",
      "connect_timeout",
      "override_input",
    ];

    if let Some(root) = self.document.as_table().into() {
      reject_unknown("", root, TOP_LEVEL)?;
    }

    if let Some(table) = self
      .document
      .get("cache")
      .and_then(toml_edit::Item::as_table)
    {
      // Scalar keys + any sub-table name are allowed at [cache] level.
      let unknown: Vec<&str> = table
        .iter()
        .filter(|(k, v)| !v.is_table() && !CACHE_SCALAR.contains(k))
        .map(|(k, _)| k)
        .collect();
      if !unknown.is_empty() {
        bail!(
          "unknown key(s) in [cache]: {}.\nHint: cache targets must be \
           sub-tables, e.g. [cache.my-s3]",
          unknown.join(", ")
        );
      }

      for (name, value) in table {
        if let Some(sub) = value.as_table() {
          reject_unknown(&format!("cache.{name}"), sub, CACHE_TARGET)?;
          if let Some(credentials) =
            sub.get("credentials").and_then(toml_edit::Item::as_table)
          {
            reject_unknown(
              &format!("cache.{name}.credentials"),
              credentials,
              CACHE_CREDENTIALS,
            )?;
          }
        }
      }
    }

    if let Some(table) = self
      .document
      .get("develop")
      .and_then(toml_edit::Item::as_table)
    {
      reject_unknown("develop", table, DEVELOP)?;
    }

    if let Some(table) = self
      .document
      .get("build")
      .and_then(toml_edit::Item::as_table)
    {
      reject_unknown("build", table, BUILD)?;
    }

    if let Some(table) = self
      .document
      .get("locate")
      .and_then(toml_edit::Item::as_table)
    {
      const LOCATE: &[&str] = &["cache_level"];
      reject_unknown("locate", table, LOCATE)?;
    }

    if let Some(table) = self
      .document
      .get("repl")
      .and_then(toml_edit::Item::as_table)
    {
      const REPL: &[&str] = &["theme"];
      reject_unknown("repl", table, REPL)?;
    }

    Ok(())
  }

  fn read_develop_config(&self) -> DevelopConfig {
    let Some(table) = self.document.get("develop") else {
      return DevelopConfig::default();
    };

    let eval_interval = table
      .get("eval_interval")
      .and_then(toml_edit::Item::as_integer)
      .map_or(5, |v| v.max(1).cast_unsigned());

    let watch_extra = table
      .get("watch_extra")
      .and_then(toml_edit::Item::as_array)
      .map(|arr| {
        arr
          .iter()
          .filter_map(toml_edit::Value::as_str)
          .map(String::from)
          .collect()
      })
      .unwrap_or_default();

    DevelopConfig {
      eval_interval,
      watch_extra,
    }
  }

  fn read_build_config(&self) -> BuildConfig {
    let Some(table) = self.document.get("build") else {
      return BuildConfig::default();
    };

    let nom = table
      .get("nom")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(true);

    let ci_backend = table
      .get("ci_backend")
      .and_then(toml_edit::Item::as_str)
      .unwrap_or("devour-flake")
      .to_string();

    let show_trace = table
      .get("show_trace")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    let keep_going = table
      .get("keep_going")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    let impure = table
      .get("impure")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    let accept_flake_config = table
      .get("accept_flake_config")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    let offline = table
      .get("offline")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let max_jobs = table
      .get("max_jobs")
      .and_then(toml_edit::Item::as_integer)
      .map(|v| v.max(0) as usize);

    // Priority: XI_CONNECT_TIMEOUT env > config.toml > default (5)
    let connect_timeout = env::var("XI_CONNECT_TIMEOUT")
      .ok()
      .and_then(|v| v.parse::<u64>().ok())
      .or_else(|| {
        table
          .get("connect_timeout")
          .and_then(toml_edit::Item::as_integer)
          .map(|v| v.max(0).cast_unsigned())
      })
      .map_or(Some(5), |v| if v == 0 { None } else { Some(v) });

    // Accept both the documented inline-table form and the
    // `[build.override_input]` section form: toml_edit models them as
    // different types, but they mean the same thing to a user.
    let override_input = table
      .get("override_input")
      .and_then(|item| {
        match item {
          toml_edit::Item::Value(toml_edit::Value::InlineTable(t)) => {
            Some(
              t.iter()
                .filter_map(|(k, v)| {
                  v.as_str().map(|s| (k.to_string(), s.to_string()))
                })
                .collect(),
            )
          },
          toml_edit::Item::Table(t) => {
            Some(
              t.iter()
                .filter_map(|(k, v)| {
                  v.as_str().map(|s| (k.to_string(), s.to_string()))
                })
                .collect(),
            )
          },
          _ => None,
        }
      })
      .unwrap_or_default();

    BuildConfig {
      nom,
      ci_backend,
      show_trace,
      keep_going,
      impure,
      accept_flake_config,
      offline,
      max_jobs,
      connect_timeout,
      override_input,
    }
  }

  fn read_locate_config(&self) -> LocateConfig {
    let Some(table) = self.document.get("locate") else {
      return LocateConfig::default();
    };

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cache_level = table
      .get("cache_level")
      .and_then(toml_edit::Item::as_integer)
      .map_or(2, |v| v.clamp(0, 2) as u8);

    LocateConfig { cache_level }
  }

  fn read_repl_config(&self) -> Result<ReplConfig> {
    let Some(table) = self.document.get("repl") else {
      return Ok(ReplConfig::default());
    };

    let theme = match table.get("theme").and_then(toml_edit::Item::as_str) {
      Some(name) => {
        name
          .parse::<xi_repl::theme::ThemeName>()
          .map_err(|e| color_eyre::eyre::eyre!("[repl]: {e}"))?
      },
      None => xi_repl::theme::ThemeName::default(),
    };

    Ok(ReplConfig { theme })
  }

  fn read_cache_config(&self) -> Result<CacheConfig> {
    let Some(cache_item) = self.document.get("cache") else {
      return Ok(CacheConfig::default());
    };

    let defaults = xi_core::cache_queue::QueueConfig::default();

    let async_push = cache_item
      .get("async_push")
      .and_then(toml_edit::Item::as_bool)
      .unwrap_or(false);

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let queue_max_size = cache_item
      .get("queue_max_size")
      .and_then(toml_edit::Item::as_integer)
      .map_or(defaults.max_size, |v| v.max(1) as usize);

    let queue_expiry_secs = cache_item
      .get("queue_expiry_days")
      .and_then(toml_edit::Item::as_integer)
      .map_or(defaults.expiry_secs, |v| {
        v.max(1).cast_unsigned() * 24 * 3600
      });

    let queue_drain_interval = cache_item
      .get("queue_drain_interval")
      .and_then(toml_edit::Item::as_integer)
      .map_or(defaults.drain_interval_secs, |v| v.max(10).cast_unsigned());

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let max_parallel_jobs = cache_item
      .get("max_parallel_jobs")
      .and_then(toml_edit::Item::as_integer)
      .map(|v| v.max(1) as usize);

    let mut targets = Vec::new();

    // Parse named sub-tables: [cache.<name>]
    if let Some(table) = cache_item.as_table() {
      for (key, value) in table {
        if let Some(sub) = value.as_table() {
          targets.push(Self::parse_cache_target(key, sub)?);
        }
      }
    }

    Ok(CacheConfig {
      targets,
      async_push,
      queue: xi_core::cache_queue::QueueConfig {
        max_size:            queue_max_size,
        expiry_secs:         queue_expiry_secs,
        drain_interval_secs: queue_drain_interval,
      },
      max_parallel_jobs,
    })
  }

  /// Parse a named cache target from a `[cache.<name>]` sub-table.
  ///
  /// # Errors
  /// Returns an error naming the target when `provider`/`preset` is an
  /// unknown value, or when `provider = "cloudflare-r2"` is missing its
  /// required `account_id`.
  fn parse_cache_target(
    name: &str,
    table: &toml_edit::Table,
  ) -> Result<xi_core::args::CacheTarget> {
    let str_field = |key: &str| -> Option<String> {
      table
        .get(key)
        .and_then(toml_edit::Item::as_str)
        .map(String::from)
    };
    let bool_field = |key: &str| -> bool {
      table
        .get(key)
        .and_then(toml_edit::Item::as_bool)
        .unwrap_or(false)
    };
    let str_array = |key: &str| -> Vec<String> {
      table
        .get(key)
        .and_then(toml_edit::Item::as_array)
        .map(|arr| {
          arr
            .iter()
            .filter_map(toml_edit::Value::as_str)
            .map(String::from)
            .collect()
        })
        .unwrap_or_default()
    };

    let push_url = str_field("push_url");
    let push_url_file = str_field("push-url-file");
    let signing_key = str_field("signing_key");
    let push_command = str_array("push_command");
    let bucket = str_field("bucket");
    let account_id = str_field("account_id");
    let region = str_field("region");
    let endpoint = str_field("endpoint");
    let mut pull_url = str_field("pull_url");
    let mut pull_public_key = str_field("pull_public_key");
    let match_patterns = str_array("match");
    let default = bool_field("default");
    let required = bool_field("required");

    let provider = match str_field("provider") {
      Some(value) => {
        Some(
          xi_core::args::CacheProvider::parse(
            &value, account_id, region, endpoint,
          )
          .map_err(|e| color_eyre::eyre::eyre!("[cache.{name}]: {e}"))?,
        )
      },
      None => None,
    };

    if let Some(preset_name) = str_field("preset") {
      let preset =
        xi_core::cache_registry::lookup(&preset_name).ok_or_else(|| {
          color_eyre::eyre::eyre!(
            "[cache.{name}]: unknown preset '{preset_name}' (expected one of: \
             {})",
            xi_core::cache_registry::known_names().join(", ")
          )
        })?;
      pull_url.get_or_insert_with(|| preset.url.to_string());
      pull_public_key.get_or_insert_with(|| preset.public_key.to_string());
    }

    let credentials = table
      .get("credentials")
      .and_then(toml_edit::Item::as_table)
      .map(|creds| {
        xi_core::args::CacheCredentials {
          access_key_id_file:     creds
            .get("access-key-id-file")
            .and_then(toml_edit::Item::as_str)
            .map(String::from),
          secret_access_key_file: creds
            .get("secret-access-key-file")
            .and_then(toml_edit::Item::as_str)
            .map(String::from),
        }
      });

    Ok(xi_core::args::CacheTarget {
      name: name.to_string(),
      push_url,
      push_url_file,
      signing_key,
      push_command,
      provider,
      bucket,
      credentials,
      pull_url,
      pull_public_key,
      preset: str_field("preset"),
      match_patterns,
      default,
      required,
    })
  }

  /// Save the document, creating parent directories as needed.
  ///
  /// # Errors
  ///
  /// Returns an error when the parent directory cannot be created or the file
  /// cannot be written.
  pub fn save(&self) -> Result<()> {
    write_private(&self.path, self.document.to_string().as_bytes())
  }
}

/// Resolve the path to xi configuration.
///
/// # Errors
///
/// Returns an error when `XI_CONFIG` is empty or no home directory can be
/// determined for the fallback path.
pub fn default_config_path() -> Result<PathBuf> {
  if let Some(path) = env::var_os(CONFIG_ENV) {
    if path.is_empty() {
      bail!("{CONFIG_ENV} is set but empty");
    }

    return Ok(PathBuf::from(path));
  }

  if let Some(config_home) = non_empty_var("XDG_CONFIG_HOME") {
    return Ok(PathBuf::from(config_home).join("xi").join(CONFIG_FILE));
  }

  if let Some(home) = non_empty_var("HOME") {
    return Ok(
      PathBuf::from(home)
        .join(".config")
        .join("xi")
        .join(CONFIG_FILE),
    );
  }

  bail!("could not determine xi configuration path; set {CONFIG_ENV}")
}

fn reject_unknown(
  section: &str,
  table: &toml_edit::Table,
  known: &[&str],
) -> Result<()> {
  let unknown: Vec<&str> = table
    .iter()
    .map(|(k, _)| k)
    .filter(|k| !known.contains(k))
    .collect();
  if unknown.is_empty() {
    return Ok(());
  }
  let label = if section.is_empty() {
    "top level".to_string()
  } else {
    format!("[{section}]")
  };
  bail!("unknown key(s) in {label}: {}", unknown.join(", "));
}

fn parse_document(path: &Path, raw: &str) -> Result<DocumentMut> {
  raw.parse::<DocumentMut>().with_context(|| {
    format!("failed to parse xi configuration at {}", path.display())
  })
}

fn canonical_or_self(path: &Path) -> PathBuf {
  path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// One `!include <path>` / `!include_try <path>` directive line.
struct IncludeDirective {
  path: String,
  try_: bool,
}

/// Pull every leading `!include`/`!include_try` directive line out of
/// `raw`, returning them alongside the remaining body (directive lines
/// blanked out so error line numbers in the rest of the file stay
/// accurate).
///
/// Mirrors the two spellings `nix.conf` itself uses for the same
/// feature.
fn extract_include_directives(raw: &str) -> (Vec<IncludeDirective>, String) {
  let mut directives = Vec::new();
  let mut body_lines = Vec::new();

  for line in raw.lines() {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix("!include_try ") {
      directives.push(IncludeDirective {
        path: rest.trim().to_owned(),
        try_: true,
      });
      body_lines.push(String::new());
    } else if let Some(rest) = trimmed.strip_prefix("!include ") {
      directives.push(IncludeDirective {
        path: rest.trim().to_owned(),
        try_: false,
      });
      body_lines.push(String::new());
    } else {
      body_lines.push(line.to_owned());
    }
  }

  (directives, body_lines.join("\n"))
}

/// Resolve `raw` (the contents of `path`) into a merged [`DocumentMut`],
/// recursively folding in every `!include`/`!include_try` directive it
/// names.
///
/// `seen` tracks paths currently on the include stack (not "ever
/// included"), so a genuine cycle (A includes B includes A) is rejected
/// while a diamond (A and B both include C) is not.
fn parse_with_includes(
  path: &Path,
  raw: &str,
  depth: usize,
  seen: &mut HashSet<PathBuf>,
) -> Result<DocumentMut> {
  if depth > MAX_INCLUDE_DEPTH {
    bail!(
      "include depth exceeded {MAX_INCLUDE_DEPTH} while loading {} (possible \
       cycle)",
      path.display()
    );
  }

  let (directives, body) = extract_include_directives(raw);
  let mut doc = parse_document(path, &body)?;
  let base_dir = path.parent().unwrap_or_else(|| Path::new("."));

  for directive in directives {
    let included_path = resolve_include_path(base_dir, &directive.path);

    if !included_path.exists() {
      if directive.try_ {
        debug!(
          "[config] skipping missing !include_try {}",
          included_path.display()
        );
        continue;
      }
      bail!(
        "included config file not found: {} (from {})",
        included_path.display(),
        path.display()
      );
    }

    let canon = canonical_or_self(&included_path);
    if !seen.insert(canon.clone()) {
      bail!(
        "include cycle detected: {} is already being included (from {})",
        included_path.display(),
        path.display()
      );
    }

    let included_raw = fs::read_to_string(&included_path)
      .with_context(|| format!("failed to read {}", included_path.display()))?;
    let included_doc =
      parse_with_includes(&included_path, &included_raw, depth + 1, seen)?;
    seen.remove(&canon);

    merge_table_into(doc.as_table_mut(), included_doc.as_table());
  }

  Ok(doc)
}

/// Resolve an `!include`/`!include_try` path relative to the including
/// file's directory; an already-absolute path is used verbatim.
fn resolve_include_path(base_dir: &Path, raw: &str) -> PathBuf {
  let candidate = Path::new(raw);
  if candidate.is_absolute() {
    candidate.to_path_buf()
  } else {
    base_dir.join(candidate)
  }
}

/// Recursively merge `incoming` into `base`: per top-level (and nested)
/// table, later-loaded (`incoming`) wins on a key collision. Collisions
/// are logged at debug, never raised as an error.
fn merge_table_into(base: &mut toml_edit::Table, incoming: &toml_edit::Table) {
  for (key, incoming_item) in incoming {
    if let (Some(base_table), Some(incoming_table)) = (
      base.get_mut(key).and_then(toml_edit::Item::as_table_mut),
      incoming_item.as_table(),
    ) {
      merge_table_into(base_table, incoming_table);
      continue;
    }

    if let Some(existing) = base.get(key)
      && existing.to_string() != incoming_item.to_string()
    {
      debug!("[config] include overrides key '{key}' (later file wins)");
    }
    base.insert(key, incoming_item.clone());
  }
}

fn non_empty_var(name: &str) -> Option<std::ffi::OsString> {
  env::var_os(name).filter(|value| !value.is_empty())
}

/// The user's XDG config path, deliberately ignoring `XI_CONFIG`:
/// that env var (and `--config`, which sets it) is its own,
/// higher-precedence cascade rung below, not a way to relocate this
/// one. Kept separate from [`default_config_path`] (which *does*
/// fold `XI_CONFIG` in, for callers that want "the one file to read
/// or write", not the full cascade) so [`cascade_sources`] can rank
/// the two independently.
fn xdg_config_path() -> Option<PathBuf> {
  if let Some(config_home) = non_empty_var("XDG_CONFIG_HOME") {
    return Some(PathBuf::from(config_home).join("xi").join(CONFIG_FILE));
  }
  if let Some(home) = non_empty_var("HOME") {
    return Some(
      PathBuf::from(home)
        .join(".config")
        .join("xi")
        .join(CONFIG_FILE),
    );
  }
  None
}

/// Every candidate source for [`ConfigStore::load_default`]'s
/// cascade, in ascending precedence (a later entry's keys win on
/// merge):
///
/// 1. System: `/etc/xi/config.toml` - a NixOS/system-manager-written machine
///    default, lowest rank so anything below can override it.
/// 2. User: `$XDG_CONFIG_HOME/xi/config.toml` (falling back to
///    `~/.config/xi/config.toml`) - the operator's own machine-wide preference.
/// 3. Project: `xi.toml`/`.xi.toml` (first found; they do not merge with each
///    other) then `.xi.local.toml`, at `project_dir` - a repo's own policy,
///    then its gitignored local override.
/// 4. `XI_CONFIG`/`--config` - the explicit, highest-precedence escape hatch,
///    same env var either way (see `lib.rs`'s re-export of `--config` into it).
///
/// Only paths that exist are returned; a missing rung contributes
/// nothing rather than erroring, matching [`Self::load_from`]'s own
/// "missing is empty" contract per rung.
fn cascade_sources(project_dir: Option<&Path>) -> Vec<PathBuf> {
  let mut sources = vec![PathBuf::from("/etc/xi").join(CONFIG_FILE)];

  if let Some(xdg) = xdg_config_path() {
    sources.push(xdg);
  }

  if let Some(dir) = project_dir {
    for name in ["xi.toml", ".xi.toml"] {
      let candidate = dir.join(name);
      if candidate.is_file() {
        sources.push(candidate);
        break;
      }
    }
    let local = dir.join(".xi.local.toml");
    if local.is_file() {
      sources.push(local);
    }
  }

  if let Some(explicit) = non_empty_var(CONFIG_ENV) {
    sources.push(PathBuf::from(explicit));
  }

  sources.retain(|p| p.is_file());
  sources
}

fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
  if let Some(parent) = path.parent() {
    create_config_dir(parent)?;
  }

  let mut options = fs::OpenOptions::new();
  options.create(true).write(true).truncate(true).mode(0o600);

  let mut file = options
    .open(path)
    .with_context(|| format!("failed to open {}", path.display()))?;
  file
    .write_all(contents)
    .with_context(|| format!("failed to write {}", path.display()))?;

  set_user_only_file(path)?;
  Ok(())
}

fn create_config_dir(path: &Path) -> Result<()> {
  let mut builder = fs::DirBuilder::new();
  builder.recursive(true).mode(0o700);
  builder
    .create(path)
    .with_context(|| format!("failed to create {}", path.display()))
}

fn set_user_only_file(path: &Path) -> Result<()> {
  fs::set_permissions(path, fs::Permissions::from_mode(0o600)).with_context(
    || format!("failed to set private permissions on {}", path.display()),
  )
}

#[cfg(test)]
mod tests {
  use std::{env, fs, os::unix::fs::PermissionsExt};

  use color_eyre::Result;
  use serial_test::serial;
  use tempfile::tempdir;

  use super::{ConfigStore, default_config_path};

  struct EnvGuard {
    key:   &'static str,
    value: Option<std::ffi::OsString>,
  }

  impl EnvGuard {
    fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
      let guard = Self {
        key,
        value: env::var_os(key),
      };
      unsafe {
        env::set_var(key, value);
      }
      guard
    }

    fn remove(key: &'static str) -> Self {
      let guard = Self {
        key,
        value: env::var_os(key),
      };
      unsafe {
        env::remove_var(key);
      }
      guard
    }
  }

  impl Drop for EnvGuard {
    fn drop(&mut self) {
      unsafe {
        if let Some(value) = &self.value {
          env::set_var(self.key, value);
        } else {
          env::remove_var(self.key);
        }
      }
    }
  }

  #[test]
  #[serial]
  fn cascade_sources_orders_user_then_project_rungs() -> Result<()> {
    let home_dir = tempdir()?;
    let xdg_config = home_dir.path().join(".config");
    fs::create_dir_all(xdg_config.join("xi"))?;
    let user_config = xdg_config.join("xi").join("config.toml");
    fs::write(&user_config, "[cache]\n")?;

    let project_dir = tempdir()?;
    let project_file = project_dir.path().join(".xi.toml");
    fs::write(&project_file, "[build]\n")?;
    let local_file = project_dir.path().join(".xi.local.toml");
    fs::write(&local_file, "[build]\n")?;

    let _xdg_guard = EnvGuard::set("XDG_CONFIG_HOME", &xdg_config);
    let _home_guard = EnvGuard::set("HOME", home_dir.path());
    let _config_guard = EnvGuard::remove("XI_CONFIG");

    let sources = super::cascade_sources(Some(project_dir.path()));
    let non_system: Vec<_> = sources
      .iter()
      .filter(|p| !p.starts_with("/etc/xi"))
      .cloned()
      .collect();

    assert_eq!(
      non_system,
      vec![user_config, project_file, local_file],
      "user XDG config must rank below project files, .xi.toml below \
       .xi.local.toml"
    );
    Ok(())
  }

  /// A root-only `/etc/xi/config.toml` is the real-world shape of
  /// this: the rung exists, this user cannot read it, and before the
  /// fix that discarded every readable rung too, silently, leaving a
  /// build with no cache targets and no explanation.
  #[test]
  #[serial]
  fn an_unreadable_rung_is_skipped_rather_than_voiding_the_cascade()
  -> Result<()> {
    let home_dir = tempdir()?;
    let xdg_config = home_dir.path().join(".config");
    fs::create_dir_all(xdg_config.join("xi"))?;
    let unreadable = xdg_config.join("xi").join("config.toml");
    fs::write(
      &unreadable,
      "[cache.unreadable]\npush_url = \"file:///a\"\n",
    )?;
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000))?;

    let readable_dir = tempdir()?;
    let readable = readable_dir.path().join("readable.toml");
    fs::write(&readable, "[cache.readable]\npush_url = \"file:///b\"\n")?;

    let _xdg_guard = EnvGuard::set("XDG_CONFIG_HOME", &xdg_config);
    let _home_guard = EnvGuard::set("HOME", home_dir.path());
    let _config_guard = EnvGuard::set("XI_CONFIG", &readable);

    let store = ConfigStore::load_default()?;
    let config = store.config()?;
    let names: Vec<&str> = config
      .cache
      .targets
      .iter()
      .map(|target| target.name.as_str())
      .collect();

    // Restore the mode so the tempdir can clean itself up.
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600))?;

    // Not an equality check: the machine running this may have a real
    // /etc/xi/config.toml contributing its own targets, and that rung
    // is exactly the one this behaviour exists to tolerate.
    assert!(
      names.contains(&"readable"),
      "the readable rung must survive an unreadable one, got {names:?}"
    );
    assert!(
      !names.contains(&"unreadable"),
      "the unreadable rung cannot contribute targets, got {names:?}"
    );
    Ok(())
  }

  #[test]
  #[serial]
  fn cascade_sources_ranks_xi_config_above_every_other_rung() -> Result<()> {
    let dir = tempdir()?;
    let explicit = dir.path().join("explicit.toml");
    fs::write(&explicit, "[cache]\n")?;

    let _config_guard = EnvGuard::set("XI_CONFIG", &explicit);

    let sources = super::cascade_sources(Some(dir.path()));
    assert_eq!(
      sources.last(),
      Some(&explicit),
      "XI_CONFIG/--config must outrank system, user, and project rungs"
    );
    Ok(())
  }

  #[test]
  fn missing_file_loads_as_default_config() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");

    let store = ConfigStore::load_from(&path)?;

    let _config = store.config()?;
    assert!(!path.exists());
    Ok(())
  }

  #[test]
  fn save_preserves_comments_and_unknown_fields() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(&path, "# keep me\n[unknown]\nvalue = 1\n")?;

    let store = ConfigStore::load_from(&path)?;
    store.save()?;

    let written = fs::read_to_string(&path)?;
    assert!(written.contains("# keep me"));
    assert!(written.contains("[unknown]"));
    assert!(written.contains("value = 1"));
    Ok(())
  }

  #[test]
  fn save_creates_private_file() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("xi").join("config.toml");
    let store = ConfigStore::load_from(&path)?;
    store.save()?;

    let mode = fs::metadata(&path)?.permissions().mode();
    assert_eq!(0, mode & 0o077);
    Ok(())
  }

  #[test]
  #[serial]
  fn xi_config_overrides_default_path() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("custom.toml");
    let _config = EnvGuard::set("XI_CONFIG", &path);

    assert_eq!(path, default_config_path()?);
    Ok(())
  }

  #[test]
  #[serial]
  fn xdg_config_home_falls_back_when_no_override_exists() -> Result<()> {
    let dir = tempdir()?;
    let _config = EnvGuard::remove("XI_CONFIG");
    let _xdg = EnvGuard::set("XDG_CONFIG_HOME", dir.path());

    assert_eq!(
      dir.path().join("xi").join("config.toml"),
      default_config_path()?
    );
    Ok(())
  }

  #[test]
  fn build_config_defaults_when_missing() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;

    assert!(config.build.nom);
    assert!(!config.build.show_trace);
    assert!(!config.build.keep_going);
    assert!(!config.build.impure);
    assert!(!config.build.accept_flake_config);
    assert!(!config.build.offline);
    assert!(config.build.max_jobs.is_none());
    assert_eq!(config.build.connect_timeout, Some(5));
    Ok(())
  }

  #[test]
  fn build_config_parses_all_fields() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[build]\nnom = false\nshow_trace = true\nkeep_going = true\nimpure = \
       true\naccept_flake_config = true\noffline = true\nmax_jobs = \
       8\nconnect_timeout = 10\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;

    assert!(!config.build.nom);
    assert!(config.build.show_trace);
    assert!(config.build.keep_going);
    assert!(config.build.impure);
    assert!(config.build.accept_flake_config);
    assert!(config.build.offline);
    assert_eq!(config.build.max_jobs, Some(8));
    assert_eq!(config.build.connect_timeout, Some(10));
    Ok(())
  }

  #[test]
  fn connect_timeout_zero_disables() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(&path, "[build]\nconnect_timeout = 0\n")?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert_eq!(config.build.connect_timeout, None);
    Ok(())
  }

  #[test]
  fn rejects_unknown_top_level_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[unknown]\nvalue = 1\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(
      err.to_string().contains("unknown key(s) in top level"),
      "unexpected error: {err}"
    );
  }

  #[test]
  fn rejects_flat_cache_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache]\npush_url = \"s3://bucket\"\nsigning_key = \"key\"\n",
    )
    .unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    let msg = err.to_string();
    assert!(
      msg.contains("unknown key(s) in [cache]"),
      "unexpected: {msg}"
    );
    assert!(msg.contains("push_url"), "should mention push_url: {msg}");
    assert!(
      msg.contains("sub-tables"),
      "should hint about sub-tables: {msg}"
    );
  }

  #[test]
  fn rejects_unknown_cache_target_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.my-s3]\npush_url = \"s3://bucket\"\nbogus = true\n",
    )
    .unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    let msg = err.to_string();
    assert!(
      msg.contains("unknown key(s) in [cache.my-s3]"),
      "unexpected: {msg}"
    );
  }

  #[test]
  fn rejects_unknown_build_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[build]\ntypo = true\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(
      err.to_string().contains("unknown key(s) in [build]"),
      "unexpected: {err}"
    );
  }

  #[test]
  fn rejects_unknown_develop_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[develop]\nfoo = 42\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(
      err.to_string().contains("unknown key(s) in [develop]"),
      "unexpected: {err}"
    );
  }

  #[test]
  fn repl_theme_defaults_to_default_when_missing() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert_eq!(config.repl.theme, xi_repl::theme::ThemeName::Default);
    Ok(())
  }

  #[test]
  fn repl_theme_parses_a_known_name() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(&path, "[repl]\ntheme = \"dracula\"\n")?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert_eq!(config.repl.theme, xi_repl::theme::ThemeName::Dracula);
    Ok(())
  }

  #[test]
  fn repl_theme_rejects_an_unknown_name() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[repl]\ntheme = \"not-a-theme\"\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("not-a-theme"), "unexpected: {msg}");
    assert!(msg.contains("dracula"), "should list valid names: {msg}");
  }

  #[test]
  fn rejects_unknown_repl_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[repl]\nfoo = 1\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(
      err.to_string().contains("unknown key(s) in [repl]"),
      "unexpected: {err}"
    );
  }

  #[test]
  fn accepts_valid_full_config() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache]\nasync_push = true\n\n[cache.my-s3]\npush_url = \
       \"s3://bucket\"\nsigning_key = \"/path/to/key\"\n\n[build]\nnom = \
       false\n\n[develop]\neval_interval = 10\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert!(config.cache.async_push);
    assert_eq!(config.cache.targets.len(), 1);
    assert_eq!(config.cache.targets[0].name, "my-s3");
    Ok(())
  }

  #[test]
  fn cloudflare_r2_target_parses_provider_and_bucket() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.personal]\nprovider = \"cloudflare-r2\"\naccount_id = \
       \"abc123\"\nbucket = \"nix-cache\"\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    let target = &config.cache.targets[0];
    assert_eq!(
      target.resolved_s3_uri(),
      "s3://nix-cache?region=auto&endpoint=https://abc123.r2.cloudflarestorage.com"
    );
    Ok(())
  }

  #[test]
  fn unknown_provider_is_a_load_time_error() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.bad]\nprovider = \"not-a-real-provider\"\nbucket = \"x\"\n",
    )
    .unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(err.to_string().contains("not-a-real-provider"));
  }

  #[test]
  fn credentials_sub_table_parses_both_files() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.my-s3]\npush_url = \
       \"s3://bucket\"\n\n[cache.my-s3.credentials]\naccess-key-id-file = \
       \"/run/secrets/akid\"\nsecret-access-key-file = \
       \"/run/secrets/secret\"\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    let creds = config.cache.targets[0].credentials.as_ref().unwrap();
    assert_eq!(
      creds.access_key_id_file.as_deref(),
      Some("/run/secrets/akid")
    );
    assert_eq!(
      creds.secret_access_key_file.as_deref(),
      Some("/run/secrets/secret")
    );
    Ok(())
  }

  #[test]
  fn push_url_file_key_parses() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.my-s3]\npush-url-file = \"/run/secrets/cache-url\"\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert_eq!(
      config.cache.targets[0].push_url_file.as_deref(),
      Some("/run/secrets/cache-url")
    );
    assert_eq!(config.cache.targets[0].push_url, None);
    Ok(())
  }

  #[test]
  fn rejects_unknown_credentials_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[cache.my-s3.credentials]\nbogus = \"x\"\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    assert!(
      err
        .to_string()
        .contains("unknown key(s) in [cache.my-s3.credentials]"),
      "unexpected: {err}"
    );
  }

  #[test]
  fn match_default_and_required_parse() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "[cache.corp]\npush_url = \"s3://bucket\"\nmatch = \
       [\"gitlab.corp.example.com/*\"]\ndefault = true\nrequired = true\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    let target = &config.cache.targets[0];
    assert_eq!(target.match_patterns, vec!["gitlab.corp.example.com/*"]);
    assert!(target.default);
    assert!(target.required);
    Ok(())
  }

  #[test]
  fn preset_resolves_pull_url_and_public_key() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(&path, "[cache.community]\npreset = \"nix-community\"\n")?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    let target = &config.cache.targets[0];
    assert_eq!(
      target.pull_url.as_deref(),
      Some("https://nix-community.cachix.org")
    );
    assert!(target.pull_public_key.is_some());
    Ok(())
  }

  #[test]
  fn unknown_preset_is_a_load_time_error() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[cache.x]\npreset = \"not-a-real-preset\"\n").unwrap();

    let store = ConfigStore::load_from(&path).unwrap();
    let err = store.config().unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("not-a-real-preset"));
    assert!(msg.contains("nix-community"));
  }

  #[test]
  fn max_parallel_jobs_parses_at_cache_top_level() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(&path, "[cache]\nmax_parallel_jobs = 3\n")?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert_eq!(config.cache.max_parallel_jobs, Some(3));
    Ok(())
  }

  // -- !include / !include_try (xi-binary-cache-include) ------------------

  #[test]
  fn include_try_of_a_missing_file_loads_successfully() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "!include_try ./not-mounted-yet.toml\n[build]\nnom = false\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert!(!config.build.nom);
    assert!(config.cache.targets.is_empty());
    Ok(())
  }

  #[test]
  fn bare_include_of_a_missing_file_is_a_load_error_naming_the_path() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "!include ./does-not-exist.toml\n").unwrap();

    let err = ConfigStore::load_from(&path).unwrap_err();
    assert!(err.to_string().contains("does-not-exist.toml"));
  }

  #[test]
  fn included_files_table_overrides_the_base_files() -> Result<()> {
    let dir = tempdir()?;
    let base_path = dir.path().join("config.toml");
    let fragment_path = dir.path().join("fragment.toml");
    fs::write(&fragment_path, "[cache.corp]\nbucket = \"real-bucket\"\n")?;
    fs::write(
      &base_path,
      "!include_try ./fragment.toml\n[cache.corp]\npush_url = \
       \"s3://placeholder\"\nbucket = \"placeholder\"\n",
    )?;

    let store = ConfigStore::load_from(&base_path)?;
    let config = store.config()?;
    assert_eq!(
      config.cache.targets[0].bucket.as_deref(),
      Some("real-bucket")
    );
    // Keys the fragment didn't mention survive from the base file.
    assert_eq!(
      config.cache.targets[0].push_url.as_deref(),
      Some("s3://placeholder")
    );
    Ok(())
  }

  #[test]
  fn include_cycle_is_detected() {
    let dir = tempdir().unwrap();
    let a_path = dir.path().join("a.toml");
    let b_path = dir.path().join("b.toml");
    fs::write(&a_path, "!include_try ./b.toml\n").unwrap();
    fs::write(&b_path, "!include_try ./a.toml\n").unwrap();

    let err = ConfigStore::load_from(&a_path).unwrap_err();
    assert!(err.to_string().contains("cycle"));
  }

  #[test]
  fn include_path_is_resolved_relative_to_the_including_file() -> Result<()> {
    let dir = tempdir()?;
    let sub_dir = dir.path().join("nested");
    fs::create_dir_all(&sub_dir)?;
    let base_path = sub_dir.join("config.toml");
    let fragment_path = sub_dir.join("fragment.toml");
    fs::write(&fragment_path, "[build]\nnom = false\n")?;
    fs::write(&base_path, "!include ./fragment.toml\n")?;

    let store = ConfigStore::load_from(&base_path)?;
    let config = store.config()?;
    assert!(!config.build.nom);
    Ok(())
  }
}
