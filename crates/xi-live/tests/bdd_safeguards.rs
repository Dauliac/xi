//! The four safeguards, scenario by scenario.
//!
//! Test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-live/spec.md`,
//! verbatim where there is one. The four requirements covered here are
//! the timing half of "Only complete lines are committed", "A frame is
//! composed, re-checked against the terminal size, and retried", "The
//! reserved height is held until freed rows are consumed" and "A region
//! too large for the terminal retires permanently".
//!
//! # What a safeguard test has to do that a protocol test does not
//!
//! Each of the four is a refusal, and a refusal is trivially passed by
//! doing nothing at all. A region that retired on its first frame
//! satisfies "retirement is permanent"; one that never drew satisfies
//! "the block does not drift"; one whose composer is a constant
//! satisfies "a resize is survived" by never resizing. So every test
//! here asserts the live case as well as the refused one: that the
//! region was drawing beforehand, that the composer really did move,
//! that the frame the safeguard let through was the right frame.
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

use xi_design_semantic::{
  AlignedSurface,
  AmbiguousPolicy,
  Capabilities,
  Environment,
  Measure,
  Motion,
  Refusal,
};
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
use xi_view::{Renderer, View, ViewName};

const ESC: char = '\u{1b}';
const SYNC_BEGIN: &str = "\u{1b}[?2026h";
const SYNC_END: &str = "\u{1b}[?2026l";
const HIDE_CURSOR: &str = "\u{1b}[?25l";
const SHOW_CURSOR: &str = "\u{1b}[?25h";
const ERASE_LINE: &str = "\u{1b}[2K";
const ONE_MILLI: Duration = Duration::from_millis(1);
/// When the last frame in `the_grace_is_asked_before_the_repaint_floor`
/// was written, so that the instant under test is inside the floor.
const LAST_FRAME: Duration = Duration::from_millis(200);

/// A roomy terminal, so that nothing retires except where a test means
/// it to.
const fn roomy() -> Terminal {
  Terminal::of(Measure::FALLBACK, 24)
}

// ---------------------------------------------------------------------------
// Composers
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

/// A composer whose terminal never changes and whose block is decided
/// in advance.
///
/// The crate ships no such type on purpose; see `src/terminal.rs`. A
/// test is the one caller for which "the size really is constant" is
/// true, and the tests that need it to move use [`Resizing`] instead.
struct Steady {
  terminal: Terminal,
  block:    Pinned,
  asked:    Cell<usize>,
}

impl Steady {
  const fn new(terminal: Terminal, block: Pinned) -> Self {
    Self {
      terminal,
      block,
      asked: Cell::new(0),
    }
  }

  fn on(drawn: &str) -> Self {
    Self::new(roomy(), block(drawn))
  }
}

impl Composer for Steady {
  fn terminal(&self) -> Terminal {
    self.asked.set(self.asked.get() + 1);
    self.terminal
  }

  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    self.block.clone()
  }
}

/// A composer whose terminal is a different width every time it is
/// asked, and whose block is drawn to whatever width it was handed.
///
/// `widths` is consumed one entry per question, so a test states the
/// sequence of sizes the region will observe across its re-checks. The
/// last entry repeats once the list runs out, which is a window that has
/// stopped moving.
struct Resizing {
  widths: Cell<usize>,
  seen:   Vec<u16>,
  rows:   u16,
}

impl Resizing {
  fn across(seen: &[u16]) -> Self {
    assert!(!seen.is_empty(), "a resizing composer needs a size");
    Self {
      widths: Cell::new(0),
      seen:   seen.to_vec(),
      rows:   24,
    }
  }

  /// How many times the region asked for the size.
  const fn asked(&self) -> usize {
    self.widths.get()
  }
}

