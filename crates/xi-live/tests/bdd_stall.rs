//! Silence, reported and never charged to the exit code.
//!
//! Test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-live/spec.md`,
//! verbatim where there is one. The requirement covered here is
//! "Silence is reported, never rendered as progress", whose two
//! scenarios are `a_quiet_build_says_so` and `a_stall_is_not_a_failure`.
//!
//! # What a stall test has to do that the scenarios do not say
//!
//! Both scenarios are passed by a region that never reports anything.
//! A region whose stall is permanently `None` satisfies "a stall is not
//! a failure" perfectly, and one that reports a stall on every frame
//! satisfies "a quiet build says so" without being able to tell quiet
//! from busy. So every test here asserts the other side as well: that a
//! talking producer is never marked, that the marker names the line it
//! should and not an older one, and that the silence it reports is the
//! silence that elapsed.
//!
//! The three traps this file is built around, each of which a green
//! build hides:
//!
//! * **A frame that draws must not look like output.** Every drawn frame
//!   empties `Pending`'s queue, so a region judging silence on the queue
//!   restarts its clock each time it succeeds and the marker never appears at
//!   all. `the_clock_is_not_restarted_by_a_frame_that_drew` is the regression,
//!   and it is why `Pending::fed` exists.
//! * **Half a line is still the producer talking.** A build writing one
//!   enormous unterminated line is not quiet, and a region counting only
//!   completed lines would call it quiet.
//!   `a_half_written_line_is_output_and_not_silence` discriminates: the instant
//!   it checks is stalled under the wrong rule and not stalled under the right
//!   one.
//! * **The marker has to reach a row.** A stall the region computes and keeps
//!   to itself satisfies no requirement. Every composer here records what it
//!   was handed and draws it, so the assertions are against the bytes of the
//!   frame and not against an accessor.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting on an exact byte stream must be allowed to \
            insist on it"
)]

use core::{cell::RefCell, fmt, time::Duration};

use xi_design_semantic::{Capabilities, Environment, Measure, Motion};
use xi_live::{
  Composer,
  Pending,
  Pinned,
  Region,
  Repaint,
  Stall,
  Terminal,
  Unopened,
};
use xi_view::{Outcome, Renderer, View, ViewName};

/// `stall.hint`, named once so a test states "one tick past the hint"
/// rather than a bare ten.
const HINT: Duration = Motion::STALL_HINT.get();
/// Comfortably past the repaint floor, so no assertion here is really
/// about `frame.interval`.
const TICK: Duration = Duration::from_millis(500);

// ---------------------------------------------------------------------------
// Composers
// ---------------------------------------------------------------------------

/// A renderer that draws a fixed string, as in `bdd_safeguards.rs`.
struct Fixed(String);

impl Renderer for Fixed {
  fn render(&self, _view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    out.write_str(&self.0)
  }
}

fn any_view() -> View {
  View::report(ViewName::StatusReport, xi_view::Report::new())
}

fn block(drawn: &str) -> Pinned {
  Pinned::rendered(&Fixed(drawn.to_owned()), &any_view())
}

/// The marker a composer draws for a stall.
///
/// Spelled here in the test rather than imported from the crate, for
/// the reason `bdd_commit_protocol.rs` spells the escape sequences
/// again: `xi-live` draws no marker at all - it hands the observation
/// to whoever draws rows - so a shared spelling would be this test
/// agreeing with itself. This is one plausible rendering of "the
/// elapsed silence and the last line seen", and the assertions are
/// that both facts arrived, not that any particular wording did.
fn marker(stall: &Stall) -> String {
  format!(
    "quiet for {}s after {}",
    stall.silence().as_secs(),
    stall.last_line().as_str().trim_end()
  )
}

/// A composer that keeps every stall it was handed and draws the last
/// one into its block.
///
/// Both halves matter. The recording is how a test asserts on the
/// observation; the drawing is how it asserts the observation reached a
/// row, which is what the requirement actually demands.
struct Watching {
  terminal: Terminal,
  seen:     RefCell<Vec<Option<Stall>>>,
}

impl Watching {
  const fn new() -> Self {
    Self {
      terminal: Terminal::of(Measure::FALLBACK, 24),
      seen:     RefCell::new(Vec::new()),
    }
  }

