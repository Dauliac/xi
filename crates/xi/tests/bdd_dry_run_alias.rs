//! `--dry-run` means the same thing everywhere it is offered.
//!
//! Bead xi-qubg.6.1. `xi-nixos` carried its own `CommonRebuildArgs`,
//! byte-identical to `xi_core`'s but for one clap attribute: the
//! canonical one spells `dry` with `alias = "dry-run"` and the copy did
//! not. Nothing in the type system notices a missing alias, so
//! `--dry-run` worked on the verbs backed by the shared bundle and was
//! refused - exit 2, "not a flag this command takes" - on the ones
//! backed by the copy, which were `os build`, `os boot` and `os test`.
//!
//! The duplicate is deleted. These scenarios are what stop it, or a
//! divergence like it, coming back: they assert the SURFACE rather than
//! the struct, so a future edit that reintroduces a near-copy fails
//! here even if it compiles.

/// Whether `xi <args>` parses at all.
fn parses(args: &[&str]) -> bool {
  <xi::interface::Main as clap::Parser>::try_parse_from(
    core::iter::once("xi").chain(args.iter().copied()),
  )
  .is_ok()
}

/// GIVEN every verb that takes a dry-run flag
/// WHEN it is spelled `--dry-run`
/// THEN it parses, exactly as `-n` and `--dry` do
///
/// The three spellings are asserted together per verb, because the
/// defect was not "a flag is missing" but "one spelling of one flag is
/// missing on some verbs", which a test for `-n` alone would never see.
#[test]
fn every_rebuild_verb_takes_all_three_dry_spellings() {
  for verb in [
    vec!["os", "build"],
    vec!["os", "boot"],
    vec!["os", "test"],
    vec!["os", "rollback"],
    vec!["home", "build"],
    vec!["darwin", "build"],
  ] {
    for spelling in ["--dry-run", "--dry", "-n"] {
      let mut args = verb.clone();
      args.push(spelling);
      assert!(
        parses(&args),
        "`xi {} {spelling}` must parse: the flag is the same flag on \
         every verb that offers it",
        verb.join(" ")
      );
    }
  }
}

/// The control that keeps the assertion above honest: a spelling that
/// was never offered is still refused, so "it parses" is not just clap
/// accepting anything after a subcommand.
#[test]
fn an_invented_spelling_is_still_refused() {
  assert!(
    !parses(&["os", "build", "--dryrun"]),
    "`--dryrun` is not a spelling this product offers; if it parses, \
     these scenarios prove nothing"
  );
}
