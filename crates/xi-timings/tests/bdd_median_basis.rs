//! Task 7.4: the basis is a median over the retained samples.
//!
//! The first `#[test]` name is the scenario name of the
//! `xi-output-timings` requirement "The basis is a median over the last
//! N samples", verbatim. The rest are named for what they forbid: a
//! mean, a window that does not bound, a median taken before the
//! concurrency gate rather than after it, and a basis that is one of the
//! samples only by accident of which one arrived last.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use core::time::Duration;

use xi_timings::{Basis, Concurrency, History, Sample};

/// Seconds, which is the unit every duration in this file is written in.
const fn secs(secs: u64) -> Duration {
  Duration::from_secs(secs)
}

/// A sample from a run given sixteen jobs.
const fn at_sixteen(taken: u64) -> Sample {
  Sample::recorded(secs(taken), Concurrency::Jobs(16))
}

/// The basis a history yields to a run given sixteen jobs.
fn basis_of(history: &History) -> Basis {
  history
    .compared_at(Concurrency::Jobs(16))
    .expect("a history with samples has a previous duration")
    .basis()
    .expect("the same limit is comparable")
}

/// Scenario: One slow run does not become "the usual".
#[test]
fn one_slow_run_does_not_become_the_usual() {
  // GIVEN four typical samples and one outlier
  let history = History::of([
    at_sixteen(62),
    at_sixteen(63),
    at_sixteen(600),
    at_sixteen(65),
    at_sixteen(66),
  ]);

  // WHEN the expected duration is computed
  let basis = basis_of(&history);

  // THEN it is the median.
  assert_eq!(basis.previous(), secs(65));

  // AND the outlier does not move it materially: it sits inside the
  // range of the four typical samples, nowhere near the fifth.
  assert!(basis.previous() >= secs(62) && basis.previous() <= secs(66));

  // AND how far out the outlier is does not matter at all, which is the
  // property a mean does not have.
  let worse = History::of([
    at_sixteen(62),
    at_sixteen(63),
    at_sixteen(6_000),
    at_sixteen(65),
    at_sixteen(66),
  ]);
  assert_eq!(basis_of(&worse).previous(), basis.previous());
}

/// The mean the median replaces, stated as the number it would have
/// been.
///
/// This is the half of the scenario that a basis of "the last sample"
/// or "the mean" would fail, and it is written as the counterfactual
/// rather than as a remark: against the mean of the same five samples,
/// an ordinary following run clears both floors and is printed as a
/// large improvement.
#[test]
fn a_mean_would_have_called_the_next_ordinary_run_news() {
  let history = History::of([
    at_sixteen(62),
    at_sixteen(63),
    at_sixteen(600),
    at_sixteen(65),
    at_sixteen(66),
  ]);

  // An ordinary run after the outlier.
  let ordinary = secs(64);

  // Against the median, nothing is printed.
  assert!(basis_of(&history).against(ordinary).is_noise());

  // Against the mean of the same five, 171s, the same run is a 107s
  // improvement and clears both floors.
  let mean = secs((62 + 63 + 600 + 65 + 66) / 5);
  let mean_basis = Sample::recorded(mean, Concurrency::Jobs(16))
    .compared_at(Concurrency::Jobs(16))
    .basis()
    .expect("the same limit is comparable");
  assert_eq!(mean, secs(171));
  assert!(mean_basis.against(ordinary).notable().is_some());
}

/// Every basis is a duration some run really measured.
///
/// An even count has two middle samples and the usual convention
/// averages them, which mints a number no run ever took and files it as
/// what this derivation takes. The lower of the two is taken instead.
#[test]
fn the_basis_is_always_a_duration_some_run_measured() {
  let taken = [10, 20, 30, 40];
  let history = History::of(taken.map(at_sixteen));

  let basis = basis_of(&history);

  assert_eq!(basis.previous(), secs(20));
  assert!(
    taken.iter().any(|&one| secs(one) == basis.previous()),
    "the basis is one of the samples"
  );
  assert_ne!(
    basis.previous(),
    secs(25),
    "the mean of the two middles is not a duration anything took"
  );
}

/// The window bounds the history, and it is the recent end that
/// survives.
///
/// Three outcomes are distinguishable here on purpose. The median of the
/// last five of `1..=8` is 6s; of all eight it would be 4s; of the first
/// five it would be 3s.
#[test]
fn only_the_last_five_samples_are_retained() {
  let mut history = History::empty();
  assert!(history.is_empty());

  for taken in 1..=8 {
    history.record(at_sixteen(taken));
  }

  assert_eq!(history.retained(), 5);
  assert_eq!(basis_of(&history).previous(), secs(6));

  // The same series handed over at once, rather than one at a time.
  let at_once = History::of((1..=8).map(at_sixteen));
  assert_eq!(at_once.retained(), 5);
  assert_eq!(basis_of(&at_once).previous(), secs(6));
}

/// The concurrency gate runs before the median, not after it.
///
/// Taking the median first and gating afterwards would mix durations
/// measured under different contention into one number and then compare
/// against it, which is the delta `compare` exists to withhold, laundered
/// through an average. The two answers are different numbers here, which
/// is what makes the ordering testable.
#[test]
fn a_sample_at_another_limit_does_not_enter_the_median() {
  let history = History::of([
    at_sixteen(60),
    Sample::recorded(secs(10), Concurrency::Jobs(1)),
    at_sixteen(64),
    Sample::recorded(secs(10), Concurrency::Jobs(1)),
    at_sixteen(68),
  ]);

  // The median of the three comparable samples.
  assert_eq!(basis_of(&history).previous(), secs(64));

  // Not the median of all five, which is what gating afterwards would
  // have produced.
  assert_ne!(basis_of(&history).previous(), secs(60));
}

