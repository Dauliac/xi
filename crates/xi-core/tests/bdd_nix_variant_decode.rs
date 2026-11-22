//! What xi reads out of `nix --version`, pinned before it is moved.
//!
//! Bead `xi-watm.2.6` set out to migrate the three `OnceLock`s in
//! `crates/xi-core/src/util.rs` onto `nix_facts::Facts::get`. It could
//! not: `crates/nix-facts/src/facts.rs` returns
//! `Error::NoAnswerObtained` unconditionally and `nix_facts::Question`
//! has no method that could produce an answer, so an accessor routed
//! through that door would fail for every xi command. The findings are
//! on the bead.
//!
//! What WAS missing and is in reach is this file. Nothing asserted the
//! value of [`NixVariant`] before it: the two proptests in
//! `crates/xi-core/src/checks.rs` that reach the decode
//! (`test_flake_features_always_returns_consistent_results` and
//! `test_repl_features_consistency_with_flake_flag`) call
//! `required_features()` twice and assert the two agree, which passes
//! for a decode hard-coded to any single variant. So the variant xi
//! acts on was unasserted while SIX branch points act on it:
//! `checks.rs:56`, `checks.rs:76-78`, `checks.rs:199`,
//! `checks.rs:244`, `checks.rs:252` and
//! `crates/xi-remote/src/remote.rs:875`. An earlier revision of this
//! file said four, which is the number of CALL sites
//! (`checks.rs:33`, `checks.rs:198`, `checks.rs:243`,
//! `remote.rs:873`) - two of them feed two branches each. Every line
//! cited in this file names the BRANCH and not the call that feeds it.
//!
//! That is why the decode is a named function now rather than a closure
//! inside `OnceLock::get_or_init`. The extraction changes no behaviour
//! and buys exactly one thing: the migration, when it is unblocked,
//! replaces ONE call and this file says what it may not change.

#![allow(clippy::expect_used)]

use xi_core::util::NixVariant;

/// The two `CppNix` releases reachable from this devshell.
///
/// Copied from `measurement-invalidation-key.md` lines 51-52, which
/// recorded them by running each store path directly rather than
/// through xi's shim. `nix --version` in this devshell answers the
/// first of the two.
///
/// The FIRST is verbatim and complete: re-measured here by running the
/// `XI_NIX_BIN` binary through `cat -A`, which gives this one line and
/// nothing after it. The SECOND is a verbatim first LINE and no claim
/// about the rest, because every probe in that measurement script goes
/// through `head -1` and nothing in this repo runs 2.34.8 any other
/// way. Both decode the same, so the distinction costs these tests
/// nothing - it is recorded so the next reader does not inherit
/// "verbatim" for a string that was never read whole.
const CPPNIX_2_34_7: &str = "nix (Nix) 2.34.7\n";
const CPPNIX_2_34_8: &str = "nix (Nix) 2.34.8\n";

/// Lix's VENDOR LINE, verbatim from the same measurement, line 53.
///
/// Its vendor CONTAINS `Nix`, which is the whole reason this file
/// exists.
///
/// The vendor LINE and not the whole output, and the distinction is not
/// pedantic: bead `xi-3ih0` records Lix 2.95.2's `nix --version` as NINE
/// lines - vendor, system type, additional system types, features, then
/// five directory and config-file paths. `measure-flake-identity.sh`
/// pipes every probe through `head -1` (`:283`, `:294`, `:301`, `:311`),
/// so line 53 of that measurement is all of the block any artifact in
/// this repo records, and nothing here can call the other eight
/// verbatim. The decode reads the WHOLE output, so those eight lines are
/// live input that this const cannot represent; see
/// `a_path_in_the_output_outvotes_the_vendor_that_printed_it` for what
/// is pinned about them and what is not.
const LIX_2_95_2: &str = "nix (Lix, like Nix) 2.95.2\n";

/// Scenario: the runtime this devshell actually invokes is read as
/// mainline Nix.
///
/// Both measured `CppNix` releases, because a decode that keyed off the
/// patch number would pass with one and not the other.
#[test]
fn cppnix_is_read_as_mainline_nix() {
  assert_eq!(NixVariant::of(CPPNIX_2_34_7), NixVariant::Nix);
  assert_eq!(NixVariant::of(CPPNIX_2_34_8), NixVariant::Nix);
}

