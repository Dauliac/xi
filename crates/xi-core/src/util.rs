use std::{
  collections::HashSet,
  ffi::OsString,
  os::unix::process::CommandExt,
  process::{Command as StdCommand, Stdio},
  sync::{LazyLock, OnceLock},
};

use color_eyre::{
  Result,
  eyre::{self, Context, bail, eyre},
};
use nix_command::{CommandKind, NixCommand};
use regex::Regex;
use tracing::{debug, warn};

use crate::command::{Command, ElevationStrategy};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NixVariant {
  Nix,
  Lix,
  Determinate,
}

impl NixVariant {
  /// Which Nix printed `version`, read out of the whole `--version`
  /// output.
  ///
  /// EXTRACTED from the closure inside [`get_nix_variant`] rather than
  /// written here fresh, and the body is unchanged from what that
  /// closure held. That closure now CALLS this, which the first
  /// revision of the extraction failed to do: it left the original
  /// branches in place as well, so this function had no production
  /// caller at all while the tests below pinned it.
  /// `the_decode_exists_once_and_production_reads_it` exists because of
  /// that commit. Bead `xi-watm.2.6` went looking for the test that
  /// covered the decode and there was none: the only tests that reach
  /// it are two proptests in `crate::checks` that call
  /// `required_features()` twice and assert the two calls agree, which
  /// a decode hard-coded to any single variant also satisfies. A
  /// decode sealed inside a `OnceLock` initialiser cannot be asserted
  /// at all - the first caller in the process fixes the value for every
  /// later one - so moving it out is what made
  /// `tests/bdd_nix_variant_decode.rs` possible to write.
  ///
  /// It takes the WHOLE output and not a line, because that is what the
  /// closure did and this extraction changes no behaviour. The match is
  /// a lowercased substring search rather than a reading of the
  /// parenthesised vendor, which has one consequence worth knowing
  /// before anyone tidies it: `nix (Lix, like Nix) 2.95.2` contains
  /// `Nix`, so the `lix` arm MUST be tried before anything looks for
  /// `nix`. Here nothing does - mainline is the fallback rather than a
  /// match - but a rewrite that made it a match would invert the two.
  ///
  /// # This is not `nix_facts::Variant`, and the gap is a decision
  ///
  /// `nix_facts::Variant` is `{CppNix, Lix, Unknown}` and has no
  /// `Determinate`. This variant reaches SIX branch points in two
  /// crates, and FOUR of them name the `Determinate` path, so that
  /// enum cannot express what those four decide. Four call sites ask -
  /// `checks.rs:33`, `checks.rs:198`, `checks.rs:243` and
  /// `crates/xi-remote/src/remote.rs:873` - and six places then
  /// branch, because two of those calls feed two branches each:
  /// `checks.rs:56` (Lix alone gets `MIN_LIX_VERSION`),
  /// `checks.rs:76-78` (the exhaustive `binary_name` match),
  /// `checks.rs:199`, `checks.rs:244`, `checks.rs:252`, and
  /// `remote.rs:875`, which returns NO
  /// `--extra-experimental-features` flags for Determinate because
  /// Determinate does not treat those features as experimental.
  ///
  /// An earlier revision of this comment said four, counting call
  /// sites and listing them as though they were branches. The omitted
  /// branch was `checks.rs:76-78`, which is one of the sites any
  /// reconciliation MUST visit, so the undercount understated the
  /// work. Citations here name the BRANCH and not the call that feeds
  /// it: `remote.rs:873` asks, `remote.rs:875` is the Determinate arm.
  ///
  /// ## Reconciling is LOUD, and an earlier revision said otherwise
  ///
  /// That revision said routing this decode at `nix_facts::Variant`
  /// would change what xi sends to a remote host SILENTLY. It is the
  /// one claim in this comment a reader would act on wrongly, so it is
  /// corrected rather than softened. MEASURED on this machine: rename
  /// this enum's `Determinate` to `Unknown`, run
  /// `cargo check -p xi-core --all-targets`, and three `E0599`s come
  /// back - `checks.rs:77`, `checks.rs:199`, `checks.rs:244`.
  /// `remote.rs:875` names the same path inside a `match` with no
  /// wildcard arm (`remote.rs:874-879`), so it is a fourth; that run
  /// cannot show it because xi-core fails to compile first and
  /// xi-remote is never reached. Separately, adding an `Unknown`
  /// variant ALONGSIDE `Determinate` yields one `E0004` at
  /// `checks.rs:75`, which is what proves the `binary_name` match
  /// cannot absorb a new variant quietly.
  ///
  /// The only wildcard over this enum is `checks.rs:57`
  /// (`_ => MIN_NIX_VERSION`), and `Unknown` would land there on
  /// precisely the branch `Determinate` lands on today, so even the
  /// one silent site is behaviour-preserving. The real hazard is
  /// several compile errors forcing an explicit decision about
  /// `Unknown`, which is the safe shape.
  ///
  /// What IS silent is the other disagreement: an unmeasured fork,
  /// which this reads as mainline Nix and nix-facts deliberately reads
  /// as `Unknown`. That one changes a value rather than deleting a
  /// variant, so nothing stops compiling. It is pinned by
  /// `an_unmeasured_fork_is_read_as_mainline_nix_today` in
  /// `tests/bdd_nix_variant_decode.rs`, which is the only thing that
  /// makes whoever reconciles them do it on purpose.
  #[must_use]
  pub fn of(version: &str) -> Self {
    let lowered = version.to_lowercase();

    // FIXME: This fails to account for Nix variants we don't check for
    // and assumes the environment is mainstream Nix. Carried over
    // verbatim with the body; `nix_facts::Variant::Unknown` is the
    // other answer and the one the fact store argues for.
    if lowered.contains("determinate") {
      Self::Determinate
    } else if lowered.contains("lix") {
      Self::Lix
    } else {
      Self::Nix
    }
  }
}