impl Composer for Resizing {
  fn terminal(&self) -> Terminal {
    let index = self.widths.get();
    self.widths.set(index + 1);
    let width = *self
      .seen
      .get(index)
      .or_else(|| self.seen.last())
      .expect("a resizing composer has at least one size");
    Terminal::of(Measure::columns(width), self.rows)
  }

  /// The block is drawn to the width it was handed, which is what makes
  /// "the frame is recomposed at the new width" observable: the row is
  /// as many dashes as there are columns.
  fn compose(&self, terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    block(&"-".repeat(usize::from(terminal.columns().get())))
  }
}

// ---------------------------------------------------------------------------
// Scaffolding
// ---------------------------------------------------------------------------

/// Opened on a block of no rows, so it reserves none. These tests are
/// about the four safeguards and not about the plan; an open that
/// reserved rows would raise the floor under every `rows_drawn`
/// assertion below. `bdd_opening.rs` asserts the reservation.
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

fn seed(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  composer: &dyn Composer,
) {
  let (painted, _) = commit(region, at, pending, composer);
  assert_eq!(painted, Repaint::Written, "the scene was not set");
}

/// How many screen rows this frame's block occupies, read off the
/// stream rather than off `region.height()`.
///
/// A frame is the prelude, then `lines` log lines each ending in `\n`,
/// then the block's rows separated by `\n` with none after the last.
/// So the terminators after the prelude number `lines + rows - 1`, and
/// that is the only arithmetic here.
///
/// The limit, stated: the prelude is found by the last `ERASE_LINE`,
/// which is sound because no producer line in this file contains one.
/// A real producer's output can - `ESC[K` is in every one of the six
/// captures in `tests/corpus/` - and `bdd_passthrough.rs` is where such
/// output is fed through; this helper is for frames whose log lines are
/// known.
fn rows_drawn(out: &str, lines: usize) -> u16 {
  let body = out
    .strip_prefix(SYNC_BEGIN)
    .and_then(|rest| rest.strip_prefix(HIDE_CURSOR))
    .and_then(|rest| rest.strip_suffix(SYNC_END))
    .and_then(|rest| rest.strip_suffix(SHOW_CURSOR))
    .expect("a written frame is one transaction");
  let after_prelude = body
    .rfind(ERASE_LINE)
    .map_or(0, |cut| cut + ERASE_LINE.len());
  let terminators = body[after_prelude..].matches('\n').count();
  // `lines + rows - 1 = terminators`, and a frame always draws at least
  // one row here.
  u16::try_from(terminators + 1 - lines)
    .expect("a frame drew more rows than a terminal has")
}

// ---------------------------------------------------------------------------
// Requirement: only complete lines are committed (the timing half)
// ---------------------------------------------------------------------------

#[test]
fn a_half_written_line_forces_a_fallback() {
  // GIVEN a producer that has emitted a line with no terminator
  let mut region = fresh();
  let mut pending = Pending::new();
  let composer = Steady::on("block");
  pending.feed("whole\nhalf a li");
  seed(&mut region, Duration::ZERO, &mut pending, &composer);
  assert!(region.retirement().is_none(), "retired before the grace");
  assert!(
    region.height() > 0,
    "nothing was drawn, so nothing can clear"
  );

  // The region keeps drawing while the grace runs: one millisecond
  // short of it is still a frame, not a retirement.
  let nearly = Motion::PARTIAL_GRACE.get().saturating_sub(ONE_MILLI);
  let (painted, _) = commit(&mut region, nearly, &mut pending, &composer);
  assert_eq!(painted, Repaint::Written, "retired a millisecond early");

  pending.feed("ne");

  // WHEN `partial.grace` elapses
  let (painted, out) = commit(
    &mut region,
    Motion::PARTIAL_GRACE.get(),
    &mut pending,
    &composer,
  );

  // THEN the region clears and reverts to append-only.
  assert_eq!(painted, Repaint::Appended);
  assert!(matches!(
    region.retirement(),
    Some(Retirement::PartialLine { .. })
  ));
  assert_eq!(region.height(), 0, "rows are still reserved after clearing");
  // Cleared: the frame it had drawn was erased, inside a transaction
  // that shows the cursor again. An operator left without a cursor is
  // the one outcome a clearing path must not produce.
  assert!(out.starts_with(SYNC_BEGIN), "{out:?}");
  assert!(out.contains(ERASE_LINE), "{out:?}");
  assert!(out.contains(SHOW_CURSOR), "{out:?}");
  assert!(!out.contains("block"), "the block was redrawn: {out:?}");
  // The half-written line was not written, before or after.
  assert!(!out.contains("half a line"), "{out:?}");
  assert_eq!(pending.partial(), "half a line");

  // Append-only from here: lines keep flowing, with no escape byte of
  // any kind.
  pending.feed(" at last\nand another\n");
  let (painted, out) =
    commit(&mut region, Duration::from_secs(9), &mut pending, &composer);
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(out, "half a line at last\nand another\n");
  assert!(!out.contains(ESC), "{out:?}");
}