/// Scenario: Lix is not read as Nix, even though it says `Nix`.
///
/// The load-bearing one. `nix (Lix, like Nix) 2.95.2` contains the
/// substring `Nix`, so any decode that looks for `nix` before `lix`
/// calls Lix mainline - and Lix is the runtime `checks.rs:56` holds to a
/// different minimum version and `checks.rs:252` gives `repl-flake` to.
/// Two rounds of this effort were wrong about which runtime answers
/// here, so the mistake is not hypothetical.
#[test]
fn lix_is_not_read_as_nix_even_though_its_vendor_says_nix() {
  assert_eq!(NixVariant::of(LIX_2_95_2), NixVariant::Lix);
}

/// One of Lix's non-vendor lines, by SHAPE and not by capture.
///
/// Kept in its own short const because it carries an escape, and
/// rustfmt does not treat an escape as atomic when it wraps a long
/// literal.
const LIX_SYSTEM_TYPE: &str = "System type: x86_64-linux\n";

/// A path line whose PATH, not whose vendor, carries `determinate`.
const LIX_USER_CONFIG: &str =
  "User configuration files: /home/determinate/.config/nix/nix.conf\n";

/// Lix's vendor line followed by later lines, in the order it prints
/// them.
fn lix_block_with(trailing: &str) -> String {
  let mut block = String::from(LIX_2_95_2);
  block.push_str(LIX_SYSTEM_TYPE);
  block.push_str(trailing);
  block
}

/// Scenario: a PATH in the output outvotes the vendor that printed it.
///
/// Two things at once, which is why both assertions are here and
/// neither is enough alone. The first is the CONTROL: the vendor line
/// by itself decodes to Lix. The second feeds the same vendor line plus
/// two later lines and gets `Determinate`, which can only happen if the
/// decode read past line 1. That is the property
/// [`NixVariant::of`]'s own doc calls load-bearing - "it takes the
/// WHOLE output and not a line" - and before this scenario NOTHING
/// pinned it: every other input in this file is a single line, so a
/// decode rewritten to read only the first line would have left the
/// whole file green.
///
/// # What is pinned here, and what is only shaped
///
/// The ANSWERS are pinned. The INPUT is not a capture and is not called
/// one. Bead `xi-3ih0` records Lix 2.95.2 printing nine lines - vendor,
/// system type, additional system types, features, and five
/// directory/config paths - but no artifact in this repo holds those
/// bytes, because `measure-flake-identity.sh` pipes every probe through
/// `head -1`. So this block reproduces the SHAPE the bead describes
/// with a path chosen to carry the substring, and the expected answer
/// comes from the rule the code states rather than from a recorded run.
/// Replace it with a captured block when a Lix runtime is reachable
/// from a test host.
///
/// # The misclassification is live, and the ordering decides it
///
/// `determinate` is tested before `lix` (`util.rs`), so a path
/// containing it beats a vendor that says Lix, and Lix then loses
/// `MIN_LIX_VERSION` at `checks.rs:56` and `repl-flake` at
/// `checks.rs:252` - it is held to mainline Nix's minimum instead. The
/// same class in the other direction is currently harmless: a `felix`
/// or `helix` in one of those paths already decodes to Lix, which a Lix
/// runtime also wants. It stops being harmless the moment any
/// multi-line vendor that is not Lix starts printing paths.
///
/// It does NOT bite the runtime this devshell uses. MEASURED directly,
/// not through `head -1`: `"$XI_NIX_BIN" --version` is exactly one
/// line, `nix (Nix) 2.34.7`, with no paths in it at all - so the
/// "`CppNix` output whose store path contains `lix`" that `xi-3ih0`
/// asks for is not a shape `CppNix` prints, and is not pinned here for
/// that reason.
#[test]
fn a_path_in_the_output_outvotes_the_vendor_that_printed_it() {
  assert_eq!(NixVariant::of(LIX_2_95_2), NixVariant::Lix);

  assert_eq!(
    NixVariant::of(&lix_block_with(LIX_USER_CONFIG)),
    NixVariant::Determinate,
    "the decode either stopped reading after the vendor line or stopped \
     preferring determinate over lix; both are changes of behaviour"
  );
}

