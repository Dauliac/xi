//! The samples a key retains, and the median over them that a delta is
//! measured against.
//!
//! # The rule
//!
//! **A single previous run may itself have been the outlier.**
//!
//! One cold cache, one machine that was also compiling something else,
//! one run that swapped: any of them becomes "what this derivation
//! takes" if the basis is simply the last duration, and then the next
//! ordinary run is reported as a large improvement. The basis is
//! therefore a median over the retained samples, and
//! [`History::compared_at`] is the only thing that computes one.
//!
//! # Why a median and not a mean
//!
//! A mean is moved by an outlier in proportion to how far out it is,
//! which is the opposite of what is wanted: the worse the anomaly, the
//! more it corrupts the basis. Runs of 62s, 63s, 65s and 66s with one of
//! 600s have a mean of 171s, against which the next ordinary 64s run is
//! a 107s improvement that clears both floors and gets printed. The
//! median of the same five is 65s, and the next ordinary run is
//! correctly nothing at all. That pair of numbers is a test rather than
//! a remark, in `tests/bdd_median_basis.rs`.
//!
//! # Why the median is always a duration some run took
//!
//! For an even count there are two middle samples, and the usual
//! convention averages them. That mints a duration no run ever took and
//! files it as the thing this derivation takes, which is the defect
//! [`Concurrency::of_max_jobs`](crate::Concurrency::of_max_jobs) already
//! refuses one layer down when it declines to invent a job limit. The
//! lower of the two middles is taken instead, so every basis this module
//! hands out was measured. The cost is a bias of at most the gap between
//! the two middle samples, and whether a gap that size is news is
//! already the floors' decision rather than this module's.
//!
//! # Why five
//!
//! The scenario fixes the lower bound: four typical samples and one
//! outlier is five, so a window that retained four could not hold the
//! case the requirement is about. Odd, so the median is a sample and not
//! a choice between two.
//!
//! The upper bound is lag. A window of `n` only adopts a genuine step
//! change, a faster builder or a new compiler, once it is the majority,
//! so after `n / 2 + 1` runs. Until then every run after the change is
//! compared against the old regime and reported as notable, which is the
//! "cries wolf" failure arriving by a different road. At five that is
//! three runs; at twenty-one it is eleven. Five is the smallest window
//! the requirement admits, and the smallest window is the one that lags
//! least.
//!
//! The number is private, for the reason [`floor`](crate::floor) gives
//! about its own two: a caller gets the decision, not the constant it
//! was taken with. It is also what makes "a history never holds more
//! than the last N" a property of this type rather than of the callers
//! that remember to trim.
//!
//! # Why the concurrency gate runs before the median and not after
//!
//! The samples at a job limit this run was not given are dropped
//! *before* the median is taken. Taking the median first and gating
//! afterwards would mix durations measured under different contention
//! into one number and then compare against it, which is exactly the
//! delta [`compare`](crate::compare) exists to withhold, laundered
//! through an average. So a history of five whose last two ran at a
//! different limit yields a median over the other three.
//!
//! When *no* retained sample is comparable, the delta is suppressed and
//! the duration shown bare is the median over everything retained. The
//! most recent sample was the obvious alternative and is the worse one:
//! it reintroduces "one slow run becomes the usual" in the one place the
//! operator still reads a number, which is the defect this requirement
//! is named after.
//!
//! # What this module does not do
//!
//! It does not hold a [`HistoryKey`](crate::HistoryKey). A history is
//! per key by construction, but the map from one to the other is the
//! store's, and the store is the bead that reads a file. Carrying the
//! key here would put half of that map in a type that cannot complete
//! it.
//!
//! # What this cannot prevent
//!
//! [`Sample::compared_at`] is public, and a caller holding one loose
//! sample can still mint a basis from it. That is 7.2's gate and the
//! degenerate case of this one, since the median of a single sample is
//! that sample; what it is not is a way to step around the median while
//! *holding a history*, because a [`History`] hands out no samples and
//! has no public field. The residual gap closes only by making
//! [`Sample::compared_at`] crate-private, which would take the
//! concurrency rule's own public surface with it, and it is stated here
//! rather than left for a reader to find.
//!
//! The window is private but not unknowable: a caller can record until
//! [`History::retained`] stops rising and have the number. What the
//! privacy prevents is a *second declaration* of it, a reader or a
//! writer carrying its own five that drifts from this one, which is the
//! same thing [`floor`](crate::floor) keeps its two values private for.

use core::time::Duration;

use crate::{
  compare::Comparison,
  sample::{Concurrency, Sample},
};

/// How many samples a key retains.
///
/// Five: the smallest odd window that holds the requirement's four
/// typical samples and one outlier, and therefore the one that adopts a
/// genuine step change soonest.
const RETAINED: usize = 5;