#[test]
fn a_tail_that_completes_restarts_the_grace() {
  // The hazard the counter in `Pending` exists for. A producer that
  // ends every frame mid-line - which is what a producer writing faster
  // than 10Hz does - would retire the region within a quarter second of
  // starting if "still half-written" were read as "the same half-written
  // line".
  let mut region = fresh();
  let mut pending = Pending::new();
  let composer = Steady::on("block");

  for frame in 0..40_u64 {
    // Each frame finishes the previous tail and starts a new one, so
    // the tail is never empty at a commit and its text keeps changing.
    pending.feed(&format!("{frame}\nnext "));
    let at = Duration::from_millis(frame * 100);
    let (painted, _) = commit(&mut region, at, &mut pending, &composer);
    assert_eq!(
      painted,
      Repaint::Written,
      "retired at frame {frame}, four seconds into a healthy producer"
    );
  }
  assert!(region.retirement().is_none());

  // And the counter is what made the difference: it moved once per
  // tail, which is the fact the region compared.
  assert_eq!(pending.partial_starts(), 40);

  // A tail that genuinely does stick still retires, so the test above
  // is not passing because the timer is dead.
  pending.feed("stuck");
  let start = Duration::from_secs(4);
  let (painted, _) = commit(&mut region, start, &mut pending, &composer);
  assert_eq!(painted, Repaint::Written);
  let (painted, _) = commit(
    &mut region,
    start + Motion::PARTIAL_GRACE.get(),
    &mut pending,
    &composer,
  );
  assert_eq!(painted, Repaint::Appended);
}

#[test]
fn the_grace_is_asked_before_the_repaint_floor() {
  // The floor refuses a commit inside 100ms and the grace is 250ms, so
  // a caller committing every 20ms observes the tail twelve times
  // before the grace expires and the floor would have swallowed all but
  // two of them. Asking the floor first makes the retirement late by up
  // to one interval, which is a quarter of the grace.
  let mut region = fresh();
  let mut pending = Pending::new();
  let composer = Steady::on("block");
  pending.feed("stuck");
  // The tail is first seen at zero, so its grace expires at 250ms.
  seed(&mut region, Duration::ZERO, &mut pending, &composer);
  seed(
    &mut region,
    Duration::from_millis(200),
    &mut pending,
    &composer,
  );

  // 60ms after the last frame and 260ms after the tail: the floor
  // refuses this instant outright and the grace has expired at it.
  let at = Duration::from_millis(260);
  assert!(at.saturating_sub(LAST_FRAME) < Motion::FRAME_INTERVAL.get());
  assert!(at >= Motion::PARTIAL_GRACE.get());

  let (painted, _) = commit(&mut region, at, &mut pending, &composer);
  assert_eq!(
    painted,
    Repaint::Appended,
    "the floor swallowed the retirement"
  );
}