  /// Every stall handed to `compose`, one entry per attempt.
  fn seen(&self) -> Vec<Option<Stall>> {
    self.seen.borrow().clone()
  }

  /// The stall handed to the most recent attempt.
  fn latest(&self) -> Option<Stall> {
    self.seen.borrow().last().cloned().flatten()
  }
}

impl Composer for Watching {
  fn terminal(&self) -> Terminal {
    self.terminal
  }

  fn compose(&self, _terminal: Terminal, stall: Option<Stall>) -> Pinned {
    let drawn = stall.as_ref().map_or_else(|| "building".to_owned(), marker);
    self.seen.borrow_mut().push(stall);
    block(&drawn)
  }
}

/// A composer that ignores the stall entirely and always draws the same
/// row.
///
/// For the exit-code scenario, where the question is whether a stalled
/// run and an untroubled one end the same way. A composer that drew the
/// marker would make the two blocks different heights, and the frames
/// would then differ for a reason that has nothing to do with the exit
/// path.
struct Deaf {
  terminal: Terminal,
  stalled:  RefCell<bool>,
}

impl Deaf {
  const fn new() -> Self {
    Self {
      terminal: Terminal::of(Measure::FALLBACK, 24),
      stalled:  RefCell::new(false),
    }
  }

  /// Whether this composer was ever told the producer had gone quiet.
  fn was_told(&self) -> bool {
    *self.stalled.borrow()
  }
}

impl Composer for Deaf {
  fn terminal(&self) -> Terminal {
    self.terminal
  }

  fn compose(&self, _terminal: Terminal, stall: Option<Stall>) -> Pinned {
    if stall.is_some() {
      *self.stalled.borrow_mut() = true;
    }
    block("building")
  }
}

/// A composer whose terminal changes width on every question, so that
/// one commit costs more than one attempt.
struct Resizing {
  asked: RefCell<u16>,
  seen:  RefCell<Vec<Option<Stall>>>,
}

impl Resizing {
  const fn new() -> Self {
    Self {
      asked: RefCell::new(0),
      seen:  RefCell::new(Vec::new()),
    }
  }

  fn seen(&self) -> Vec<Option<Stall>> {
    self.seen.borrow().clone()
  }
}

impl Composer for Resizing {
  fn terminal(&self) -> Terminal {
    let mut asked = self.asked.borrow_mut();
    *asked += 1;
    Terminal::of(Measure::columns(60 + *asked), 24)
  }

  fn compose(&self, _terminal: Terminal, stall: Option<Stall>) -> Pinned {
    self.seen.borrow_mut().push(stall);
    block("building")
  }
}

// ---------------------------------------------------------------------------
// Scaffolding
// ---------------------------------------------------------------------------

/// Opened on a block of no rows, so it reserves none, for the reason
/// `bdd_safeguards.rs` gives: these tests are about the silence timer
/// and not about the plan.
fn fresh() -> Region {
  Unopened::new(Capabilities::detect(&Environment::tty("xterm-kitty")))
    .expect("a tty at Tier 2 may redraw")
    .open(&block(""))
}

fn commit(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  composer: &dyn Composer,
) -> (Repaint, String) {
  let mut out = String::new();
  let painted = region
    .commit(&mut out, at, pending, composer)
    .expect("a String accepts writes");
  (painted, out)
}

/// Commit a frame that is expected to draw, and hand back its bytes.
///
/// Every call here states what the commit did rather than discarding
/// it. `Repaint` is `#[must_use]` precisely so a refused frame cannot
/// be mistaken for a drawn one, and a stall test that let an
/// `Unsettled` pass for a frame would be asserting on a block that was
/// never composed.
fn drew(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  composer: &dyn Composer,
) -> String {
  let (painted, out) = commit(region, at, pending, composer);
  assert_eq!(painted, Repaint::Written, "this frame was expected to draw");
  out
}

// ---------------------------------------------------------------------------
// Scenario: A quiet build says so
// ---------------------------------------------------------------------------

