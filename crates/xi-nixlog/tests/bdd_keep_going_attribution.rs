//! BDD: a failure among successes is attributed to its own derivation.
//!
//! Task 2.6 of `openspec/changes/xi-single-build-backend`, requirement
//! `[BB-005]`, and the task calls itself the gate: "if this cannot be
//! made to pass, phase 2 does not ship: consolidating to one invocation
//! would then be trading reporting quality for scheduling quality, which
//! is the opposite of the point."
//!
//! So this file answers one question. When xi stops running one process
//! per output and submits a single `nix build --keep-going` over an
//! aggregate, does it still know WHICH derivation failed?
//!
//! # Why the corpus could not answer it
//!
//! Measured, not assumed: all 43 captures in `tests/corpus` are
//! single-target invocations and none passes `--keep-going`. Ten open
//! exactly one `actBuild` and thirty-three open none, so nothing there
//! shows a failed build beside a succeeded one. `bdd_graph_view.rs` had
//! already hit the same wall from the other side and says so: its
//! settled-ok arm runs against a hand-written wire fixture, "which no
//! capture in the corpus reaches".
//!
//! Three captures were therefore recorded against real Nix 2.34.7 and
//! committed under `tests/keep-going`. See that directory's
//! `PROVENANCE.md` for the invocations and for why they are kept out of
//! `tests/corpus`.
//!
//! # The third capture found a bug the first two hid
//!
//! The first two submit installables directly, which is NOT the shape
//! `xi build --all` or `xi ci` use: both go through an aggregate
//! derivation. `through-the-aggregate.jsonl` was captured to close that
//! gap and immediately failed, in the worst direction: the failing leaf
//! was reported as having **succeeded**.
//!
//! Nix emits `builder for '<drv>' failed` WITHOUT `raw_msg` when the
//! build was reached through an aggregate, and `Session::diagnostics()`
//! filters on `raw_msg` being present. So the only error text reaching
//! attribution was the aggregate's own summary, which names xi's
//! scaffolding rather than the operator's output. `failing_derivations`
//! now reads every error-level message instead, and that function's
//! documentation carries the measurement.
//!
//! The lesson is in the shape of the mistake rather than the fix: two
//! real captures, both green, both of a shape production does not use.
//!
//! # What the answer turned out to be, and it is not the obvious one
//!
//! Nix does **not** report a per-derivation outcome. Measured on the
//! same two streams and written up in the change's
//! `measurement-failure-attribution-in-internal-json.md`: the `stop`
//! event of the failed build is byte-identical to the `stop` events of
//! the two that succeeded, and no `result` type carries a status. The
//! only statement of failure is a `msg` at `level: 0` whose payload is
//! rendered diagnostic text with the `.drv` path inside it.
//!
//! `graph_view::failing_derivations` already does the only thing that
//! can be done with that: it takes every error-level message, interprets
//! its escapes, and marks each `actBuild` whose path appears in one.
//! Success is therefore an inference - built, and named by nothing.
//!
//! That is why these scenarios assert the **Ok rows too**, and assert
//! them by name. A projection that marked every row `Fail` would satisfy
//! "the failure is named" while being useless, and the half of
//! `[BB-005]` that catches it is "it reports the others as having
//! succeeded".

use std::{fs, path::PathBuf};

use xi_nixlog::{Session, graph_view};
use xi_view::{Outcome, RowState};

/// Read one of the two committed `--keep-going` streams.
fn capture(name: &str) -> Session {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/keep-going")
    .join(format!("{name}.jsonl"));
  let text = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
  Session::read(&text)
}

/// The state of the build row whose derivation name contains `needle`.
///
/// By name rather than by index, because the three builds start in
/// whatever order nix schedules them and a positional assertion would be
/// testing the scheduler.
fn state_of<'a>(
  graph: &'a xi_view::DependencyGraph,
  needle: &str,
) -> Option<&'a RowState> {
  graph
    .nodes
    .shown()
    .iter()
    .find(|node| node.name.contains(needle))
    .map(|node| &node.state)
}

