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
  /// The removed `ci_backend` key, as written, when it is still there.
  ///
  /// Task 2.9 of `xi-single-build-backend`, and the key could not simply
  /// be dropped. It is listed in `BUILD` below, which `reject_unknown`
  /// consumes, and `reject_unknown` **returns an error**: deleting the
  /// entry does not make xi ignore the key, it makes xi refuse to start
  /// for everyone who still has it. The operator who reported `xi-6jes`
  /// has `ci_backend = "nix-fast-build"` set today, so that would have
  /// turned one outage into two.
  ///
  /// So the key stays accepted, is acted on nowhere, and `Some` is the
  /// signal to warn by name.
  pub ci_backend:          Option<String>,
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
      ci_backend:          None,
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
      // Removed as a setting, retained as an accepted key: this list is
      // an allowlist whose absence is an error, not an ignore. See
      // `BuildConfig::ci_backend`.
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

    let ci_backend = table
      .get("ci_backend")
      .and_then(toml_edit::Item::as_str)
      .map(ToString::to_string);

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

  /// The directory holding this store's `config.toml`.
  ///
  /// Exposed because `xi cache key` derives a target's signing-key path
  /// from it, and resolving `XDG_CONFIG_HOME` a second time instead
  /// would ignore `XI_CONFIG`: an operator running with
  /// `XI_CONFIG=/etc/xi/config.toml` would get a key under `~/.config`
  /// recorded by a file that cannot be moved together with it.
  #[must_use]
  pub fn directory(&self) -> &Path {
    self.path.parent().unwrap_or_else(|| Path::new("."))
  }

  /// Record `key_path` as `[cache.<target>] signing_key` in the
  /// in-memory document.
  ///
  /// A `toml_edit` edit rather than a serialize-the-whole-config round
  /// trip, for the reason `save_preserves_comments_and_unknown_fields`
  /// exists: the operator's comments, key order and keys xi does not
  /// model all survive, so recording one derived path does not silently
  /// rewrite a file xi only partly understands.
  ///
  /// Does not write. [`Self::save_unless_managed`] decides whether the
  /// edit may reach the disk at all.
  ///
  /// # Errors
  ///
  /// Returns an error when `key_path` is not valid UTF-8, or when
  /// `[cache]` or `[cache.<target>]` is present as something other than
  /// a table - an inline `cache = { r2 = { ... } }`, which
  /// [`Self::read_cache_config`] does not read either.
  pub fn set_cache_signing_key(
    &mut self,
    target: &str,
    key_path: &Path,
  ) -> Result<()> {
    let value = key_path.to_str().ok_or_else(|| {
      color_eyre::eyre::eyre!(
        "signing key path {} is not valid UTF-8 and cannot be recorded in {}",
        key_path.display(),
        self.path.display()
      )
    })?;

    if self.document.get("cache").is_none() {
      let mut table = toml_edit::Table::new();
      // Implicit so a config gaining its first target renders
      // `[cache.r2]` on its own rather than an empty `[cache]` header
      // above it. Only ever set on a table this call created, because
      // `set_implicit` on one the operator wrote is xi having an opinion
      // about their formatting.
      table.set_implicit(true);
      self.document.insert("cache", toml_edit::Item::Table(table));
    }

    let cache = self
      .document
      .get_mut("cache")
      .and_then(toml_edit::Item::as_table_mut)
      .ok_or_else(|| {
        color_eyre::eyre::eyre!(
          "[cache] in {} is not a table, so [cache.{target}] cannot be \
           recorded",
          self.path.display()
        )
      })?;

    let entry = cache
      .entry(target)
      .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
    let table = entry.as_table_mut().ok_or_else(|| {
      color_eyre::eyre::eyre!(
        "[cache.{target}] in {} is not a table, so signing_key cannot be \
         recorded there",
        self.path.display()
      )
    })?;
    table.insert("signing_key", toml_edit::value(value));
    Ok(())
  }

  /// Whether a Nix module owns this store's `config.toml`.
  ///
  /// The same predicate `cache-prestage` applies to `nix.conf`, applied
  /// to the other file xi writes. Ownership is a property of a path, not
  /// of a scope, which is why one detector serves both.
  #[must_use]
  pub fn ownership(&self) -> xi_core::sources::cache_prestage::Ownership {
    xi_core::sources::cache_prestage::Ownership::detect(&self.path)
  }

  /// [`Self::save`], but only when nothing else owns the file.
  ///
  /// `save` had no production caller until `xi cache key`, and two
  /// things it does not check turn out to matter the moment one exists.
  ///
  /// **A Nix module may own the file.** [`write_private`] opens with
  /// `create(true).write(true).truncate(true)`, and opening a symlink
  /// for writing *follows* it - so against the store path xi's own
  /// home-manager module installs through
  /// `xdg.configFile."xi/config.toml"` the open fails `EROFS`, and the
  /// [`set_user_only_file`] right after it would fail the same way. A
  /// raw `EROFS` from inside a write is not how an operator should learn
  /// that their configuration is declarative.
  ///
  /// **The document in memory is not always the document on disk.**
  /// [`Self::load_from`] folds every `!include`d file into one
  /// `DocumentMut` and blanks out the directive lines, so writing it
  /// back would inline every included file's content into `config.toml`
  /// and delete the `!include` that put it there. That is silent data
  /// loss rather than a failed write, and it is refused for the same
  /// reason: xi must not learn an operator's layout by destroying it.
  ///
  /// Neither refusal is an error. "Something else owns this file" is an
  /// answer, following `cache_prestage`'s own rule that a "nothing
  /// happened" reply is not a malfunction, and the caller renders the
  /// assignment to add instead - see [`cache_signing_key_assignment`].
  ///
  /// # Errors
  ///
  /// Propagates [`Self::save`]'s errors, and only those: a refusal is a
  /// value, not an error.
  pub fn save_unless_managed(&self) -> Result<SaveOutcome> {
    if self.ownership().is_declarative() {
      debug!(
        "[config] {} is installed by a Nix module; not writing",
        self.path.display()
      );
      return Ok(SaveOutcome::RefusedDeclarative);
    }
    if self.has_include_directives() {
      debug!(
        "[config] {} assembles itself from !include directives; not writing",
        self.path.display()
      );
      return Ok(SaveOutcome::RefusedIncluded);
    }
    self.save()?;
    Ok(SaveOutcome::Written)
  }

  /// Whether the file on disk assembles itself from other files.
  ///
  /// Read at save time rather than remembered from load time, so the
  /// answer is about the bytes a write would replace rather than about
  /// the bytes a load happened to see. A missing file has no directives,
  /// which is the first-ever-`save` case.
  fn has_include_directives(&self) -> bool {
    fs::read_to_string(&self.path)
      .is_ok_and(|raw| !extract_include_directives(&raw).0.is_empty())
  }
}

