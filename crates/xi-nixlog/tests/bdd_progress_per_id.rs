//! Task 3.4: progress is kept per activity id with its unit, and ids are
//! never merged.
//!
//! "Never merge ids: the compressed total exceeds the uncompressed one,
//! so a merge fabricates an overflow." These fixtures prove the
//! statement on the corpus, then prove the model has no way to express
//! the merge.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::float_cmp
)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::ActivityKind;
use xi_view::Unit;

/// Scenario: three denominators in three units.
///
/// The specification's own scenario, from `s02-substitute-remote`: one
/// substitution of one path, three progress streams, three ids, three
/// units, simultaneously.
#[test]
fn three_denominators_in_three_units() {
  // GIVEN the capture `s02-substitute-remote/internal.jsonl`
  let session = support::session("s02-substitute-remote");

  // WHEN progress results are grouped by activity id
  let tracked: Vec<_> = session.progress().in_stream_order().collect();
  assert_eq!(tracked.len(), 3, "three ids report progress");

  // THEN one id reports compressed wire bytes reaching 1 189 356
  let wire = tracked
    .iter()
    .find(|t| t.kind() == Some(ActivityKind::FileTransfer))
    .expect("the transfer reports");
  assert_eq!(wire.unit(), Some(Unit::CompressedBytes));
  assert_eq!(wire.peak().done(), 1_189_356);

  // AND another reports uncompressed store bytes reaching 1 189 320
  let store = tracked
    .iter()
    .find(|t| t.kind() == Some(ActivityKind::CopyPath))
    .expect("the copy reports");
  assert_eq!(store.unit(), Some(Unit::StoreBytes));
  assert_eq!(store.peak().done(), 1_189_320);

  // AND a third reports a path count reaching 1
  let paths = tracked
    .iter()
    .find(|t| t.kind() == Some(ActivityKind::CopyPaths))
    .expect("the aggregate reports");
  assert_eq!(paths.unit(), Some(Unit::Paths));
  assert_eq!(paths.peak().done(), 1);

  // AND the compressed number is the larger of the two byte counts,
  // which is the whole reason the next scenario exists
  assert!(wire.peak().done() > store.peak().done());
}

/// Scenario: merging ids fabricates an overflow.
///
/// Within each id, `done` never exceeds `expected`. Add the columns
/// across ids and it does, by the thirty-six bytes the compressor saved,
/// and a bar drawn from the sum runs past its own end.
#[test]
fn merging_ids_fabricates_an_overflow() {
  // GIVEN the same capture
  let session = support::session("s02-substitute-remote");

  // WHEN `done` and `expected` are compared WITHIN each activity id
  for tracked in session.progress().in_stream_order() {
    // THEN `done` never exceeds `expected` on any id
    assert!(
      !tracked.ever_overflowed(),
      "{} overflowed within one id: {:?}",
      tracked.activity(),
      tracked.peak()
    );
    let completion = tracked.completion().expect("each id got a total");
    assert!(completion.fraction() <= 1.0);
  }

  // AND when the same values are merged across ids, `done` appears to
  // exceed `expected`. The merge a renderer is tempted to make is the
  // one that reads both byte channels as "the bytes of this path": the
  // transfer counts them compressed on the wire and the copy counts them
  // uncompressed in the store, so the numerator comes from one id and
  // the denominator from the other.
  //
  // This sum is computed HERE, in a test, out of two per-id records.
  // The library has no method that would produce it, which is the point.
  let wire = session
    .progress()
    .of_unit(Unit::CompressedBytes)
    .next()
    .expect("the transfer");
  let store = session
    .progress()
    .of_unit(Unit::StoreBytes)
    .next()
    .expect("the copy");
  let merged_done = wire.peak().done();
  let merged_expected = store
    .completion()
    .expect("the copy got a total")
    .expected()
    .get();
  assert!(
    merged_done > merged_expected,
    "merging the two byte channels must overflow: {merged_done} vs \
     {merged_expected}"
  );
  assert_eq!(merged_done - merged_expected, 36, "the compressor's saving");

  // AND the per-id reading of the very same numbers is sound: each
  // numerator sits under its own denominator.
  assert_eq!(wire.peak().done(), 1_189_356);
  assert_eq!(
    wire
      .completion()
      .expect("the transfer got a total")
      .expected()
      .get(),
    1_189_356
  );
  assert_eq!(store.peak().done(), 1_189_320);
  assert_eq!(merged_expected, 1_189_320);
}

/// Scenario: no id in the whole corpus ever overflows on its own.
///
/// 1014 progress reports across 44 captures. The overflow is not in the
/// data.
#[test]
fn no_activity_in_the_corpus_overflows_within_its_own_id() {
  let mut reports = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for tracked in session.progress().in_stream_order() {
      reports += tracked.reports();
      assert!(
        !tracked.ever_overflowed(),
        "{capture}: {} overflowed: {:?}",
        tracked.activity(),
        tracked.peak()
      );
    }
  }
  assert_eq!(reports, 1014, "the corpus reports progress 1014 times");
}

