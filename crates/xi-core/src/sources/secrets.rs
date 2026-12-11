//! The `[sources.secrets.<name>]` stanza.
//!
//! Secrets are declared next to the rest of the sources config but are
//! deliberately *not* part of the scalar precedence ladder in
//! [`super::config::Layers`]: a secret is a record, not a value, so the
//! ladder merges them by name instead of letting one rung replace the
//! whole set.
//!
//! The payloads never enter a Nix closure. `xi push` uploads them
//! out-of-band over SSH, which is the whole reason this stanza exists
//! rather than a `builtins.readFile` in the flake.
//!
//! Owned by the `xi-sources-push` capability; parsed here because
//! `xi-core` is where the `[sources]` table is read and because the
//! daemons cannot depend on the push crate.

use std::{
  collections::{BTreeMap, BTreeSet, hash_map::RandomState},
  fmt,
  hash::{BuildHasher as _, Hasher as _},
  path::{Component, Path, PathBuf},
  sync::OnceLock,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::config::{ConfigError, line_of};

/// Every key a `[sources.secrets.<name>]` table accepts.
///
/// Closed, like [`super::config::SOURCES_KEYS`]: a typo is a load-time
/// error rather than a secret that silently lands with the wrong mode.
pub const SECRET_KEYS: &[&str] = &[
  "source",
  "destination",
  "owner",
  "group",
  "mode",
  "upload-at",
  "upload_at",
];

/// Mode a secret lands with when the stanza does not say.
pub const DEFAULT_SECRET_MODE: &str = "0600";

/// Owner a secret lands as when the stanza does not say.
pub const DEFAULT_SECRET_OWNER: &str = "root";

/// When in the push pipeline a secret is uploaded.
#[derive(
  Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum UploadAt {
  /// Before activation. The default, because a unit that needs the
  /// secret to start is the common case.
  #[default]
  PreActivate,
  /// After activation, for secrets a freshly activated generation has to
  /// be running to receive.
  PostActivate,
}

impl UploadAt {
  /// Both spellings, for the "one of a, b" error tail.
  pub const ALL: &'static [&'static str] = &["pre_activate", "post_activate"];

  /// Parse the config spelling, accepting snake and kebab case.
  ///
  /// The spec writes `pre_activate`; the rest of the `[sources]` table is
  /// kebab-case. Accepting both costs nothing and spares the operator a
  /// coin flip.
  #[must_use]
  pub fn from_config_str(raw: &str) -> Option<Self> {
    match raw.trim() {
      "pre_activate" | "pre-activate" => Some(Self::PreActivate),
      "post_activate" | "post-activate" => Some(Self::PostActivate),
      _ => None,
    }
  }

  /// Stable `snake_case` token used on the wire.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::PreActivate => "pre_activate",
      Self::PostActivate => "post_activate",
    }
  }
}

impl fmt::Display for UploadAt {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// One declared secret: a local file and where it lands on the target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretSpec {
  /// Stanza name, i.e. the `<name>` in `[sources.secrets.<name>]`.
  pub name:        String,
  /// Path on the operator's machine. May be relative to the config file.
  pub source:      PathBuf,
  /// Absolute path on the target.
  pub destination: PathBuf,
  /// Owning user on the target. Defaults to [`DEFAULT_SECRET_OWNER`].
  pub owner:       String,
  /// Owning group on the target. `None` means the owner's primary group.
  pub group:       Option<String>,
  /// Octal mode string. Defaults to [`DEFAULT_SECRET_MODE`].
  pub mode:        String,
  /// Which side of activation the upload happens on.
  pub upload_at:   UploadAt,
}

impl SecretSpec {
  /// The `source` path resolved against the directory holding the config
  /// file that declared it.
  ///
  /// A relative `source` is the documented spelling (`source = "./key"`),
  /// and a push can be started from any CWD, so the relative path has to
  /// be anchored to something stable.
  #[must_use]
  pub fn source_from(&self, config_dir: &Path) -> PathBuf {
    if self.source.is_absolute() {
      self.source.clone()
    } else {
      config_dir.join(&self.source)
    }
  }
}

