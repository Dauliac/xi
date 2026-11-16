//! The gate between a previous duration and a delta.
//!
//! # The rule
//!
//! A delta is admissible only when the previous run and the current one
//! were given the same concurrency. When they were not, the previous
//! duration is shown bare and no delta is printed, because a confident
//! wrong delta is worse than an absent one.
//!
//! # Why the two outcomes are different types
//!
//! Both carry a duration, so an enum of two `Duration`s would let a
//! caller take the suppressed one and compute exactly the delta this
//! module exists to withhold. [`Basis`] and [`Suppressed`] are
//! separate names for that reason: whatever computes a delta takes a
//! [`Basis`], and there is no way to obtain one from a [`Suppressed`].
//!
//! # What the split cannot prevent
//!
//! Two durations can always be subtracted, and [`Suppressed`] has to
//! hand its own out because the requirement says the previous duration
//! is *shown*. What the split buys is narrower than "the delta is
//! impossible" and is worth stating as the smaller thing it is: no
//! function that asks for a [`Basis`] can be reached with a withheld
//! duration, so the arithmetic has to be written out by hand, at a call
//! site, by someone who had to name a type to get the number. The
//! remaining gap closes only in the renderer, which is not this crate's
//! to close.
//!
//! The floors a delta must additionally clear live on the [`Basis`]
//! side of this gate, in [`floor`](crate::floor). Nothing here computes
//! a difference: this module decides whether the previous duration may
//! be compared at all, and that one decides whether the comparison is
//! worth printing.

use core::time::Duration;

use crate::sample::Concurrency;

/// A previous duration a delta may be computed against.
///
/// # Why this is not constructible
///
/// The field is private and the constructor is crate-private, so the
/// only way to hold a `Basis` is to have been handed one by
/// [`Sample::compared_at`](crate::Sample::compared_at) after it applied
/// the concurrency rule. A `pub` field here, or a public constructor
/// taking two concurrencies the caller names, would both let a caller
/// mint a basis out of a duration the gate had just withheld, which is
/// the whole of what this module prevents.
///
/// What it is *for* is [`Basis::against`](crate::Basis::against), which
/// applies the two floors and is the only thing that admits a delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Basis(Duration);

impl Basis {
  /// The previous duration.
  #[must_use]
  pub const fn previous(self) -> Duration {
    self.0
  }
}

/// A previous duration that may be shown and not compared.
///
/// It is still displayed: the requirement says the previous duration is
/// shown bare, not that it is withheld. What is withheld is the delta,
/// and the way it is withheld is that this type is not a [`Basis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Suppressed(Duration);

impl Suppressed {
  /// The previous duration, to be shown bare.
  #[must_use]
  pub const fn previous(self) -> Duration {
    self.0
  }
}

/// What the history permits the run that just finished to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Comparison {
  /// Both runs were given the same known concurrency.
  Comparable(Basis),
  /// The concurrencies differed, or at least one was unknown.
  Suppressed(Suppressed),
}

impl Comparison {
  /// Apply the concurrency rule to `previous`.
  ///
  /// `recorded` is the concurrency of the run that produced `previous`;
  /// `now` is the concurrency of the run asking. The decision is
  /// [`Concurrency::agrees_with`] and nothing else, which is why an
  /// unknown on either side suppresses: a limit nobody recorded is not
  /// evidence that the limit held still.
  ///
  /// # Why this is crate-private
  ///
  /// It is the only thing that mints a [`Basis`], and both of its
  /// concurrencies are parameters. Public, it would let a caller holding
  /// a suppressed duration pass the *same* concurrency twice and get
  /// back the delta basis the gate had just refused it.
  /// [`Sample::compared_at`](crate::Sample::compared_at) is the entry
  /// point, and it reads the recorded side off the sample rather than
  /// taking it from the caller.
  pub(crate) const fn of(
    previous: Duration,
    recorded: Concurrency,
    now: Concurrency,
  ) -> Self {
    if recorded.agrees_with(now) {
      Self::Comparable(Basis(previous))
    } else {
      Self::Suppressed(Suppressed(previous))
    }
  }

  /// The previous duration, which is shown either way.
  ///
  /// A [`Duration`] rather than an `xi_view::Timing`. The facade's
  /// `Measured` is documented as observed *on this run*, and this one
  /// was observed on a previous one; borrowing the spelling because it
  /// renders the way we want is how a vocabulary stops meaning what it
  /// says. Which of the three spellings this becomes is the renderer's
  /// decision, from a number this crate hands over plain.
  #[must_use]
  pub const fn previous(self) -> Duration {
    match self {
      Self::Comparable(basis) => basis.previous(),
      Self::Suppressed(bare) => bare.previous(),
    }
  }

  /// The basis a delta may be computed against, when there is one.
  ///
  /// [`None`] is the suppression. A caller that reaches for a delta
  /// gets nothing to compute it from rather than a number with a
  /// warning attached.
  #[must_use]
  pub const fn basis(self) -> Option<Basis> {
    match self {
      Self::Comparable(basis) => Some(basis),
      Self::Suppressed(_) => None,
    }
  }

  /// Whether the delta is withheld.
  #[must_use]
  pub const fn is_suppressed(self) -> bool {
    matches!(self, Self::Suppressed(_))
  }
}
