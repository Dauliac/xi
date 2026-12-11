//! When a region may start, and what it leaves behind when it stops.
//!
//! Test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-live/spec.md`,
//! verbatim where there is one. The requirement covered here is "The
//! region opens when the plan is known and freezes on failure", whose
//! three clauses are a gate, a height and a terminator.
//!
//! # What these tests have to do that the safeguard tests do not
//!
//! Both halves of this requirement are passed trivially by a renderer
//! that does nothing. "Its last frame is left in scrollback" is
//! satisfied by a `close` with an empty body; "it opens at its final
//! height" is satisfied by a region whose height never changes because
//! it never draws. So every test here asserts the other branch as well:
//! that the success path really does erase, that the block whose height
//! is being held really was shorter than the reservation, and that the
//! frame the freeze left behind was a frame somebody drew.
//!
//! The gate's own half - that a frame cannot be committed before the
//! plan is known, or after the run ended - is not assertable from a
//! test, because the call does not compile. It lives as a `compile_fail`
//! pair in `src/lib.rs`, each with the control that proves the probe
//! fails for the one reason it names.
//!
//! The escape sequences are spelled out again rather than imported, for
//! the reason `bdd_commit_protocol.rs` gives: `crate::csi` is private,
//! and a test that imported the implementation's spelling would pass
//! against a typo in it.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting on an exact byte stream must be allowed to \
            insist on it"
)]

use core::{cell::Cell, fmt, time::Duration};

use xi_design_semantic::{Capabilities, Environment, Measure, Motion};
use xi_live::{
  Composer,
  Pending,
  Pinned,
  Region,
  Repaint,
  Retirement,
  Stall,
  Terminal,
  Unopened,
};
use xi_view::{Outcome, Renderer, View, ViewName};

const ESC: char = '\u{1b}';
const SYNC_BEGIN: &str = "\u{1b}[?2026h";
const SYNC_END: &str = "\u{1b}[?2026l";
const HIDE_CURSOR: &str = "\u{1b}[?25l";
const SHOW_CURSOR: &str = "\u{1b}[?25h";
const ERASE_LINE: &str = "\u{1b}[2K";
const CURSOR_UP: &str = "\u{1b}[A";

/// A frame interval apart, so no commit in this file is refused by the
/// repaint floor. Read from the token rather than written as a number:
/// a floor that moved would otherwise silently turn these tests into
/// assertions about `Repaint::Floored`.
fn nth_frame(n: u32) -> Duration {
  Motion::FRAME_INTERVAL.get() * n
}

/// A roomy terminal, so nothing here retires except where a test means
/// it to.
const fn roomy() -> Terminal {
  Terminal::of(Measure::FALLBACK, 24)
}

// ---------------------------------------------------------------------------
// Blocks and composers
// ---------------------------------------------------------------------------

/// A renderer that draws a fixed string, as in `bdd_commit_protocol.rs`.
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

/// A composer whose block is a different shape every time it is
/// composed.
///
/// The build case this requirement is about: at the moment the plan
/// resolves the block is a header and nothing else, because no
/// derivation has started; three lanes appear; they finish and it is a
/// header again. Each entry is one commit's block, and the last entry
/// repeats once the list runs out.
struct Changing {
  blocks:   Vec<Pinned>,
  composed: Cell<usize>,
}

impl Changing {
  fn over(drawn: &[&str]) -> Self {
    assert!(!drawn.is_empty(), "a composer needs a block");
    Self {
      blocks:   drawn.iter().map(|each| block(each)).collect(),
      composed: Cell::new(0),
    }
  }

  /// The block the *next* commit will be given, without consuming it.
  fn upcoming(&self) -> &Pinned {
    self
      .blocks
      .get(self.composed.get())
      .or_else(|| self.blocks.last())
      .expect("a composer has at least one block")
  }
}

impl Composer for Changing {
  fn terminal(&self) -> Terminal {
    roomy()
  }