/// What [`ConfigStore::save_unless_managed`] did, or declined to do.
///
/// Three states rather than a `Result`, because two of them are answers
/// and only a real I/O failure is an error. A caller matching on this
/// has to say something for each, which is the point: both refusals need
/// the operator told what to do instead, and a `bool` would have let a
/// caller treat "not written" as "written".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
  /// The file was written.
  Written,
  /// A Nix module installs `config.toml` as a store symlink, so the
  /// write would have followed the symlink into the read-only store.
  RefusedDeclarative,
  /// `config.toml` assembles itself from `!include`d files, so writing
  /// the merged document back would inline them and delete the
  /// directives.
  RefusedIncluded,
}

impl SaveOutcome {
  /// Whether anything reached the disk.
  #[must_use]
  pub const fn wrote(self) -> bool {
    matches!(self, Self::Written)
  }

  /// Why nothing was written, in words an operator can act on, or `None`
  /// when something was.
  ///
  /// Here rather than at the call site so the two refusals cannot be
  /// explained one way by `xi cache key` and another way by the next
  /// verb that writes `config.toml`.
  #[must_use]
  pub const fn because(self) -> Option<&'static str> {
    match self {
      Self::Written => None,
      Self::RefusedDeclarative => {
        Some("config.toml is installed by a Nix module as a store symlink")
      },
      Self::RefusedIncluded => {
        Some("config.toml is assembled from !include directives")
      },
    }
  }
}

/// The module option carrying one target's `signing_key` when
/// `config.toml` is itself module-managed.
///
/// `programs.xi.settings` is a freeform TOML type on both module heads
/// (`modules/nixos/settings.nix`, `modules/home-manager/settings.nix`),
/// so the option path is the TOML path with `.` separators and nothing
/// else. That is why one spelling serves both scopes and does not have
/// to branch on which module installed the file.
///
/// The target name is always quoted, for the reason
/// `cache_prestage::quote_attr` always quotes: a cache can be named
/// after the host it lives on, and the unquoted spelling would split
/// `cache.example.com` into three attributes.
#[must_use]
pub fn cache_signing_key_option(target_name: &str) -> String {
  format!("programs.xi.settings.cache.{target_name:?}.signing_key")
}