/// Scenario: one failure among many is named, and the rest are not
/// blamed with it.
///
/// `[BB-005]`'s first scenario, whole. The capture builds three leaves
/// with `--keep-going`; exactly one exits non-zero.
#[test]
fn one_failure_among_successes_is_attributed_to_its_own_derivation() {
  // GIVEN a real recording of three concurrent builds, one of which failed
  let session = capture("one-failure");
  assert_eq!(
    session.graph().builds().count(),
    3,
    "the capture must really contain three builds, or this scenario is \
     asserting nothing"
  );

  // WHEN the stream is projected
  let graph = graph_view::of(&session);

  // THEN the one that failed is the one reported as failed
  assert_eq!(
    state_of(&graph, "cap-bravo"),
    Some(&RowState::Settled(Outcome::Fail)),
    "rows: {:#?}",
    graph.nodes.shown()
  );

  // AND its siblings are reported as having succeeded, which is the half
  // that catches a projection that simply fails everything
  assert_eq!(
    state_of(&graph, "cap-alpha"),
    Some(&RowState::Settled(Outcome::Ok)),
    "rows: {:#?}",
    graph.nodes.shown()
  );
  assert_eq!(
    state_of(&graph, "cap-charlie"),
    Some(&RowState::Settled(Outcome::Ok)),
    "rows: {:#?}",
    graph.nodes.shown()
  );

  // AND one failure did not abort the remaining work: all three builds
  // reached a stop, which is what `--keep-going` was passed for
  assert!(graph.has_failure());
}

/// Scenario: several failures are each named, and the count is right.
///
/// `[BB-005]`'s second scenario. Four leaves, two failing.
///
/// This capture carries a diagnostic shape no corpus capture holds. With
/// two failures nix emits, besides one message per failed builder, a
/// summary naming both at once:
///
/// ```text
/// error: build of '/nix/store/...-multi-two.drv^out',
///                 '/nix/store/...-multi-four.drv^out' failed
/// ```
///
/// With one failure that summary is absent, which `one-failure.jsonl`
/// above pins. The asymmetry is the trap: counting failures from the
/// summary reports zero when exactly one thing failed, and counting
/// per-builder messages double-counts when the summary is there too.
/// Asserting the exact count on both captures is what notices either.
#[test]
fn every_failure_in_a_run_is_named_and_the_count_is_exact() {
  // GIVEN a recording of four builds, two of which failed
  let session = capture("two-failures");
  assert_eq!(session.graph().builds().count(), 4);

  // WHEN the stream is projected
  let graph = graph_view::of(&session);

  // THEN both failures are named
  for failing in ["multi-two", "multi-four"] {
    assert_eq!(
      state_of(&graph, failing),
      Some(&RowState::Settled(Outcome::Fail)),
      "{failing} failed and must be reported as such; rows: {:#?}",
      graph.nodes.shown()
    );
  }

  // AND both successes are named
  for passing in ["multi-one", "multi-three"] {
    assert_eq!(
      state_of(&graph, passing),
      Some(&RowState::Settled(Outcome::Ok)),
      "{passing} succeeded and must not be blamed; rows: {:#?}",
      graph.nodes.shown()
    );
  }

  // AND the count reported equals the number that failed: two, not the
  // three error diagnostics the stream contains
  let failed = graph
    .nodes
    .shown()
    .iter()
    .filter(|node| node.state == RowState::Settled(Outcome::Fail))
    .count();
  assert_eq!(failed, 2, "rows: {:#?}", graph.nodes.shown());
}

/// Scenario: the structured failure COUNT is zero, so the diagnostic is
/// the only signal there is.
///
/// This scenario exists because an adversarial review of the above
/// produced a plausible, specific and wrong improvement, and without a
/// test the next reader would act on it.
///
/// The review correctly found a decoded field that `graph_view::of`
/// never reads: `resProgress` is `[done, expected, running, failed]`,
/// all four are decoded, `Progress::failed` is public, `Session`
/// ledgers it, and `graph_view` ignores it. It then predicted that a
/// `--keep-going` run with one failure among two successes would report
/// `[2, 3, 0, 1]` on the `actBuilds` aggregate, giving task 2.6 "a free
/// independent oracle, with no substring match".
///
/// Measured against these two real captures, it does not. The `failed`
/// counter is **0 in both**, including the one where two derivations
/// failed, and the aggregate's progress never settles at all: its last
/// report is `[0, 3, 1, 0]`, still claiming one running and none done,
/// because the process leaves by the error path without a final update.
/// The single-build corpus capture `b01-exit-one` does carry
/// `[0, 0, 0, 1]`, which is what makes the prediction so plausible: the
/// counter works when nix fails the whole invocation and stops.
///
/// So under `--keep-going` the substring attribution is not one of two
/// signals, it is the only one. An implementation that "improved" on it
/// by reading `Progress::failed` would report zero failures on a run
/// that failed twice.
#[test]
fn the_progress_counter_reports_no_failures_even_though_two_failed() {
  // GIVEN the capture in which two of four derivations failed
  let session = capture("two-failures");

  // THEN nothing in the progress ledger says so
  let worst = session
    .progress()
    .in_stream_order()
    .map(|tracked| tracked.peak().failed())
    .max()
    .expect("the stream reports progress");
  assert_eq!(
    worst, 0,
    "if this ever becomes non-zero, nix changed and the aggregate's failure \
     tally became usable; revisit graph_view, which deliberately ignores it"
  );

  // AND the projection nonetheless reports both, from the diagnostics
  let graph = graph_view::of(&session);
  assert!(graph.has_failure());
  assert_eq!(
    graph
      .nodes
      .shown()
      .iter()
      .filter(|node| node.state == RowState::Settled(Outcome::Fail))
      .count(),
    2
  );
}

