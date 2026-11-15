//! Task 3.2: the activity graph, built from `parent` ids, so a log line
//! can be attributed to its derivation and its phase.
//!
//! A `result` carries an id and a payload. Nothing else. On its own,
//! "line 412 of some build" is unusable; a live surface needs "line 412
//! of the `checkPhase` of `b08-check-phase-0.1.0.drv`". The `parent`
//! chain is the only thing on the wire that supplies it.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{ActivityKind, ActivityNode};

/// Scenario: a line of build log is attributed to its derivation.
///
/// `b08-check-phase` builds one derivation, runs its `checkPhase` and
/// fails there. Every one of the lines the builder wrote must come back
/// naming that derivation.
#[test]
fn a_build_log_line_is_attributed_to_its_derivation() {
  // GIVEN a capture with one build and a failing check phase
  let session = support::session("b08-check-phase");

  // WHEN the build is found
  let build = session
    .graph()
    .builds()
    .next()
    .expect("b08 builds one derivation");

  // THEN its log lines arrived against it, and attribution names the
  // derivation they belong to
  assert!(!build.log.is_empty(), "the builder wrote output");
  let attribution = session.graph().attribution(build.id());
  let derivation = attribution
    .derivation
    .expect("a build attributes to its own derivation");
  assert!(
    derivation.ends_with("-b08-check-phase-0.1.0.drv"),
    "unexpected derivation: {derivation}"
  );
  assert_eq!(attribution.build, Some(build.id()));
}

/// Scenario: a line is attributed to the phase the build was in.
///
/// The phase arrives as a separate `result` against the same id, so the
/// graph is also where "which phase" is answered.
#[test]
fn a_build_log_line_is_attributed_to_its_phase() {
  // GIVEN the same capture
  let session = support::session("b08-check-phase");

  // WHEN the build's attribution is read
  let build = session.graph().builds().next().expect("one build");
  let attribution = session.graph().attribution(build.id());

  // THEN the phase the build last reported is the failing one
  assert_eq!(
    attribution.phase,
    Some("checkPhase"),
    "b08 fails in its check phase"
  );
}

/// Scenario: a child's attribution climbs to its parent build.
///
/// The property that makes the graph worth having: an activity beneath a
/// build gets the build's answer, not its own.
#[test]
fn an_activity_beneath_a_build_inherits_the_builds_attribution() {
  // GIVEN a capture whose transfer hangs beneath a copy
  let session = support::session("s02-substitute-remote");

  // WHEN a parented activity is found
  let child = session
    .graph()
    .in_stream_order()
    .find(|node| node.start.parent.is_some())
    .expect("s02 parents its file transfer under its copy");
  let parent = child.start.parent.expect("it has a parent");

  // THEN the parent is the copy-path activity, and the ancestry runs
  // child then parent
  assert_eq!(child.kind(), ActivityKind::FileTransfer);
  assert_eq!(
    session.graph().get(parent).map(ActivityNode::kind),
    Some(ActivityKind::CopyPath)
  );
  assert_eq!(session.graph().ancestry(child.id()), vec![
    child.id(),
    parent
  ]);
}

/// Scenario: an activity with no parent is a root, not an orphan.
///
/// The wire writes `parent: 0` for a top-level activity. Zero is not an
/// activity, so the model holds `None` and the activity is a root.
#[test]
fn a_parentless_activity_is_a_root() {
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for node in session.graph().in_stream_order() {
      if node.start.parent.is_none() {
        assert!(
          session.graph().roots().contains(&node.id()),
          "{capture}: a parentless activity must be a root"
        );
      }
    }
    // AND a root is a root for one of exactly two reasons: it named no
    // parent, or it named one this stream never opened. Neither is
    // invented: the id it named is still on the node.
    for root in session.graph().roots() {
      let node = session.graph().get(*root).expect("a root is a node");
      let orphaned = node
        .start
        .parent
        .is_some_and(|parent| session.graph().get(parent).is_none());
      assert!(
        node.start.parent.is_none() || orphaned,
        "{capture}: {root} is a root but its parent did start"
      );
    }
  }
}

/// Scenario: a child that overtakes its parent is re-parented, not
/// stranded.
///
/// A start naming a parent the stream has not carried yet is recorded as
/// a root, which is right while the parent is unknown and wrong the
/// moment it arrives. Leaving the decision unrevisited records one edge
/// in neither direction: `roots()` reports an activity that has a
/// parent, and the parent reports no children - so a renderer walking
/// the tree downward draws a duplicated subtree at top level under a
/// childless parent. `attribution()` survives because it walks
/// `start.parent` upward, which is exactly why this hides.
#[test]
fn a_child_that_arrives_before_its_parent_is_attached_when_it_does() {
  // GIVEN a stream whose child start precedes its parent's
  let capture = concat!(
    r#"@nix {"action":"start","id":2,"level":0,"parent":1,"text":"","type":101}"#,
    "\n",
    r#"@nix {"action":"start","id":1,"level":0,"parent":0,"text":"","type":100}"#,
    "\n"
  );

  // WHEN it is folded
  let session = xi_nixlog::Session::read(capture);
  let (child, parent) =
    (xi_nixlog::ActivityId::new(2), xi_nixlog::ActivityId::new(1));

  // THEN only the genuinely parentless activity is a root
  assert_eq!(session.graph().roots(), &[parent]);
  // AND the edge exists downward as well as upward
  assert_eq!(
    session
      .graph()
      .get(parent)
      .expect("the parent started")
      .children
      .as_slice(),
    &[child]
  );
  assert_eq!(session.graph().ancestry(child), vec![child, parent]);
}

/// Scenario: ancestry terminates even if the stream describes a cycle.
///
/// A renderer that hung on malformed input would be worse than one that
/// showed nothing. The walk is bounded by the nodes it has seen.
#[test]
fn ancestry_terminates_on_every_capture() {
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for node in session.graph().in_stream_order() {
      let chain = session.graph().ancestry(node.id());
      assert!(
        chain.len() <= session.graph().len(),
        "{capture}: ancestry of {} is longer than the graph",
        node.id()
      );
      assert_eq!(chain.first().copied(), Some(node.id()));
    }
  }
}

/// Scenario: every activity that reports progress is one the stream
/// opened.
///
/// This is what lets [`xi_nixlog::ProgressLedger`] give a report its unit:
/// the unit comes from the activity's kind, and an id with no activity
/// would have no kind and therefore no unit.
#[test]
fn every_progress_reporting_id_is_a_known_activity() {
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for tracked in session.progress().in_stream_order() {
      assert!(
        session.graph().get(tracked.activity()).is_some(),
        "{capture}: progress arrived on {} which never started",
        tracked.activity()
      );
      // AND the unit it was given came from that activity's own kind,
      // never from a fallback
      let node = session
        .graph()
        .get(tracked.activity())
        .expect("checked just above");
      assert_eq!(
        tracked.kind(),
        Some(node.kind()),
        "{capture}: {} was given a unit from the wrong kind",
        tracked.activity()
      );
      assert_eq!(tracked.unit(), Some(node.kind().progress_unit()));
    }
  }
}
