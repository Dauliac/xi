//! Where the history lives, and the one place it may not.
//!
//! The nix store is immutable and garbage collected. A history kept
//! inside it could not be appended to, and would be deleted by the next
//! `nix-collect-garbage` without anything noticing. So the history lives
//! under the state home, and a resolution that lands in the store is
//! refused rather than corrected: a corrected path is a path nobody
//! asked for, and this is the one crate in the workspace that writes
//! outside the store at all.

use std::{
  env,
  path::{Component, Path, PathBuf},
};

/// Where nix keeps the store when nothing says otherwise.
const DEFAULT_STORE: &str = "/nix/store";

/// The variable nix reads a relocated store from.
///
/// Read rather than assumed, because a hardcoded `/nix/store` is blind
/// on exactly the machines where the store is somewhere else, and being
/// blind here means writing into the store on the one machine whose
/// operator went out of their way to move it.
const STORE_DIR_VAR: &str = "NIX_STORE_DIR";

/// The variable the state home is read from first.
const STATE_HOME_VAR: &str = "XDG_STATE_HOME";

/// The fallback the XDG basedir specification names.
const STATE_HOME_FALLBACK: &str = ".local/state";

/// This crate's own directory beneath a state home.
///
/// `xi/timings`, not bare `xi`: `xi-core`'s sources model and
/// `xi-develop`'s sidecars already share `$XDG_STATE_HOME/xi` with no
/// subdirectory of their own, and each has had to learn the other's file
/// names to avoid reporting them as corruption. A new writer taking its
/// own subdirectory is how that list stops growing.
const UNDER_STATE_HOME: &str = "xi/timings";

/// The directory the duration history is kept in.
///
/// Held as a value rather than recomputed, so the refusal below happens
/// once, at resolution, instead of at every write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryHome(PathBuf);

impl HistoryHome {
  /// The history directory under `state_home`, unless that would put it
  /// inside `store`.
  ///
  /// Taking both as parameters is what makes the rule testable without
  /// a process-wide environment mutation, and it is the whole of
  /// [`HistoryHome::resolve`]'s logic.
  ///
  /// # Both paths must be absolute, and neither may contain `..`
  ///
  /// The comparison below is the only thing keeping this crate out of
  /// the store, and it is lexical. Two spellings defeat a lexical
  /// comparison, and both were reachable:
  ///
  /// * a **relative** path, against which `starts_with` matches nothing. A
  ///   `NIX_STORE_DIR` of `nix/store` resolved the history to
  ///   `/nix/store/x/xi/timings` - inside the store, which is the one place the
  ///   requirement forbids - while every test passed.
  /// * a **`..` component**, which walks back in after the comparison has
  ///   already been satisfied. `/tmp/../nix/store` shares no leading component
  ///   with `/nix/store` and is the store.
  ///
  /// Both are refused rather than normalised, because normalising `..`
  /// without the filesystem is wrong in the presence of symlinks and
  /// *with* the filesystem is a `stat` in a crate whose contract is
  /// that it never blocks a build. A refusal costs a prediction;
  /// getting it wrong costs a write into the store.
  ///
  /// # What this comparison cannot see
  ///
  /// The paths are compared by component, so `/nix/storeage` is not the
  /// store and `/nix/store` is. Neither is resolved on the filesystem,
  /// so a state home that is a **symlink** into the store is accepted
  /// here. That is the one remaining gap, it needs IO to close, and it
  /// is stated rather than discovered.
  #[must_use]
  pub fn under(state_home: &Path, store: &Path) -> Option<Self> {
    if !is_literal(state_home) || !is_literal(store) {
      return None;
    }
    let directory = state_home.join(UNDER_STATE_HOME);
    (!directory.starts_with(store)).then_some(Self(directory))
  }

  /// The history directory for this process, or nothing.
  ///
  /// `$XDG_STATE_HOME`, else `$HOME/.local/state`, else nothing at all.
  /// There is deliberately no `/tmp` fallback: a history under `/tmp` is
  /// a history that disappears, and a prediction drawn from four samples
  /// that are all from today is worse than no prediction. Nothing here
  /// touches the filesystem, so a home that cannot be resolved costs a
  /// caller two environment reads and a [`None`].
  #[must_use]
  pub fn resolve() -> Option<Self> {
    let state_home = non_empty(STATE_HOME_VAR).or_else(|| {
      non_empty("HOME").map(|home| home.join(STATE_HOME_FALLBACK))
    })?;
    let store =
      non_empty(STORE_DIR_VAR).unwrap_or_else(|| PathBuf::from(DEFAULT_STORE));
    Self::under(&state_home, &store)
  }

  /// The directory itself.
  #[must_use]
  pub fn path(&self) -> &Path {
    &self.0
  }
}

/// Whether `path` says where it is without anything having to resolve
/// it.
///
/// Absolute, and with no `..` to walk back out of wherever the
/// comparison put it. `.` needs no check: [`Path::components`] drops it
/// from an absolute path, so `/nix/./store` already compares equal to
/// `/nix/store`.
fn is_literal(path: &Path) -> bool {
  path.is_absolute()
    && !path.components().any(|part| part == Component::ParentDir)
}

/// Read `variable`, treating an empty value as unset.
///
/// An exported-but-empty `XDG_STATE_HOME` would otherwise resolve the
/// history to `xi/timings` relative to the process's working directory.
/// A non-empty but *relative* value has the same defect and is refused
/// by [`HistoryHome::under`], which is where the rule belongs: it
/// applies to the store variable too, and that one is load-bearing.
fn non_empty(variable: &str) -> Option<PathBuf> {
  env::var_os(variable)
    .filter(|value| !value.is_empty())
    .map(PathBuf::from)
}