/// Parse the `[sources.secrets]` sub-table.
///
/// `raw` and `path` are only used to build the file+line error location;
/// `table` is the already-parsed `secrets` table.
///
/// # Errors
///
/// Returns a [`ConfigError::File`] naming the offending stanza's line for
/// an unknown key, a wrongly-typed value, a missing required key, or a
/// value that fails validation.
pub fn parse_secrets_table(
  path: &Path,
  raw: &str,
  table: &toml_edit::Table,
) -> Result<BTreeMap<String, SecretSpec>, ConfigError> {
  let mut out = BTreeMap::new();

  for (name, item) in table {
    let line = table
      .key(name)
      .and_then(toml_edit::Key::span)
      .or_else(|| table.span())
      .map_or(1, |span| line_of(raw, span.start));
    let fail = |message: String| {
      ConfigError::File {
        path: path.to_path_buf(),
        line,
        message,
      }
    };

    let stanza = item.as_table().ok_or_else(|| {
      fail(format!(
        "[sources.secrets.{name}] must be a table of secret settings"
      ))
    })?;

    out.insert(name.to_owned(), parse_one_secret(name, stanza, &fail)?);
  }

  Ok(out)
}

/// Parse a single `[sources.secrets.<name>]` stanza.
fn parse_one_secret(
  name: &str,
  stanza: &toml_edit::Table,
  fail: &impl Fn(String) -> ConfigError,
) -> Result<SecretSpec, ConfigError> {
  for (key, _) in stanza {
    if !SECRET_KEYS.contains(&key) {
      return Err(fail(format!(
        "unknown key '{key}' in [sources.secrets.{name}]"
      )));
    }
  }

  let string = |key: &str| -> Result<Option<&str>, ConfigError> {
    stanza.get(key).map_or_else(
      || Ok(None),
      |item| {
        item.as_str().map(Some).ok_or_else(|| {
          fail(format!(
            "'{key}' in [sources.secrets.{name}] must be a string"
          ))
        })
      },
    )
  };

  let source = string("source")?.ok_or_else(|| {
    fail(format!("[sources.secrets.{name}] needs a 'source' path"))
  })?;
  if source.trim().is_empty() {
    return Err(fail(format!(
      "'source' in [sources.secrets.{name}] must not be empty"
    )));
  }

  let destination = string("destination")?.ok_or_else(|| {
    fail(format!(
      "[sources.secrets.{name}] needs a 'destination' path"
    ))
  })?;
  if !Path::new(destination.trim()).is_absolute() {
    return Err(fail(format!(
      "'destination' in [sources.secrets.{name}] must be absolute; got \
       '{destination}'"
    )));
  }

  let mode = match string("mode")? {
    Some(raw) => {
      validate_mode(raw).map_err(|m| {
        fail(format!("'mode' in [sources.secrets.{name}]: {m}"))
      })?;
      raw.trim().to_owned()
    },
    None => DEFAULT_SECRET_MODE.to_owned(),
  };

  let upload_at = match string("upload-at")?.or(string("upload_at")?) {
    Some(raw) => {
      UploadAt::from_config_str(raw).ok_or_else(|| {
        fail(format!(
          "'upload_at' in [sources.secrets.{name}] must be one of {}; got \
           '{raw}'",
          UploadAt::ALL.join(", ")
        ))
      })?
    },
    None => UploadAt::default(),
  };

  let owner = string("owner")?
    .map(str::trim)
    .filter(|o| !o.is_empty())
    .unwrap_or(DEFAULT_SECRET_OWNER)
    .to_owned();
  let group = string("group")?
    .map(str::trim)
    .filter(|g| !g.is_empty())
    .map(ToOwned::to_owned);

  Ok(SecretSpec {
    name: name.to_owned(),
    source: PathBuf::from(source.trim()),
    destination: PathBuf::from(destination.trim()),
    owner,
    group,
    mode,
    upload_at,
  })
}

