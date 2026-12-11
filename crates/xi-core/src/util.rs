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
  /// Which Nix printed `version`, read out of the parenthesised vendor
  /// on the FIRST line of its `--version` output.
  ///
  /// This SUMMARY line said "read out of the whole `--version` output"
  /// for one round after the body below stopped being true of it. The
  /// body was corrected and the headline was not, which is the half a
  /// reader sees first and the single reason bead `xi-3ih0`'s verifier
  /// returned `agreed=false`. Corrected under bead `xi-vuk9`.
  ///
  /// EXTRACTED from the closure inside [`get_nix_variant`] rather than
  /// written here fresh. The body is NO LONGER what that closure held:
  /// see "The vendor decides, and it did not used to" below for the one
  /// behaviour change and the misclassification that forced it. That
  /// closure now CALLS this, which the first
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
  /// # The vendor decides, and it did not used to
  ///
  /// This reads the parenthesised VENDOR off the FIRST line, and
  /// nothing else the runtime printed. An earlier revision of this
  /// comment said the opposite and called it load-bearing: "it takes
  /// the WHOLE output and not a line, because that is what the closure
  /// did and this extraction changes no behaviour". That claim was
  /// accurate about the code, and the code was wrong - which is worse
  /// than a wrong comment alone, because it told the next reader the
  /// hazard was a feature.
  ///
  /// MEASURED, bead `xi-3ih0`: Lix 2.95.2's `nix --version` prints NINE
  /// lines, five of them paths, captured verbatim as `LIX_2_95_2` in
  /// `tests/bdd_nix_variant_decode.rs`. Line 9 is its data directory,
  /// `/nix/store/<hash>-lix-2.95.2/share`, and line 6 is
  /// `User configuration files: $HOME/.config/nix/nix.conf`. A
  /// lowercased substring search over that block matched `lix` in a
  /// store path as readily as in the vendor, and matched `determinate`
  /// in a home directory. Since `determinate` was tried first, a Lix
  /// host whose home, user, container or CI runner was named
  /// `determinate` decoded as `Determinate` - and then lost
  /// `MIN_LIX_VERSION` at `checks.rs:56`, lost `repl-flake` at
  /// `checks.rs:252`, took the wrong `binary_name` at `checks.rs:76-78`
  /// and stopped being sent `--extra-experimental-features` at
  /// `remote.rs:875`. Four wrong answers out of one path component.
  ///
  /// Both reachable `CppNix` releases print exactly ONE line and no
  /// path at all - measured through `cat -A` and `wc -l` rather than
  /// `head -1` - so on a real host the hazard could only bite the Lix
  /// side. It is pinned in both directions anyway: the rule is that
  /// only the vendor decides, and the next multi-line vendor inherits
  /// it.
  ///
  /// The match is still a lowercased SUBSTRING search, now over the
  /// vendor rather than over everything, and that keeps two properties
  /// an exact comparison would drop: `nix (Determinate Nix 3.11.2)
  /// 2.31.2` is found by substring and not by equality, and the
  /// case-insensitivity that `the_vendor_is_read_without_regard_to_case`
  /// pins. Inside a vendor the arm order no longer decides anything a
  /// real runtime prints, because Lix's vendor carries no
  /// `determinate`, so `determinate_wins_when_the_vendor_names_both`
  /// pins the order that this narrowing would otherwise have left
  /// untested.
  ///
  /// When the first line has no parentheses the fallback is that FIRST
  /// LINE, not the whole output. Falling back to the whole output is
  /// precisely the reading that caused the misclassification, so a
  /// runtime printing a bare `nix 2.34.7` gets a less precise read and
  /// still cannot have its answer chosen by a directory name. Empty
  /// input lands on `Nix`, which is what [`get_nix_variant`] already
  /// warns and returns when `nix --version` said nothing at all.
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
    let vendor = Self::vendor_of(version).to_lowercase();

    // FIXME: This fails to account for Nix variants we don't check for
    // and assumes the environment is mainstream Nix.
    // `nix_facts::Variant::Unknown` is the other answer and the one the
    // fact store argues for.
    if vendor.contains("determinate") {
      Self::Determinate
    } else if vendor.contains("lix") {
      Self::Lix
    } else {
      Self::Nix
    }
  }

  /// What `version` named between parentheses on its FIRST line.
  ///
  /// The whole narrowing lives here, so the arms above read as they
  /// always did and one function says what the decode is allowed to
  /// look at. The parentheses are found by [`parenthesised`], which
  /// [`nix_version_of`] also uses to read the field on the OTHER side
  /// of them; restricting to the first line is this reader's own
  /// choice, and it is what stops a later path line being read as a
  /// vendor when the first line has no parentheses.
  ///
  /// # How this differs from `nix_facts::Variant::of`, corrected
  ///
  /// Both read a parenthesised vendor, which is the one thing they
  /// agree on and is worth one less argument for the reconciliation
  /// that bead `xi-watm.2.6` is blocked on. An earlier revision of this
  /// comment then said the two "differ only in scanning the whole
  /// string for the first `(` rather than the first line". That
  /// undercount is corrected rather than softened, because it is the
  /// sentence a reconciler would plan against.
  ///
  /// MEASURED by reading `Variant::of` in
  /// `crates/nix-facts/src/recipe/installation.rs`, at the revision
  /// that also holds
  /// `an_unmeasured_runtime_reads_as_unknown_rather_than_as_a_guess`.
  /// The SYMBOL and not a line range, because the range moved while
  /// this was being written: a sibling took that function from `:298`
  /// to `:509` mid-round, which is the same drift bead `xi-vuk9`
  /// recorded one crate over. Its body was re-read after the move and
  /// is unchanged, so the four differences below still hold.
  /// FOUR differences, not one:
  ///
  /// 1. it scans the WHOLE string for the first `(`, as the earlier revision
  ///    said;
  /// 2. with no complete `(...)` it returns `Unknown`, where this falls back to
  ///    the first line;
  /// 3. it compares with `starts_with("Lix")` and `== "Nix"`, where this
  ///    lowercases and asks `contains`, so `LIX, like Nix` and `Determinate Nix
  ///    3.11.2` are read here and not there;
  /// 4. and therefore an unrecognised vendor is `Unknown` there and `Nix` here,
  ///    which is the disagreement
  ///    `an_unmeasured_fork_is_read_as_mainline_nix_today` pins.
  ///
  /// A sibling owns that file this round. If its `of` has moved, the
  /// count above is what was there when this was written and the
  /// reconciliation should re-measure rather than trust it.
  fn vendor_of(version: &str) -> &str {
    let first_line = version.lines().next().unwrap_or("");

    parenthesised(first_line).map_or(first_line, |(vendor, _)| vendor)
  }
}