  /// `Region::commit` composes once per settled attempt, so one call
  /// here is one frame. The counter advances on compose and not on
  /// `terminal`, which is asked twice per attempt.
  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    let drawn = self.upcoming().clone();
    self.composed.set(self.composed.get() + 1);
    drawn
  }
}

// ---------------------------------------------------------------------------
// Scaffolding
// ---------------------------------------------------------------------------

fn granted() -> Unopened {
  Unopened::new(Capabilities::detect(&Environment::tty("xterm-kitty")))
    .expect("a tty at Tier 2 may redraw")
}

fn opened_on(plan: &Pinned) -> Region {
  granted().open(plan)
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

fn closed(
  region: Region,
  pending: &mut Pending,
  composer: &dyn Composer,
  outcome: Outcome,
) -> String {
  let (settled, shut) = ending(region, pending, composer, outcome);
  format!("{settled}{shut}")
}

/// The two halves of ending a region, kept apart.
///
/// `settle` draws the frame the repaint floor deferred and `close` turns
/// the rows into history, and since bead xi-uv6i those are different
/// bytes with different rules: the catch-up is an ordinary frame, and
/// `close` on failure is still exactly one line terminator and no escape
/// byte at all. A helper that concatenated them would let a change to
/// either one pass by looking like a change to the other.
fn ending(
  region: Region,
  pending: &mut Pending,
  composer: &dyn Composer,
  outcome: Outcome,
) -> (String, String) {
  let mut settled = String::new();
  let closing = region
    .settle(&mut settled, Duration::ZERO, pending, composer, outcome)
    .expect("a String accepts writes");
  let mut shut = String::new();
  closing
    .close(&mut shut, pending)
    .expect("a String accepts writes");
  (settled, shut)
}

/// The rows of one written frame, top to bottom, with the prelude and
/// the brackets taken off.
///
/// The prelude is found by the last `ERASE_LINE`, which is sound because
/// no producer line in this file contains one; `bdd_passthrough.rs` is
/// where output that does is fed through. On the first frame of a run
/// there is no erase at all and the body starts at the beginning, which
/// is the case this helper exists for.
fn rows_of(out: &str, lines: usize) -> Vec<String> {
  let body = out
    .strip_prefix(SYNC_BEGIN)
    .and_then(|rest| rest.strip_prefix(HIDE_CURSOR))
    .and_then(|rest| rest.strip_suffix(SYNC_END))
    .and_then(|rest| rest.strip_suffix(SHOW_CURSOR))
    .unwrap_or_else(|| panic!("a written frame is one transaction: {out:?}"));
  let after_prelude = body
    .rfind(ERASE_LINE)
    .map_or(0, |cut| cut + ERASE_LINE.len());
  body[after_prelude..]
    .split('\n')
    .skip(lines)
    .map(ToOwned::to_owned)
    .collect()
}

// ---------------------------------------------------------------------------
// Requirement: the region opens when the plan is known
// ---------------------------------------------------------------------------

#[test]
fn nothing_jumps_on_open() {
  // GIVEN a run whose plan has just been resolved. The plan's block is
  // four rows: a header and three lanes, because the plan says three
  // derivations will be building at once.
  let plan = block("building 0/38\n  lane\n  lane\n  lane");
  assert_eq!(plan.height(), 4);

  // The block the renderer actually draws at this instant is one row,
  // because no derivation has started yet. Without a reservation the
  // region would open one row tall and grow to four as the lanes fill,
  // moving the whole log up three rows while it did. That is the jump,
  // and this assertion is what stops the test passing vacuously.
  let composer = Changing::over(&[
    "building 0/38",
    "building 1/38\n  hello",
    "building 4/38\n  hello\n  glibc\n  gcc",
    "building 38/38",
  ]);
  assert_eq!(composer.upcoming().height(), 1);

  let mut region = opened_on(&plan);
  assert_eq!(region.reserved(), 4, "the plan's height was not reserved");
  assert_eq!(region.height(), 0, "opening drew a frame by itself");

  // WHEN the region opens - the first committed frame.
  let mut pending = Pending::new();
  let (painted, out) =
    commit(&mut region, nth_frame(0), &mut pending, &composer);

  // THEN it opens at its final height.
  assert_eq!(painted, Repaint::Written);
  assert_eq!(
    region.height(),
    4,
    "the first frame was not four rows: {out:?}"
  );
  let rows = rows_of(&out, 0);
  assert_eq!(
    rows,
    vec!["", "", "", "building 0/38"],
    "the block is not welded to the bottom of its reservation"
  );
  // Nothing was erased: the first frame of a run has no previous frame,
  // and erasing would eat rows of the operator's own scrollback.
  assert!(!out.contains(ERASE_LINE), "{out:?}");
  assert!(!out.contains(CURSOR_UP), "{out:?}");

  // The height holds while the log scrolls past. This is the clause the
  // anchoring rule alone does not give: a reservation that only exists
  // to be spent is spent within four log lines, and the block then
  // drifts up as each lane appears.
  pending.feed("line one\nline two\nline three\nline four\nline five\n");
  let (painted, out) =
    commit(&mut region, nth_frame(1), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert_eq!(region.height(), 4, "five log lines ate the reservation");
  assert_eq!(rows_of(&out, 5), vec!["", "", "building 1/38", "  hello"]);

  // And it holds while the block fills out to the height the plan
  // predicted, which is the frame that would otherwise have jumped.
  let (painted, out) =
    commit(&mut region, nth_frame(2), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert_eq!(region.height(), 4);
  assert_eq!(
    rows_of(&out, 0),
    vec!["building 4/38", "  hello", "  glibc", "  gcc"],
    "a full block should need no padding"
  );

  // And it holds when the lanes collapse at the end of the build, which
  // is the same jump in the other direction.
  let (painted, out) =
    commit(&mut region, nth_frame(3), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert_eq!(region.height(), 4);
  assert_eq!(rows_of(&out, 0), vec!["", "", "", "building 38/38"]);
  assert_eq!(region.reserved(), 4, "the final height moved");
}

#[test]
fn a_plan_that_under_predicted_is_drawn_in_full() {
  // The reservation is a floor and not a ceiling. A block taller than
  // the plan implied is still drawn whole, because truncating a row is
  // not a thing this crate may do to a renderer's content. Recorded as
  // a property rather than left to be discovered: it is the one case
  // where the region does jump, and the cause is the plan rather than
  // the region.
  let mut region = opened_on(&block("one row"));
  assert_eq!(region.reserved(), 1);

  let composer = Changing::over(&["a\nb\nc"]);
  let mut pending = Pending::new();
  let (painted, out) =
    commit(&mut region, nth_frame(0), &mut pending, &composer);

  assert_eq!(painted, Repaint::Written);
  assert_eq!(rows_of(&out, 0), vec!["a", "b", "c"]);
  assert_eq!(region.height(), 3);
  assert_eq!(region.reserved(), 1, "the floor rose to meet the block");
}

#[test]
fn the_log_flows_while_the_plan_is_unknown() {
  // Not a scenario of its own, and it is what makes the gate affordable.
  // Nix evaluates, locks and fetches for several seconds before it knows
  // what it will build; a renderer that held those lines until the plan
  // resolved would be worse than one with no region at all.
  let waiting = granted();
  let mut pending = Pending::new();
  pending.feed("evaluating flake\ncopying input\nhalf a li");

  let mut out = String::new();
  let painted = waiting
    .append(&mut out, &mut pending)
    .expect("a String accepts writes");

  assert_eq!(painted, Repaint::Appended);
  assert_eq!(out, "evaluating flake\ncopying input\n");
  assert!(
    !out.contains(ESC),
    "an unopened region moved the cursor: {out:?}"
  );
  // The same half-written-line discipline as a frame: the tail is not a
  // line and is left where the producer left it.
  assert_eq!(pending.partial(), "half a li");

  // And the region that opens afterwards is the one that was waiting,
  // so the lines already written are not redrawn into the block.
  pending.feed("ne\n");
  let mut region = waiting.open(&block("plan"));
  let composer = Changing::over(&["plan"]);
  let (painted, out) =
    commit(&mut region, nth_frame(0), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert!(out.contains("half a line\n"), "{out:?}");
  assert!(!out.contains("evaluating flake"), "{out:?}");
}

// ---------------------------------------------------------------------------
// Requirement: the region freezes on failure
// ---------------------------------------------------------------------------

#[test]
fn the_crash_frame_is_evidence() {
  // GIVEN a run that fails, with a frame on the screen naming the state
  // it failed in.
  let plan = block("building 7/38\n  hello 00:12");
  let composer = Changing::over(&["building 7/38\n  hello 00:12"]);
  let mut region = opened_on(&plan);
  let mut pending = Pending::new();
  let (painted, drawn) =
    commit(&mut region, nth_frame(0), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert!(drawn.contains("hello 00:12"), "the scene was not set");
  assert_eq!(region.height(), 2);

  // WHEN the region closes.
  let (_, out) = ending(region, &mut pending, &composer, Outcome::Fail);

  // THEN its last frame is left in scrollback: one terminator takes the
  // cursor off the block's last row and the rows become history.
  //
  // Measured on `close` alone, which is where the property lives. Bead
  // xi-uv6i put a catch-up frame in `settle` ahead of this, so a test
  // measuring both halves together would read that frame's erase and
  // conclude this one had started erasing. The property is unchanged and
  // so is the assertion; only what it is pointed at moved.
  assert_eq!(
    out, "\n",
    "the crash frame was not left exactly as it was drawn"
  );
  // Nothing erased, nothing moved, nothing redrawn. Asserted by name as
  // well as by the equality above, because the equality is the kind of
  // assertion a later change weakens without noticing what it gave up.
  assert!(!out.contains(ERASE_LINE), "{out:?}");
  assert!(!out.contains(CURSOR_UP), "{out:?}");
  assert!(!out.contains(ESC), "{out:?}");
  assert!(
    !out.contains("hello 00:12"),
    "the frame was drawn twice: {out:?}"
  );
}

#[test]
fn a_finished_run_takes_its_block_away() {
  // The other branch, so "freeze on failure" is not passed by a `close`
  // that never erases anything. A successful run's block is a progress
  // display for work that is over, and leaving it would park a stale
  // `building 38/38` above the real answer in everybody's scrollback.
  let composer = Changing::over(&["building 38/38\n  one\n  two"]);
  let mut region = opened_on(&block("building 0/38\n  one\n  two"));
  let mut pending = Pending::new();
  let (painted, _) = commit(&mut region, nth_frame(0), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  assert_eq!(region.height(), 3);

  let out = closed(region, &mut pending, &composer, Outcome::Ok);

  // Erased by the same protocol a frame uses, and inside the same
  // bracket: a half-erased block with the cursor hidden is what an
  // operator is left looking at if the transaction is not closed.
  assert!(out.starts_with(SYNC_BEGIN), "{out:?}");
  assert!(out.ends_with(SYNC_END), "{out:?}");
  assert!(out.contains(HIDE_CURSOR), "{out:?}");
  assert!(out.contains(SHOW_CURSOR), "{out:?}");
  assert_eq!(out.matches(ERASE_LINE).count(), 3, "{out:?}");
  assert_eq!(out.matches(CURSOR_UP).count(), 2, "{out:?}");
  assert!(!out.contains('\n'), "a closed run scrolled a blank row in");
}

#[test]
fn only_a_failure_freezes() {
  // The split is `Outcome::is_failure`, so a run that warned erases. The
  // same line the live specification draws for a stall: "the exit code
  // is success, because the build may simply have been slow". A run that
  // warned still answered the question it was asked.
  for outcome in [Outcome::Ok, Outcome::Info, Outcome::Warn, Outcome::Fail] {
    let composer = Changing::over(&["block"]);
    let mut region = opened_on(&block("block"));
    let mut pending = Pending::new();
    let (painted, _) =
      commit(&mut region, nth_frame(0), &mut pending, &composer);
    assert_eq!(painted, Repaint::Written);

    let (settled, out) = ending(region, &mut pending, &composer, outcome);
    if outcome.is_failure() {
      assert_eq!(out, "\n", "{outcome:?} did not freeze its frame");
      // And the catch-up ran, because a frame frozen as evidence has to
      // be the state at the moment of failure. See `Region::settle`.
      assert!(
        settled.contains(ERASE_LINE),
        "{outcome:?} froze a frame without refreshing it: {settled:?}"
      );
    } else {
      assert!(
        out.contains(ERASE_LINE),
        "{outcome:?} left its block on the screen: {out:?}"
      );
      // And nothing was composed in order to be erased a moment later.
      assert!(
        settled.is_empty(),
        "{outcome:?} drew a frame nobody would read: {settled:?}"
      );
    }
  }
}

#[test]
fn closing_drains_the_queue_on_either_outcome() {
  // A line the producer wrote after the last frame is still the
  // producer's output and still has to reach the stream.
  //
  // It used to land *below* the frozen frame on the failure path, out of
  // order, and `Region::close` recorded that as "the ordering this
  // cannot fix": writing it in order would have meant erasing the frame
  // to make room. Bead xi-uv6i's catch-up frame is that erase-and-redraw,
  // drawn for a different reason, and it carries the queue past on its
  // way - so the straggler now scrolls above the refreshed block, which
  // is the order the producer wrote it in. Asserted here rather than
  // left as a happy accident, because it is the kind of improvement a
  // later change reverts without noticing.
  for outcome in [Outcome::Fail, Outcome::Ok] {
    let composer = Changing::over(&["block"]);
    let mut region = opened_on(&block("block"));
    let mut pending = Pending::new();
    let (painted, _) =
      commit(&mut region, nth_frame(0), &mut pending, &composer);
    assert_eq!(painted, Repaint::Written);

    pending.feed("a straggler\nand a tail");
    let (settled, out) = ending(region, &mut pending, &composer, outcome);

    if outcome.is_failure() {
      // Above the block, in the order it was written, and the frame that
      // freezes is the one drawn after it.
      assert!(
        settled.contains("a straggler\n"),
        "{outcome:?} lost the straggler: {settled:?}"
      );
      assert!(
        settled.find("a straggler").unwrap() < settled.find("block").unwrap(),
        "{outcome:?} wrote the straggler below the frame: {settled:?}"
      );
      assert_eq!(out, "\n", "{outcome:?}: {out:?}");
    } else {
      // Success draws no catch-up, so the straggler still arrives after
      // the erase, which is the only place left for it.
      assert!(settled.is_empty(), "{outcome:?}: {settled:?}");
      assert!(out.ends_with("a straggler\n"), "{outcome:?}: {out:?}");
    }
    // Either way the half-written tail stayed behind: a frame containing
    // half a line corrupts both.
    assert_eq!(pending.partial(), "and a tail", "{outcome:?}");
    assert!(pending.queued().is_empty(), "{outcome:?}");
  }
}

#[test]
fn a_retired_region_has_no_frame_to_freeze() {
  // Retirement already erased the block, so there is nothing on the
  // screen that closing could leave behind and no rows it could erase
  // twice. A `\n` here would scroll a blank row into the operator's
  // history for nothing.
  let composer = Changing::over(&["block"]);
  let mut region = opened_on(&block("block"));
  let mut pending = Pending::new();
  pending.feed("whole\nhalf a li");
  let (painted, _) = commit(&mut region, nth_frame(0), &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);

  let overdue = nth_frame(0) + Motion::PARTIAL_GRACE.get();
  let (painted, _) = commit(&mut region, overdue, &mut pending, &composer);
  assert_eq!(painted, Repaint::Appended);
  assert!(matches!(
    region.retirement(),
    Some(Retirement::PartialLine { .. })
  ));
  assert_eq!(region.height(), 0);
  // The plan's height is what the plan asked for, not what is on the
  // screen, so retiring does not rewrite it.
  assert_eq!(region.reserved(), 1);

  let out = closed(region, &mut pending, &composer, Outcome::Fail);
  assert!(out.is_empty(), "a retired region froze something: {out:?}");
}

#[test]
fn closing_before_the_first_frame_writes_nothing() {
  // A run that failed during evaluation: the plan resolved, the region
  // opened, and nothing was ever drawn. There is no last frame, so there
  // is nothing to freeze and no reservation to erase - the rows were
  // reserved, never taken.
  let region = opened_on(&block("four\nrow\nplan\nhere"));
  assert_eq!(region.reserved(), 4);
  assert_eq!(region.height(), 0);

  let mut pending = Pending::new();
  pending.feed("error: attribute missing\n");
  // The composer is never asked: `close` draws the deferred frame only
  // when there is a block on screen to defer, and here there never was
  // one. Asserted by the empty-output expectation below.
  let composer = Changing::over(&["never asked"]);
  let out = closed(region, &mut pending, &composer, Outcome::Fail);

  assert_eq!(out, "error: attribute missing\n");
  assert!(!out.contains(ESC), "{out:?}");
}

// ---------------------------------------------------------------------------
// Where the reservation meets the other four safeguards
// ---------------------------------------------------------------------------

#[test]
fn a_plan_too_tall_for_the_terminal_retires_the_region() {
  // The reservation is judged against the screen, not the block. Without
  // that, a plan predicting thirty lanes on a twenty-four-row terminal
  // would admit its one-row opening block, draw thirty rows, and walk
  // the upward erase six rows off the top of the screen - where `CSI A`
  // clamps and the erase repeats silently on row zero.
  let mut region = opened_on(&block(&"row\n".repeat(30)));
  assert_eq!(region.reserved(), 30);

  let composer = Changing::over(&["building 0/38"]);
  assert_eq!(composer.upcoming().height(), 1, "the block itself fits");

  let mut pending = Pending::new();
  let (painted, out) =
    commit(&mut region, nth_frame(0), &mut pending, &composer);

  assert_eq!(painted, Repaint::Appended);
  assert_eq!(
    region.retirement(),
    Some(Retirement::TooShort {
      needed:    30,
      available: 24,
    }),
    "the fit was judged against the block and not the reservation"
  );
  // Nothing had been drawn, so the retiring commit has nothing to erase.
  assert!(out.is_empty(), "{out:?}");
  assert_eq!(region.height(), 0);
}

#[test]
fn the_erase_still_matches_the_rows_the_last_frame_drew() {
  // The arithmetic `src/region.rs` rests on, re-asserted with a
  // reservation in play because the reservation is a third term in it.
  // A frame that draws `d` rows must be erased by exactly `d` erases,
  // or the block walks up the screen one row per frame while every
  // individual write looks correct.
  let composer =
    Changing::over(&["h", "h\n a", "h\n a\n b\n c\n d", "h\n a", "h"]);
  let mut region = opened_on(&block("h\n a\n b"));
  assert_eq!(region.reserved(), 3);

  let mut pending = Pending::new();
  let mut drew = 0_usize;
  for frame in 0..5_u32 {
    // One log line per frame, so the anchoring reservation is always
    // being spent and the floor is the only thing holding the height.
    pending.feed("a log line\n");
    let (painted, out) =
      commit(&mut region, nth_frame(frame), &mut pending, &composer);
    assert_eq!(painted, Repaint::Written, "frame {frame}");

    assert_eq!(
      out.matches(ERASE_LINE).count(),
      drew,
      "frame {frame} erased something other than what frame {} drew: {out:?}",
      frame.saturating_sub(1)
    );
    if drew > 0 {
      assert_eq!(out.matches(CURSOR_UP).count(), drew - 1, "frame {frame}");
    }

    drew = rows_of(&out, 1).len();
    assert_eq!(
      drew,
      usize::from(region.height()),
      "frame {frame} drew rows it did not claim"
    );
    assert!(drew >= 3, "frame {frame} fell below the plan's height");
  }
}