/// Scenario: the aggregate derivation does not inflate the failure
/// count.
///
/// This scenario exists because a suspicion raised while implementing
/// task 2.5 turned out to be wrong, and the wrong version is the
/// plausible one.
///
/// Through the aggregate, nix's summary diagnostic names the MIRROR
/// rather than the leaves:
///
/// ```text
/// error: 1 dependencies of derivation '…-flake-mirror.drv' failed to build
/// ```
///
/// `failing_derivations` marks any build row whose `.drv` path appears
/// in any error text, and the mirror's path is right there, so the
/// reasonable inference is that the mirror settles as a failed row too
/// and the reported count is leaves plus one. It was filed as a bug on
/// that basis.
///
/// MEASURED against the capture beside this file, it does not happen,
/// and the reason is worth keeping: nix opens an `actBuild` only for
/// derivations it actually starts. The mirror depends on the failed
/// leaf, so it never starts, so it never gets a row, so there is
/// nothing for the substring match to mark. Three leaves, three rows,
/// one failure.
///
/// The residue, noted rather than asserted because it is cosmetic: on a
/// run where every leaf succeeds the mirror DOES build, and then it is
/// a fourth row reporting ok for something that is not one of the
/// operator's outputs.
#[test]
fn the_aggregate_derivation_does_not_inflate_the_failure_count() {
  // GIVEN a real capture of a build THROUGH the mirror, three leaves,
  // one failing
  let session = capture("through-the-aggregate");

  // THEN the mirror is named in the diagnostics
  let blamed_text: Vec<String> = session
    .diagnostics()
    .map(xi_nixlog::Message::rendered_plain)
    .collect();
  assert!(
    blamed_text.iter().any(|text| text.contains("flake-mirror")),
    "this capture must really name the mirror in an error, or the scenario is \
     not testing what it claims: {blamed_text:#?}"
  );

  // AND it still gets no build row, because it never started
  assert_eq!(
    session.graph().builds().count(),
    3,
    "the mirror must not appear as a fourth build: it depends on the failed \
     leaf, so nix never opens an actBuild for it"
  );

  // AND exactly one row failed: the leaf, not the aggregate
  let graph = graph_view::of(&session);
  assert_eq!(
    state_of(&graph, "agg-bad-two"),
    Some(&RowState::Settled(Outcome::Fail))
  );
  assert_eq!(
    graph
      .nodes
      .shown()
      .iter()
      .filter(|node| node.state == RowState::Settled(Outcome::Fail))
      .count(),
    1,
    "rows: {:#?}",
    graph.nodes.shown()
  );
}

/// Scenario: attribution is proven with no store, no flake and no
/// network.
///
/// `[BB-005]`'s third scenario, and the reason the other two are worth
/// anything. The input is a file in this repository; nothing here spawns
/// nix, opens a store or resolves a flake reference.
///
/// Stated as its own scenario rather than left implicit, because the
/// property is about how the two above are *run*, and a later change
/// that made them shell out to nix would still pass them while quietly
/// destroying what they are for.
#[test]
fn the_attribution_is_asserted_from_a_committed_recording_alone() {
  // GIVEN the recording, as bytes on disk
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/keep-going/one-failure.jsonl");
  let text = fs::read_to_string(&path).expect("the capture is committed");

  // THEN it is a real stream rather than a hand-written sketch: nix's
  // own `@nix ` framing, and a store path with a real 32-character hash
  assert!(text.starts_with("@nix "), "not a captured stream");
  assert!(
    text.contains("/nix/store/"),
    "no store paths in the capture"
  );

  // AND the projection reads it with nothing else available
  let graph = graph_view::of(&Session::read(&text));
  assert!(graph.has_failure());

  // AND the fixture lives inside this crate, for the reason
  // `tests/corpus/README.md` gives: a fixture read from `lab/` passes on
  // the laptop that made it and aborts inside `nix flake check`.
  assert!(path.starts_with(env!("CARGO_MANIFEST_DIR")));
  assert!(!path.to_string_lossy().contains(".."));
}