// ---------------------------------------------------------------------------
// Requirement: a frame is composed, re-checked against the terminal size
// ---------------------------------------------------------------------------

#[test]
fn a_resize_mid_transaction_is_survived() {
  // GIVEN a frame composed at one width
  let mut region = fresh();
  let mut pending = Pending::new();
  // The region asks, composes, asks again. Reading 40 then 60 is a
  // resize between the two statements of one frame; reading 60 twice
  // after it is a window that has stopped moving.
  let composer = Resizing::across(&[40, 60, 60, 60]);

  // WHEN the terminal is resized before the write completes
  let (painted, out) =
    commit(&mut region, Duration::ZERO, &mut pending, &composer);

  // THEN the frame is recomposed at the new width and rewritten.
  assert_eq!(painted, Repaint::Written);
  assert!(out.contains(&"-".repeat(60)), "not recomposed: {out:?}");
  assert!(
    !out.contains(&"-".repeat(61)),
    "composed at a width nobody reported: {out:?}"
  );
  // The 40-column frame was composed and thrown away, not written: a
  // region that wrote the first composition and then the second would
  // also contain sixty dashes.
  assert_eq!(
    out.matches('-').count(),
    60,
    "a discarded composition reached the stream: {out:?}"
  );
  // Two attempts, two questions each.
  assert_eq!(composer.asked(), 4);
}

#[test]
fn a_size_that_never_settles_abandons_the_frame_after_three_attempts() {
  // "up to three attempts". A hand on a window edge changes the size
  // for as long as it is moving, and the answer is to let the next
  // frame try rather than to spin.
  let mut region = fresh();
  let mut pending = Pending::new();
  pending.feed("precious\n");
  // A different width at every question, forever.
  let composer = Resizing::across(&[40, 50, 60, 70, 80, 70, 60, 50]);

  let (painted, out) =
    commit(&mut region, Duration::ZERO, &mut pending, &composer);

  assert_eq!(painted, Repaint::Unsettled);
  assert!(out.is_empty(), "{out:?}");
  // Three attempts and no more, two questions each.
  assert_eq!(composer.asked(), 6);

  // Nothing was consumed and nothing was retired: an unsettled frame
  // costs the caller only the frame.
  assert!(!painted.drained());
  assert_eq!(pending.queued().len(), 1);
  assert!(region.retirement().is_none());
  assert_eq!(region.height(), 0);

  // And the floor was not advanced, so the very next commit may write.
  let settled = Steady::on("block");
  let (painted, out) = commit(
    &mut region,
    Duration::from_millis(1),
    &mut pending,
    &settled,
  );
  assert_eq!(painted, Repaint::Written);
  assert!(out.contains("precious\n"), "{out:?}");
}

// ---------------------------------------------------------------------------
// Requirement: the reserved height is held until freed rows are consumed
// ---------------------------------------------------------------------------

#[test]
fn the_block_does_not_drift() {
  // GIVEN a block that has lost rows because a lane collapsed: four
  // rows become two.
  let mut region = fresh();
  let mut pending = Pending::new();
  let four = Steady::on("a\nb\nc\nd");
  seed(&mut region, Duration::ZERO, &mut pending, &four);
  assert_eq!(region.height(), 4);

  // WHEN the next frame is committed, with no log output to consume the
  // freed rows
  let two = Steady::on("a\nb");
  let (painted, out) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &two);
  assert_eq!(painted, Repaint::Written);

  // THEN the reserved height is unchanged.
  assert_eq!(region.height(), 4);
  // And the rows really were drawn, not merely counted: the block is
  // two rows under two blank ones, so the cursor comes to rest at the
  // bottom of the screen where the next erase expects it.
  assert!(
    out.ends_with(&format!("\n\na\nb{SHOW_CURSOR}{SYNC_END}")),
    "{out:?}"
  );

  // One log line consumes one freed row, and only one.
  pending.feed("one line\n");
  let (_, out) =
    commit(&mut region, Duration::from_secs(2), &mut pending, &two);
  assert_eq!(region.height(), 3);
  assert_eq!(rows_drawn(&out, 1), 3, "{out:?}");
  assert!(out.contains("one line\n\na\nb"), "{out:?}");

  // The last freed row goes with the next line, and the reservation
  // then matches the block.
  pending.feed("another\n");
  let (_, out) =
    commit(&mut region, Duration::from_secs(3), &mut pending, &two);
  assert_eq!(region.height(), 2);
  assert_eq!(rows_drawn(&out, 1), 2, "{out:?}");
  assert!(
    out.ends_with(&format!("another\na\nb{SHOW_CURSOR}{SYNC_END}")),
    "{out:?}"
  );
}