/// Scenario: a proportion cannot be built without an id and a unit.
///
/// [`xi_nixlog::Completion`] is the only route to a fraction, it is
/// produced by a method on one id's record, and it carries that id and
/// that unit. There is no constructor taking two bare numbers.
#[test]
fn a_proportion_always_names_its_activity_and_its_unit() {
  let session = support::session("s02-substitute-remote");
  for tracked in session.progress().in_stream_order() {
    let completion = tracked.completion().expect("each id got a total");
    assert_eq!(completion.activity(), tracked.activity());
    assert_eq!(Some(completion.unit()), tracked.unit());
    assert_eq!(completion.done(), tracked.latest().done());
  }
}

/// Scenario: an activity with no total yet is indeterminate, not zero.
///
/// Returning `None` is how "we do not know how big this is" stays a
/// different thing from "it is nought per cent done", which is what a
/// zero denominator silently becomes.
#[test]
fn an_activity_with_no_total_has_no_proportion() {
  // GIVEN a stream that reports progress before any total arrives
  let capture = concat!(
    r#"@nix {"action":"start","id":4,"level":0,"parent":0,"text":"","type":104}"#,
    "\n",
    r#"@nix {"action":"result","fields":[0,0,1,0],"id":4,"type":105}"#,
    "\n"
  );

  // WHEN it is folded
  let session = xi_nixlog::Session::read(capture);
  let tracked = session
    .progress()
    .get(xi_nixlog::ActivityId::new(4))
    .expect("it reported");

  // THEN there is no proportion to draw, and the unit is still known
  assert_eq!(tracked.completion(), None);
  assert_eq!(tracked.unit(), Some(Unit::Derivations));
  assert_eq!(tracked.latest().running(), 1);
}

/// Scenario: a report that overtakes its `start` is not given a unit.
///
/// `Session::observe_line` is public and incremental, and `xi-deploy`
/// already reattaches to a run in flight, so a stream read from the
/// middle has results whose `start` is behind it. Resolving those to
/// `ActivityKind::Unknown` would be indistinguishable from a genuine
/// `actUnknown` activity, and `Unknown`'s unit is `Unit::Items` - so a
/// renderer would draw "3/10 items" for a 1.1 MiB download, with total
/// conviction and nothing in the value saying it was a guess.
#[test]
fn a_report_arriving_before_its_start_has_no_unit_to_draw() {
  // GIVEN a stream picked up mid-flight: a result on id 9, then the
  // start that says id 9 is a copy-path, then another result
  let result =
    r#"@nix {"action":"result","fields":[4,10,1,0],"id":9,"type":105}"#;
  let start = r#"@nix {"action":"start","id":9,"level":0,"parent":0,"text":"","type":100}"#;

  // WHEN only the first result has been folded
  let mut session = xi_nixlog::Session::new();
  session.observe_line(result);
  let early = session
    .progress()
    .get(xi_nixlog::ActivityId::new(9))
    .expect("it reported")
    .clone();

  // THEN the kind is absent rather than guessed, and with no unit there
  // is no proportion to draw either - even though a denominator arrived
  assert_eq!(early.kind(), None);
  assert_eq!(early.unit(), None);
  assert_eq!(early.completion(), None);
  assert_eq!(early.latest().expected(), 10);
  // AND the absence is not `actUnknown` wearing a different hat: a
  // genuine unknown-kind activity answers with a kind, and that kind's
  // unit really is `items`.
  assert_eq!(
    xi_nixlog::ActivityKind::from_start_type(0).progress_unit(),
    Unit::Items
  );

  // WHEN the start finally arrives
  session.observe_line(start);
  let repaired = session
    .progress()
    .get(xi_nixlog::ActivityId::new(9))
    .expect("it reported");

  // THEN the record is repaired at once, without waiting for a further
  // report that may never come
  assert_eq!(repaired.kind(), Some(xi_nixlog::ActivityKind::CopyPath));
  assert_eq!(repaired.unit(), Some(Unit::StoreBytes));
  assert_eq!(
    repaired.completion().map(xi_nixlog::Completion::unit),
    Some(Unit::StoreBytes)
  );
  // AND the graph agrees, which is the join the unit depends on
  assert_eq!(
    session
      .graph()
      .get(xi_nixlog::ActivityId::new(9))
      .map(xi_nixlog::ActivityNode::kind),
    Some(xi_nixlog::ActivityKind::CopyPath)
  );
}

/// Scenario: the ledger offers no way to total progress.
///
/// The structural half of "never merge ids", read off this crate's own
/// sources. A method named for a total would be the first step of the
/// defect, so there is none to call.
#[test]
fn the_ledger_offers_no_totalling_method() {
  let progress = std::fs::read_to_string(
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .join("src/progress.rs"),
  )
  .expect("the module is readable");

  for banned in [
    "fn total",
    "fn overall",
    "fn sum",
    "fn combined",
    "fn merge",
    "impl Add",
    "impl core::ops::Add",
    "impl Sum",
    "impl std::iter::Sum",
  ] {
    assert!(
      !progress.contains(banned),
      "`{banned}` appears in progress.rs; merging ids must have no spelling"
    );
  }
}