/// The whole line an operator adds to their Nix configuration when xi
/// may not record a derived key path itself.
///
/// Rendered as the assignment rather than as prose, because the operator
/// has to paste it: a sentence describing where the value goes is a
/// sentence they have to translate back into Nix.
#[must_use]
pub fn cache_signing_key_assignment(
  target_name: &str,
  key_path: &Path,
) -> String {
  format!(
    "{} = \"{}\";",
    cache_signing_key_option(target_name),
    key_path.display()
  )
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
  // The section name goes INTO the sentence rather than into a label of
  // its own. Both spellings print the same bytes; only this one keeps the
  // TOML header out of a literal that is wholly a bracketed token, which
  // is the single shape `xtask arch`'s formatting class reads as a label
  // (`formatting.rs::presentation_in`). The brackets are TOML's syntax,
  // not this project's vocabulary, so there is no component to port here,
  // only a literal to stop mis-reading. The siblings that already name a
  // section in an error, `reject_unknown`'s caller at the `[cache]` hint
  // and the `[cache.{name}]` wrappers, spell it inline for the same
  // reason.
  if section.is_empty() {
    bail!("unknown key(s) in top level: {}", unknown.join(", "));
  }
  bail!("unknown key(s) in [{section}]: {}", unknown.join(", "));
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
      "[build]\nshow_trace = true\nkeep_going = true\nimpure = \
       true\naccept_flake_config = true\noffline = true\nmax_jobs = \
       8\nconnect_timeout = 10\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;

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
       \"s3://bucket\"\nsigning_key = \"/path/to/key\"\n\n[build]\nshow_trace \
       = true\n\n[develop]\neval_interval = 10\n",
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
      "!include_try ./not-mounted-yet.toml\n[build]\nshow_trace = true\n",
    )?;

    let store = ConfigStore::load_from(&path)?;
    let config = store.config()?;
    assert!(config.cache.targets.is_empty());
    // `show_trace` defaults to false, so this is what proves a missing
    // `!include_try` does not discard the base document's own body.
    // Commit c0c977f removed the `[build]` key this test used to assert
    // on and rewrote the fixture to `show_trace = true` without
    // restoring an equivalent assertion, so the body went unchecked.
    assert!(config.build.show_trace);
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
    fs::write(&fragment_path, "[build]\nshow_trace = true\n")?;
    fs::write(&base_path, "!include ./fragment.toml\n")?;

    let store = ConfigStore::load_from(&base_path)?;
    let config = store.config()?;
    // `show_trace` defaults to false and only the FRAGMENT sets it, so
    // this holds only if `./fragment.toml` resolved against the including
    // file's own directory AND merged. Commit c0c977f removed the
    // `[build]` key this test used to assert on and rewrote the fixture
    // to `show_trace = true` without restoring the assertion, which left
    // the test proving only that the load did not error, and left
    // `config` unused.
    assert!(config.build.show_trace);
    Ok(())
  }
}

/// `xi cache key`'s half of `config.toml`: recording a derived
/// `signing_key`, and declining to when something else owns the file.
///
/// A module of its own rather than more cases in `tests` above, because
/// every one of these is about [`ConfigStore::save_unless_managed`]
/// rather than about parsing, and because the store-symlink fixtures
/// need their own environment guard.
#[cfg(test)]
#[expect(clippy::unwrap_used, clippy::expect_used, reason = "Fine in tests")]
mod signing_key_record_tests {
  use std::{fs, os::unix::fs::PermissionsExt, path::Path};

  use serial_test::serial;
  use tempfile::tempdir;

  use super::{
    ConfigStore,
    SaveOutcome,
    cache_signing_key_assignment,
    cache_signing_key_option,
  };

  /// Sets `XI_NIX_SYSROOT` for one test and puts it back afterwards.
  ///
  /// A second copy of `tests::EnvGuard` rather than a shared one,
  /// because that type is private to its own module and widening it to
  /// share would make a test helper part of this file's surface. Every
  /// test that uses this is `#[serial]`: the process environment is
  /// shared, so two of them at once would read each other's sysroot.
  struct SysrootGuard {
    previous: Option<std::ffi::OsString>,
  }