#[test]
fn the_cursor_comes_to_rest_at_the_bottom_of_every_frame() {
  // The property the padding exists to produce, asserted over a run
  // rather than at one shrink. `scrolled + drawn >= reserved` is what
  // keeps the cursor on the bottom row; anything less leaves the block
  // stranded that many rows up, permanently, because the next erase
  // starts from the new resting place.
  //
  // Asserted against the bytes that reached the terminal rather than
  // against `region.height()`, so that bookkeeping agreeing with itself
  // cannot pass this.
  let mut region = fresh();
  let mut pending = Pending::new();
  let shapes = [
    "a\nb\nc\nd\ne",
    "a\nb",
    "a",
    "a\nb\nc",
    "a",
    "a\nb\nc\nd",
    "a",
    "a",
  ];
  let logs = [0_usize, 0, 0, 2, 0, 1, 0, 9];

  for (frame, (drawn, lines)) in shapes.iter().zip(logs).enumerate() {
    let reserved = region.height();
    for line in 0..lines {
      pending.feed(&format!("frame {frame} line {line}\n"));
    }
    let composer = Steady::on(drawn);
    let (painted, out) = commit(
      &mut region,
      Duration::from_secs(frame as u64),
      &mut pending,
      &composer,
    );
    assert_eq!(painted, Repaint::Written);

    let rows = rows_drawn(&out, lines);
    let scrolled = u16::try_from(lines).unwrap();
    assert!(
      scrolled + rows >= reserved,
      "frame {frame}: {scrolled} log lines and {rows} block rows do not fill \
       the {reserved} rows the region had reserved, so the block is {} rows \
       off the bottom from here on: {out:?}",
      reserved - scrolled - rows
    );
    assert_eq!(
      region.height(),
      rows,
      "frame {frame}: the region reserved a different number of rows than it \
       drew: {out:?}"
    );
  }
}

#[test]
fn a_block_that_grows_reserves_the_rows_it_drew() {
  // The other direction, so the anchoring is not a `max` that only ever
  // goes up. Growing takes effect at once: there is nothing to hold.
  let mut region = fresh();
  let mut pending = Pending::new();
  seed(&mut region, Duration::ZERO, &mut pending, &Steady::on("a"));
  assert_eq!(region.height(), 1);
  let (_, out) = commit(
    &mut region,
    Duration::from_secs(1),
    &mut pending,
    &Steady::on("a\nb\nc"),
  );
  assert_eq!(region.height(), 3);
  assert!(
    out.ends_with(&format!("a\nb\nc{SHOW_CURSOR}{SYNC_END}")),
    "{out:?}"
  );
}

// ---------------------------------------------------------------------------
// Requirement: a region too large for the terminal retires permanently
// ---------------------------------------------------------------------------

