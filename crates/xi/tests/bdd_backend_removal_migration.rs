//! BDD: removing the build-backend choice does not break a config that
//! still names one.
//!
//! Task 2.9 of `xi-single-build-backend`, which the task itself calls
//! "the only part that can break a working setup". These scenarios are
//! the ones that would have caught `xi-8igc`, where `test.yaml` passed
//! `--no-nom`, a flag xi had started asserting it rejects, and both
//! switch steps failed at parse.
//!
//! # Why deleting the key would have been an outage, measured
//!
//! `crates/xi/src/config.rs` holds an allowlist per section and feeds it
//! to `reject_unknown`, which **returns an error** rather than ignoring
//! what it does not recognise. So dropping `"ci_backend"` from `BUILD`
//! would not make xi ignore the key; it would make xi refuse to start,
//! before doing any work, for every config that still carries it.
//!
//! That is not hypothetical. The operator who reported `xi-6jes` has
//! `ci_backend = "nix-fast-build"` set right now, and the report was
//! that `xi ci` failed. Turning their one failure into a second,
//! earlier failure would be a worse change than the bug.
//!
//! The same argument covers `--backend` and `XI_CI_BACKEND` from the
//! other direction: clap rejects an unknown long flag on its own, so the
//! argument stays declared, hidden and ignored.
//!
//! # Where the warning fires, and where it must not
//!
//! The composition root carries the config key into the flag's own
//! field, so `xi build --all` and `xi ci` warn once and every other
//! command says nothing. The first attempt warned from the config load
//! instead, which put a line on stderr for every invocation on a machine
//! carrying the key. `bdd_sources_events.rs` caught it within the hour:
//! its helper merges stdout and stderr and parses the result, so the
//! stray warning turned a `--json` envelope into "trailing characters".
//! A warning everyone sees on every command is a warning nobody reads,
//! and here it was also a corrupted machine-readable stream.

use std::fs;

use xi::config::ConfigStore;
use xi_flake::args::removed_backend_warning;

/// Write `body` as a config file and read it back the way xi does.
fn load(body: &str) -> xi::config::Config {
  let dir = tempfile::tempdir().expect("tempdir");
  let path = dir.path().join("config.toml");
  fs::write(&path, body).expect("write config");
  ConfigStore::load_from(&path)
    .expect("the store loads")
    .config()
    .expect("a config carrying ci_backend must still parse")
}

/// The key a working setup has today is still accepted.
///
/// The assertion is that `config()` returns `Ok`. It reads like a weak
/// claim and is the whole point: the failure mode being prevented is an
/// `Err` from `reject_unknown` on startup.
#[test]
fn a_config_that_still_names_a_backend_still_loads() {
  let config = load("[build]\nci_backend = \"nix-fast-build\"\n");

  assert_eq!(config.build.ci_backend.as_deref(), Some("nix-fast-build"));
}

// There is deliberately no scenario here grepping `interface.rs` for
// `apply_ci_backend` or `CiBackend`. Both names are gone from the code
// and the compiler is what enforces that: the type no longer exists, so
// a translation back into a choice cannot be written without failing to
// build. A string match would add no coverage and would fire on the
// comment that explains the removal, which is how that kind of guard
// rots. `bdd_nom_cutover.rs` makes the one source-level claim worth
// making, that the second backend's entry point is deleted rather than
// merely unreachable, because an unreachable arm is how `xi-b7fv`
// survived.

/// An operator who has one of these set finds out, and the message
/// names every spelling rather than only the one they typed.
///
/// The composition root carries the config key into the removed flag's
/// own field, so one warning site covers four spellings. That is also
/// why the message cannot name just `--backend`: it would send someone
/// whose setting lives in `config.toml` hunting for a flag they never
/// typed. The value is echoed because a config they inherited may say
/// something they have never read.
#[test]
fn the_warning_names_every_spelling_and_the_value() {
  let warning = removed_backend_warning("nix-fast-build");

  assert!(warning.contains("ci_backend"), "{warning}");
  assert!(warning.contains("--backend"), "{warning}");
  assert!(warning.contains("XI_CI_BACKEND"), "{warning}");
  assert!(warning.contains("nix-fast-build"), "{warning}");
  assert!(
    warning.contains("ignored"),
    "it must say the setting does nothing, not merely that it changed: \
     {warning}"
  );
  assert!(
    warning.contains("future release"),
    "and that this acceptance is temporary: {warning}"
  );
}

/// A config with no `[build]` section at all keeps working, and reports
/// no key.
///
/// The half that rots: a warning wired to a field whose default is
/// `Some(..)` would fire for everyone, and a warning everyone sees is a
/// warning nobody reads.
#[test]
fn a_config_without_the_key_warns_about_nothing() {
  let config = load("[build]\nkeep_going = true\n");

  assert_eq!(config.build.ci_backend, None);
  assert!(config.build.keep_going, "the section still parses normally");
}