  impl SysrootGuard {
    fn set(root: &Path) -> Self {
      let guard = Self {
        previous: std::env::var_os("XI_NIX_SYSROOT"),
      };
      unsafe {
        std::env::set_var("XI_NIX_SYSROOT", root);
      }
      guard
    }
  }

  impl Drop for SysrootGuard {
    fn drop(&mut self) {
      unsafe {
        if let Some(value) = &self.previous {
          std::env::set_var("XI_NIX_SYSROOT", value);
        } else {
          std::env::remove_var("XI_NIX_SYSROOT");
        }
      }
    }
  }

  /// A `config.toml` presented the way home-manager's
  /// `xdg.configFile."xi/config.toml"` presents it: a symlink into the
  /// store, pointing at a file nothing may write.
  ///
  /// Returns the sysroot, the symlink an operator would open, and the
  /// store file behind it.
  fn store_managed_fixture(
    root: &Path,
    body: &str,
  ) -> (std::path::PathBuf, std::path::PathBuf) {
    let store = root.join("nix/store/aaaa-xi-config");
    fs::create_dir_all(&store).unwrap();
    let store_file = store.join("config.toml");
    fs::write(&store_file, body).unwrap();

    let xi_dir = root.join("home/.config/xi");
    fs::create_dir_all(&xi_dir).unwrap();
    let link = xi_dir.join("config.toml");
    std::os::unix::fs::symlink(&store_file, &link).unwrap();

    // Read-only, as the real store is. A write that got through would
    // fail here rather than quietly succeeding and leaving the test
    // passing for the wrong reason.
    fs::set_permissions(&store_file, fs::Permissions::from_mode(0o444))
      .unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o555)).unwrap();

    (link, store_file)
  }

  /// Put the fixture's modes back so `TempDir::drop` can clean up.
  fn reopen_fixture(store_file: &Path) {
    let store = store_file.parent().unwrap();
    let _ = fs::set_permissions(store, fs::Permissions::from_mode(0o755));
    let _ = fs::set_permissions(store_file, fs::Permissions::from_mode(0o644));
  }

  // 1.4. The first production caller of `save`.
  #[test]
  fn a_derived_key_path_is_recorded_without_losing_the_file_around_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
      &path,
      "# mine, keep it\n[cache.r2]\npush_url = \"s3://bucket\"\n",
    )
    .unwrap();

    let mut store = ConfigStore::load_from(&path).unwrap();
    store
      .set_cache_signing_key("r2", Path::new("/cfg/xi/keys/r2.secret"))
      .unwrap();
    assert_eq!(store.save_unless_managed().unwrap(), SaveOutcome::Written);

    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains("# mine, keep it"), "{written}");
    assert!(written.contains("push_url = \"s3://bucket\""), "{written}");
    assert!(
      written.contains("signing_key = \"/cfg/xi/keys/r2.secret\""),
      "{written}"
    );

    // And it reads back as the field xi parses, not merely as text.
    let reloaded = ConfigStore::load_from(&path).unwrap();
    let target = reloaded
      .config()
      .unwrap()
      .cache
      .targets
      .into_iter()
      .find(|t| t.name == "r2")
      .expect("r2 is still there");
    assert_eq!(
      target.signing_key.as_deref(),
      Some("/cfg/xi/keys/r2.secret")
    );

    // `write_private`'s posture is unchanged: still the invoking user's
    // only.
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "got {mode:o}");
  }

  #[test]
  fn a_config_with_no_cache_table_gains_one_target_header() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");

    let mut store = ConfigStore::load_from(&path).unwrap();
    store
      .set_cache_signing_key("r2", Path::new("/cfg/xi/keys/r2.secret"))
      .unwrap();
    store.save_unless_managed().unwrap();

    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains("[cache.r2]"), "{written}");
    assert!(
      !written.contains("[cache]\n"),
      "an empty [cache] header says nothing: {written}"
    );
    assert!(ConfigStore::load_from(&path).unwrap().config().is_ok());
  }

  // 1.4b. The regression guard for the defect found in review: `save`
  // called unconditionally cannot work under the home-manager module.
  #[test]
  #[serial]
  fn a_store_managed_config_toml_is_refused_with_no_write_and_no_erofs() {
    let dir = tempdir().unwrap();
    let (link, store_file) = store_managed_fixture(
      dir.path(),
      "[cache.r2]\npush_url = \"s3://bucket\"\n",
    );
    let _sysroot = SysrootGuard::set(dir.path());
    let before = fs::read_to_string(&store_file).unwrap();

    let mut store = ConfigStore::load_from(&link).unwrap();
    assert!(
      store.ownership().is_declarative(),
      "the fixture is the shape home-manager installs"
    );
    store
      .set_cache_signing_key("r2", Path::new("/cfg/xi/keys/r2.secret"))
      .unwrap();

    // `Ok`, not an error: this is the whole claim. A raw EROFS from
    // inside `write_private` must not be how the operator learns the
    // file is managed.
    let outcome = store.save_unless_managed().unwrap();

    assert_eq!(outcome, SaveOutcome::RefusedDeclarative);
    assert!(!outcome.wrote());
    assert!(
      outcome
        .because()
        .is_some_and(|why| why.contains("Nix module")),
      "the refusal has to say who owns the file"
    );
    assert_eq!(
      fs::read_to_string(&store_file).unwrap(),
      before,
      "nothing may reach the store path"
    );
    assert!(
      fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink(),
      "the symlink itself must survive too"
    );

    reopen_fixture(&store_file);
  }

  #[test]
  #[serial]
  fn an_unmanaged_config_toml_under_the_same_sysroot_still_writes() {
    let dir = tempdir().unwrap();
    // Same sysroot, so the store directory resolves the same way; the
    // only difference is that this file is nobody's but the operator's.
    let (_link, store_file) = store_managed_fixture(dir.path(), "\n");
    let _sysroot = SysrootGuard::set(dir.path());

    let plain = dir.path().join("home/.config/xi/plain.toml");
    fs::write(&plain, "[cache.r2]\n").unwrap();

    let mut store = ConfigStore::load_from(&plain).unwrap();
    store
      .set_cache_signing_key("r2", Path::new("/cfg/xi/keys/r2.secret"))
      .unwrap();

    assert_eq!(store.save_unless_managed().unwrap(), SaveOutcome::Written);
    assert!(
      fs::read_to_string(&plain).unwrap().contains("signing_key"),
      "ownership is a property of a path, not of a host"
    );

    reopen_fixture(&store_file);
  }

  #[test]
  fn an_included_config_toml_is_refused_rather_than_flattened() {
    let dir = tempdir().unwrap();
    let included = dir.path().join("targets.toml");
    fs::write(&included, "[cache.r2]\npush_url = \"s3://bucket\"\n").unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "!include targets.toml\n[build]\nkeep_going = true\n")
      .unwrap();
    let before = fs::read_to_string(&path).unwrap();

    let mut store = ConfigStore::load_from(&path).unwrap();
    store
      .set_cache_signing_key("r2", Path::new("/cfg/xi/keys/r2.secret"))
      .unwrap();

    let outcome = store.save_unless_managed().unwrap();

    assert_eq!(outcome, SaveOutcome::RefusedIncluded);
    assert_eq!(
      fs::read_to_string(&path).unwrap(),
      before,
      "writing the merged document would inline targets.toml and delete the \
       !include that put it there"
    );
    assert!(
      outcome
        .because()
        .is_some_and(|why| why.contains("!include")),
      "the refusal has to name the directive"
    );
  }

  #[test]
  fn the_module_assignment_names_the_option_and_the_path() {
    assert_eq!(
      cache_signing_key_option("r2"),
      "programs.xi.settings.cache.\"r2\".signing_key"
    );
    // A cache named after the host it lives on must not split into
    // three attributes.
    assert_eq!(
      cache_signing_key_option("cache.example.com"),
      "programs.xi.settings.cache.\"cache.example.com\".signing_key"
    );

    let line =
      cache_signing_key_assignment("r2", Path::new("/cfg/xi/keys/r2.secret"));
    assert_eq!(
      line,
      "programs.xi.settings.cache.\"r2\".signing_key = \
       \"/cfg/xi/keys/r2.secret\";"
    );
  }

  #[test]
  fn the_config_directory_is_the_one_holding_the_config_file() {
    let store = ConfigStore::load_from("/etc/xi/config.toml").unwrap();
    assert_eq!(store.directory(), Path::new("/etc/xi"));
  }
}
