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
use xi_view::{ElisionReason, Outcome, RowState};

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

/// The `start` for one derivation being built, under a chosen id.
///
/// [`build_start`] pins id 7 because one row needs no id of its own. A
/// graph long enough to be folded needs every row distinct, and the id
/// is what the activity graph keys on: two starts sharing one id are one
/// activity, which would make a twenty-row fixture silently draw one
/// row.
fn build_start_id(id: u64, drv: &str) -> String {
  event(&format!(
    "'action':'start','id':{id},'level':3,'parent':0,'text':'building','type':\
     105,'fields':['{drv}','',1,1]"
  ))
}

/// The `stop` for a chosen id.
fn stop_id(id: u64) -> String {
  event(&format!("'action':'stop','id':{id}"))
}

/// The `start` nix writes for a derivation queued behind the slot limit.
///
/// `type` 111 is `actBuildWaiting`, and nix attaches no typed detail to
/// it, so the row is named for the `text` nix sends. These are the rows
/// nothing bounds: `max-jobs` bounds the builds, and the queue behind
/// them is as wide as the closure.
fn waiting_start(id: u64, what: &str) -> String {
  event(&format!(
    "'action':'start','id':{id},'level':3,'parent':0,'text':'waiting \
     {what}','type':111,'fields':[]"
  ))
}

/// The diagnostic that blames one derivation, in nix's own wording.
///
/// `level` 0 is `lvlError`, which is the level the projection filters
/// on, and the store path appears in full because the path *is* the
/// link: nix's `stop` carries no status, so the error text is the only
/// thing that says which build failed.
///
/// `raw_msg` as well as `msg`, and not for symmetry with the captures:
/// `Message::is_diagnostic` is `raw.is_some()`, because the wire marks a
/// diagnostic by carrying the unrendered form rather than by its level.
/// The first version of this helper sent `msg` alone, and the session
/// filed it as an ordinary message - so the build read as settled-ok,
/// and the scenario below passed its cap assertion while testing nothing
/// about a failure.
fn blames(drv: &str) -> String {
  let text = format!("error: builder for {drv} failed with exit code 1");
  event(&format!(
    "'action':'msg','level':0,'msg':'{text}','raw_msg':'{text}'"
  ))
}

/// A derivation path for row `n`, with a hash-shaped prefix.
///
/// Thirty-two characters before the dash, because that is what
/// `name_of` uses to decide a prefix is a hash rather than part of the
/// name. A fixture with a short prefix would be testing the fallback.
fn drv(n: u64) -> String {
  format!("/nix/store/{n:0>32}-row-{n:02}.drv")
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
/// building it, and the transfer count is what says it arrived from
/// somewhere else rather than being built here.
///
/// It draws no row, and that is correct rather than a gap: `nix copy`
/// walks a path list instead of realising a goal, so it opens `actCopyPath`
/// and never `actSubstitute`, and `actCopyPath` is an aggregate's member
/// rather than a row. The row case is
/// `a_substitution_a_build_performs_is_a_row` below.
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

/// Scenario: a substitution a *build* performs is a row.
///
/// `is_shown` admits `Substitute`, and until `s04-substitute-build` was
/// captured no capture in the corpus emitted one: the whole cache layer is
/// `nix copy`, which never opens that activity. So the one branch of the
/// projection that draws a fetch was reachable only in theory, in both
/// directions - nothing proved it drew a row, and nothing would have
/// noticed if it had stopped.
///
/// `s04` is a `nix build` whose output is missing from the target store and
/// present in a cache, which is what a warm-store build actually is.
#[test]
fn a_substitution_a_build_performs_is_a_row() {
  // GIVEN the capture whose build substituted instead of building
  let session = support::session("s04-substitute-build");

  // WHEN the session is projected
  let graph = graph_view::of(&session);

  // THEN the fetch is one row, named for the path it pulled rather than
  // for a derivation, because there is no derivation: nothing was built
  let shown = graph.nodes.shown();
  assert_eq!(shown.len(), 1, "{shown:#?}");
  assert_eq!(shown[0].name, "c01-success");
  assert_eq!(
    session.graph().builds().count(),
    0,
    "this capture must not build anything, or it is no longer the \
     substitute-only case"
  );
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
    // `total`, not `shown`. The tally is computed off every row before
    // the fold and the cap run, which is the whole reason a folded
    // failure cannot make a long graph report itself as fine; comparing
    // it to `shown` would assert the opposite - that the tally shrinks
    // with the screen - and would start failing the day a capture got
    // long rather than the day the projection got wrong.
    let rows = u64::try_from(graph.nodes.total()).expect("a small graph");
    assert_eq!(
      counted, rows,
      "{case}: the summary says {counted} and there are {rows} rows"
    );
    // AND no capture in the corpus is long enough to exercise either
    // omission, which is why the scenarios below are built from wire
    // fixtures: the longest capture opens a single row.
    assert_eq!(
      graph.nodes.shown().len(),
      graph.nodes.total(),
      "{case}: a corpus capture started folding - the omission scenarios \
       below are no longer the only coverage of it"
    );
  }
}

