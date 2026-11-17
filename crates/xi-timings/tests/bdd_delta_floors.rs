//! Task 7.3: a delta clears two floors, or it is not printed.
//!
//! The first three `#[test]` names are the scenario names of the
//! `xi-output-timings` requirement "A delta clears two floors or is not
//! printed", verbatim. The rest are named for what they forbid: a
//! conjunction that is really a disjunction, a floor that only looks at
//! one direction, and a second gate that can be reached without passing
//! the first.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use core::time::Duration;

use xi_timings::{Basis, Concurrency, Movement, Noise, Sample};

/// The only way to a [`Basis`]: a sample compared at the limit it was
/// recorded at.
///
/// Written out rather than hidden, because it is the point of the
/// ordering. The floors are the second gate, and a test that could mint
/// a basis would be testing them somewhere the code cannot be reached.
const fn usually(previous: Duration) -> Basis {
  Sample::recorded(previous, Concurrency::Jobs(16))
    .compared_at(Concurrency::Jobs(16))
    .basis()
    .expect("the same limit is comparable")
}

/// Scenario: A small relative change on a short build is noise.
#[test]
fn a_small_relative_change_on_a_short_build_is_noise() {
  // GIVEN a derivation whose duration moved by 20% of 200ms
  let basis = usually(Duration::from_millis(200));
  let measured = Duration::from_millis(240);

  // WHEN the delta is considered
  let movement = basis.against(measured);

  // THEN nothing is printed
  assert!(movement.is_noise());
  assert_eq!(movement.notable(), None);

  // AND the reason is the one the scenario gives: it clears the
  // relative floor and not the absolute one. Without this half the
  // test would also pass against a gate that refused everything.
  assert_eq!(movement.noise(), Some(Noise::BelowAbsolute));
}

/// Scenario: A small absolute change on a long build is noise.
#[test]
fn a_small_absolute_change_on_a_long_build_is_noise() {
  // GIVEN a derivation whose duration moved by 2s out of eight hours
  let basis = usually(Duration::from_hours(8));
  let measured = Duration::from_hours(8) + Duration::from_secs(2);

  // WHEN the delta is considered
  let movement = basis.against(measured);

  // THEN nothing is printed, because it clears the absolute floor but
  // not the relative one.
  assert!(movement.is_noise());
  assert_eq!(movement.notable(), None);
  assert_eq!(movement.noise(), Some(Noise::BelowRelative));
}

/// Scenario: A display that cries wolf is treated as a defect.
#[test]
fn a_display_that_cries_wolf_is_treated_as_a_defect() {
  // GIVEN repeated runs with ordinary variation
  let basis = usually(Duration::from_secs(64));
  let ordinary = [
    Duration::from_millis(62_800),
    Duration::from_millis(63_500),
    Duration::from_secs(64),
    Duration::from_millis(64_900),
    Duration::from_secs(66),
  ];

  // WHEN they are rendered
  // THEN no delta appears on any of them.
  for measured in ordinary {
    let movement = basis.against(measured);
    assert!(
      movement.is_noise(),
      "{measured:?} against 64s is ordinary variation, not news"
    );
    assert_eq!(movement.notable(), None, "{measured:?}");
  }
}

/// A run that really did change is still printed.
///
/// The negative half of all three scenarios above. Without it the
/// requirement is satisfied by a gate that returns noise for
/// everything, which is silence rather than a judgement.
#[test]
fn a_change_that_clears_both_floors_is_printed() {
  let basis = usually(Duration::from_secs(64));
  let measured = Duration::from_secs(128);

  let movement = basis.against(measured);

  let Movement::Notable(notable) = movement else {
    panic!("doubling an hour-scale build is news")
  };
  assert_eq!(movement.noise(), None);
  assert_eq!(notable.basis(), Duration::from_secs(64));
  assert_eq!(notable.measured(), Duration::from_secs(128));
  assert_eq!(notable.by(), Duration::from_secs(64));
}

/// Both floors are required, which is to say the gate is an `and`.
///
/// The three scenarios each pin one cell of this table. The fourth cell
/// is what makes it a table: an `or` would pass the two noise scenarios
/// only by accident of which floor each of them misses.
#[test]
fn a_change_clears_both_floors_or_it_is_not_printed() {
  // basis, measured, what the two floors say
  let cases = [
    // Neither: 1% of 10s is 100ms.
    (
      Duration::from_secs(10),
      Duration::from_millis(10_100),
      Some(Noise::BelowBoth),
    ),
    // Relative only: 20% of 200ms is 40ms.
    (
      Duration::from_millis(200),
      Duration::from_millis(240),
      Some(Noise::BelowAbsolute),
    ),
    // Absolute only: 2s out of eight hours.
    (
      Duration::from_hours(8),
      Duration::from_hours(8) + Duration::from_secs(2),
      Some(Noise::BelowRelative),
    ),
    // Both: 50% of 64s, and 32s of it.
    (Duration::from_secs(64), Duration::from_secs(96), None),
  ];

  for (previous, measured, expected) in cases {
    let movement = usually(previous).against(measured);
    assert_eq!(movement.noise(), expected, "{previous:?} -> {measured:?}");
    assert_eq!(
      movement.notable().is_some(),
      expected.is_none(),
      "{previous:?} -> {measured:?}"
    );
  }
}

