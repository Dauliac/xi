//! What the session can still reach of the build that failed.
//!
//! > Entering without a kept build tree is the common case and MUST be
//! > stated plainly rather than papered over.
//!
//! The degraded case is the default, not the exception: nix removes a
//! failed build's tree unless it was told beforehand not to. So the
//! model's job is to make the statement unavoidable and the advice
//! honest, and it does both the same way: the remedies are *derived*
//! from the case rather than taken from a caller, and the case that has
//! no tree has no field a tree could be written into.

use xi_view::{Absence, Note, Outcome, PathRef, Remedies, Remedy, Value};

/// Whether the failed build left a tree behind.
///
/// # Why the remedies are derived and conditional
///
/// Retention is a decision taken *before* the build that fails. Nothing
/// an operator runs afterwards can produce a tree for a build that has
/// already been cleaned up, so every remedy this type offers is about
/// the next run, and none of them is
/// [machine-applicable](xi_view::Applicability::Machine): there is no
/// command xi could run on the operator's behalf that would change the
/// session they are already in.
///
/// That is a property of the values rather than a habit of the callers.
/// [`Self::remedies`] computes the set on the way out, so there is no
/// field a "recover it now" suggestion could be pushed into:
///
/// ```compile_fail
/// use xi_debug::Fidelity;
/// use xi_view::Remedy;
/// let mut fidelity = Fidelity::Gone;
/// // `remedies` is derived, not stored: there is no set to push into.
/// fidelity.remedies.push(Remedy::machine("xi debug --recover", "no"));
/// ```
///
/// And the degraded case carries nothing a path could hide in:
///
/// ```compile_fail
/// use xi_debug::Fidelity;
/// use xi_view::PathRef;
/// // `Gone` is a unit variant: a session with no tree cannot be
/// // holding one.
/// let _ = Fidelity::Gone(PathRef::worktree("/tmp/nix-build-foo-0"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fidelity {
  /// The build ran with failed-tree retention on, and the tree it left
  /// is at this path.
  Kept(PathRef),
  /// No tree was kept, which is what nix does unless it was told
  /// otherwise before the build started.
  Gone,
}

impl Fidelity {
  /// The nix setting that retains a failed build's tree.
  ///
  /// Spelled as the option rather than as one subcommand's flag.
  /// `--keep-failed` exists on the rebuild and deploy verbs and not on
  /// the flake ones, where the same setting is reached through
  /// `--option`; naming the option is true for every verb that builds,
  /// and a remedy that is true only for the verb the operator did not
  /// run is worse than no remedy.
  pub const RETENTION: &'static str = "--option keep-failed true";

  /// When the retention remedy applies, which is the whole of
  /// "retention cannot be applied retroactively".
  pub const RETENTION_CONDITION: &'static str =
    "passed to the run that fails: a tree that was not kept before the \
     failure cannot be produced after it";

  /// What the retention remedy achieves.
  pub const RETENTION_EFFECT: &'static str =
    "keep the failed build's tree, so the next session can enter it";

  /// Why a degraded session has no tree.
  pub const GONE_BECAUSE: &'static str =
    "the build ran without failed-tree retention, so nix removed it";

  /// What a degraded session cannot do.
  pub const GONE_LIMITATION: &'static str =
    "the build tree is gone: a phase cannot be re-run on it and nothing the \
     builder wrote can be read";

  /// The tree, when there is one.
  #[must_use]
  pub const fn tree(&self) -> Option<&PathRef> {
    match self {
      Self::Kept(path) => Some(path),
      Self::Gone => None,
    }
  }

  /// Whether the session is missing the tree it would otherwise work on.
  #[must_use]
  pub const fn is_degraded(&self) -> bool {
    matches!(self, Self::Gone)
  }

  /// The tree as a record value: the path, or the absence and its
  /// reason.
  ///
  /// [`Value::Absent`] rather than a dropped row, because a dropped row
  /// and an unsupported one read the same to anybody who does not know
  /// the schema. The session states the fact it does not have.
  #[must_use]
  pub fn value(&self) -> Value {
    match self {
      Self::Kept(path) => Value::Path(path.clone()),
      Self::Gone => Value::Absent(Absence::new(Self::GONE_BECAUSE)),
    }
  }

  /// What the session cannot do, in words, when there is anything it
  /// cannot do.
  #[must_use]
  pub fn limitation(&self) -> Option<Note> {
    match self {
      Self::Kept(_) => None,
      Self::Gone => Some(Note::new(Outcome::Warn, Self::GONE_LIMITATION)),
    }
  }

  /// What to do about it, derived.
  ///
  /// Empty when a tree was kept: there is nothing to advise. One remedy
  /// when it was not, and it is a [`Remedy::when`] rather than a
  /// [`Remedy::always`] because it does not apply to the session the
  /// operator is in.
  #[must_use]
  pub fn remedies(&self) -> Remedies {
    let mut out = Remedies::new();
    if self.is_degraded() {
      out.push(Remedy::when(
        Self::RETENTION,
        Self::RETENTION_EFFECT,
        Self::RETENTION_CONDITION,
      ));
    }
    out
  }
}