/// Scenario: a graph wider than the cap is bounded by it.
///
/// The bug bead xi-3dme names. The fold takes the settled-ok rows and
/// nothing else, so a build whose rows are all *unsettled* used to walk
/// straight past it and draw every one of them. `max-jobs` bounds what is
/// running; nothing bounds the `actBuildWaiting` queue behind it, so a
/// wide closure opens as many as it likes - and a pinned region that grew
/// with the closure would push the whole log off the screen, which is the
/// thing the fold exists to prevent.
#[test]
fn a_graph_wider_than_the_cap_is_bounded_by_it() {
  // GIVEN forty derivations queued at once and none of them finished
  let wire: String = (0..40)
    .map(|n| waiting_start(100 + n, &format!("for slot {n}")))
    .collect();

  // WHEN the session is projected
  let graph = graph_view::of(&Session::read(&wire));

  // THEN the block is bounded, which it was not before
  assert_eq!(
    graph.nodes.shown().len(),
    graph_view::SHOWN,
    "a wide graph drew {} rows",
    graph.nodes.shown().len()
  );

  // AND the rows it did not draw are counted rather than gone
  let elision = graph.nodes.elided().expect("twenty-eight rows were capped");
  assert_eq!(elision.omitted(), 40 - graph_view::SHOWN);
  assert_eq!(graph.nodes.total(), 40);

  // AND the cap names itself, because nothing was folded here: every row
  // is waiting, so the fold had nothing to take and a composed reason
  // with an empty half would be a count with no meaning
  assert_eq!(elision.reason(), &ElisionReason::Capped {
    limit: graph_view::SHOWN,
  });

  // AND the tally still counts every one of them
  let waiting = graph
    .summary
    .tallies()
    .iter()
    .find(|tally| tally.label == "waiting")
    .expect("a waiting cell");
  assert_eq!(waiting.n, 40);
}

/// Scenario: a graph long in both ways states both omissions.
///
/// A settled build is long in its finished rows and a wide one is long in
/// its queue, and a real build is both at once: twenty derivations built
/// while twenty more wait. One fold cannot bound that and one cap cannot
/// either - a cap alone would spend its whole budget on finished rows -
/// so the listing does both and says both counts, which is the shape
/// `Listing::folding_then_capped` exists for.
#[test]
fn a_graph_long_in_both_ways_states_both_omissions() {
  // GIVEN twenty derivations built and twenty more still queued
  let built: String = (0..20)
    .flat_map(|n| [build_start_id(200 + n, &drv(n)), stop_id(200 + n)])
    .collect();
  let waiting: String = (0..20)
    .map(|n| waiting_start(300 + n, &format!("for slot {n}")))
    .collect();

  // WHEN the session is projected
  let graph = graph_view::of(&Session::read(&(built + &waiting)));

  // THEN twelve rows are drawn and the other twenty-eight are accounted
  assert_eq!(graph.nodes.shown().len(), graph_view::SHOWN);
  assert_eq!(graph.nodes.total(), 40);

  // AND the rows that survived are the queued ones, because the fold ran
  // before the cap: the finished rows carry no news and spending the cap
  // on them is exactly the mistake
  assert!(
    graph
      .nodes
      .shown()
      .iter()
      .all(|node| node.state == RowState::Pending),
    "the cap was spent on finished rows: {:#?}",
    graph.nodes.shown()
  );

  // AND both omissions reach the reader, with their own counts
  let described = graph
    .nodes
    .elided()
    .expect("twenty-eight rows were dropped")
    .reason()
    .describe();
  assert!(
    described.contains("20") && described.contains("all built"),
    "the fold went unsaid: {described}"
  );
  assert!(
    described.contains('8') && described.contains("capped at 12"),
    "the cap went unsaid: {described}"
  );
}

/// Scenario: a failing row the cap hides still fails the block.
///
/// The one thing the new cap could have broken. `has_failure` reads the
/// summary as well as the shown rows precisely so that an elided failure
/// cannot make a long graph report itself as fine, and the cap is a
/// second way for a failing row to leave `shown`. A prefix is not chosen
/// for interest, so a failure nix opened late falls outside it - and a
/// failing build exiting zero because the screen was short is the worst
/// outcome this surface has.
#[test]
fn a_failing_row_the_cap_hides_still_fails_the_block() {
  // GIVEN twenty queued derivations, and then one that builds and fails
  let failing = drv(99);
  let queued: String = (0..20)
    .map(|n| waiting_start(400 + n, &format!("for slot {n}")))
    .collect();
  let wire =
    queued + &build_start_id(500, &failing) + &stop_id(500) + &blames(&failing);

  // WHEN the session is projected
  let graph = graph_view::of(&Session::read(&wire));

  // THEN the failing row is genuinely not on the screen
  assert_eq!(graph.nodes.shown().len(), graph_view::SHOWN);
  assert!(
    !graph
      .nodes
      .shown()
      .iter()
      .any(|node| node.state == RowState::Settled(Outcome::Fail)),
    "the fixture does not hide the failure, so it tests nothing: {:#?}",
    graph.nodes.shown()
  );

  // AND the block reports the failure anyway, off the tally
  assert!(
    graph.has_failure(),
    "a capped failure made the graph report itself as fine"
  );
  let failed = graph
    .summary
    .tallies()
    .iter()
    .find(|tally| tally.label == "failed")
    .expect("a failed cell");
  assert_eq!(failed.n, 1);
}