/// A change exactly at a floor has cleared it.
///
/// A floor is a decision about equality at its own boundary, and
/// leaving that to a rounded ratio would make the boundary depend on
/// the magnitudes either side of it. The pair below and the pair at
/// each floor are one nanosecond apart.
#[test]
fn a_change_exactly_at_a_floor_has_cleared_it() {
  // 5% of 2s is 100ms, under the absolute floor, so that one binds.
  let short = usually(Duration::from_secs(2));
  assert_eq!(
    short.against(Duration::from_millis(2_250)).noise(),
    None,
    "a change of exactly the absolute floor clears it"
  );
  assert_eq!(
    short
      .against(Duration::from_millis(2_249) + Duration::from_nanos(999_999))
      .noise(),
    Some(Noise::BelowAbsolute),
    "one nanosecond under it does not"
  );

  // 5% of 100s is 5s, well over the absolute floor, so the relative one
  // binds instead.
  let long = usually(Duration::from_secs(100));
  assert_eq!(
    long.against(Duration::from_secs(105)).noise(),
    None,
    "a change of exactly five percent clears the relative floor"
  );
  assert_eq!(
    long
      .against(Duration::from_secs(104) + Duration::from_nanos(999_999_999))
      .noise(),
    Some(Noise::BelowRelative),
    "one nanosecond under it does not"
  );
}

/// The floors are blind to the direction they withhold.
///
/// A gate that only measured the slower side would print every
/// improvement unchecked, and "it got 40ms faster" on a 200ms build is
/// the same non-news as "it got 40ms slower".
#[test]
fn the_floors_are_blind_to_the_direction_they_withhold() {
  let short = usually(Duration::from_millis(200));
  assert_eq!(
    short.against(Duration::from_millis(240)).noise(),
    Some(Noise::BelowAbsolute),
  );
  assert_eq!(
    short.against(Duration::from_millis(160)).noise(),
    Some(Noise::BelowAbsolute),
  );

  let long = usually(Duration::from_secs(64));
  for measured in [Duration::from_secs(96), Duration::from_secs(32)] {
    let notable = long
      .against(measured)
      .notable()
      .expect("a third either way is news");
    assert_eq!(notable.by(), Duration::from_secs(32), "{measured:?}");
    assert_eq!(notable.basis(), Duration::from_secs(64), "{measured:?}");
    assert_eq!(notable.measured(), measured);
  }
}

/// A change of nothing is not news, whatever the basis.
///
/// Including against a zero basis, where the integer form of the
/// relative test would otherwise answer "cleared" for zero against
/// zero. That is the arithmetic of 0/0 rather than a judgement about a
/// build.
#[test]
fn a_change_of_nothing_is_not_news() {
  for previous in [
    Duration::ZERO,
    Duration::from_millis(200),
    Duration::from_secs(64),
    Duration::from_hours(8),
  ] {
    let movement = usually(previous).against(previous);
    assert_eq!(
      movement.noise(),
      Some(Noise::BelowBoth),
      "{previous:?} against itself"
    );
    assert_eq!(movement.notable(), None, "{previous:?}");
  }
}

/// The floors are the second gate and cannot be reached around the
/// first.
///
/// `against` lives on [`Basis`], and a `Basis` is what the concurrency
/// gate hands back only when the two runs were given the same limit. So
/// a change large enough to clear both floors is still never asked
/// about when the limits differed: there is nothing to ask.
#[test]
fn the_floors_are_reached_only_through_the_concurrency_gate() {
  let sample = Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));

  // The same change that is notable above.
  let comparable = sample.compared_at(Concurrency::Jobs(16));
  assert!(
    comparable
      .basis()
      .expect("the same limit is comparable")
      .against(Duration::from_secs(128))
      .notable()
      .is_some()
  );

  // A different limit yields no basis, so the floors are never
  // consulted and the doubling is not printed as a delta.
  let suppressed = sample.compared_at(Concurrency::Jobs(1));
  assert_eq!(suppressed.basis(), None);
  assert_eq!(suppressed.previous(), Duration::from_secs(64));
}

/// The two readings of one decision cannot disagree.
///
/// `is_noise`, `noise` and `notable` are three readings of one
/// judgement, and a caller that trusted one while another disagreed
/// would print a delta it had just been told to withhold.
#[test]
fn the_three_readings_of_one_decision_cannot_disagree() {
  let cases = [
    (Duration::from_millis(200), Duration::from_millis(240)),
    (Duration::from_millis(200), Duration::from_millis(400)),
    (Duration::from_secs(64), Duration::from_secs(64)),
    (Duration::from_secs(64), Duration::from_secs(128)),
    (Duration::from_secs(10), Duration::from_millis(10_100)),
    (
      Duration::from_hours(8),
      Duration::from_hours(8) + Duration::from_secs(2),
    ),
    (Duration::ZERO, Duration::from_secs(5)),
  ];

  for (previous, measured) in cases {
    let movement = usually(previous).against(measured);

    assert_eq!(
      movement.is_noise(),
      movement.notable().is_none(),
      "{previous:?} -> {measured:?}",
    );
    assert_eq!(
      movement.is_noise(),
      movement.noise().is_some(),
      "{previous:?} -> {measured:?}",
    );
    assert!(
      matches!(movement, Movement::Notable(_)) != movement.is_noise(),
      "{previous:?} -> {measured:?}",
    );
  }
}

/// A previously immeasurable build that now takes real time is news.
///
/// The counterpart to the zero case above: zero against zero is not
/// news, but five seconds against zero is, and the relative floor must
/// not be the thing that silences it.
#[test]
fn a_build_that_went_from_nothing_to_seconds_is_news() {
  let notable = usually(Duration::ZERO)
    .against(Duration::from_secs(5))
    .notable()
    .expect("nothing to five seconds is news");

  assert_eq!(notable.basis(), Duration::ZERO);
  assert_eq!(notable.measured(), Duration::from_secs(5));
  assert_eq!(notable.by(), Duration::from_secs(5));
}