#[test]
fn a_quiet_build_says_so() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  // GIVEN a running derivation that has said what it is doing.
  pending.feed("building firefox-141.0\n");
  let (painted, first) =
    commit(&mut region, Duration::ZERO, &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert!(
    first.contains("building firefox-141.0\n"),
    "the line should have scrolled past the block"
  );
  assert_eq!(
    composer.latest(),
    None,
    "a producer that just spoke is not quiet"
  );

  // WHEN it has emitted nothing for longer than `stall.hint` and its row
  // is rendered.
  let (painted, frame) =
    commit(&mut region, HINT + TICK, &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);

  // THEN a stall marker appears with the elapsed silence and the last
  // line seen - in the frame, not merely in the region.
  let stall = composer
    .latest()
    .expect("ten and a half seconds of silence is a stall");
  assert_eq!(stall.silence(), HINT + TICK);
  assert_eq!(stall.last_line().as_str(), "building firefox-141.0\n");
  assert!(
    frame.contains("quiet for 10s after building firefox-141.0"),
    "the marker never reached a row: {frame:?}"
  );
}

#[test]
fn silence_shorter_than_the_hint_is_not_a_stall() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);

  // One tick short of the hint. The boundary is `>=`, so this is the
  // last instant that is not a stall.
  let (_, frame) = commit(
    &mut region,
    HINT.saturating_sub(TICK),
    &mut pending,
    &composer,
  );
  assert_eq!(composer.latest(), None);
  assert!(
    frame.contains("building") && !frame.contains("quiet for"),
    "a build that has been quiet for nine and a half seconds is not stalled \
     yet: {frame:?}"
  );

  // And the instant itself is.
  drew(&mut region, HINT, &mut pending, &composer);
  assert!(
    composer.latest().is_some(),
    "the hint is the instant a stall begins, not the instant after"
  );
}

#[test]
fn a_build_that_is_talking_is_never_stalled() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  // A line every half second for a minute - six times the hint.
  let mut at = Duration::ZERO;
  for step in 0..120_u32 {
    pending.feed(&format!("building derivation {step}\n"));
    let (painted, _) = commit(&mut region, at, &mut pending, &composer);
    assert_eq!(painted, Repaint::Written);
    at += TICK;
  }

  assert!(
    composer.seen().iter().all(Option::is_none),
    "a producer writing twice a second was reported as stalled"
  );
}

#[test]
fn the_clock_is_not_restarted_by_a_frame_that_drew() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  let (painted, _) =
    commit(&mut region, Duration::ZERO, &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert!(
    pending.queued().is_empty(),
    "the frame should have drained the queue, which is the hazard"
  );

  // Twenty frames of silence, each of which draws and each of which
  // finds an empty queue. A region judging silence on the queue would
  // restart its clock at every one of them and would never report.
  let mut at = TICK;
  while at < HINT {
    let (painted, _) = commit(&mut region, at, &mut pending, &composer);
    assert_eq!(painted, Repaint::Written);
    assert_eq!(composer.latest(), None, "not stalled yet at {at:?}");
    at += TICK;
  }

  drew(&mut region, HINT, &mut pending, &composer);
  let stall = composer
    .latest()
    .expect("twenty quiet frames in a row is a stall");
  assert_eq!(
    stall.silence(),
    HINT,
    "the silence should run from the last line, not from the last frame"
  );
}

#[test]
fn a_half_written_line_is_output_and_not_silence() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);

  // Five seconds in the producer writes half a line, and a tenth of a
  // second later finishes it. That is a producer talking, so the
  // silence clock restarts at 5.1s and not at zero. Both feeds are
  // inside `partial.grace`, so the tail never retires the region.
  let five = Duration::from_secs(5);
  pending.feed("copying path /nix/store/");
  drew(&mut region, five, &mut pending, &composer);
  pending.feed("aaaa-firefox\n");
  drew(
    &mut region,
    five + Duration::from_millis(100),
    &mut pending,
    &composer,
  );
  assert!(!region.is_retired(), "the tail completed inside its grace");

  // The discriminating instant. Measured from the first line it is
  // 10.5s of silence and a stall; measured from the bytes the producer
  // actually wrote it is 5.4s and is not.
  drew(&mut region, HINT + TICK, &mut pending, &composer);
  assert_eq!(
    composer.latest(),
    None,
    "half a line is the producer talking, so the clock had restarted"
  );

  // And from there the hint still works.
  drew(
    &mut region,
    five + Duration::from_millis(100) + HINT,
    &mut pending,
    &composer,
  );
  let stall = composer.latest().expect("ten seconds past the last byte");
  assert_eq!(stall.silence(), HINT);
  assert_eq!(
    stall.last_line().as_str(),
    "copying path /nix/store/aaaa-firefox\n",
    "the marker names the completed line and never half of one"
  );
}