static NIX_VERSION_OUTPUT: OnceLock<Option<String>> = OnceLock::new();
static NIX_VARIANT: OnceLock<NixVariant> = OnceLock::new();
static NIX_EXPERIMENTAL_FEATURES: OnceLock<HashSet<String>> = OnceLock::new();

fn format_argv(argv: &[OsString]) -> String {
  argv
    .iter()
    .map(|arg| {
      let arg = arg.to_string_lossy().into_owned();
      shlex::try_quote(&arg)
        .map_or_else(|_| arg.clone(), std::borrow::Cow::into_owned)
    })
    .collect::<Vec<_>>()
    .join(" ")
}

fn capture_nix_stdout(command: &NixCommand) -> Result<String> {
  let argv = command.argv();
  let command_text = format_argv(&argv);
  let output = command
    .output()
    .wrap_err_with(|| format!("Failed to run {command_text}"))?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    if stderr.is_empty() {
      bail!("{command_text} failed ({})", output.status);
    }
    bail!(
      "{command_text} failed ({})\nstderr:\n{stderr}",
      output.status
    );
  }

  String::from_utf8(output.stdout)
    .wrap_err_with(|| format!("{command_text} produced non-UTF-8 stdout"))
}

/// Fetches and caches the raw output from `nix --version` command.
/// This is called once and shared by both variant and version detection.
fn get_nix_version_output() -> Option<&'static String> {
  NIX_VERSION_OUTPUT
    .get_or_init(|| {
      capture_nix_stdout(&NixCommand::raw().arg("--version")).ok()
    })
    .as_ref()
}

