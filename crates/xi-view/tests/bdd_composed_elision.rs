//! Two omissions on one listing, and the arithmetic that keeps them
//! honest.
//!
//! A [`Listing`](xi_view::Listing) holds one
//! [`Elision`](xi_view::Elision) and an `Elision` holds one count, so
//! until `folding_then_capped` a listing that dropped content twice had
//! to throw one of the two omissions away. Throwing away the *second* is
//! what a dependency graph would have done - fold the finished rows,
//! then cap the rest - and the reader would have been told about the
//! fold while the cap took rows out from under them unannounced.
//!
//! The rule these scenarios hold is the one every truncating constructor
//! in `semantics.rs` holds: the constructor computes the omission, so a
//! caller cannot drop content without the count becoming part of the
//! value. Composition is where that rule is easiest to lose, because
//! there are now two counts and one slot to put them in.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

use xi_view::{Elision, ElisionReason, Listing};

/// `n` items, the first `settled` of them marked as nothing to report.
///
/// A `bool` rather than a state enum: what the fold is sorting on here
/// is "would the predicate keep it", and anything richer would be a
/// model of a dependency graph rather than a fixture for a listing.
fn rows(n: usize, settled: usize) -> Vec<(usize, bool)> {
  (0..n).map(|index| (index, index < settled)).collect()
}

/// The reason a dependency graph folds with.
fn built() -> ElisionReason {
  ElisionReason::Collapsed {
    all_in_state: "built".to_owned(),
  }
}

/// Scenario: a listing that dropped content twice says so twice.
///
/// Thirty rows, eighteen of them settled, capped at five. The fold takes
/// the eighteen and the cap takes seven of the twelve left, and both
/// numbers reach the reader through the one elision the listing holds.
/// Written against the arrangement a wide build actually produces - far
/// more unsettled rows than the cap - because that is the arrangement
/// the single-elision shape could not describe.
#[test]
fn a_listing_that_dropped_content_twice_states_both_counts() {
  // GIVEN thirty rows, eighteen of which carry no news
  let items = rows(30, 18);

  // WHEN the settled ones are folded away and the rest capped at five
  let listing = Listing::folding_then_capped(items, built(), |row| !row.1, 5);

  // THEN five rows are shown, which is the cap and not the fold
  assert_eq!(listing.shown().len(), 5);

  // AND the omission counts every row that left, by either route
  let elision = listing.elided().expect("twenty-five rows were dropped");
  assert_eq!(elision.omitted(), 25);

  // AND it says which route took how many
  let described = elision.reason().describe();
  assert!(
    described.contains("18"),
    "the fold went unsaid: {described}"
  );
  assert!(described.contains('7'), "the cap went unsaid: {described}");
  assert!(
    described.contains("all built"),
    "the fold lost its reason: {described}"
  );
  assert!(
    described.contains("capped at 5"),
    "the cap lost its reason: {described}"
  );
}

/// Scenario: a composed listing still totals what it was handed.
///
/// The invariant the whole shape rests on. `total` is `shown + omitted`,
/// so a composition that summed its two counts wrong would make a block
/// claim a length its producer never produced - and a dependency graph
/// reads that number against its own summary. Checked across the three
/// arrangements that differ, rather than one, because the arms that lose
/// a count are the ones where a pass drops nothing.
#[test]
fn a_composed_listing_still_totals_what_it_was_handed() {
  for (n, settled, limit) in [
    (30_usize, 18_usize, 5_usize),
    (30, 0, 5),
    (30, 30, 5),
    (30, 18, 12),
    (30, 18, 99),
    (0, 0, 5),
    (1, 0, 0),
  ] {
    let listing = Listing::folding_then_capped(
      rows(n, settled),
      built(),
      |row| !row.1,
      limit,
    );
    assert_eq!(
      listing.total(),
      n,
      "{n} rows, {settled} settled, capped at {limit}: the listing lost count \
       of itself"
    );
    assert!(
      listing.shown().len() <= limit,
      "{n} rows, {settled} settled, capped at {limit}: the cap did not hold"
    );
  }
}