/// The `(...)` section of ONE line: what sits between the parentheses,
/// and what follows the closing one.
///
/// `nix --version`'s first line carries three fields - the program
/// name, a parenthesised vendor, and Nix's own version - and two
/// readers here want different ones. [`NixVariant::vendor_of`] takes
/// the first half of this pair, [`nix_version_of`] the second. One
/// split for both is what stops them disagreeing about where the vendor
/// ends, which is exactly the disagreement bead `xi-i9g0` was: the
/// version reader had no notion of a vendor at all and matched the
/// first digits in the blob.
///
/// `None` when the line holds no COMPLETE `(...)`, an unclosed `(`
/// included. The two readers then fall back differently and both say
/// why; that choice is deliberately not made here.
fn parenthesised(line: &str) -> Option<(&str, &str)> {
  let (_, rest) = line.split_once('(')?;

  rest.split_once(')')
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

/// What `output`'s FIRST line printed AFTER the parenthesised vendor:
/// the version of NIX, and not of whatever ships it.
///
/// The pure half of [`get_nix_version`], split out the way
/// [`NixVariant::of`] is split out of [`get_nix_variant`], and for the
/// same reason: the IO half cannot be asserted, because its `OnceLock`
/// needs a `nix` binary and fixes one answer for the whole process.
///
/// # Bead `xi-i9g0`: this used to be the whole first line
///
/// [`get_nix_version`] returned the first line entire, and `checks.rs`
/// handed that blob to [`normalize_version_string`], whose
/// `VERSION_REGEX` takes the FIRST digit group it finds anywhere in it.
///
/// MEASURED in this tree, through the public pair the way `checks.rs`
/// calls it: `normalize_version_string("nix (Determinate Nix 3.11.2)
/// 2.31.2")` returned `3.11.2`. That is the Determinate PRODUCT
/// version; the Nix underneath is `2.31.2`. `checks.rs` then compared
/// `3.11.2` against `MIN_NIX_VERSION`, so on a Determinate host the
/// minimum-version check was satisfied by a number that has nothing to
/// do with Nix, for ANY Nix underneath. The failure direction was
/// "always satisfied", which is why it went a long time unseen. The
/// same measurement on `nix (Nix) 2.34.7` returned `2.34.7` and was the
/// control: only a vendor that prints a NUMBER is affected, which is
/// why neither `CppNix` nor Lix ever showed it.
///
/// So the version is read as a FIELD rather than found in a blob,
/// which is what [`NixVariant::vendor_of`] already did one field over.
/// Both now split at the same parentheses, via [`parenthesised`].
///
/// # The fallbacks, both of them deliberate
///
/// With no complete `(...)` on the first line, the whole first LINE is
/// returned - never the whole output. A wrapper printing a bare
/// `nix 2.34.7` is the shape that reaches it, and no capture in
/// `tests/bdd_nix_variant_decode.rs` has it: all four vendor lines
/// there print a parenthesised vendor on line 1, as does the `nix`
/// that `PATH` resolves to in this devshell. So this half is DEFENSIVE
/// with no known producer, and the paren-less inputs in that file are
/// constructed to exercise it.
///
/// Those four vendor lines are THREE real runtimes plus ONE synthetic
/// line. This sentence called all four "runtimes" until bead
/// `xi-npda`, which overstated the evidence by one. MEASURED under
/// that bead by running each store path's own `nix --version`:
/// `nix (Nix) 2.34.7`, the build `XI_NIX_BIN` names;
/// `nix (Nix) 2.34.8`; and `nix (Lix, like Nix) 2.95.2`, reached by
/// prepending the default profile's `bin` to `PATH`. The fourth,
/// `DETERMINATE_3_11_2`, that file declares SYNTHETIC in its own doc.
/// CONTROL for that, in its THIRD wording, both corrections made
/// under bead `xi-npda`. The first said "runtimes" of all four when
/// one is synthetic. The second traded that for "every `nix` and `lix`
/// binary in this store was run", and nobody had run every such
/// binary: a universal quantifier over a store is not something a
/// glob over release names can earn.
///
/// WHAT WAS RUN, which is all this now claims. Every store path
/// holding an executable `bin/nix` or `bin/lix` - 22 entries over
/// 32959 paths, 14 distinct binaries once each is resolved through its
/// symlinks, one of the 14 being xi's own shim - invoked with
/// `--version`, with STDOUT read SEPARATELY from stderr. That
/// separation is why this wording exists at all: a verifier's earlier
/// census merged the two with `2>&1`, read config-parse warnings as
/// vendor lines, and withdrew the finding it drew from them. All 14
/// exited 0 and printed FIVE distinct line-1 values, every one
/// `nix (Nix) <version>` or `nix (Lix, like Nix) <version>`, none a
/// Determinate vendor. Five rather than three because the store holds
/// builds this devshell never resolves.
///
/// THE BOUND, stated rather than left to be mistaken for proof: that
/// is a census of ONE filename shape in ONE store, so a Determinate
/// build installing its binary under any other name or path would not
/// be in it. The claim is about this host's store and not about
/// Determinate. So the Determinate line is evidence about the AGREED
/// SHAPE of a two-number vendor line, not about what anything on this
/// host prints.
///
/// This paragraph used to end by asserting that xi itself ships such
/// a wrapper, and that was the SECOND time the claim was made. Round
/// 1 of bead `xi-i9g0`'s measurement attributed `nix (Nix) 2.34.7` to
/// xi's dev shim answering for itself; round 2 refuted it, and
/// `design.md` section 1 already carried the correction when the
/// sentence was re-committed here.
///
/// MEASURED again under bead `xi-rglz`, by running the `nix` that
/// `PATH` resolves to in this devshell: the shim is a three-line
/// script that exports `XI_NIX_BIN` and `exec`s `xi nix "$@"`, and it
/// prints `nix (Nix) 2.34.7` (vendor parenthesised, version present),
/// because it execs THROUGH a real `CppNix` and prints no version line
/// of its own. CONTROL: prepending the default profile's `bin` to
/// `PATH` instead answers `nix (Lix, like Nix) 2.95.2`, so the shim's
/// number is the one `XI_NIX_BIN` names rather than whatever `PATH`
/// would otherwise have found - `XI_NIX_BIN` is checked first in
/// `nix_command`'s `find_real_nix_binary_uncached`.
///
/// The fallback stays because the alternative is worse, not because
/// anything produces its input. Falling back to the OUTPUT instead
/// would let a store path three lines down answer with its own digits,
/// which is the path-outvotes-the-vendor bug bead `xi-3ih0` fixed one
/// field over;
/// `the_version_is_read_from_the_first_line_and_not_from_a_path_below_it`
/// is what holds this side of it.
///
/// `None` only when there is no first line at all, which is the empty
/// output [`get_nix_version`] has always reported as an error. An
/// EMPTY field - `nix (Nix) ` with nothing after the vendor - returns
/// `Some("")` and not `None`, on purpose: this function is documented
/// not to validate, and `checks.rs` already turns an unparsable
/// version into a warning and a skipped check rather than a failure.
/// Promoting it to `None` here would turn that skip into a hard error
/// on a host whose Nix merely prints oddly.
#[must_use]
pub fn nix_version_of(output: &str) -> Option<&str> {
  let first_line = output.lines().next()?;

  Some(
    parenthesised(first_line)
      .map_or(first_line, |(_, version)| version)
      .trim(),
  )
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
/// The parsing is [`nix_version_of`], which is where the shape of a
/// `--version` line is described and where bead `xi-i9g0` is written
/// up. This function is the IO half and nothing else: it must stay
/// thin, because nothing can assert it.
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
  let output = get_nix_version_output()
    .ok_or_else(|| eyre::eyre!("No output from nix --version command"))?;

  let version = nix_version_of(output)
    .ok_or_else(|| eyre::eyre!("No version string found"))?;

  Ok(version.to_string())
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

/// The env var [`self_elevate_once`] sets on its re-exec'd child so
/// [`is_self_elevated`] can tell "I am that re-exec" apart from "a
/// human ran me directly as root", which a scope's own root check
/// still needs to refuse.
const SELF_ELEVATED_ENV: &str = "XI_SELF_ELEVATED";

/// The env var [`self_elevate_once`]/[`self_elevate_once_with_args`]
/// set to the pre-elevation working directory, read by
/// cwd-discovery callers (`.xi.local.toml`'s project-config lookup,
/// chiefly) that would otherwise silently find nothing: `pkexec`
/// resets the working directory to the target user's home before
/// exec'ing the target - unlike `sudo`, which preserves it - so a
/// cwd-relative lookup that only reads `env::current_dir()` loses the
/// operator's actual directory the moment elevation picks `pkexec`.
pub const ORIGINAL_CWD_ENV: &str = "XI_ORIGINAL_CWD";

/// Record the current working directory into [`ORIGINAL_CWD_ENV`]
/// before self-elevating, best-effort - an unreadable cwd leaves the
/// var unset, which callers must already treat the same as "not
/// elevated" (no var at all).
///
/// Safety: called early, before any additional threads exist, same as
/// every other `set_var` call in this module's self-elevation path.
unsafe fn record_original_cwd() {
  if let Ok(cwd) = std::env::current_dir() {
    unsafe {
      std::env::set_var(ORIGINAL_CWD_ENV, cwd);
    }
  }
}

/// Like [`self_elevate`], but marks the re-exec'd child as
/// self-elevated so a caller whose root check also accepts
/// [`is_self_elevated`] does not immediately bail on it.
///
/// Exists for callers (`xi system build`/`switch`) that need the
/// *entire* command - not just one privileged step - to run as a
/// single already-root process: re-executing step by step under its
/// own `Command::elevate` would otherwise prompt for a password once
/// per elevated step instead of once for the whole operation.
///
/// # Panics
///
/// Panics if the process re-execution with elevated privileges fails.
#[allow(clippy::panic, clippy::expect_used)]
pub fn self_elevate_once(strategy: ElevationStrategy) -> ! {
  // Must be set *before* `self_elevate_cmd` builds its `env_args`:
  // `sudo`'s own `env_reset` strips the surrounding environment, so
  // the marker has to ride through the explicit `env KEY=VALUE ...`
  // argv `with_required_env` already assembles for every `XI_*`
  // variable present at that point, not a `.env()` call on the
  // outer (pre-sudo) `std::process::Command`, which `sudo` would
  // simply discard before exec'ing the target.
  //
  // Safety: called early, before any additional threads exist.
  unsafe {
    std::env::set_var(SELF_ELEVATED_ENV, "1");
    record_original_cwd();
  }

  let mut cmd = Command::self_elevate_cmd(strategy)
    .expect("Failed to create self-elevation command");
  debug!("{:?}", cmd);

  let err = cmd.exec();
  panic!("{err}");
}

/// Like [`self_elevate_once`], but re-executes with `args` instead of
/// the current process's own argv - see
/// [`Command::self_elevate_cmd_with_args`] for why a caller would want
/// that: a decision made in-process (e.g. "adopt `cwd` for this
/// scope") has to be spelled out explicitly on the re-exec's argv, or
/// it is silently lost - the re-exec sees only whatever the human
/// actually typed, not this process's own in-memory state.
///
/// # Panics
///
/// Panics if the process re-execution with elevated privileges fails.
#[allow(clippy::panic, clippy::expect_used)]
pub fn self_elevate_once_with_args<I, S>(
  strategy: ElevationStrategy,
  args: I,
) -> !
where
  I: IntoIterator<Item = S>,
  S: AsRef<str>,
{
  // Safety: called early, before any additional threads exist.
  unsafe {
    std::env::set_var(SELF_ELEVATED_ENV, "1");
    record_original_cwd();
  }

  let mut cmd = Command::self_elevate_cmd_with_args(strategy, args)
    .expect("Failed to create self-elevation command");
  debug!("{:?}", cmd);

  let err = cmd.exec();
  panic!("{err}");
}

/// Whether this process is the root re-exec [`self_elevate_once`]
/// produced, as opposed to a human directly invoking xi as root.
#[must_use]
pub fn is_self_elevated() -> bool {
  std::env::var_os(SELF_ELEVATED_ENV).is_some()
}

/// `env::current_dir()`, preferring [`ORIGINAL_CWD_ENV`] when a
/// self-elevation helper recorded it: every cwd-relative lookup
/// (`.xi.local.toml` discovery, the config cascade below) needs this
/// instead of a plain `current_dir()` call, or a `pkexec`-elevated
/// re-exec silently finds nothing (`pkexec` resets the working
/// directory to the target user's home before exec'ing its target,
/// unlike `sudo`, which preserves it).
///
/// Falls back to `.` when neither is available, matching every
/// caller's own prior fallback.
#[must_use]
pub fn original_or_current_dir() -> std::path::PathBuf {
  std::env::var_os(ORIGINAL_CWD_ENV)
    .map(std::path::PathBuf::from)
    .or_else(|| std::env::current_dir().ok())
    .unwrap_or_else(|| std::path::PathBuf::from("."))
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