/// Get the Nix variant
///
/// # Panics
///
/// If any of the Nix commands fail, or the regex fails to compile, this will
/// function will panic.
pub fn get_nix_variant() -> &'static NixVariant {
  NIX_VARIANT.get_or_init(|| {
    let output = get_nix_version_output();

    // XXX: If running with dry=true or Nix is not installed, output might be
    // None The latter is less likely to occur, but we still want graceful
    // handling.
    let Some(output_str) = output else {
      warn!("Failed to get Nix version output. Assuming mainline Nix");
      return NixVariant::Nix;
    };

    // A CALL and not the decode itself. The decode stood here as a
    // lowercase-and-three-branches inline in this closure, and the
    // extraction to `NixVariant::of` left that copy behind: for one
    // commit `tests/bdd_nix_variant_decode.rs` pinned a function with no
    // production caller while the variant six branch points act on came
    // from the copy, and every scenario in that file was green
    // throughout.
    // `the_decode_exists_once_and_production_reads_it` fails the build if
    // the copy comes back - and it reads only the half of this file above
    // the `cfg(test)` module, because reading the file whole let a call
    // in that module stand in for THIS line while production ignored the
    // decode entirely. Do not spell that attribute in full anywhere above
    // here: the scan cuts at its first occurrence, so a mention in prose
    // cuts above this call and the scan goes red. Loud, but a waste of a
    // test run.
    NixVariant::of(output_str)
  });

  #[allow(clippy::expect_used)]
  NIX_VARIANT
    .get()
    .expect("NIX_VARIANT should be initialized by get_nix_variant")
}

// Matches and captures major, minor, and optional patch numbers from semantic
// version strings, optionally followed by a "pre" pre-release suffix.
#[allow(clippy::expect_used)]
static VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?(?:pre\d*)?")
    .expect("VERSION_REGEX should be valid")
});

/// Normalizes a version string to be compatible with semver parsing.
///
/// This function handles, or at least tries to handle, various Nix
/// vendors' complex version formats by extracting just the semantic
/// version part.
///
/// Examples of supported formats:
/// - "2.25.0-pre" -> "2.25.0"
/// - "2.24.14-1" -> "2.24.14"
/// - "`2.30pre20250521_76a4d4c2`" -> "2.30.0"
/// - "2.91.1" -> "2.91.1"
///
/// # Arguments
///
/// * `version` - The raw version string to normalize
///
/// # Returns
///
/// * `String` - The normalized version string suitable for semver parsing
pub fn normalize_version_string(version: &str) -> String {
  if let Some(captures) = VERSION_REGEX.captures(version) {
    let major = captures.get(1).map_or_else(
      || {
        debug!("Failed to extract major version from '{version}'",);
        version
      },
      |m| m.as_str(),
    );
    let minor = captures.get(2).map_or_else(
      || {
        debug!("Failed to extract minor version from '{version}'");
        version
      },
      |m| m.as_str(),
    );
    let patch = captures.get(3).map_or("0", |m| m.as_str());

    let normalized = format!("{major}.{minor}.{patch}");
    if version != normalized {
      debug!("Version normalized: '{version}' -> '{normalized}'");
    }

    return normalized;
  }

  // Fallback: split on common separators and take the first part
  let base_version = version
    .split(&['-', '+', 'p', '_'][..])
    .next()
    .unwrap_or(version);

  // Version should have all three components (major.minor.patch)
  let normalized = match base_version.split('.').collect::<Vec<_>>().as_slice()
  {
    [major] => format!("{major}.0.0"),
    [major, minor] => format!("{major}.{minor}.0"),
    _ => base_version.to_string(),
  };

  if version != normalized {
    debug!("Version normalized: '{}' -> '{}'", version, normalized);
  }

  normalized
}

