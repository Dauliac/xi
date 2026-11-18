//! Motion, which collapses to nothing under four conditions and never
//! touches a severity.
//!
//! > "Every duration MUST collapse to `t.instant` below Tier 2, on
//! > `TERM=dumb`, under `NO_COLOR`, or when the reader prefers reduced
//! > motion. Nothing animates a severity."
//!
//! The severity half is the one worth arguing. An error that fades in is
//! a lie about when it happened: the reader's eye arrives during the
//! fade and reads a half-strength glyph as a half-strength problem. So
//! [`Motion::for_severity`] is a function that returns
//! [`Motion::INSTANT`] and takes no arguments, because there is no
//! condition under which the answer is different.
//!
//! The other half is "reduced motion loses no state". Collapsing a
//! transition is not the same as skipping it: every state change is
//! still rendered, there is simply nothing between the states.

use core::time::Duration;

use crate::capability::{Capabilities, Colour, Tier};

/// How long a transition takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Motion(Duration);

impl Motion {
  /// No transition at all. The collapsed value, and the only value a
  /// severity ever takes.
  pub const INSTANT: Self = Self(Duration::ZERO);
  /// A press acknowledging itself.
  pub const TAP: Self = Self(Duration::from_millis(90));
  /// One value replacing another in place.
  pub const SWAP: Self = Self(Duration::from_millis(180));
  /// Something arriving that was not there before.
  pub const REVEAL: Self = Self(Duration::from_millis(260));
  /// A region coming to rest after a burst of changes.
  pub const SETTLE: Self = Self(Duration::from_millis(420));
  /// One frame of a spinner.
  pub const SPIN_FRAME: Self = Self(Duration::from_millis(80));
  /// How often a live region repaints.
  pub const FRAME_INTERVAL: Self = Self(Duration::from_millis(100));
  /// How long a partial line is given before it is treated as stalled.
  pub const PARTIAL_GRACE: Self = Self(Duration::from_millis(250));
  /// How long silence runs before the reader is told about it.
  pub const STALL_HINT: Self = Self(Duration::from_secs(10));
  /// How often an append-only log emits a liveness line.
  pub const CI_TICK: Self = Self(Duration::from_secs(30));

  /// A motion of `duration`.
  #[must_use]
  pub const fn of(duration: Duration) -> Self {
    Self(duration)
  }

  /// The duration.
  #[must_use]
  pub const fn get(self) -> Duration {
    self.0
  }

  /// Whether anything moves.
  #[must_use]
  pub const fn is_instant(self) -> bool {
    self.0.is_zero()
  }

  /// What a severity is allowed to animate with, which is nothing.
  ///
  /// Takes no conditions, because the answer does not depend on any.
  #[must_use]
  pub const fn for_severity() -> Self {
    Self::INSTANT
  }

  /// This motion under the stated conditions.
  #[must_use]
  pub const fn under(self, conditions: Conditions) -> Self {
    if conditions.collapses() {
      Self::INSTANT
    } else {
      self
    }
  }
}

/// The four conditions that collapse motion.
///
/// A struct rather than four booleans at the call site, so the set is
/// closed: a fifth condition is a field here and an edit to
/// [`Conditions::collapses`], not a forgotten `&&` in one renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Conditions {
  /// What the terminal can be asked to do.
  pub tier:           Tier,
  /// `TERM=dumb`, or any other reason colour is off.
  ///
  /// The requirement names `TERM=dumb` and `NO_COLOR` separately, and
  /// both arrive here as one fact because the cascade has already
  /// decided it and recorded *which* it was in
  /// [`Colour::Suppressed`].
  pub colour_is_off:  bool,
  /// The reader asked for reduced motion.
  pub reduced_motion: bool,
}

impl Conditions {
  /// The conditions a detected capability set implies, plus the reader's
  /// own preference, which no cascade can detect.
  #[must_use]
  pub const fn of(capabilities: Capabilities, reduced_motion: bool) -> Self {
    Self {
      tier: capabilities.tier(),
      colour_is_off: !matches!(capabilities.colour(), Colour::Allowed),
      reduced_motion,
    }
  }

  /// Whether every duration collapses to [`Motion::INSTANT`].
  #[must_use]
  pub const fn collapses(self) -> bool {
    // Below Tier 2 there is no synchronised update, so an animation
    // would tear rather than move.
    (self.tier.number() < Tier::Synchronised.number())
      || self.colour_is_off
      || self.reduced_motion
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::capability::Environment;

  #[test]
  fn a_severity_never_fades() {
    assert!(Motion::for_severity().is_instant());
  }

  #[test]
  fn motion_collapses_below_tier_two() {
    let caps = Capabilities::detect(&Environment::piped());
    let conditions = Conditions::of(caps, false);
    assert!(conditions.collapses());
    assert_eq!(Motion::REVEAL.under(conditions), Motion::INSTANT);
  }

  #[test]
  fn motion_survives_on_a_capable_tty() {
    let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
    let conditions = Conditions::of(caps, false);
    assert!(!conditions.collapses());
    assert_eq!(Motion::REVEAL.under(conditions), Motion::REVEAL);
  }

  #[test]
  fn reduced_motion_is_honoured_without_losing_state() {
    let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
    let conditions = Conditions::of(caps, true);
    // Nothing animates...
    assert_eq!(Motion::SWAP.under(conditions), Motion::INSTANT);
    // ...and the frame interval is a repaint cadence rather than an
    // animation, so a live region still renders every state change.
    assert!(!Motion::FRAME_INTERVAL.is_instant());
  }
}
