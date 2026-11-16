//! Task 7.2: the concurrency is recorded alongside each sample, and the
//! delta is suppressed when it differs.
//!
//! The first `#[test]` name is the scenario name of the
//! `xi-output-timings` requirement "An invalid comparison is suppressed,
//! not shown", verbatim. The rest are named for what they forbid, and
//! each of them is a way the suppression was reachable around.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use core::time::Duration;

use xi_timings::{Comparison, Concurrency, Sample};

/// What the previous run took.
const PREVIOUS: Duration = Duration::from_secs(64);

/// Scenario: Core contention invalidates the comparison.
#[test]
fn core_contention_invalidates_the_comparison() {
  // GIVEN a sample recorded at one job limit and a current run at a
  // different one
  let recorded = Sample::recorded(PREVIOUS, Concurrency::Jobs(16));
  let now = Concurrency::Jobs(1);

  // WHEN the delta would be computed
  let comparison = recorded.compared_at(now);

  // THEN no delta is printed: there is nothing to compute one from,
  // because a confident wrong delta is worse than an absent one.
  assert!(comparison.is_suppressed());
  assert_eq!(comparison.basis(), None);

  // AND the previous duration is shown bare.
  assert_eq!(comparison.previous(), PREVIOUS);
  assert!(matches!(comparison, Comparison::Suppressed(_)));
}

/// The same job limit is the only thing that admits a delta.
///
/// The negative half of the scenario above. Without it the requirement
/// would be satisfied by a gate that suppressed everything, which is
/// silence rather than a comparison.
#[test]
fn a_matching_job_limit_admits_the_comparison() {
  let recorded = Sample::recorded(PREVIOUS, Concurrency::Jobs(16));

  let comparison = recorded.compared_at(Concurrency::Jobs(16));

  assert!(!comparison.is_suppressed());
  let basis = comparison.basis().expect("a matching limit is comparable");
  assert_eq!(basis.previous(), PREVIOUS);
  assert_eq!(comparison.previous(), PREVIOUS);
}

/// An unrecorded limit is not evidence that the limit held still.
///
/// The sharpest case, and the reason [`Concurrency`] has no
/// [`PartialEq`]: a derived `==` answers `true` for two unknowns, and
/// the symptom would be a confident delta between two runs about whose
/// concurrency nothing at all is known. `Option<usize>` has the same
/// defect, which is why the absence is a variant here rather than a
/// `None` the caller unwraps.
#[test]
fn an_unknown_limit_never_agrees_with_another_unknown_one() {
  assert!(!Concurrency::Unknown.agrees_with(Concurrency::Unknown));

  let unrecorded = Sample::recorded(PREVIOUS, Concurrency::Unknown);
  let comparison = unrecorded.compared_at(Concurrency::Unknown);

  assert!(comparison.is_suppressed());
  assert_eq!(comparison.basis(), None);
  assert_eq!(comparison.previous(), PREVIOUS);
}

/// An unknown on either side suppresses, whichever side it is.
#[test]
fn an_unknown_limit_on_either_side_suppresses() {
  let recorded = Sample::recorded(PREVIOUS, Concurrency::Jobs(16));
  assert!(recorded.compared_at(Concurrency::Unknown).is_suppressed());

  let unrecorded = Sample::recorded(PREVIOUS, Concurrency::Unknown);
  assert!(
    unrecorded
      .compared_at(Concurrency::Jobs(16))
      .is_suppressed()
  );
}

