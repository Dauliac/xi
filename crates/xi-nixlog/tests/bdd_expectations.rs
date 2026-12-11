//! Task 3.5: an expectation attaches to the activity that **reported**
//! it, which is the aggregate, and not to the activity whose kind the
//! payload names.
//!
//! This is the subtle one. `resSetExpected` carries an activity kind in
//! `fields[0]`, which reads like "this total is for the copy-path
//! activity". It is not. It arrives on the id of the aggregate that is
//! summing those activities, and the aggregate's own kind is something
//! else entirely. A consumer that went looking for "the activity whose
//! kind this is" would hang the number off the wrong activity, and off
//! an arbitrary one of several as soon as the copy involves more than
//! one path.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::ActivityKind;
use xi_view::Unit;

/// Scenario: the expectation for copy-path arrives on the aggregate.
///
/// The specification's scenario, on both cache-layer captures.
#[test]
fn the_expectation_for_copy_path_arrives_on_the_aggregate() {
  for capture in ["s01-substitute-local", "s02-substitute-remote"] {
    // GIVEN either cache-layer capture
    let session = support::session(capture);

    // WHEN the expectation naming activity kind 100 is located
    let reported = session
      .expectations()
      .about(ActivityKind::CopyPath)
      .next()
      .unwrap_or_else(|| panic!("{capture} reports a copy-path total"));

    // THEN it arrives on an activity whose own kind is 103
    assert_eq!(reported.about, ActivityKind::CopyPath);
    assert_eq!(reported.about.start_type(), 100);
    assert_eq!(reported.reporter_kind, Some(ActivityKind::CopyPaths));
    assert_eq!(
      reported
        .reporter_kind
        .expect("the reporter started")
        .start_type(),
      103
    );
    assert!(reported.is_reported_by_an_aggregate());

    // AND the reporting activity really is the one the graph holds at
    // that id, so the attribution is not an assumption
    let node = session
      .graph()
      .get(reported.reporter)
      .expect("the reporter started");
    assert_eq!(node.kind(), ActivityKind::CopyPaths);
  }
}

/// Scenario: the copy-path expectation is a byte count.
///
/// 288 for a 288-byte payload and 1 189 320 for a 1.1 MiB one. Read as a
/// path count the second would claim a million paths were being copied.
/// The unit comes from the kind the total is **about**, which is why
/// [`xi_nixlog::ReportedExpectation::unit`] exists at all.
#[test]
fn the_copy_path_expectation_is_a_byte_count() {
  // GIVEN the small and the large cache capture
  for (capture, expected) in [
    ("s01-substitute-local", 288_u64),
    ("s02-substitute-remote", 1_189_320),
  ] {
    // WHEN the expectation for kind 100 is read
    let reported = support::session(capture)
      .expectations()
      .about(ActivityKind::CopyPath)
      .next()
      .copied()
      .unwrap_or_else(|| panic!("{capture} reports a copy-path total"));

    // THEN it is that number, interpreted as bytes
    assert_eq!(reported.expected, expected, "{capture}");
    assert_eq!(reported.unit(), Unit::StoreBytes, "{capture}");
    assert_ne!(reported.unit(), Unit::Paths, "{capture}");
  }
}

/// Scenario: the reporter's own progress is in a different unit from the
/// total it reports.
///
/// The clearest statement of why the two must not be conflated. The
/// copy-paths aggregate reports a total of 1 189 320 **store bytes** and
/// its own progress of 1 **path**, on one id, at the same time.
#[test]
fn a_reporters_own_unit_differs_from_the_unit_it_reports() {
  // GIVEN the large cache capture
  let session = support::session("s02-substitute-remote");

  // WHEN the aggregate's total and its own progress are read
  let reported = session
    .expectations()
    .about(ActivityKind::CopyPath)
    .next()
    .expect("a copy-path total");
  let own = session
    .progress()
    .get(reported.reporter)
    .expect("the aggregate reports its own progress");

  // THEN one id carries two units, and they are not the same unit
  assert_eq!(reported.unit(), Unit::StoreBytes);
  assert_eq!(reported.expected, 1_189_320);
  assert_eq!(own.unit(), Some(Unit::Paths));
  assert_eq!(own.peak().done(), 1);
  assert_ne!(Some(reported.unit()), own.unit());
}

/// Scenario: across the corpus, a total is never reported by an activity
/// of the kind it names.
///
/// 120 `set-expected` results in 44 captures. Not one of them is
/// self-describing, which is what makes "attach it to the activity of
/// that kind" wrong every single time rather than merely sometimes.
#[test]
fn no_total_in_the_corpus_is_reported_by_an_activity_of_its_own_kind() {
  let mut totals = 0_usize;
  let mut self_described = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for reported in session.expectations().in_stream_order() {
      totals += 1;
      if reported.reporter_kind == Some(reported.about) {
        self_described += 1;
      }
      // AND the reporter is always an activity the stream opened
      assert!(
        session.graph().get(reported.reporter).is_some(),
        "{capture}: a total arrived on an activity that never started"
      );
    }
  }
  assert!(totals > 0, "the corpus reports totals");
  assert_eq!(
    self_described, 0,
    "a total is never reported by an activity of its own kind"
  );
}

/// Scenario: the ledger will not hand out a bare number.
///
/// The structural half. [`xi_nixlog::ExpectationLedger::about`] returns
/// [`xi_nixlog::ReportedExpectation`] values, each still naming its
/// reporter, so "whose total is this" cannot go unanswered. There is no
/// accessor that resolves a kind to an activity.
#[test]
fn the_ledger_never_resolves_a_kind_to_an_activity() {
  let progress = std::fs::read_to_string(
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .join("src/progress.rs"),
  )
  .expect("the module is readable");

  for banned in [
    "fn activity_of_kind",
    "fn for_kind",
    "fn expected_for",
    "-> Option<u64>",
  ] {
    assert!(
      !progress.contains(banned),
      "`{banned}` appears in progress.rs; a total must keep its reporter"
    );
  }

  // AND every reporter named is an id, never a kind
  let session = support::session("s02-substitute-remote");
  for reported in session.expectations().in_stream_order() {
    assert!(reported.reporter.get() > 0);
  }
}