/// Scenario: the vendor is matched without regard to case.
///
/// The decode lowercases before it compares, so this holds by that
/// construction rather than by a second rule. It is asserted because
/// the obvious tidy - comparing the parenthesised vendor exactly, which
/// is what `nix_facts::Variant::of` does - would drop it, and this file
/// is what that tidy has to argue with.
#[test]
fn the_vendor_is_read_without_regard_to_case() {
  assert_eq!(
    NixVariant::of("nix (LIX, like Nix) 2.95.2\n"),
    NixVariant::Lix
  );
}

/// Scenario: Determinate Nix is its own variant and is not collapsed.
///
/// SYNTHETIC INPUT, said plainly because every other literal in this
/// file was measured. No Determinate runtime is reachable from this
/// machine and nothing in this repo records its `--version` line, so
/// what is pinned here is the RULE the code states - any output
/// mentioning `determinate` is Determinate - and not a captured string.
/// Replace the literal with a captured one if a Determinate host ever
/// runs these tests.
///
/// It is pinned anyway because it is the variant with the most
/// behaviour hanging off it and the one most at risk from the
/// migration: `nix_facts::Variant` is `{CppNix, Lix, Unknown}` and
/// cannot express it at all. Four places name the `Determinate` path -
/// `checks.rs:77`, `checks.rs:199`, `checks.rs:244` and
/// `remote.rs:875` - and routing this decode through that enum as it
/// stands matches none of them.
///
/// AN EARLIER REVISION OF THIS COMMENT SAID THAT HAPPENS SILENTLY, and
/// said the operator-visible result would be xi passing
/// `--extra-experimental-features nix-command flakes` to Determinate
/// hosts. It cannot: the `match` at `remote.rs:874-879` has no
/// wildcard arm, so the arm at `:875` does not fall through, it stops
/// compiling. MEASURED by renaming this enum's `Determinate` to
/// `Unknown` and running `cargo check -p xi-core --all-targets`: three
/// `E0599`s at `checks.rs:77`, `checks.rs:199` and `checks.rs:244`,
/// with `remote.rs:875` a fourth that the run cannot reach because
/// xi-core fails first. The only wildcard over this enum is
/// `checks.rs:57` (`_ => MIN_NIX_VERSION`), where `Unknown` would land
/// on exactly the branch `Determinate` lands on today.
///
/// So what this scenario defends is not a silent wire change. It is
/// the rule itself: Determinate is a value xi decides things with, and
/// a reconciliation has to say out loud what `Unknown` means at each
/// of those four places instead of inheriting an answer.
#[test]
fn determinate_is_its_own_variant_and_not_mainline_nix() {
  assert_eq!(
    NixVariant::of("nix (Determinate Nix 3.11.2) 2.31.2\n"),
    NixVariant::Determinate
  );
}

/// Scenario: an unmeasured fork is read as mainline Nix.
///
/// CHARACTERISATION, and the one assertion in this file that records a
/// behaviour the migration is expected to CHANGE rather than keep.
/// `util.rs`'s own `FIXME` says this decode "assumes the environment is
/// mainstream Nix", so the fallback is a decision rather than an
/// oversight - but `nix_facts::Variant` answers `Unknown` for the same
/// input and argues for it: "a fork nobody has probed gets no inherited
/// answer", because every runtime behaviour the fact store branches on
/// was measured per runtime and not per family.
///
/// Both cannot be true at once. This test exists so that whoever
/// reconciles them does it on purpose and has to edit this line, rather
/// than discovering afterwards that a fork started being held to
/// mainline Nix's minimum version.
#[test]
fn an_unmeasured_fork_is_read_as_mainline_nix_today() {
  assert_eq!(NixVariant::of("nix (SomeFork) 9.9.9\n"), NixVariant::Nix);
}

/// Scenario: nothing at all is read as mainline Nix.
///
/// `get_nix_variant` already warns and returns `NixVariant::Nix` when
/// `nix --version` produced no output, so the empty decode agreeing
/// with that is what keeps the two paths from disagreeing about a Nix
/// that is not installed.
#[test]
fn an_empty_version_line_is_read_as_mainline_nix() {
  assert_eq!(NixVariant::of(""), NixVariant::Nix);
}