/// An absent `--max-jobs` becomes unknown, never a default.
///
/// `xi`'s `--max-jobs` is an `Option<usize>` and is simply not passed
/// through when it is absent, so nix resolves its own limit from
/// `nix.conf` or from `auto` and xi never learns the number. Filling
/// that in with a default would file an invented number as though it
/// had been observed, and the next run's invented number would then
/// agree with it.
#[test]
fn an_absent_flag_is_unknown_and_not_a_default() {
  assert!(matches!(
    Concurrency::of_max_jobs(None),
    Concurrency::Unknown
  ));
  assert_eq!(Concurrency::of_max_jobs(None).jobs(), None);

  assert!(matches!(
    Concurrency::of_max_jobs(Some(16)),
    Concurrency::Jobs(16)
  ));
  assert_eq!(Concurrency::of_max_jobs(Some(16)).jobs(), Some(16));

  // Two runs that both omitted the flag do not thereby agree.
  assert!(
    !Concurrency::of_max_jobs(None).agrees_with(Concurrency::of_max_jobs(None))
  );
}

/// Zero jobs is a setting, not an error.
///
/// `--max-jobs 0` tells nix to build nothing locally and hand
/// everything to its remote builders. Refusing it would turn a
/// deliberate configuration into an unknown, and an unknown suppresses
/// every comparison that machine could make.
#[test]
fn a_limit_of_zero_is_carried_like_any_other() {
  let none_locally = Sample::recorded(PREVIOUS, Concurrency::Jobs(0));

  assert!(
    !none_locally
      .compared_at(Concurrency::Jobs(0))
      .is_suppressed()
  );
  assert!(
    none_locally
      .compared_at(Concurrency::Jobs(1))
      .is_suppressed()
  );
  assert!(
    none_locally
      .compared_at(Concurrency::Unknown)
      .is_suppressed()
  );
}

/// The concurrency a sample was recorded at is readable, and is the one
/// it was given.
///
/// Carried verbatim: this crate does not interpret the number, for the
/// same reason it does not re-derive the builder from flags.
#[test]
fn a_sample_carries_the_concurrency_it_was_recorded_at() {
  for jobs in [0_usize, 1, 8, 16] {
    let sample = Sample::recorded(PREVIOUS, Concurrency::Jobs(jobs));
    assert_eq!(sample.concurrency().jobs(), Some(jobs));
  }

  let unrecorded = Sample::recorded(PREVIOUS, Concurrency::Unknown);
  assert_eq!(unrecorded.concurrency().jobs(), None);
}

/// The suppression does not depend on which duration is larger.
///
/// A gate that only suppressed the slower direction would still print
/// the good news, and "it got faster" across two different job limits
/// is the same wrong claim as "it got slower".
#[test]
fn the_suppression_is_blind_to_the_direction_it_withholds() {
  for previous in [
    Duration::from_millis(1),
    Duration::from_secs(64),
    Duration::from_hours(8),
  ] {
    let sample = Sample::recorded(previous, Concurrency::Jobs(16));
    let comparison = sample.compared_at(Concurrency::Jobs(2));

    assert!(comparison.is_suppressed(), "{previous:?}");
    assert_eq!(comparison.basis(), None, "{previous:?}");
    assert_eq!(comparison.previous(), previous, "{previous:?}");
  }
}

/// A comparison reports exactly one of the two outcomes.
///
/// `is_suppressed` and `basis` are two readings of one decision, and a
/// caller that trusted the first while the second disagreed would print
/// a delta it had just been told to withhold.
#[test]
fn the_two_readings_of_one_decision_cannot_disagree() {
  for (recorded, now) in [
    (Concurrency::Jobs(16), Concurrency::Jobs(16)),
    (Concurrency::Jobs(16), Concurrency::Jobs(1)),
    (Concurrency::Jobs(0), Concurrency::Jobs(0)),
    (Concurrency::Unknown, Concurrency::Unknown),
    (Concurrency::Unknown, Concurrency::Jobs(4)),
    (Concurrency::Jobs(4), Concurrency::Unknown),
  ] {
    let comparison = Sample::recorded(PREVIOUS, recorded).compared_at(now);

    assert_eq!(
      comparison.is_suppressed(),
      comparison.basis().is_none(),
      "{recorded:?} against {now:?}",
    );
    assert_eq!(
      comparison.is_suppressed(),
      !recorded.agrees_with(now),
      "{recorded:?} against {now:?}",
    );
  }
}