/// A history with nothing comparable in it still shows a number, and it
/// is a median too.
///
/// The requirement says a suppressed duration is still *shown*. Showing
/// the most recent sample instead would reintroduce "one slow run
/// becomes the usual" in the one place the operator still reads a
/// number.
#[test]
fn a_history_with_no_comparable_sample_shows_its_median_bare() {
  let alone = |taken| Sample::recorded(secs(taken), Concurrency::Jobs(1));
  let history =
    History::of([alone(10), alone(12), alone(600), alone(16), alone(18)]);

  let comparison = history
    .compared_at(Concurrency::Jobs(16))
    .expect("a history with samples has a previous duration");

  assert!(comparison.is_suppressed());
  assert_eq!(comparison.basis(), None);
  assert_eq!(comparison.previous(), secs(16));
}

/// An unrecorded limit does not become comparable by being in a history.
///
/// `Concurrency::Unknown` agrees with nothing, including another
/// unknown, and routing the same samples through a median must not be
/// the thing that forgets it.
#[test]
fn an_unrecorded_limit_is_still_not_comparable_through_a_history() {
  let unknown = |taken| Sample::recorded(secs(taken), Concurrency::Unknown);
  let history = History::of([unknown(60), unknown(64), unknown(68)]);

  for now in [Concurrency::Unknown, Concurrency::Jobs(16)] {
    let comparison = history
      .compared_at(now)
      .expect("a history with samples has a previous duration");
    assert!(comparison.is_suppressed(), "{now:?}");
    assert_eq!(comparison.basis(), None, "{now:?}");
    assert_eq!(comparison.previous(), secs(64), "{now:?}");
  }
}

/// An empty history is not a suppression.
///
/// A suppression has a number and withholds the delta; an empty history
/// has no number at all, which is what the live row's "no history means
/// no estimate" needs to be able to tell apart.
#[test]
fn an_empty_history_is_not_a_suppression() {
  for history in [History::empty(), History::of([]), History::default()] {
    assert!(history.is_empty());
    assert_eq!(history.retained(), 0);
    assert_eq!(history.compared_at(Concurrency::Jobs(16)), None);
    assert_eq!(history.compared_at(Concurrency::Unknown), None);
  }
}

/// A change that is real becomes the usual once it is the majority.
///
/// The negative half of every test above: a basis that ignored the
/// outlier by ignoring everything recent would pass all of them and
/// never follow a new machine or a new compiler. Three runs out of five
/// is where it turns, which is the lag the window's size was chosen
/// against.
#[test]
fn a_real_change_becomes_the_usual_once_it_is_the_majority() {
  let mut history = History::of([62, 63, 64, 65, 66].map(at_sixteen));
  assert_eq!(basis_of(&history).previous(), secs(64));

  history.record(at_sixteen(200));
  assert_eq!(
    basis_of(&history).previous(),
    secs(65),
    "one run is not news"
  );

  history.record(at_sixteen(200));
  assert_eq!(basis_of(&history).previous(), secs(66), "nor are two");

  history.record(at_sixteen(200));
  assert_eq!(
    basis_of(&history).previous(),
    secs(200),
    "three out of five is the new usual"
  );
}

/// The basis is neither the first sample nor the last.
///
/// Both are one-line implementations that would satisfy a test checking
/// only that *some* retained duration came back.
#[test]
fn the_basis_is_neither_the_first_sample_nor_the_last() {
  let history = History::of([100, 1, 2, 3, 4].map(at_sixteen));

  let basis = basis_of(&history);

  assert_eq!(basis.previous(), secs(3));
  assert_ne!(
    basis.previous(),
    secs(100),
    "not the oldest retained sample"
  );
  assert_ne!(basis.previous(), secs(4), "not the most recent one");
}

/// The order samples arrived in does not move the median.
///
/// Within one window the median is a property of the set, so a reader
/// that restores a history in a different order than it was written
/// cannot change what the basis is.
#[test]
fn the_order_samples_arrived_in_does_not_move_the_median() {
  let orders = [
    [62, 63, 600, 65, 66],
    [600, 62, 63, 65, 66],
    [62, 63, 65, 66, 600],
    [66, 65, 63, 62, 600],
  ];

  for order in orders {
    let history = History::of(order.map(at_sixteen));
    assert_eq!(basis_of(&history).previous(), secs(65), "{order:?}");
  }
}

/// A history of one sample is that sample, which is 7.2's gate.
///
/// The median of a single sample is itself, so the two entry points
/// answer the same thing where they overlap. A difference between them
/// would mean the crate had two opinions about what a previous duration
/// is.
#[test]
fn a_history_of_one_sample_agrees_with_the_sample_itself() {
  let history = History::of([at_sixteen(64)]);

  assert_eq!(basis_of(&history).previous(), secs(64));
  assert_eq!(
    basis_of(&history).previous(),
    at_sixteen(64)
      .compared_at(Concurrency::Jobs(16))
      .basis()
      .expect("the same limit is comparable")
      .previous()
  );

  // And the suppression agrees too.
  assert!(
    history
      .compared_at(Concurrency::Jobs(1))
      .expect("a history with samples has a previous duration")
      .is_suppressed()
  );
}