/// Reject a mode string `chmod` would not accept.
///
/// # Errors
///
/// Returns the reason, without a location prefix.
pub fn validate_mode(raw: &str) -> Result<(), String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return Err("must not be empty".to_owned());
  }
  if !(3..=4).contains(&trimmed.len())
    || !trimmed.bytes().all(|b| (b'0'..=b'7').contains(&b))
  {
    return Err(format!(
      "must be a 3- or 4-digit octal string such as 0400; got '{trimmed}'"
    ));
  }
  Ok(())
}

/// Merge two secret sets, letting `high` win per name.
///
/// Per *name*, not per set: two config files each declaring a different
/// secret both contribute, which is what makes a machine-local stanza
/// usable alongside a repo-wide one.
#[must_use]
pub fn merge_secrets(
  high: &BTreeMap<String, SecretSpec>,
  low: &BTreeMap<String, SecretSpec>,
) -> BTreeMap<String, SecretSpec> {
  let mut merged = low.clone();
  for (name, spec) in high {
    merged.insert(name.clone(), spec.clone());
  }
  merged
}

/// Names declared both here and by a Nix secret module on the target.
///
/// `xi push` warns on each and defers to the module: agenix and sops-nix
/// put the secret in the activation script, so xi uploading the same name
/// out-of-band would race the module for the destination path.
#[must_use]
pub fn conflicting_names(
  declared: &BTreeMap<String, SecretSpec>,
  module_declared: &BTreeSet<String>,
) -> Vec<String> {
  declared
    .keys()
    .filter(|name| module_declared.contains(name.as_str()))
    .cloned()
    .collect()
}

/// What a file-surface diff may print for one path.
///
/// Two answers, and deliberately no third: a renderer may print a file's
/// bytes, or it may print the file's name and [`redacted_digest`]. A
/// "probably fine, show a preview" middle is exactly the state this type
/// exists to make unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disclosure {
  /// The name and a digest, and nothing else. The answer for everything
  /// not positively disclosed, which includes every path this module
  /// cannot classify.
  NameAndDigest,
  /// The bytes may be printed.
  Content,
}

/// Whether a file-surface diff may print the body of `path`.
///
/// A home-manager file surface on a developer machine holds SSH and
/// cluster credentials among a couple of hundred entries, so a walker
/// that prints content prints private keys into a terminal, a scrollback
/// buffer and very likely a pasted bug report. This function is the one
/// place that decides, and it fails closed.
///
/// # The contract a renderer has to honour
///
/// 1. Call this once per entry, with the path **on the machine** that an
///    operator would recognise, and never with the store path the entry
///    resolves through. A store path matches no declared secret and no
///    disclosure, so passing one is safe but useless; it is also not what was
///    classified, because a symlink's target is not its name.
/// 2. Reading the bytes is allowed; printing them is not. A
///    [`Disclosure::NameAndDigest`] entry still has to be read to be digested.
///    What must not happen is those bytes reaching a sink, a log record, an
///    error message, or a child process's argv.
/// 3. For [`Disclosure::NameAndDigest`], print the name and [`redacted_digest`]
///    and nothing else. Not a byte size, not a line count, not a first line:
///    each of those is a fact about the content of a file that was just
///    classified as a secret.
///
/// # What each argument is
///
/// `declared` is the `[sources.secrets]` map the sources model already
/// resolved, and `config_dir` is what a relative [`SecretSpec::source`]
/// anchors to, exactly as in [`SecretSpec::source_from`]. Both sides of a
/// declared secret count - its source on this machine and its destination
/// on the target - and a declared path covers everything under it, so a
/// directory-valued secret needs no second entry per file.
///
/// `disclosed` is the set of paths positively classified as *not* secret.
/// It is a parameter rather than a constant because nothing in this
/// workspace is in a position to assert that some path is safe to print;
/// an empty set is the correct default, and it means the diff reports
/// names and digests for everything. A disclosure has to survive
/// resolution as well as comparison: the path is followed through its
/// symlinks and may not land on a declared secret, and a path this
/// process cannot resolve stays redacted.
///
/// # Why there is no list of secret-looking paths here
///
/// Adding one would buy nothing. A dotfile directory full of keys is
/// redacted below because it is *unclassified*, so a pattern list would
/// only move the paths somebody thought of into a stronger branch while
/// leaving every path they did not think of exactly as safe as it already
/// is - and it would be the second list of secrets in this crate, which
/// is the thing the bead that asked for this function forbade.
#[must_use]
pub fn disclosure_for(
  path: &Path,
  declared: &BTreeMap<String, SecretSpec>,
  config_dir: &Path,
  disclosed: &BTreeSet<PathBuf>,
) -> Disclosure {
  let Some(subject) = comparable(path) else {
    // Not absolute, or walks up through `..`, so a comparison against it
    // could mean a different file than the one it spells. Unclassifiable
    // is secret.
    return Disclosure::NameAndDigest;
  };

  let is_declared = declared.values().any(|spec| {
    covers(&spec.source_from(config_dir), &subject)
      || covers(&spec.destination, &subject)
  });

  // Exact paths only on the disclosure side, never an ancestor:
  // disclosing a directory would also disclose whatever a later
  // generation drops into it, which is how a disclosed config directory
  // ends up printing the one file in it that holds a token.
  let is_disclosed = disclosed
    .iter()
    .filter_map(|entry| comparable(entry))
    .any(|entry| entry == subject);

  if is_declared || !is_disclosed {
    return Disclosure::NameAndDigest;
  }

  // The spelling is disclosed, so now the file behind the spelling has to
  // be too: a path is not a file, and a symlink nothing declares can
  // still resolve onto a declared secret, which the string comparison
  // above answers `Content` for.
  match behind(&subject) {
    // Nothing is there to read, so there is no body to print.
    Behind::Nothing => Disclosure::Content,
    Behind::Dangling | Behind::Unknown => Disclosure::NameAndDigest,
    Behind::File(real) => {
      let aliases_a_secret = declared.values().any(|spec| {
        resolves_under(&real, &spec.source_from(config_dir))
          || resolves_under(&real, &spec.destination)
      });
      if aliases_a_secret {
        Disclosure::NameAndDigest
      } else {
        Disclosure::Content
      }
    },
  }
}