/// What one key has been taking, as the last few runs measured it.
///
/// # Why there is no accessor for the samples
///
/// A caller that could take the samples back out could pick one and ask
/// it for a basis, which is a basis over one run rather than a median
/// over the retained ones. The retention and the median are the whole of
/// what this type is for, so the samples go in and a decision comes out.
///
/// # Why there is no [`PartialEq`]
///
/// A [`Sample`] carries a [`Concurrency`], which deliberately has
/// neither [`PartialEq`] nor [`Hash`] because two unrecorded limits are
/// not the same limit. A history that compared equal would compare its
/// samples, so it inherits the refusal rather than quietly deriving its
/// way around it.
#[derive(Debug, Clone, Default)]
pub struct History {
  /// The retained samples, oldest first, never more than `RETAINED`.
  samples: Vec<Sample>,
}

impl History {
  /// A key nothing has been recorded against yet.
  #[must_use]
  pub const fn empty() -> Self {
    Self {
      samples: Vec::new(),
    }
  }

  /// The history a series of samples leaves behind, oldest first.
  ///
  /// Only the last `RETAINED` survive, whatever the length of the
  /// series, which is what makes the window a property of this type
  /// rather than of the reader that fills it.
  ///
  /// **Oldest first** is a contract and not a preference, and it is the
  /// one thing here a type cannot carry: a sample has no timestamp,
  /// because nothing in the requirement asks what time a build ran. So a
  /// reader that restores a file newest first keeps the five oldest
  /// samples instead of the five most recent, and the median is over the
  /// wrong window rather than visibly wrong. Order decides nothing else:
  /// within one window the median is a property of the set, which
  /// `tests/bdd_median_basis.rs` pins.
  #[must_use]
  pub fn of(samples: impl IntoIterator<Item = Sample>) -> Self {
    let mut history = Self::empty();
    for sample in samples {
      history.record(sample);
    }
    history
  }

  /// Add what this run took, dropping whatever has fallen out of the
  /// window.
  pub fn record(&mut self, sample: Sample) {
    self.samples.push(sample);
    let excess = self.samples.len().saturating_sub(RETAINED);
    if excess > 0 {
      self.samples.drain(..excess);
    }
  }

  /// How many samples are retained.
  ///
  /// The count, and not the samples: see the type's own note on why
  /// they do not come back out.
  #[must_use]
  pub const fn retained(&self) -> usize {
    self.samples.len()
  }

  /// Whether nothing has been recorded against this key.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.samples.is_empty()
  }

  /// The retained samples, oldest first.
  ///
  /// Crate-private, and for the same reason
  /// [`Sample::taken`](crate::Sample::taken) is: the one reader is
  /// [`store`](crate::store), which has to write the window back out
  /// and cannot do that through a per-sample gate. Public, this would
  /// be the accessor the type's own documentation explains it does not
  /// have, and a caller could pick one sample, ask it for a basis and
  /// have the single previous duration the median exists to replace.
  ///
  /// It is also what keeps the window in one place: the writer emits
  /// what is retained rather than trimming to a `RETAINED` of its own.
  pub(crate) fn samples(&self) -> &[Sample] {
    &self.samples
  }

  /// What this history permits the run that just finished to say.
  ///
  /// [`None`] is an empty history: there is no previous duration at all,
  /// so there is nothing to show bare and nothing to compare against.
  /// That is a different answer from a suppression, which has a number
  /// and withholds the delta.
  ///
  /// Otherwise the concurrency rule selects the samples this run may be
  /// compared against, and the median over those is the basis. The
  /// branch is chosen by `Comparison::of` reading a concurrency off a
  /// *sample*, never one this function names, so a history with no
  /// comparable sample cannot be talked into a basis by the way the call
  /// is written.
  #[must_use]
  pub fn compared_at(&self, now: Concurrency) -> Option<Comparison> {
    let agreeing = self
      .samples
      .iter()
      .find(|sample| sample.concurrency().agrees_with(now));

    // The concurrency handed to the gate is read off a sample either
    // way: an agreeing one when there is one, and otherwise the oldest
    // retained, which cannot agree because none of them does. The `?`
    // is the empty history, where there is no sample to read it off.
    let witness = agreeing.or_else(|| self.samples.first())?;

    let series = if agreeing.is_some() {
      // Gated first, so the samples at another limit are gone before
      // the median rather than averaged into it.
      median(
        self
          .samples
          .iter()
          .filter(|sample| sample.concurrency().agrees_with(now))
          .map(|sample| sample.taken()),
      )
    } else {
      median(self.samples.iter().map(|sample| sample.taken()))
    };

    Some(Comparison::of(series?, witness.concurrency(), now))
  }
}

/// The median of a series, which is always one of its own values.
///
/// [`None`] for an empty series. For an even count this is the lower of
/// the two middle samples rather than their mean, so that no basis is a
/// duration that was never measured.
fn median(series: impl Iterator<Item = Duration>) -> Option<Duration> {
  let mut series: Vec<Duration> = series.collect();
  series.sort_unstable();
  let middle = series.len().checked_sub(1)? / 2;
  series.get(middle).copied()
}