#[test]
fn retirement_is_permanent_not_per_frame() {
  // GIVEN a terminal narrower than the block's minimum. The block is
  // forty columns; the terminal is twenty.
  let mut region = fresh();
  let mut pending = Pending::new();
  let wide_block = block(&"-".repeat(40));
  let narrow =
    Steady::new(Terminal::of(Measure::columns(20), 24), wide_block.clone());

  // It was a live region first: a test that retired on frame one would
  // pass this scenario by never having worked.
  let roomy_composer = Steady::new(roomy(), wide_block);
  seed(&mut region, Duration::ZERO, &mut pending, &roomy_composer);
  assert!(region.height() > 0);

  // WHEN the region retires
  let (painted, out) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &narrow);
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(
    region.retirement(),
    Some(Retirement::TooNarrow {
      needed:    40,
      available: 20,
    })
  );
  assert!(
    out.contains(ERASE_LINE),
    "the block was not cleared: {out:?}"
  );
  assert!(out.contains(SHOW_CURSOR), "{out:?}");
  assert!(!out.contains('-'), "the block was redrawn: {out:?}");

  // THEN it does not reappear later in the same run, however roomy the
  // terminal becomes.
  for second in 2..12_u64 {
    pending.feed(&format!("line {second}\n"));
    let (painted, out) = commit(
      &mut region,
      Duration::from_secs(second),
      &mut pending,
      &roomy_composer,
    );
    assert_eq!(painted, Repaint::Appended, "the region came back");
    assert_eq!(out, format!("line {second}\n"));
    assert!(
      !out.contains(ESC),
      "an escape byte after retirement: {out:?}"
    );
  }
  assert_eq!(region.height(), 0);
  // The composer was never asked to draw again either: a retired region
  // does not compose a frame it will not write.
  assert_eq!(
    roomy_composer.asked.get(),
    2,
    "the retired region kept measuring the terminal"
  );
}

#[test]
fn ambiguous_width_doubling_triggers_the_same_path() {
  // GIVEN a terminal configured for double-width ambiguity
  let mut region = fresh();
  let mut pending = Pending::new();
  // A box-drawing row, which is what an aligned surface is made of.
  let drawn = "\u{2500}\u{2500}\u{2500}";
  let ordinary = Steady::new(roomy(), block(drawn));
  seed(&mut region, Duration::ZERO, &mut pending, &ordinary);
  assert!(region.retirement().is_none());

  let doubling =
    Steady::new(roomy().under(AmbiguousPolicy::TwoCells), block(drawn));

  // WHEN it is detected
  let (painted, _) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &doubling);

  // THEN the aligned surfaces retire by the same mechanism.
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(region.retirement(), Some(Retirement::AmbiguityDoubles));

  // "The same mechanism" is the claim, so it is asserted and not
  // asserted-adjacent: `xi-design-semantic` already refuses this row for this
  // reason, and the region's answer is that refusal one level up rather
  // than a second opinion about ambiguity.
  assert_eq!(
    AlignedSurface::under(AmbiguousPolicy::TwoCells).admit(drawn),
    Err(Refusal::AmbiguityDoubles)
  );
  assert!(
    AlignedSurface::under(AmbiguousPolicy::OneCell)
      .admit(drawn)
      .is_ok()
  );

  // And it is permanent here too, which is the half of "the same path"
  // that is about this crate rather than about width.
  let (painted, _) =
    commit(&mut region, Duration::from_secs(2), &mut pending, &ordinary);
  assert_eq!(painted, Repaint::Appended);
}

#[test]
fn a_block_that_fills_the_screen_retires_rather_than_erase_off_the_top() {
  // A block as tall as the terminal leaves no row for the log, and the
  // upward erase would walk past row zero, where `CSI A` clamps instead
  // of wrapping: the erase then repeats on the top row and the frame is
  // drawn into the wreckage.
  let mut region = fresh();
  let mut pending = Pending::new();
  let tall: String = (0..8)
    .map(|n| format!("row {n}"))
    .collect::<Vec<_>>()
    .join("\n");
  let short = Steady::new(Terminal::of(Measure::FALLBACK, 8), block(&tall));

  let (painted, _) = commit(&mut region, Duration::ZERO, &mut pending, &short);
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(
    region.retirement(),
    Some(Retirement::TooShort {
      needed:    8,
      available: 8,
    })
  );

  // One row taller and the same block fits, so the boundary is where it
  // is claimed to be rather than anywhere at all.
  let mut taller = fresh();
  let roomier = Steady::new(Terminal::of(Measure::FALLBACK, 9), block(&tall));
  let (painted, _) =
    commit(&mut taller, Duration::ZERO, &mut pending, &roomier);
  assert_eq!(painted, Repaint::Written);
  assert!(taller.retirement().is_none());
}