/// What a path resolves to once its symlinks are followed.
enum Behind {
  /// The file the path really names.
  File(PathBuf),
  /// Nothing, so the path has no body a renderer could print.
  Nothing,
  /// A symlink whose target does not exist. The path exists, so this is
  /// not [`Behind::Nothing`]; what it WOULD name is undeterminable, so
  /// a *subject* with this answer is secret. On the comparison side it
  /// means "not this file": the compared `real` was canonicalised, so it
  /// exists, and a dangling target does not, so the two cannot be the
  /// same current file.
  Dangling,
  /// Undeterminable, so the path may name anything.
  Unknown,
}

/// Resolve `path` through its symlinks.
///
/// `NotFound` is [`Behind::Nothing`] rather than a failure, and has to
/// be: a declared `destination` names a path on the *target* machine, and
/// a file the reviewed change deletes is gone from this one, so reading
/// "absent" as undeterminable would redact every path on a machine that
/// holds no secret at all. Every other error is [`Behind::Unknown`],
/// because a path this process cannot resolve is a path it cannot swear
/// is not a secret.
///
/// A *dangling symlink* is the one case `NotFound` conflates with absence
/// and must not: the path exists, so this is not "nothing is there", and
/// the target it spells says nothing about what it would have named. It
/// is its own variant because its two sides differ - a dangling subject
/// is secret, while a dangling *declared* path cannot be what an existing
/// file resolves to. Treating it as "may be anything" withheld every
/// path on a machine whose declared `destination` dangles, which is the
/// routine state of a stow- or nix-managed home.
///
/// shortcut: resolving symlinks cannot see a *hard* link, which has no
/// canonical name; upgrade to a device+inode identity check if a caller
/// ever discloses paths it did not enumerate itself.
fn behind(path: &Path) -> Behind {
  match std::fs::canonicalize(path) {
    Ok(real) => Behind::File(real),
    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
      if std::fs::symlink_metadata(path).is_ok() {
        Behind::Dangling
      } else {
        Behind::Nothing
      }
    },
    Err(_) => Behind::Unknown,
  }
}