/// Scenario: a pass that dropped nothing does not invent half an
/// omission.
///
/// `Elision` is built on a `NonZeroUsize` precisely so that an elision of
/// nothing is unrepresentable, and a composition that wrapped an empty
/// half would be a count with no meaning sitting next to a real one. So
/// when only one pass drops anything, that pass's own reason stands
/// alone and the composite never appears.
#[test]
fn a_pass_that_dropped_nothing_leaves_the_other_reason_standing_alone() {
  // GIVEN nothing settled, so the fold has nothing to take
  let only_capped =
    Listing::folding_then_capped(rows(10, 0), built(), |row| !row.1, 4);
  assert_eq!(
    only_capped.elided().expect("six were capped").reason(),
    &ElisionReason::Capped { limit: 4 }
  );

  // GIVEN everything settled, so the cap has nothing left to take
  let only_folded =
    Listing::folding_then_capped(rows(10, 10), built(), |row| !row.1, 4);
  assert_eq!(
    only_folded.elided().expect("ten were folded").reason(),
    &built()
  );

  // GIVEN neither pass drops anything, there is no omission at all
  let neither =
    Listing::folding_then_capped(rows(3, 0), built(), |row| !row.1, 4);
  assert_eq!(neither.elided(), None);
  assert_eq!(neither.shown().len(), 3);
}

/// Scenario: the fold runs before the cap, and the order is visible.
///
/// Capping first would spend the whole budget on rows the fold was about
/// to remove, which is the failure mode that makes the composition worth
/// having at all: ten settled rows ahead of two running ones, capped at
/// two, must show the two running ones and not the first two settled.
#[test]
fn the_fold_runs_first_so_the_cap_is_spent_on_what_survived_it() {
  // GIVEN ten settled rows followed by two that are not
  let listing =
    Listing::folding_then_capped(rows(12, 10), built(), |row| !row.1, 2);

  // THEN the two shown are the unsettled ones, by index
  let shown: Vec<usize> = listing.shown().iter().map(|row| row.0).collect();
  assert_eq!(shown, [10, 11], "the cap was spent before the fold ran");

  // AND nothing was taken twice: ten folded, nothing capped
  let elision = listing.elided().expect("ten rows were folded");
  assert_eq!(elision.omitted(), 10);
  assert_eq!(elision.reason(), &built());
}

/// Scenario: a composed elision cannot misstate its own total.
///
/// `Elision::then` computes the outer count from its two halves rather
/// than taking it, for the same reason the truncating constructors
/// compute theirs: a total passed in is a total that can disagree with
/// the omissions it is made of, and a reader has no way to tell which
/// of the three numbers is the lie.
#[test]
fn a_composed_elision_computes_its_total_rather_than_taking_one() {
  let first = Elision::of(18, built()).expect("eighteen folded");
  let second =
    Elision::of(7, ElisionReason::Capped { limit: 5 }).expect("seven capped");
  let composed = Elision::then(first.clone(), second.clone());

  assert_eq!(composed.omitted(), 25);
  assert_eq!(composed.reason(), &ElisionReason::Twice {
    first:  Box::new(first),
    second: Box::new(second),
  });
}

/// Scenario: stream order survives both passes.
///
/// A dependency graph indents its rows by depth, so the one thing it
/// cannot survive is a reordering: a child drawn before its parent is
/// drawn under the wrong parent. Neither pass may sort, and the cap
/// keeps a prefix for the same reason.
#[test]
fn both_passes_preserve_the_order_they_were_given() {
  let listing =
    Listing::folding_then_capped(rows(40, 20), built(), |row| !row.1, 6);
  let shown: Vec<usize> = listing.shown().iter().map(|row| row.0).collect();

  assert_eq!(shown, [20, 21, 22, 23, 24, 25]);
  assert!(shown.windows(2).all(|pair| pair[0] < pair[1]), "{shown:?}");
}