#[test]
fn the_marker_names_the_last_line_and_not_an_earlier_one() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("unpacking sources\n");
  pending.feed("running phase: buildPhase\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);

  drew(&mut region, HINT, &mut pending, &composer);
  let stall = composer.latest().expect("ten seconds of silence");
  assert_eq!(stall.last_line().as_str(), "running phase: buildPhase\n");
}

#[test]
fn a_producer_that_has_said_nothing_at_all_is_not_described() {
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  // Silence from the first instant to well past the hint. There is no
  // last line, so there is nothing a marker could name, and this crate
  // will not draw one that names nothing. `src/stall.rs` carries the
  // argument and states the cost.
  drew(&mut region, Duration::ZERO, &mut pending, &composer);
  let (_, frame) = commit(&mut region, HINT * 3, &mut pending, &composer);

  assert_eq!(composer.latest(), None);
  assert!(
    !frame.contains("quiet for"),
    "a marker naming nothing should not have been drawn: {frame:?}"
  );
}

#[test]
fn every_attempt_of_one_frame_sees_the_same_silence() {
  let composer = Resizing::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  let (painted, _) =
    commit(&mut region, Duration::ZERO, &mut pending, &composer);
  assert_eq!(
    painted,
    Repaint::Unsettled,
    "this composer never holds still, so no frame of this test draws"
  );
  let before = composer.seen().len();

  let (painted, _) = commit(&mut region, HINT + TICK, &mut pending, &composer);
  assert_eq!(
    painted,
    Repaint::Unsettled,
    "a terminal that never holds still abandons the frame"
  );

  let attempts = composer.seen();
  let this_frame = &attempts[before..];
  assert_eq!(this_frame.len(), 3, "three attempts, from `ATTEMPTS`");
  assert!(
    this_frame.windows(2).all(|pair| pair[0] == pair[1]),
    "one commit is one statement about one instant, so every attempt must be \
     handed the same silence: {this_frame:?}"
  );
  assert!(
    this_frame[0].is_some(),
    "the scene is a stalled producer, so this proves equality of something \
     rather than of three `None`s"
  );
}

// ---------------------------------------------------------------------------
// Scenario: A stall is not a failure
// ---------------------------------------------------------------------------

#[test]
fn a_stall_is_not_a_failure() {
  // GIVEN a run that stalled but eventually succeeded.
  let composer = Deaf::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);
  drew(&mut region, HINT + TICK, &mut pending, &composer);
  assert!(
    composer.was_told(),
    "the scene is a run that stalled, so the stall must have happened"
  );

  pending.feed("built '/nix/store/aaaa-firefox'\n");
  drew(&mut region, HINT * 2, &mut pending, &composer);

  // WHEN it exits.
  let mut out = String::new();
  region
    .settle(
      &mut out,
      Duration::ZERO,
      &mut pending,
      &composer,
      Outcome::Ok,
    )
    .and_then(|closing| closing.close(&mut out, &mut pending))
    .expect("a String accepts writes");

  // THEN the outcome is a success, and the region treated it as one: it
  // erased its block rather than freezing it into scrollback, which is
  // the branch `close` takes only for a non-failure.
  assert!(!Outcome::Ok.is_failure());
  assert!(
    out.starts_with("\u{1b}[?2026h"),
    "a successful close erases inside a transaction: {out:?}"
  );

  // The comparison that makes it an assertion about the stall rather
  // than about `close`: the same run without the silence ends in
  // exactly the same bytes.
  let quick = Deaf::new();
  let mut untroubled = fresh();
  let mut talking = Pending::new();
  talking.feed("building firefox-141.0\n");
  drew(&mut untroubled, Duration::ZERO, &mut talking, &quick);
  talking.feed("built '/nix/store/aaaa-firefox'\n");
  drew(&mut untroubled, TICK, &mut talking, &quick);
  assert!(!quick.was_told(), "this run never went quiet");

  let mut same = String::new();
  untroubled
    .settle(&mut same, Duration::ZERO, &mut talking, &quick, Outcome::Ok)
    .and_then(|closing| closing.close(&mut same, &mut talking))
    .expect("a String accepts writes");
  assert_eq!(
    out, same,
    "a run that stalled and a run that did not must end identically"
  );
}

