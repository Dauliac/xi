//! Task 7.1, the location half: the history lives outside the nix
//! store.
//!
//! The `xi-output-timings` requirement "History lives outside the store
//! and never blocks a build" carries two scenarios, and both are about
//! the *tolerance* half, which is task 7.5's. What 7.1 owns is the
//! sentence itself, so these tests are named for what they forbid
//! rather than for a scenario that does not exist yet.
//!
//! Nothing here touches the filesystem and nothing mutates the
//! process's environment: [`HistoryHome::under`] takes the state home
//! and the store as parameters precisely so the rule can be tested
//! without a global, and `resolve` is the two environment reads over
//! it.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::path::{Path, PathBuf};

use xi_timings::HistoryHome;

/// The store, where nothing says otherwise.
const STORE: &str = "/nix/store";

fn under(state_home: &str) -> Option<HistoryHome> {
  HistoryHome::under(Path::new(state_home), Path::new(STORE))
}

/// The history lives outside the store, under the state home.
#[test]
fn history_lives_outside_the_store() {
  let home = under("/home/operator/.local/state")
    .expect("a state home outside the store is accepted");

  assert_eq!(
    home.path(),
    PathBuf::from("/home/operator/.local/state/xi/timings"),
  );
  assert!(!home.path().starts_with(STORE));
}

/// A state home inside the store is refused, not relocated.
///
/// The store is immutable and garbage collected. Quietly moving the
/// history somewhere else would hand back a path nobody asked for; a
/// refusal is a value the caller can see.
#[test]
fn a_home_inside_the_store_is_refused() {
  for inside in [
    "/nix/store",
    "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-state",
  ] {
    assert_eq!(under(inside), None, "{inside}");
  }
}

/// The comparison is by component, so a neighbour of the store is not
/// the store.
///
/// A string prefix test would refuse `/nix/storeage`, and a crate whose
/// only failure mode is silence would then be silent forever on that
/// machine with no way to find out why.
#[test]
fn a_path_that_merely_starts_with_the_store_is_not_the_store() {
  let home = under("/nix/storeage").expect("that is not the store");
  assert_eq!(home.path(), PathBuf::from("/nix/storeage/xi/timings"));
}

/// A relocated store is honoured, and the default is not.
///
/// On a machine whose store was moved, a hardcoded `/nix/store` would
/// be blind in both directions at once: it would accept a state home
/// inside the real store and refuse one that is merely named like the
/// default.
#[test]
fn a_relocated_store_is_honoured() {
  let relocated = Path::new("/data/nix/store");

  assert_eq!(
    HistoryHome::under(Path::new("/data/nix/store/state"), relocated),
    None,
  );

  let home = HistoryHome::under(Path::new("/nix/store"), relocated)
    .expect("the default store is not this machine's store");
  assert_eq!(home.path(), PathBuf::from("/nix/store/xi/timings"));
}

/// The directory is this crate's own, not the shared `xi` root.
///
/// `xi-core`'s sources model and `xi-develop`'s sidecars already share
/// `$XDG_STATE_HOME/xi` with no subdirectory each, and `xi-core` had to
/// learn `xi-develop`'s file names to stop reporting them as
/// corruption. A new writer that took the shared root would be the
/// third name on that list.
#[test]
fn the_directory_is_this_crates_own() {
  let home = under("/home/operator/.local/state").expect("accepted");
  assert!(home.path().ends_with("xi/timings"));
}

/// Whatever this machine's environment says, the resolved home is
/// outside the store and is this crate's own directory.
///
/// Ambient rather than fixtured on purpose: it is the only assertion
/// available on [`HistoryHome::resolve`] that does not mutate a
/// process-wide variable, and it still catches a resolve that stopped
/// going through [`HistoryHome::under`].
#[test]
fn the_resolved_home_is_never_inside_the_store() {
  if let Some(home) = HistoryHome::resolve() {
    assert!(home.path().ends_with("xi/timings"), "{:?}", home.path());
    assert!(!home.path().starts_with(STORE), "{:?}", home.path());
  }
}

/// A relative state home is refused.
///
/// The XDG basedir specification says a relative value is to be
/// ignored. Accepting one resolves the history to `xi/timings` relative
/// to the working directory, which is a different history in every
/// directory the operator happens to be standing in.
#[test]
fn a_relative_state_home_is_refused() {
  for relative in [".local/state", "state", "../state", ""] {
    assert_eq!(
      HistoryHome::under(Path::new(relative), Path::new(STORE)),
      None,
      "{relative:?}",
    );
  }
}

/// A store that cannot be located refuses every home.
///
/// Found by the verify pass, and it is the sharpest hole this crate
/// had: the component comparison is the only thing keeping the history
/// out of the store, and against a *relative* store it matches nothing
/// at all. A `NIX_STORE_DIR` of `nix/store` resolved the history to
/// `/nix/store/x/xi/timings` - inside the store, which is the one place
/// the requirement forbids - while every test in this file passed.
#[test]
fn a_store_that_cannot_be_located_refuses_every_home() {
  for unlocatable in ["nix/store", "store", "", "./nix/store"] {
    assert_eq!(
      HistoryHome::under(Path::new("/nix/store/x"), Path::new(unlocatable)),
      None,
      "{unlocatable:?}",
    );
    assert_eq!(
      HistoryHome::under(
        Path::new("/home/operator/.local/state"),
        Path::new(unlocatable),
      ),
      None,
      "{unlocatable:?}",
    );
  }
}

/// A path that walks back into the store is refused.
///
/// Found by the verify pass, one round after the absoluteness check
/// that was supposed to have closed this class. `/tmp/../nix/store` is
/// absolute, shares no leading component with `/nix/store`, and is the
/// store. A lexical comparison has exactly two blind spots and the
/// first fix only closed one of them.
#[test]
fn a_path_that_walks_back_into_the_store_is_refused() {
  assert_eq!(
    HistoryHome::under(Path::new("/tmp/../nix/store"), Path::new(STORE)),
    None,
  );
  assert_eq!(
    HistoryHome::under(
      Path::new("/home/operator/.local/state"),
      Path::new("/tmp/../nix/store"),
    ),
    None,
  );

  // A `.` needs no refusal: an absolute path drops it on comparison.
  let home =
    HistoryHome::under(Path::new("/home/./operator"), Path::new(STORE))
      .expect("a current-dir component is not an escape");
  assert!(home.path().ends_with("xi/timings"));
  assert_eq!(
    HistoryHome::under(Path::new("/nix/./store/x"), Path::new(STORE)),
    None,
    "a `.` must not hide the store either",
  );
}