/// Retrieves the installed Nix version as a string (cached).
///
/// This function parses the cached output from `nix --version` command.
/// The command is only executed once per program run and shared with
/// `get_nix_variant()` for optimal performance.
/// This function does not perform any kind of validation; its sole purpose is
/// to get the version. To validate a version string, use
/// `normalize_version_string()`.
///
/// # Returns
///
/// * `Result<String>` - The Nix version string or an error if the version
///   cannot be retrieved.
///
/// # Errors
///
/// Returns an error if:
/// - The `nix --version` command produces no output
/// - The output contains no valid version string
pub fn get_nix_version() -> Result<String> {
  let output = get_nix_version_output();

  let version_str = output
    .as_ref()
    .ok_or_else(|| eyre::eyre!("No output from nix --version command"))?
    .lines()
    .next()
    .ok_or_else(|| eyre::eyre!("No version string found"))?;

  Ok(version_str.to_string())
}

/// Prompts the user for ssh key login if needed.
///
/// # Errors
///
/// Returns an error if:
/// - The `ssh-add -L` command fails to execute
/// - The `ssh-add` command fails to spawn or complete
///
/// # Note
///
/// This func is a no-op when no SSH agent socket is configured (which is
/// unlikely but possible), i.e., when no `SSH_AUTH_SOCK` is set. This behaviour
/// is valid, and SSH can authenticate via the keys in `~/.ssh` or via
/// `~/.ssh/config` without an agent. Xi should be able to handle the
/// case without erroring.
pub fn ensure_ssh_key_login() -> Result<()> {
  // No usable agent socket means ssh-add has nothing to talk to.
  let agent_available = std::env::var_os("SSH_AUTH_SOCK")
    .is_some_and(|s| std::path::Path::new(&s).exists());
  if !agent_available {
    debug!("SSH agent socket not available, skipping ssh-add check");

    return Ok(());
  }

  // ssh-add -L checks if there are any currently usable ssh keys
  if StdCommand::new("ssh-add")
    .arg("-L")
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()?
    .success()
  {
    return Ok(());
  }

  StdCommand::new("ssh-add")
    .stdin(Stdio::inherit())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .spawn()?
    .wait()?;

  Ok(())
}

/// Gets the hostname of the current system
///
/// # Arguments
///
/// * `supplied_hostname` - An optional hostname provided by the user.
///
/// # Returns
///
/// * `Ok(String)` with the resolved hostname.
/// * `Err` if no hostname is supplied and fetching the system hostname fails.
///
/// # Errors
///
/// Returns an error if:
/// - No hostname is supplied and the system hostname cannot be retrieved
/// - On macOS: the dynamic store hostname lookup fails
pub fn get_hostname(supplied_hostname: Option<String>) -> Result<String> {
  if let Some(h) = supplied_hostname {
    return Ok(h);
  }
  #[cfg(not(target_os = "macos"))]
  {
    use color_eyre::eyre::Context;

    nix::unistd::gethostname()
      .context("Failed to get hostname, and no hostname supplied")?
      .into_string()
      .map_err(|_| eyre::eyre!("Hostname contains invalid UTF-8"))
  }
  #[cfg(target_os = "macos")]
  {
    use color_eyre::eyre::bail;
    use system_configuration::{
      core_foundation::{base::TCFType, string::CFString},
      sys::dynamic_store_copy_specific::SCDynamicStoreCopyLocalHostName,
    };

    let ptr = unsafe { SCDynamicStoreCopyLocalHostName(std::ptr::null()) };
    if ptr.is_null() {
      bail!("Failed to get hostname, and no hostname supplied");
    }
    let name = unsafe { CFString::wrap_under_get_rule(ptr) };

    Ok(name.to_string())
  }
}

/// Retrieves all enabled experimental features in Nix (cached).
///
/// This function executes the `nix config show experimental-features` command
/// once, caches the result, and returns a `HashSet` of the enabled features.
/// Subsequent calls return the cached value for optimal performance.
///
/// # Returns
///
/// * `Result<HashSet<String>>` - A `HashSet` of enabled experimental features
///   or an error.
///
/// # Errors
///
/// Returns an error if the `nix config show experimental-features` command
/// fails to execute.
pub fn get_nix_experimental_features() -> Result<HashSet<String>> {
  // Try to get cached features first
  if let Some(features) = NIX_EXPERIMENTAL_FEATURES.get() {
    return Ok(features.clone());
  }

  // Not cached, fetch them
  let output = capture_nix_stdout(
    &NixCommand::new(CommandKind::Config)
      .args(["show", "experimental-features"]),
  )?;

  let enabled_features: HashSet<String> =
    output.split_whitespace().map(String::from).collect();

  // Cache the result and return
  let _ = NIX_EXPERIMENTAL_FEATURES.set(enabled_features.clone());
  Ok(enabled_features)
}