/// Whether the already-resolved `real` is `declared`, or something under
/// it, once `declared` is resolved the same way.
fn resolves_under(real: &Path, declared: &Path) -> bool {
  match behind(declared) {
    Behind::File(declared) => real.starts_with(declared),
    // Nothing is behind the declared path, so `real` is not it; a
    // dangling declared link likewise - `real` exists and the dangling
    // target does not (see [`Behind::Dangling`]).
    Behind::Nothing | Behind::Dangling => false,
    // It may be exactly this file, and this side may not guess.
    Behind::Unknown => true,
  }
}

/// Whether `declared` is `subject` or one of its ancestors.
fn covers(declared: &Path, subject: &Path) -> bool {
  comparable(declared).is_some_and(|declared| subject.starts_with(declared))
}

/// `path` with its `.` components dropped, or `None` when it is relative
/// or walks up through `..`.
///
/// Both halves earn their keep. [`SecretSpec::source_from`] composes
/// `/srv/cfg` and `./key` into `/srv/cfg/./key`, which is the same file as
/// the `/srv/cfg/key` a walker reports, and which no string comparison
/// would say so. And a `..` makes a path comparison meaningless, which on
/// this side of the decision has to mean "secret".
fn comparable(path: &Path) -> Option<PathBuf> {
  if !path.is_absolute() {
    return None;
  }
  let mut out = PathBuf::new();
  for component in path.components() {
    match component {
      Component::CurDir => {},
      Component::ParentDir => return None,
      other => out.push(other),
    }
  }
  Some(out)
}

/// Salt for [`redacted_digest`], drawn once per process and never
/// printed.
static DIGEST_SALT: OnceLock<u64> = OnceLock::new();

/// A digest of `bytes` that is safe to print for a file whose body is
/// not.
///
/// SHA-256 over the salt followed by `bytes`, lower-case hex. SHA-256
/// because `sha2` is already this crate's digest; the whole string
/// because the renderer owns how wide a column is, not the model.
///
/// # Why it is salted
///
/// A digest of a *short* file is itself a disclosure. A four-digit PIN, a
/// password from a published list or a known-format token is confirmed by
/// digesting candidates until one matches, so an unsalted digest of a
/// one-line secret pasted into a bug report hands the reader the secret.
/// A salt the reader does not have removes that whole move, and it costs
/// only cross-run comparison: a surface diff compares two generations
/// inside one invocation, so both sides see the same salt and "changed"
/// against "unchanged" survives, while two separate runs deliberately
/// disagree.
#[must_use]
pub fn redacted_digest(bytes: &[u8]) -> String {
  let salt = *DIGEST_SALT.get_or_init(|| {
    // A fresh `RandomState`'s hash keys, seeded per process by the
    // standard library, turned into one number by hashing nothing. The
    // same trick, and the same way of not adding a `rand` dependency for
    // eight bytes, as `xi-deploy`'s push id.
    RandomState::new().build_hasher().finish()
  });

  let mut hasher = Sha256::new();
  hasher.update(salt.to_le_bytes());
  hasher.update(bytes);
  hex(&hasher.finalize())
}