#[test]
fn a_terminal_that_loses_rows_retires_on_the_reservation_not_the_block() {
  // Where "retires permanently" and "the reserved height is held" meet,
  // and the frame that falls between them is drawn off the top of the
  // screen. A six-row block on an eight-row terminal is fine. The window
  // is then dragged down to five rows and the lane collapses, so the
  // block is two rows - which fits five comfortably - while the region
  // is still holding the four rows the log has not consumed. It would
  // draw six on a screen with five, and the upward erase would walk past
  // row zero, where `CSI A` clamps rather than wrapping: the erase
  // repeats on the top row and the frame is written into the wreckage.
  //
  // Judged on the block alone this frame is admitted, which is why the
  // fit is judged on what the region will occupy.
  let mut region = fresh();
  let mut pending = Pending::new();
  let six = Steady::new(
    Terminal::of(Measure::FALLBACK, 8),
    block("a\nb\nc\nd\ne\nf"),
  );
  seed(&mut region, Duration::ZERO, &mut pending, &six);
  assert_eq!(region.height(), 6);

  let shrunk = Steady::new(Terminal::of(Measure::FALLBACK, 5), block("a\nb"));
  // The block on its own fits: this is the admission that would have
  // been granted, spelled out so the test is about the difference rather
  // than about retiring in general.
  assert!(shrunk.terminal.admits(&block("a\nb"), 2).is_ok());

  let (painted, _) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &shrunk);
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(
    region.retirement(),
    Some(Retirement::TooShort {
      needed:    6,
      available: 5,
    })
  );

  // And once the log has consumed the freed rows the same block and the
  // same terminal are fine, so the rule is about the reservation and not
  // about the window having shrunk at all.
  let mut other = fresh();
  let mut queued = Pending::new();
  seed(&mut other, Duration::ZERO, &mut queued, &six);
  for line in 0..4 {
    queued.feed(&format!("line {line}\n"));
  }
  let (painted, _) =
    commit(&mut other, Duration::from_secs(1), &mut queued, &shrunk);
  assert_eq!(painted, Repaint::Written);
  assert_eq!(other.height(), 2);
}

#[test]
fn a_retirement_says_which_one_it_was() {
  // The reason is kept rather than collapsed to a boolean, because the
  // four want different things said to an operator wondering where the
  // block went.
  let reasons = [
    Retirement::TooNarrow {
      needed:    120,
      available: 80,
    },
    Retirement::TooShort {
      needed:    24,
      available: 24,
    },
    Retirement::AmbiguityDoubles,
    Retirement::PartialLine {
      grace: Motion::PARTIAL_GRACE.get(),
    },
  ];
  let mut said: Vec<String> = Vec::new();
  for reason in reasons {
    let text = reason.to_string();
    assert!(
      !text.is_empty() && text.is_ascii(),
      "a retirement reason an operator cannot read: {text:?}"
    );
    assert!(
      said.iter().all(|other| *other != text),
      "two reasons say the same thing: {text:?}"
    );
    said.push(text);
  }
  // The numbers are in the sentence, not only in the variant: "the
  // block needs 120 columns and the terminal has 80" is actionable and
  // "too narrow" is not.
  assert!(
    said[0].contains("120") && said[0].contains("80"),
    "{said:?}"
  );
  assert!(said[3].contains("250"), "{said:?}");
}

// ---------------------------------------------------------------------------
// The safeguards against each other
// ---------------------------------------------------------------------------

