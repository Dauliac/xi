//! The session, projected onto the dependency graph a person watches.
//!
//! `Session::graph` had no reader at all before this: `xi-core`'s pump
//! says "it is in the session; a surface that draws it is `xi-live`'s and
//! is not wired yet". So every scenario here runs over a real `nix
//! --log-format internal-json` capture from `tests/corpus`, because the
//! only way to know a projection of nix's vocabulary is right is to point
//! it at nix's own bytes.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{PREFIX, Session, graph_view};
use xi_view::{Outcome, RowState};

/// One `@nix` line, written with apostrophes where nix writes quotes.
///
/// A nix event is a hundred and twenty columns of escaped quotes, and
/// rustfmt will wrap one in the middle of `{{\"` and leave behind a
/// literal that no longer parses - which it did, once, to the first
/// version of these scenarios. Apostrophes have no meaning inside a Rust
/// string, so the formatter may wrap wherever it likes and the bytes
/// handed to the decoder are the same either way.
///
/// Only the `@nix ` prefix and the braces are added. What goes in is
/// otherwise exactly what nix puts on the wire.
fn event(body: &str) -> String {
  format!("{PREFIX}{{{}}}\n", body.replace('\'', "\""))
}

/// The `start` nix writes for one derivation being built.
///
/// `type` 105 is `actBuild` and `fields[0]` is the derivation, which is
/// the only place the store path appears: the `text` nix also sends is a
/// sentence and is not what the projection reads.
fn build_start(drv: &str) -> String {
  event(&format!(
    "'action':'start','id':7,'level':3,'parent':0,'text':'building','type':\
     105,'fields':['{drv}','',1,1]"
  ))
}

/// The `stop` that says the build ended.
///
/// Ended, not succeeded. Nix sends the same `stop` either way, which is
/// why the projection reads the diagnostics to find out which it was.
fn build_stop() -> String {
  event("'action':'stop','id':7")
}

/// Scenario: a realisation with nothing to build draws no rows.
///
/// `c01-success` is the capture named for succeeding, and it opens no
/// `actBuild` at all: its output was already in the store, so nix
/// evaluated, opened the three aggregates and stopped. The graph is
/// therefore empty, and that is the right answer rather than a gap - an
/// operator watching a build that had nothing to do should see nothing to
/// do.
///
/// This scenario was written the other way round first, asserting one
/// settled row, on the assumption that the capture called `c01-success`
/// contained a successful build. It does not, and no capture in the
/// corpus does: the eleven that open an `actBuild` are the `b*` failure
/// fixtures. That is a fact about the corpus, which is why the settled-ok
/// arm is exercised below against a minimal wire fixture instead.
#[test]
fn a_realisation_with_nothing_to_build_draws_no_rows() {
  // GIVEN the capture of a realisation whose output was already present
  let session = support::session("c01-success");

  // WHEN the session is projected
  let graph = graph_view::of(&session);

  // THEN there is nothing to show, and nothing was invented to fill it
  assert!(graph.nodes.shown().is_empty(), "{:#?}", graph.nodes.shown());
  assert!(graph.summary.tallies().is_empty(), "a zero cell was drawn");
  assert!(!graph.has_failure());

  // AND that is because nix opened no build, not because the projection
  // dropped one
  assert_eq!(session.graph().builds().count(), 0);
  assert!(session.graph().aggregates().count() > 0);
}

/// Scenario: a build that stopped with nothing blaming it is built.
///
/// The success arm, which no capture in the corpus reaches: every `b*`
/// fixture builds and then fails. So this is the two events nix emits for
/// a build that worked, in nix's own wire format, fed through the same
/// `Session::read` every other scenario here uses. Hand-written input and
/// not a hand-written session: what is under test is the projection, and
/// giving it a fabricated `Session` would skip the decode the projection
/// depends on.
#[test]
fn a_build_that_stopped_unblamed_is_settled_ok() {
  // GIVEN the two lines nix writes for a build that worked
  let drv = concat!(
    "/nix",
    "/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-hello-1.0.drv"
  );
  let wire = build_start(drv) + &build_stop();
  let session = Session::read(&wire);

  // WHEN it is projected
  let graph = graph_view::of(&session);

  // THEN the row is settled as a success, named for the derivation
  assert_eq!(graph.nodes.shown().len(), 1, "{:#?}", graph.nodes.shown());
  assert_eq!(graph.nodes.shown()[0].name, "hello-1.0");
  assert_eq!(graph.nodes.shown()[0].state, RowState::Settled(Outcome::Ok));
  assert!(!graph.has_failure());

  // AND the tally under it says so, with no cell for what did not happen
  let labels: Vec<&str> = graph
    .summary
    .tallies()
    .iter()
    .map(|tally| tally.label.as_str())
    .collect();
  assert_eq!(labels, ["built"]);
}

/// Scenario: a build still running is running, not finished.
///
/// The distinction the whole live surface exists to draw. One `start` and
/// no `stop` is what an operator is looking at for most of a build, and a
/// projection that reported it as settled would make every frame of a
/// running build read as a finished one.
#[test]
fn a_build_with_no_stop_is_still_running() {
  let drv = concat!(
    "/nix",
    "/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-hello-1.0.drv"
  );
  let wire = build_start(drv);
  let graph = graph_view::of(&Session::read(&wire));

  assert_eq!(graph.nodes.shown()[0].state, RowState::Running);
  let labels: Vec<&str> = graph
    .summary
    .tallies()
    .iter()
    .map(|tally| tally.label.as_str())
    .collect();
  assert_eq!(labels, ["running"]);
}

