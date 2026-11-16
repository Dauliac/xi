//! What the history retains for one finished build: a duration, and the
//! concurrency the run that produced it was given.
//!
//! # Why the concurrency travels with the duration
//!
//! A derivation built at `max-jobs 16` contends for cores against
//! fifteen siblings and is legitimately slower than the same derivation
//! built alone. The duration on its own therefore does not say what it
//! appears to say, and a delta computed across two different job limits
//! measures the limit rather than the build.
//!
//! The alternative was to put the concurrency in the key, which is why
//! [`key`](crate::key) states that it is deliberately not there: a
//! history split into one bucket per job limit never accumulates enough
//! samples in any one bucket to have a median. Recording it alongside
//! keeps every sample in one series and costs only the runs whose limit
//! moved.
//!
//! That median is [`history`](crate::history)'s, and it applies this
//! rule before taking it rather than after: the samples at a limit this
//! run was not given are dropped first, so the one series does not
//! become one average over incomparable runs.
//!
//! # What this module cannot see
//!
//! `--cores` is a second axis of contention and is not modelled here.
//! The requirement names the job limit, the scenario names a job limit,
//! and widening the recorded value to a pair without a scenario to
//! size it would be an invention. A run whose `--cores` moved while its
//! `--max-jobs` held still is therefore comparable as far as this
//! module is concerned, and that is stated rather than discovered.

use core::time::Duration;

use crate::compare::Comparison;

/// How many derivations a run was allowed to build at once.
///
/// # Why there is no [`PartialEq`]
///
/// Because `==` would be wrong on exactly the case that matters.
/// [`Concurrency::Unknown`] is not a value, it is the absence of one,
/// and two runs that each failed to record their job limit were not
/// thereby given the same one. A derived `==` answers `true` there, and
/// the symptom would be a confident delta between two unrelated runs,
/// which is the single outcome the requirement exists to prevent.
///
/// [`Concurrency::agrees_with`] is the comparison, and it is the only
/// one. Leaving the trait off makes the wrong spelling a compile error
/// rather than a review note.
///
/// [`Hash`] is off for the same reason, found by the verify pass: two
/// values that hash alike are comparable by hashing them, and a derived
/// [`Hash`] answers alike for two unknowns exactly as a derived `==`
/// would. A back door that needs one more line is still a back door.
#[derive(Debug, Clone, Copy)]
pub enum Concurrency {
  /// The job limit the run was given.
  ///
  /// Zero is a real setting rather than an error: `--max-jobs 0` tells
  /// nix to build nothing locally and hand everything to its remote
  /// builders, so it is carried like any other number.
  Jobs(usize),
  /// The run did not record one.
  ///
  /// Not hypothetical. `xi`'s `--max-jobs` is an `Option<usize>` that
  /// is simply not passed through when it is absent, and nix then
  /// resolves its own limit from `nix.conf` or from `auto`. On that
  /// path the number exists and xi never learns it.
  Unknown,
}

impl Concurrency {
  /// The concurrency a `--max-jobs` value describes.
  ///
  /// An absent flag becomes [`Concurrency::Unknown`] and not a default.
  /// A default would be a number this process invented, filed as though
  /// it had been observed, and compared against the next run's invented
  /// number as though both had been measured.
  #[must_use]
  pub const fn of_max_jobs(max_jobs: Option<usize>) -> Self {
    match max_jobs {
      Some(jobs) => Self::Jobs(jobs),
      None => Self::Unknown,
    }
  }

  /// Whether both runs are known to have been given the same limit.
  ///
  /// False whenever either side is [`Concurrency::Unknown`], including
  /// when both are. The question is not "do these two describe the same
  /// state of knowledge" but "were these two builds given the same
  /// number of cores to contend for", and two unrecorded limits are no
  /// evidence at all.
  #[must_use]
  pub const fn agrees_with(self, other: Self) -> bool {
    match (self, other) {
      (Self::Jobs(mine), Self::Jobs(theirs)) => mine == theirs,
      _ => false,
    }
  }

  /// The limit, when there is one.
  #[must_use]
  pub const fn jobs(self) -> Option<usize> {
    match self {
      Self::Jobs(jobs) => Some(jobs),
      Self::Unknown => None,
    }
  }
}

/// One finished build, as the history retains it.
///
/// # Why the duration is not readable
///
/// There is no public accessor for it. A sample's duration leaves this
/// type through [`Sample::compared_at`], which is the function that
/// applies the concurrency rule, so the rule cannot be stepped around by
/// a caller who holds a sample and subtracts.
///
/// [`Sample::taken`] is the one other way out and is crate-private,
/// because [`History`](crate::History) has to sort the retained
/// durations to find their median and a median cannot be taken through a
/// per-sample gate. It is behind the same two gates by construction:
/// what it feeds is the thing that mints the basis, and that still reads
/// a concurrency off a sample rather than taking one from a caller.
///
/// This is not a claim that two durations cannot be subtracted, which
/// no type system prevents. It is the narrower and achievable one: a
/// *previous* run's duration cannot be pulled out of the history
/// without the gate having been applied to it first, and the gate is
/// what decides whether the number may be compared or only shown.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
  /// What the build took.
  taken:       Duration,
  /// What the run that produced it was given.
  concurrency: Concurrency,
}

impl Sample {
  /// A duration, with the concurrency of the run that produced it.
  ///
  /// Both are required. There is no constructor taking a bare duration,
  /// because a sample whose concurrency is unrecorded is still a sample
  /// whose concurrency is *stated*: it is
  /// [`Concurrency::Unknown`], and it compares against nothing.
  #[must_use]
  pub const fn recorded(taken: Duration, concurrency: Concurrency) -> Self {
    Self { taken, concurrency }
  }

  /// What the run that produced this sample was given.
  #[must_use]
  pub const fn concurrency(self) -> Concurrency {
    self.concurrency
  }

  /// What the build took.
  ///
  /// Crate-private, and the only reader is
  /// [`History::compared_at`](crate::History::compared_at): a median is
  /// a decision over a *series*, so the durations have to be sorted
  /// together and cannot each pass through
  /// [`Sample::compared_at`](Self::compared_at) on the way. Public, it
  /// would be the per-sample duration accessor this type exists not to
  /// have.
  pub(crate) const fn taken(self) -> Duration {
    self.taken
  }

  /// What this sample permits the current run to say.
  ///
  /// `now` is the concurrency *this* run was given. When the two agree
  /// the previous duration becomes a [`Basis`](crate::Basis) and a
  /// delta against it is admissible; when they do not, the previous
  /// duration is returned for display and nothing else.
  #[must_use]
  pub const fn compared_at(self, now: Concurrency) -> Comparison {
    Comparison::of(self.taken, self.concurrency, now)
  }
}