#[test]
fn a_retired_region_asks_for_nothing_and_writes_no_escape_byte() {
  // The four safeguards share one outcome, and the outcome is the thing
  // an operator sees. Whichever of them fired, what follows is a
  // program that never had a region: no size question, no composition,
  // no escape sequence, and the producer's lines in order.
  for which in 0..3_u8 {
    let mut region = fresh();
    let mut pending = Pending::new();
    let composer = match which {
      0 => Steady::new(Terminal::of(Measure::columns(2), 24), block("wide")),
      1 => Steady::new(Terminal::of(Measure::FALLBACK, 2), block("a\nb")),
      _ => {
        Steady::new(roomy().under(AmbiguousPolicy::TwoCells), block("\u{2500}"))
      },
    };
    let (painted, out) =
      commit(&mut region, Duration::ZERO, &mut pending, &composer);
    assert_eq!(painted, Repaint::Appended, "case {which}");
    // Nothing was on the screen yet, so there was nothing to clear and
    // not one byte was written.
    assert!(out.is_empty(), "case {which}: {out:?}");
    assert!(region.is_retired(), "case {which}");

    let asked = composer.asked.get();
    pending.feed("a\nb\n");
    let (painted, out) =
      commit(&mut region, Duration::from_secs(1), &mut pending, &composer);
    assert_eq!(painted, Repaint::Appended, "case {which}");
    assert_eq!(out, "a\nb\n", "case {which}");
    assert_eq!(
      composer.asked.get(),
      asked,
      "case {which}: a retired region measured the terminal"
    );
  }
}

#[test]
fn an_unsettled_frame_is_not_a_retirement() {
  // The one refusal here that is temporary. Conflating it with the
  // three that are permanent would cost an operator their live region
  // for the rest of a build because they dragged a window edge.
  let mut region = fresh();
  let mut pending = Pending::new();
  let moving = Resizing::across(&[40, 50, 60, 70, 80, 90]);
  let (painted, _) = commit(&mut region, Duration::ZERO, &mut pending, &moving);
  assert_eq!(painted, Repaint::Unsettled);
  assert!(!region.is_retired());
  assert_eq!(region.retirement(), None);
}

#[test]
fn a_coloured_block_is_judged_by_what_it_draws_not_by_what_it_carries() {
  // SCENARIO: the block fits the pane, and every escape byte in it is
  // counted as if it printed.
  //
  // Bead xi-dqc4. The fit check measured raw rows, and an SGR sequence is
  // one zero-width `ESC` followed by printable ASCII, so a coloured glyph
  // measured fourteen cells. It went unnoticed because the root selected
  // `Plain`, which writes no escape, so no row the check ever saw could
  // contain one. The root now selects `Line`, and `Line` opens the block
  // with a dim band rule.

  // GIVEN a block whose widest row draws in 10 columns and carries the
  // exact sequence `xi-design-component::sgr` writes for a 256-colour ink
  let coloured = block("\u{1b}[38;5;240m\u{2500}\u{1b}[0m building\n");
  let pane = Terminal::of(Measure::columns(20), 24);

  // WHEN the terminal is asked whether it admits it
  // THEN it does, because 10 is fewer than 20
  assert_eq!(pane.admits(&coloured, 3), Ok(()));

  // AND the negative control: the same row without its colour was always
  // admitted, so the assertion above is about the escapes and not about
  // the width.
  assert_eq!(pane.admits(&block("\u{2500} building\n"), 3), Ok(()));

  // AND a block that genuinely does not fit is still refused, so the fix
  // did not turn the check off. 25 drawn columns against 20.
  assert!(matches!(
    pane.admits(
      &block("\u{1b}[38;5;240m-------------------------\u{1b}[0m\n"),
      3
    ),
    Err(Retirement::TooNarrow {
      needed:    25,
      available: 20,
    })
  ));
}
