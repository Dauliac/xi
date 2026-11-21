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
//! acts on was unasserted while four production sites branch on it:
//! `checks.rs:56`, `checks.rs:199`, `checks.rs:244` and
//! `crates/xi-remote/src/remote.rs:875`.
//!
//! That is why the decode is a named function now rather than a closure
//! inside `OnceLock::get_or_init`. The extraction changes no behaviour
//! and buys exactly one thing: the migration, when it is unblocked,
//! replaces ONE call and this file says what it may not change.

#![allow(clippy::expect_used)]

use xi_core::util::NixVariant;

/// The two `CppNix` releases reachable from this devshell, verbatim.
///
/// Copied from `measurement-invalidation-key.md` lines 51-52, which
/// recorded them by running each store path directly rather than
/// through xi's shim. `nix --version` in this devshell answers the
/// first of the two.
const CPPNIX_2_34_7: &str = "nix (Nix) 2.34.7\n";
const CPPNIX_2_34_8: &str = "nix (Nix) 2.34.8\n";

/// Lix, verbatim from the same measurement, line 53.
///
/// Its vendor CONTAINS `Nix`, which is the whole reason this file
/// exists.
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
/// cannot express it at all, so routing this decode through nix-facts
/// as that enum stands would send Determinate to `Unknown`, which
/// matches none of the four `Determinate` arms. The operator-visible
/// result would be xi passing
/// `--extra-experimental-features nix-command flakes` on remote
/// deployments to Determinate hosts (`remote.rs:875` returns no flags
/// there today) and warning about features Determinate does not treat
/// as experimental (`checks.rs:199`).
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
/// four sites branch on came from a copy nothing tested - and every
/// scenario above was green throughout. That is the failure mode the
/// scan closes: the pinned decode and the used decode have to be the
/// same code, and a copy is how they stop being.
#[test]
fn the_decode_exists_once_and_production_reads_it() {
  let util = std::fs::read_to_string(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/util.rs"
  ))
  .expect("xi-core owns src/util.rs");

  assert_eq!(
    util.matches(DETERMINATE_ARM).count(),
    1,
    "the variant decode is written twice in util.rs; the copy outside \
     NixVariant::of is the one no scenario above can see"
  );
  assert!(
    util.contains("NixVariant::of("),
    "util.rs no longer reaches NixVariant::of, so the decode the scenarios \
     above pin is not the decode xi runs"
  );
}