/// Gets the missing experimental features from a required list.
///
/// # Arguments
///
/// * `required_features` - A slice of string slices representing the features
///   required.
///
/// # Returns
///
/// * `Result<Vec<String>>` - A vector of missing experimental features or an
///   error.
///
/// # Errors
///
/// Returns an error if retrieving the list of enabled experimental features
/// fails.
pub fn get_missing_experimental_features(
  required_features: &[&str],
) -> Result<Vec<String>> {
  let enabled_features = get_nix_experimental_features()?;

  let missing_features: Vec<String> = required_features
    .iter()
    .filter(|&feature| !enabled_features.contains(*feature))
    .map(|&s| s.to_string())
    .collect();

  Ok(missing_features)
}

/// Self-elevates the current process by re-executing it with `sudo`
///
/// # Panics
///
/// Panics if the process re-execution with elevated privileges fails.
///
/// # Examples
///
/// ```rust
/// use xi_core::command::ElevationStrategy;
///
/// // Elevate the current process to run as root
/// let elevate: fn(ElevationStrategy) -> ! = xi_core::util::self_elevate;
/// ```
#[allow(clippy::panic, clippy::expect_used)]
pub fn self_elevate(strategy: ElevationStrategy) -> ! {
  let mut cmd = Command::self_elevate_cmd(strategy)
    .expect("Failed to create self-elevation command");
  debug!("{:?}", cmd);

  let err = cmd.exec();
  panic!("{err}");
}

/// Gets the available image variants for a non-flake installable.
///
/// This function uses nix-instantiate to evaluate the available image
/// variants from a Nix expression or file, matching the behavior of
/// nixos-rebuild's `get_build_image_variants` function.
///
/// # Arguments
///
/// * `installable` - The original installable to evaluate
/// * `hostname` - The hostname to use for the configuration
///
/// # Returns
///
/// * `Result<Vec<String>>` - A vector of available image variant names
///
/// # Errors
///
/// Returns an error if:
/// - The nix-instantiate command fails
/// - The JSON output cannot be parsed
/// - The installable does not have images attribute
pub fn get_build_image_variants(
  installable: &crate::installable::Installable,
  hostname: &str,
) -> Result<Vec<String>> {
  let expr = match installable {
    crate::installable::Installable::File { path, .. } => {
      format!(
        r#"
let
  value = import "{}";
  set = if builtins.isFunction value then value {{}} else value;
  config = set.nixosConfigurations."{hostname}" or set;
in
  builtins.attrNames config.config.system.build.images
        "#,
        path.display(),
      )
    },
    crate::installable::Installable::Expression { expression, .. } => {
      format!(
        r#"
let
  value = {expression};
  set = if builtins.isFunction value then value {{}} else value;
  config = set.nixosConfigurations."{hostname}" or set;
in
  builtins.attrNames config.config.system.build.images
        "#
      )
    },
    _ => {
      return Err(eyre!(
        "get_build_image_variants only supports file and expression \
         installables"
      ));
    },
  };

  let result = capture_nix_stdout(
    &NixCommand::nix_instantiate()
      .arg("--eval")
      .arg("--strict")
      .arg("--json")
      .arg("--expr")
      .arg(expr),
  )?;

  let variants: Vec<String> = serde_json::from_str(&result)
    .wrap_err("Failed to parse image variants JSON")?;

  Ok(variants)
}