/// Scenario: the name is the derivation's, with the hash taken off.
///
/// A graph is read, and `7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-b01-exit-one.drv`
/// is not something a person reads. The full path still identifies the
/// derivation; the row carries what identifies it to a reader.
#[test]
fn a_row_is_named_for_its_derivation_not_its_store_path() {
  let graph = graph_view::of(&support::session("b01-exit-one"));
  let node = &graph.nodes.shown()[0];

  assert_eq!(node.name, "b01-exit-one");
  assert!(!node.name.contains("/nix/store"), "{}", node.name);
  assert!(!node.name.ends_with(".drv"), "{}", node.name);
}

/// Scenario: a failing build is a failing row, and the block says so.
///
/// Nix reports no per-activity verdict - a build that failed emits the
/// same `stop` as one that succeeded - so the failure has to come from the
/// diagnostics, which name the derivation in full. This is the scenario
/// that would silently pass with every row marked `Ok`, which is why it
/// asserts the outcome rather than the row count.
#[test]
fn a_failing_build_is_a_failing_row() {
  // GIVEN a capture of a builder that exited one
  let session = support::session("b01-exit-one");

  // WHEN the session is projected
  let graph = graph_view::of(&session);

  // THEN the row that failed is settled as a failure
  assert_eq!(
    graph.nodes.shown()[0].state,
    RowState::Settled(Outcome::Fail),
    "a stop alone was read as success: {:#?}",
    graph.nodes.shown()[0]
  );

  // AND the block answers for it, which is what makes a failing build
  // unable to exit zero through this surface
  assert!(
    graph.has_failure(),
    "the graph did not report its own failure"
  );

  // AND the tally names it
  let failed = graph
    .summary
    .tallies()
    .iter()
    .find(|tally| tally.label == "failed")
    .expect("a failed cell");
  assert_eq!(failed.n, 1);
}

/// Scenario: a substitution is a pull, not a build.
///
/// `s01-substitute-local` fetches the output from a cache instead of
/// building it. The row exists - something is happening and the operator
/// is waiting on it - and the transfer count is what says it arrived from
/// somewhere else.
#[test]
fn a_substitution_is_counted_as_arriving() {
  // GIVEN a capture that substitutes rather than builds
  let session = support::session("s01-substitute-local");

  // WHEN the session is projected
  let graph = graph_view::of(&session);

  // THEN something arrived
  assert!(
    graph.transfers.pull > 0,
    "a substitution was not counted as a pull: {:?}",
    graph.transfers
  );
  // AND nothing left, because this capture copies nothing out
  assert_eq!(graph.transfers.push, 0);
}

/// Scenario: the aggregates are not rows.
///
/// Nix opens `actBuilds`, `actCopyPaths` and `actRealise` around the real
/// work. They are counts, and a count is the summary's job; drawing them
/// as nodes would put three rows in every graph that are about the graph
/// rather than about any derivation.
#[test]
fn the_aggregate_activities_are_not_rows() {
  let session = support::session("b01-exit-one");
  let graph = graph_view::of(&session);

  // The capture has the aggregates in it...
  let aggregates = session.graph().aggregates().count();
  assert!(aggregates > 0, "the capture has no aggregate to exclude");

  // ...and none of them became a row.
  assert_eq!(
    graph.nodes.shown().len(),
    session.graph().builds().count(),
    "an aggregate reached the rows: {:#?}",
    graph.nodes
  );
}

/// Scenario: a capture that built nothing draws an empty graph.
///
/// `x01-flake-show` evaluates and builds nothing at all. An empty graph is
/// a real answer, and the thing that must not happen is a row invented to
/// fill it or a summary cell reading zero.
#[test]
fn a_capture_with_no_build_has_no_rows() {
  let graph = graph_view::of(&support::session("x01-flake-show"));

  assert!(graph.nodes.shown().is_empty(), "{:#?}", graph.nodes.shown());
  assert!(graph.summary.tallies().is_empty(), "a zero cell was drawn");
  assert!(!graph.has_failure());
}

/// Scenario: what nix does not say stays unsaid.
///
/// `rev`, `dirty`, `elapsed` and `predicted` are not facts nix attaches to
/// an activity: the first two are about the flake and the last two need a
/// clock and a history. The projection leaves them empty rather than
/// guessing, and this is the scenario that fails if somebody later fills
/// one in from something that is not it.
#[test]
fn the_projection_invents_no_fact_nix_did_not_report() {
  let graph = graph_view::of(&support::session("b01-exit-one"));

  for node in graph.nodes.shown() {
    assert_eq!(node.rev, None, "{}", node.name);
    assert!(!node.dirty, "{}", node.name);
    assert_eq!(node.elapsed, None, "{}", node.name);
    assert_eq!(node.predicted, None, "{}", node.name);
  }
}

/// Scenario: the summary agrees with the rows above it.
///
/// Derived from the nodes rather than from nix's own `actBuilds`
/// expectation, and this is why: a summary that disagreed with the rows it
/// sits under would be worse than no summary at all. Checked across the
/// whole corpus, because one capture agreeing is not the claim.
#[test]
fn the_summary_counts_the_rows_it_sits_under() {
  for case in support::CAPTURES {
    let graph = graph_view::of(&support::session(case));
    let counted: u64 = graph.summary.tallies().iter().map(|t| t.n).sum();
    let rows = u64::try_from(graph.nodes.shown().len()).expect("a small graph");
    assert_eq!(
      counted, rows,
      "{case}: the summary says {counted} and there are {rows} rows"
    );
  }
}