#[test]
fn a_stall_is_a_warning_and_a_warning_exits_zero() {
  // The severity is a constant with no parameters, so there is no
  // condition under which a stall is a failure and no argument by which
  // a caller could ask for one.
  assert_eq!(Stall::severity(), Outcome::Warn);
  assert!(!Stall::severity().is_failure());

  // And the value it names is the workspace's, not this crate's: the
  // thing that decides the exit code is the same `is_failure` every
  // other surface asks.
  assert!(Outcome::Fail.is_failure());
  assert!(!Outcome::Warn.is_failure());
}

#[test]
fn a_stalled_run_that_really_failed_still_freezes_its_frame() {
  // The other direction, so that `a_stall_is_not_a_failure` is not
  // passed by a `close` that ignores its outcome altogether.
  let composer = Deaf::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);
  drew(&mut region, HINT + TICK, &mut pending, &composer);
  assert!(composer.was_told());

  // The two halves separately: bead xi-uv6i put a catch-up frame in
  // `settle`, and the property under test belongs to `close`.
  let mut settled = String::new();
  let closing = region
    .settle(
      &mut settled,
      Duration::ZERO,
      &mut pending,
      &composer,
      Outcome::Fail,
    )
    .expect("a String accepts writes");
  let mut out = String::new();
  closing
    .close(&mut out, &mut pending)
    .expect("a String accepts writes");
  assert_eq!(
    out, "\n",
    "a failure freezes the frame with one terminator and erases nothing"
  );
  // And the catch-up asked this composer for a frame without a stall,
  // which is what `settle` passes: the producer has stopped, so a marker
  // saying it went quiet would be describing the wrong thing. `Deaf`
  // ignores the stall either way, so this asserts the frame happened
  // rather than what it said.
  assert!(
    settled.contains("building"),
    "the frame that froze was not refreshed: {settled:?}"
  );
}

#[test]
fn a_retired_region_reports_no_stall() {
  // A region that gave up has no row for a marker to appear in, and
  // asks its composer for nothing at all. The silence timer must not be
  // the one thing that starts talking to it again.
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);

  // A tail that outlives `partial.grace` retires the region.
  pending.feed("copying path");
  let (painted, _) = commit(
    &mut region,
    Duration::from_millis(200),
    &mut pending,
    &composer,
  );
  assert_eq!(painted, Repaint::Written);
  let (painted, _) = commit(
    &mut region,
    Duration::from_millis(600),
    &mut pending,
    &composer,
  );
  assert_eq!(painted, Repaint::Appended);
  assert!(region.is_retired(), "the tail outlived its grace");

  let asked = composer.seen().len();
  let (painted, out) = commit(&mut region, HINT * 2, &mut pending, &composer);
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(
    composer.seen().len(),
    asked,
    "a retired region must not compose, stalled or not"
  );
  assert!(
    !out.contains("quiet for"),
    "a retired region draws no block and therefore no marker: {out:?}"
  );
}

#[test]
fn the_clock_keeps_running_through_floored_frames() {
  // A commit refused by the repaint floor writes nothing, and is still
  // an observation that the producer said nothing. A silence timer that
  // only ran on frames that drew would be measuring the renderer's
  // cadence rather than the producer's quiet.
  let composer = Watching::new();
  let mut region = fresh();
  let mut pending = Pending::new();

  pending.feed("building firefox-141.0\n");
  drew(&mut region, Duration::ZERO, &mut pending, &composer);

  // Ten milliseconds apart, well inside `frame.interval`.
  let mut at = Duration::from_millis(10);
  let mut floored = 0_u32;
  while at < HINT {
    let (painted, out) = commit(&mut region, at, &mut pending, &composer);
    if painted == Repaint::Floored {
      floored += 1;
      assert!(out.is_empty(), "a floored frame writes nothing");
    }
    at += Duration::from_millis(10);
  }
  assert!(floored > 0, "the scene needs frames the floor refused");

  drew(&mut region, HINT, &mut pending, &composer);
  let stall = composer.latest().expect("ten seconds of silence");
  assert_eq!(
    stall.silence(),
    HINT,
    "the silence runs from the producer's last byte, not from the last frame \
     the floor admitted"
  );
}