/// Gets the available image variants for a flake installable.
///
/// This function uses nix eval to evaluate the available image
/// variants from a flake.
///
/// # Arguments
///
/// * `installable` - The flake installable to evaluate
///
/// # Returns
///
/// * `Result<Vec<String>>` - A vector of available image variant names
///
/// # Errors
///
/// Returns an error if:
/// - The nix eval command fails
/// - The JSON output cannot be parsed
/// - The flake installable does not have images attribute
pub fn get_build_image_variants_flake(
  installable: &crate::installable::Installable,
) -> Result<Vec<String>> {
  let result = capture_nix_stdout(
    &NixCommand::new(CommandKind::Eval)
      .arg("--json")
      .args(installable.to_args())
      .arg("--apply")
      .arg("builtins.attrNames"),
  )?;

  let variants: Vec<String> = serde_json::from_str(&result)
    .wrap_err("Failed to parse image variants JSON")?;

  Ok(variants)
}

#[cfg(test)]
#[expect(clippy::expect_used, clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use super::*;
  use crate::installable::Installable;

  #[test]
  fn test_get_build_image_variants_expression() {
    let installable = Installable::Expression {
      expression: r"
{
  nixosConfigurations.test = {
    config.system.build.images = {
      iso = {};
      disk = {};
      container = {};
    };
  };
}
      "
      .to_string(),
      attribute:  vec![],
    };

    let result = get_build_image_variants(&installable, "test");
    assert!(result.is_ok());

    let variants = result.unwrap();
    assert_eq!(variants.len(), 3);
    assert!(variants.contains(&"iso".to_string()));
    assert!(variants.contains(&"disk".to_string()));
    assert!(variants.contains(&"container".to_string()));
  }

  #[test]
  fn test_get_build_image_variants_file() {
    let test_file = tempfile::Builder::new()
      .prefix("xi-test")
      .tempfile()
      .expect("Failed to create temp file");
    let test_content = r#"
{
  nixosConfigurations.test = {
    config.system.build.images = {
      iso = "test-iso";
      disk = "test-disk";
      container = "test-container";
    };
  };
}
"#;

    std::fs::write(&test_file, test_content)
      .expect("Failed to write test file");

    let installable = Installable::File {
      path:      test_file.path().to_path_buf(),
      attribute: vec![],
    };

    let result = get_build_image_variants(&installable, "test");
    assert!(result.is_ok());

    let variants = result.unwrap();
    assert_eq!(variants.len(), 3);
    assert!(variants.contains(&"iso".to_string()));
    assert!(variants.contains(&"disk".to_string()));
    assert!(variants.contains(&"container".to_string()));
  }

  #[test]
  fn test_get_build_image_variants_flake() {
    use std::fs;

    let test_dir = tempfile::Builder::new()
      .prefix("xi-test")
      .tempdir()
      .expect("Failed to create temp dir");

    // Canonicalize to resolve symlinks
    let canonical = test_dir
      .path()
      .canonicalize()
      .expect("Failed to canonicalize temp dir");
    let test_file = canonical.join("flake.nix");
    let test_content = r"
{
  outputs = _: {
    nixosConfigurations.test.config.system.build.images = {
      iso = { };
      disk = { };
      container = { };
    };
  };
}
";
    fs::write(&test_file, test_content).expect("Failed to write test file");

    let installable = Installable::Flake {
      reference: format!("path:{}", canonical.display()),
      attribute: vec![
        "nixosConfigurations".to_owned(),
        "test".to_string(),
        "config".to_string(),
        "system".to_string(),
        "build".to_string(),
        "images".to_string(),
      ],
    };

    let result = get_build_image_variants_flake(&installable);

    assert!(result.is_ok());

    let variants = result.unwrap();
    assert_eq!(variants.len(), 3);
    assert!(variants.contains(&"iso".to_string()));
    assert!(variants.contains(&"disk".to_string()));
    assert!(variants.contains(&"container".to_string()));
  }
}
