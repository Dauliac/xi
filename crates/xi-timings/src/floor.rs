//! The two floors a change clears, or is not printed.
//!
//! # The rule
//!
//! A change must be large **in proportion** and large **in itself**.
//! Either floor alone admits a whole class of change that is not news:
//! a proportion alone flags 40ms on a 200ms build, an absolute alone
//! flags 2s on an eight-hour one. The two are therefore a conjunction,
//! and there is no public way to ask for one of them.
//!
//! # Why the values are what they are
//!
//! The requirement's three scenarios are the whole of what bounds them.
//! The first two fix an interval for each floor:
//!
//! | the scenario          | the change | what it must do                                |
//! | --------------------- | ---------- | ---------------------------------------------- |
//! | 20% of 200ms          | 40ms       | clear the relative floor, miss the absolute one |
//! | 2s out of eight hours | 2s         | clear the absolute floor, miss the relative one |
//!
//! So the absolute floor lies above 40ms and at or below 2s, and the
//! relative floor lies above 0.007%, which is what 2s is of eight
//! hours, and at or below 20%.
//!
//! The third scenario picks the relative floor out of its interval.
//! Ordinary run-to-run variation on a build machine is a few percent,
//! and a display that flags ordinary variation is read as decoration
//! within a week, so the floor goes above that rather than as close to
//! the first scenario as it is allowed to: **5%**.
//!
//! The absolute floor is **250ms**, and the argument is the interaction
//! between the two rather than either alone. A change clears both only
//! when it is at least `max(absolute, 5% of the basis)`, so the
//! absolute floor is the only one that says anything at all about a
//! build shorter than twenty times it. At `1s` that is every build
//! under twenty seconds, which is most derivations in a run, and the
//! relative rule would be dead for all of them. At `250ms` it is builds
//! under five seconds. The value also sits near the middle of its own
//! interval on a log scale, about six times the change the first
//! scenario silences and about an eighth of the one the second scenario
//! admits, so neither bound is near enough to be load-bearing.
//!
//! # Why the values are not public
//!
//! `xi-output-components` says a threshold is read from the component
//! that owns it and not restated per surface, because a threshold
//! rounded differently at six call sites is six behaviours. A caller
//! gets the decision, not the numbers it was taken with. Publishing
//! them later is additive; taking them back would not be.
//!
//! # What the floors cannot prevent
//!
//! Both durations are already in the caller's hands when it asks: it
//! measured one, and the other is the previous duration that is shown
//! beside it. So this is not a claim that a sub-floor difference cannot
//! be computed. It is the same narrower claim [`compare`](crate::compare)
//! makes one layer down: no function that asks for a [`Notable`] can be
//! reached with a change the floors refused, so the arithmetic has to be
//! written out by hand, at a call site, by someone who had to name a
//! type to get the number.
//!
//! The gap is concrete and worth naming rather than implying. The token
//! layer's `Delta::of` takes two bare durations, and
//! [`Comparison::previous`](crate::Comparison::previous) hands one out
//! in *both* of its branches, because the requirement says a suppressed
//! duration is still shown. A composition root can therefore draw a
//! delta that both gates refused, and no type in this crate stops it.
//! Closing it means making the renderer's only path to a delta take a
//! [`Notable`], which is the renderer's bead and not this one; the two
//! crates cannot be wired the other way round, because the token layer
//! is the UI definition and a consumer is below it.
//!
//! # Why the token layer's own refusal is not a second threshold
//!
//! `Delta::of` returns nothing when the two durations are equal, on the
//! grounds that a delta of nothing is not news. That is a molecule
//! declining to draw `+0s`, not a floor: it refuses a strict subset of
//! what these floors refuse, so the two cannot disagree. A floor added
//! *there* would be the thing that makes them disagree, and would be
//! the "threshold restated per surface" that `xi-output-components`
//! forbids. The policy lives here, and only here.

use core::time::Duration;

use crate::compare::Basis;

/// The relative floor, as a percentage of the basis.
///
/// The basis is the denominator, not the measurement: the question is
/// how far this run strayed from the usual, and dividing by this run's
/// own duration would make the same pair of numbers two different
/// proportions depending on which way it moved.
const RELATIVE_FLOOR_PERCENT: u128 = 5;

/// The absolute floor.
const ABSOLUTE_FLOOR: Duration = Duration::from_millis(250);

/// What a measured duration is permitted to say against a basis.
///
/// The requirement's own word: a derivation whose duration *moved*. A
/// `Delta` is what the token layer draws once this says there is one,
/// and spelling it that way here would be two vocabularies for one
/// fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Movement {
  /// Large enough in proportion and in itself. A delta may be printed.
  Notable(Notable),
  /// Below at least one floor. Nothing is printed.
  Noise(Noise),
}