/// Lower-case hex, because a digest reaches an operator as text.
fn hex(bytes: &[u8]) -> String {
  use std::fmt::Write as _;

  bytes
    .iter()
    .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
      // Writing to a `String` cannot fail.
      let _ = write!(out, "{byte:02x}");
      out
    })
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  fn parse(raw: &str) -> Result<BTreeMap<String, SecretSpec>, ConfigError> {
    let doc = toml_edit::Document::parse(raw).expect("valid toml");
    let table = doc
      .get("sources")
      .and_then(toml_edit::Item::as_table)
      .and_then(|t| t.get("secrets"))
      .and_then(toml_edit::Item::as_table)
      .expect("secrets table");
    parse_secrets_table(Path::new(".xi.toml"), raw, table)
  }

  #[test]
  fn defaults_fill_the_optional_keys() {
    let secrets = parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "/run/keys/key"
      "#,
    )
    .expect("parses");

    let key = secrets.get("key").expect("key stanza");
    assert_eq!(key.mode, DEFAULT_SECRET_MODE);
    assert_eq!(key.owner, DEFAULT_SECRET_OWNER);
    assert_eq!(key.group, None);
    assert_eq!(key.upload_at, UploadAt::PreActivate);
  }

  #[test]
  fn both_upload_at_spellings_parse() {
    for spelling in ["post_activate", "post-activate"] {
      let secrets = parse(&format!(
        r#"
          [sources.secrets.key]
          source = "./key"
          destination = "/run/keys/key"
          upload-at = "{spelling}"
        "#
      ))
      .expect("parses");
      assert_eq!(
        secrets.get("key").expect("key").upload_at,
        UploadAt::PostActivate
      );
    }
  }

  #[test]
  fn a_relative_destination_is_rejected() {
    let err = parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "run/keys/key"
      "#,
    )
    .expect_err("relative destination");
    assert!(format!("{err}").contains("must be absolute"), "got: {err}");
  }

  #[test]
  fn an_unknown_key_is_rejected_with_a_line() {
    let err = parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "/run/keys/key"
        onwer = "root"
      "#,
    )
    .expect_err("typo");
    let ConfigError::File { line, message, .. } = err else {
      panic!("expected a file error")
    };
    assert!(message.contains("unknown key 'onwer'"), "got: {message}");
    assert!(line > 1, "the error should point at the stanza, got {line}");
  }

  #[test]
  fn a_non_octal_mode_is_rejected() {
    let err = parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "/run/keys/key"
        mode = "rw-------"
      "#,
    )
    .expect_err("bad mode");
    assert!(format!("{err}").contains("octal"), "got: {err}");
  }

  #[test]
  fn merge_is_per_name_not_per_set() {
    let high = parse(
      r#"
        [sources.secrets.a]
        source = "./a-high"
        destination = "/run/keys/a"
      "#,
    )
    .expect("parses");
    let low = parse(
      r#"
        [sources.secrets.a]
        source = "./a-low"
        destination = "/run/keys/a"

        [sources.secrets.b]
        source = "./b"
        destination = "/run/keys/b"
      "#,
    )
    .expect("parses");

    let merged = merge_secrets(&high, &low);
    assert_eq!(merged.len(), 2, "b must survive from the lower rung");
    assert_eq!(
      merged.get("a").expect("a").source,
      PathBuf::from("./a-high"),
      "the higher rung wins for a shared name"
    );
  }

  #[test]
  fn a_relative_source_anchors_to_the_config_dir() {
    let secrets = parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "/run/keys/key"
      "#,
    )
    .expect("parses");
    let resolved = secrets
      .get("key")
      .expect("key")
      .source_from(Path::new("/srv/cfg"));
    assert_eq!(resolved, PathBuf::from("/srv/cfg/./key"));
  }

  #[test]
  fn module_declared_names_are_reported_as_conflicts() {
    let secrets = parse(
      r#"
        [sources.secrets.ssh-key]
        source = "./key"
        destination = "/run/keys/key"

        [sources.secrets.other]
        source = "./other"
        destination = "/run/keys/other"
      "#,
    )
    .expect("parses");
    let module = BTreeSet::from(["ssh-key".to_owned()]);
    assert_eq!(conflicting_names(&secrets, &module), vec!["ssh-key"]);
  }

  /// What `xi push` passes as the anchor for a relative `source`: the
  /// sources dir, as `orchestrate.rs` already does.
  const CONFIG_DIR: &str = "/srv/cfg";

  /// One declared secret, spelled the documented way (`./key`) so the
  /// `.`-component case is exercised rather than assumed away.
  fn one_declared() -> BTreeMap<String, SecretSpec> {
    parse(
      r#"
        [sources.secrets.key]
        source = "./key"
        destination = "/run/keys/key"
      "#,
    )
    .expect("parses")
  }

  fn disclosure(
    path: &str,
    declared: &BTreeMap<String, SecretSpec>,
    disclosed: &BTreeSet<PathBuf>,
  ) -> Disclosure {
    disclosure_for(Path::new(path), declared, Path::new(CONFIG_DIR), disclosed)
  }

  #[test]
  fn a_declared_secret_is_redacted_on_both_of_its_sides() {
    let declared = one_declared();
    for path in ["/srv/cfg/key", "/run/keys/key"] {
      assert_eq!(
        disclosure(path, &declared, &BTreeSet::new()),
        Disclosure::NameAndDigest,
        "{path} is a declared secret"
      );
    }
  }

  #[test]
  fn an_unrecognised_path_is_redacted_because_the_default_is_closed() {
    // THE fail-closed case, and the one a refactor is most likely to
    // break: neither of these is declared anywhere, and both are a
    // private key or a cluster credential on the machine this runs on.
    for path in ["/home/u/.ssh/id_ed25519", "/home/u/.kube/config"] {
      assert_eq!(
        disclosure(path, &BTreeMap::new(), &BTreeSet::new()),
        Disclosure::NameAndDigest,
        "{path} is classified by nothing, so it must be redacted"
      );
    }
  }

  #[test]
  fn only_a_positively_disclosed_path_shows_content() {
    let disclosed =
      BTreeSet::from([PathBuf::from("/home/u/.config/starship.toml")]);
    assert_eq!(
      disclosure(
        "/home/u/.config/starship.toml",
        &BTreeMap::new(),
        &disclosed
      ),
      Disclosure::Content
    );
  }

  #[test]
  fn a_disclosed_path_does_not_disclose_its_neighbours_or_children() {
    let disclosed = BTreeSet::from([PathBuf::from("/home/u/.config")]);
    for path in ["/home/u/.config/gh/hosts.yml", "/home/u/.config/op/token"] {
      assert_eq!(
        disclosure(path, &BTreeMap::new(), &disclosed),
        Disclosure::NameAndDigest,
        "disclosing a directory must not disclose {path}"
      );
    }
  }

  #[test]
  fn a_declared_directory_covers_every_file_under_it() {
    let declared = parse(
      r#"
        [sources.secrets.keys]
        source = "./keys"
        destination = "/run/keys"
      "#,
    )
    .expect("parses");
    for path in ["/run/keys/deep/key", "/srv/cfg/keys/deep/key"] {
      assert_eq!(
        disclosure(path, &declared, &BTreeSet::new()),
        Disclosure::NameAndDigest,
        "{path} is under a declared secret"
      );
    }
  }

  #[test]
  fn a_declared_secret_beats_a_disclosure_of_the_same_path() {
    let disclosed = BTreeSet::from([PathBuf::from("/run/keys/key")]);
    assert_eq!(
      disclosure("/run/keys/key", &one_declared(), &disclosed),
      Disclosure::NameAndDigest
    );
  }

  #[test]
  fn an_uncomparable_path_is_redacted() {
    let disclosed =
      BTreeSet::from([PathBuf::from("/home/u/.config/starship.toml")]);
    for path in [
      // Relative: there is nothing to compare it against.
      ".config/starship.toml",
      // Reaches a disclosed path by walking up, i.e. the spelling is not
      // the file.
      "/home/u/.config/../.config/starship.toml",
    ] {
      assert_eq!(
        disclosure(path, &BTreeMap::new(), &disclosed),
        Disclosure::NameAndDigest,
        "{path} cannot be compared, so it must be redacted"
      );
    }
  }

  #[test]
  fn a_redacted_digest_is_hex_that_is_not_derivable_from_the_content() {
    let body = b"a one-line token\n";
    let digest = redacted_digest(body);

    assert_eq!(digest.len(), 64, "a whole SHA-256, hex-encoded");
    assert!(digest.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(
      digest,
      redacted_digest(body),
      "the two sides of one diff must agree"
    );
    assert_ne!(
      digest,
      redacted_digest(b"a different token\n"),
      "a changed file must be visible as changed"
    );

    // The salt is the whole point: a reader of pasted output must not be
    // able to confirm a guess at a short secret by digesting candidates.
    let mut unsalted = Sha256::new();
    unsalted.update(body);
    assert_ne!(digest, hex(&unsalted.finalize()));
  }
}