/// The `determinate` arm's literal, quotes included, in its own const.
///
/// Its own const because rustfmt does not treat an escape sequence as
/// atomic when it wraps a long string, so an escape-bearing literal kept
/// short cannot be split by a later reformat. Quoted rather than bare
/// because that is what makes the scan below ignore prose: clippy's
/// `doc_markdown` requires an identifier in a doc comment to be
/// backticked, so documentation spells it `determinate` and only code
/// spells it with quotes.
const DETERMINATE_ARM: &str = "\"determinate\"";

/// Where `util.rs` stops being production code.
///
/// The scan below cuts here before it counts anything, and the cut is
/// the whole reason this const exists. Reading the file WHOLE - which is
/// what the scan did for one commit - includes `util.rs`' own
/// `#[cfg(test)] mod tests`, and that admitted a MEASURED bypass:
/// hard-code the production call in `get_nix_variant` to
/// `NixVariant::Nix`, bind the captured output as `_output_str`, and add
/// one `NixVariant::of` call inside that test module. Result on this
/// machine: 7 tests run, 7 passed, exit 0, with production no longer
/// reading the pinned decode at all. It failed the other way too - a
/// bare `determinate` literal added to the same test module took the
/// first count to 2, so the guard went red and blamed a production copy
/// that did not exist.
///
/// This is the repo's standing rule for any test that reads its own
/// crate's source: split the `cfg(test)` half off FIRST. The rule was
/// written down after this bit the effort once already.
///
/// The cut takes the FIRST occurrence, so spelling this attribute in
/// full anywhere in `util.rs` above the production call cuts too early
/// and the second assertion below goes red. That is not hypothetical:
/// it happened while writing the comment that now warns about it. It is
/// the behaviour we want - early cuts are loud, see the assertions -
/// but `util.rs` says `cfg(test)` without brackets on purpose.
const CFG_TEST: &str = "#[cfg(test)]";

/// Scenario: the decode exists once, and the production path reads it.
///
/// A SOURCE SCAN, in the manner of `bdd_no_progress_bars.rs`, because
/// nothing behavioural can reach the production path from here:
/// `get_nix_variant` needs a `nix` binary to answer, and its `OnceLock`
/// fixes the value for the whole process on the first ask, so a second
/// scenario could not disagree with the first even if it wanted to.
///
/// It is here because extracting [`NixVariant::of`] left the original
/// decode in place inside `OnceLock::get_or_init`. For one commit this
/// file asserted a function with NO production caller, while the variant
/// six branch points act on came from a copy nothing tested - and every
/// scenario above was green throughout. That is the failure mode the
/// scan closes: the pinned decode and the used decode have to be the
/// same code, and a copy is how they stop being.
///
/// # What this scan cannot see, stated rather than closed
///
/// It reads ONE file, `xi-core/src/util.rs`, so a decode copy landing in
/// another file is invisible to it. Measured today across the workspace:
/// `rg 'contains("determinate")|contains("lix")'` over every `.rs` file
/// returns exactly `util.rs:78` and `util.rs:80`, so there is no such
/// copy to find and nothing weaker than this scan would be needed to
/// find one. Declared in the manner of the architecture gate's own
/// stated blind spots - a bound a reader can rely on, not a hole left
/// open quietly. Widening the read to the whole crate would also widen
/// what counts as a false positive, and the cheap version of that is
/// what the `CFG_TEST` cut above had to undo.
#[test]
fn the_decode_exists_once_and_production_reads_it() {
  let util = std::fs::read_to_string(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/util.rs"
  ))
  .expect("xi-core owns src/util.rs");

  // BOTH assertions read this and NEITHER reads `util`. See `CFG_TEST`
  // for the bypass that the unsplit read admitted. When the marker is
  // absent there is no test half, so the whole file is the production
  // half. An over-eager cut cannot pass quietly either: the count below
  // is exactly 1 and not at-most-1, so a cut landing above the decode
  // takes it to 0 and the assertion that follows loses the call site.
  let production = util
    .split_once(CFG_TEST)
    .map_or(util.as_str(), |(before_tests, _)| before_tests);

  assert_eq!(
    production.matches(DETERMINATE_ARM).count(),
    1,
    "the variant decode is written twice in util.rs; the copy outside \
     NixVariant::of is the one no scenario above can see"
  );
  assert!(
    production.contains("NixVariant::of("),
    "util.rs no longer reaches NixVariant::of, so the decode the scenarios \
     above pin is not the decode xi runs"
  );
}