impl Movement {
  /// The change a delta may be drawn from, when there is one.
  ///
  /// [`None`] is the refusal. A caller that reaches for a delta gets
  /// nothing to draw one from rather than a number with a caveat
  /// attached, which is the same shape as
  /// [`Comparison::basis`](crate::Comparison::basis).
  #[must_use]
  pub const fn notable(self) -> Option<Notable> {
    match self {
      Self::Notable(notable) => Some(notable),
      Self::Noise(_) => None,
    }
  }

  /// Why nothing is printed, when nothing is.
  #[must_use]
  pub const fn noise(self) -> Option<Noise> {
    match self {
      Self::Noise(noise) => Some(noise),
      Self::Notable(_) => None,
    }
  }

  /// Whether the delta is withheld.
  #[must_use]
  pub const fn is_noise(self) -> bool {
    matches!(self, Self::Noise(_))
  }
}

/// A change that cleared both floors.
///
/// # Why this is not constructible
///
/// The fields are private and the constructor is crate-private, so the
/// only way to hold one is to have been handed it by [`Basis::against`]
/// after it applied both floors. A public constructor, or public
/// fields, would let a caller mint the admission the floors had just
/// refused it, which is the whole of what this module prevents.
///
/// # What it deliberately does not carry
///
/// A direction. Slower and faster resolve two different intentions in
/// the token layer, which owns that distinction and derives it from
/// exactly these two durations. Naming it again here would be a second
/// vocabulary for one fact, which is what `Elision`, `Origin`,
/// `Outcome`, `Ink`, `Part` and `SyncMode` each cost once already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Notable {
  /// What the derivation usually takes.
  basis:    Duration,
  /// What it took this time.
  measured: Duration,
}

impl Notable {
  /// What the derivation usually takes.
  #[must_use]
  pub const fn basis(self) -> Duration {
    self.basis
  }

  /// What it took this time.
  #[must_use]
  pub const fn measured(self) -> Duration {
    self.measured
  }

  /// How far the two are apart, without saying which way.
  ///
  /// The direction is the token layer's to name, from the two durations
  /// above. This is the magnitude alone, for a caller that wants it
  /// without subtracting by hand.
  #[must_use]
  pub const fn by(self) -> Duration {
    // One of the two saturates to zero, so the other is the distance.
    let slower = self.measured.saturating_sub(self.basis);
    if slower.is_zero() {
      self.basis.saturating_sub(self.measured)
    } else {
      slower
    }
  }
}

/// Why a change is not printed.
///
/// Three cases rather than one, because which floor held a change back
/// is the content of the requirement's two scenarios: each of them
/// clears one floor and misses the other, and a single `Noise` would
/// make the two tests indistinguishable from a gate that refused
/// everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Noise {
  /// Large enough in proportion, too small in itself.
  BelowAbsolute,
  /// Large enough in itself, too small in proportion.
  BelowRelative,
  /// Below both floors.
  BelowBoth,
}

impl Basis {
  /// What `measured` is permitted to say against this basis.
  ///
  /// Both floors are applied, and there is no entry point that applies
  /// one. This sits on [`Basis`] rather than on a duration pair so that
  /// the floors can only be reached through the concurrency gate: a
  /// basis is what [`Sample::compared_at`](crate::Sample::compared_at)
  /// hands back when the two runs were given the same limit, so a
  /// change this function admits has cleared both gates in order.
  ///
  /// # A change of nothing
  ///
  /// It is [`Noise::BelowBoth`], including when the basis is itself
  /// zero. The integer form of the relative test answers "cleared" for
  /// zero against zero, which is the arithmetic of 0/0 rather than a
  /// judgement about a build, and a delta of nothing is not news in
  /// either direction.
  #[must_use]
  pub const fn against(self, measured: Duration) -> Movement {
    let basis = self.previous();
    let by = distance_nanos(basis, measured);

    if by == 0 {
      return Movement::Noise(Noise::BelowBoth);
    }

    let absolute = by >= ABSOLUTE_FLOOR.as_nanos();
    let relative = by * 100 >= basis.as_nanos() * RELATIVE_FLOOR_PERCENT;

    match (absolute, relative) {
      (true, true) => Movement::Notable(Notable { basis, measured }),
      (false, true) => Movement::Noise(Noise::BelowAbsolute),
      (true, false) => Movement::Noise(Noise::BelowRelative),
      (false, false) => Movement::Noise(Noise::BelowBoth),
    }
  }
}

/// How far two durations are apart, in nanoseconds.
///
/// Integer arithmetic rather than a ratio of floats, because a floor is
/// a decision about equality at its own boundary and a rounded
/// comparison makes that boundary depend on the magnitudes either side
/// of it. A [`Duration`] holds at most about 1.8e28 nanoseconds, so
/// neither product in [`Basis::against`] comes near overflowing a
/// `u128`.
const fn distance_nanos(basis: Duration, measured: Duration) -> u128 {
  basis.as_nanos().abs_diff(measured.as_nanos())
}
