//! Bead xi-u3kj: `Build::run` takes the composition root's live region,
//! and the path that cannot draw one gives it back.
//!
//! `xi os`, `xi home` and `xi darwin` now open a region at the root and
//! thread it here, which is what made this file necessary. A region is
//! not a value that can be forgotten: `xi::live::Driver` has no `Drop`
//! impl, so the reserved rows and the displaced cursor are released by
//! `Monitor::finish` and by nothing else. An unfed region is also never
//! an error - it is simply blank - so the only way this stays true is a
//! test that watches for the release.
//!
//! The elevated path is the one that provably cannot feed a region:
//! `Build::run` hands the invocation to `sudo` and never reaches the
//! parsed stream. It is therefore the path worth pinning, and it is
//! reachable without a real `nix`, a real store or a password prompt,
//! because a forced elevation program that is not on `PATH` fails before
//! anything is spawned.
//!
//! What the monitor *draws* is somebody else's scenario:
//! `crates/xi-nixlog/tests/bdd_keep_going_attribution.rs` proves that
//! half against recorded streams. This one asserts arrival and release.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_core::{
  command::{Build, ElevationStrategy},
  installable::Installable,
  nixlog::Monitor,
  sink::Sink,
};
use xi_view::DependencyGraph;

/// A region that records what it was told and draws nothing.
#[derive(Default)]
struct CountingMonitor {
  lines:  usize,
  graphs: usize,
  /// `Some(failed)` once `finish` has been called, which is the whole
  /// claim: the rows were given back.
  closed: Option<bool>,
}

impl Monitor for CountingMonitor {
  fn line(&mut self, _text: &str) {
    self.lines += 1;
  }

  fn graph(&mut self, _graph: DependencyGraph) {
    self.graphs += 1;
  }

  fn finish(&mut self, failed: bool) {
    self.closed = Some(failed);
  }
}

/// An installable this test never realises: the run fails at elevation,
/// before `nix` is asked anything.
fn unbuilt() -> Installable {
  Installable::Flake {
    reference: "github:user/repo".to_string(),
    attribute: vec!["toplevel".to_string()],
  }
}

/// Scenario: an elevated build gives back the region it was handed.
///
/// GIVEN a `Build` with an elevation strategy, and a live region
/// WHEN it runs
/// THEN the region is closed, and nothing was drawn into it first.
#[test]
fn an_elevated_build_releases_the_region_it_cannot_draw_into() {
  let sink = Sink::capture();
  let mut monitor = CountingMonitor::default();

  let outcome = Build::new(unbuilt())
    .elevate(Some(ElevationStrategy::Force("no-such-elevation-program")))
    .run(&sink, Some(&mut monitor));

  assert!(
    outcome.is_err(),
    "a forced elevation program that is not on PATH must fail the run, or \
     this scenario is measuring a build instead of the early return"
  );
  assert_eq!(
    monitor.closed,
    Some(false),
    "the elevated path must close the region it was handed: `Driver` has no \
     `Drop`, so a missing `finish` leaves reserved rows and a displaced \
     cursor behind"
  );
  assert_eq!(
    monitor.lines, 0,
    "the elevated stream belongs to `sudo` and is not parsed, so no line may \
     be drawn into the region"
  );
  assert_eq!(
    monitor.graphs, 0,
    "and no graph either - a closed region that was painted once would say \
     this path reads the stream"
  );
}

/// Scenario: an unelevated build is handed the region rather than a sink
/// to append to.
///
/// GIVEN a `Build` with no elevation strategy
/// WHEN its signature is named in full
/// THEN it accepts the root's `Monitor` alongside the sink.
///
/// A compile-time scenario, for the reason
/// `crates/xi-nixos/tests/bdd_renderer_threading.rs` gives for its own:
/// reaching the spawn needs a real `nix` and a real store, and the shape
/// of the entry point is what this bead changed. Drop the parameter and
/// this file fails to compile, naming the call.
#[test]
fn the_unelevated_path_takes_the_roots_region() {
  fn threaded(
    build: &Build,
    sink: &Sink,
    monitor: Option<&mut dyn Monitor>,
  ) -> color_eyre::Result<()> {
    build.run(sink, monitor)
  }

  // Never called: the cast is the assertion.
  let _ = threaded
    as fn(&Build, &Sink, Option<&mut dyn Monitor>) -> color_eyre::Result<()>;
}
