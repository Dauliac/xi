//! The commit protocol, and the four safeguards around it.
//!
//! > "Each frame, inside one synchronised-update transaction, the
//! > renderer erases the block upward line by line, writes the complete
//! > pending log lines so they scroll naturally, then redraws the block
//! > at the bottom. A DECSTBM scroll region MUST NOT be used."
//!
//! # The cursor invariant, which everything here depends on
//!
//! Between commits the cursor rests **at the end of the last row of the
//! block**, because the block is drawn with no trailing newline. That is
//! not an incidental detail, it is the only position this crate can
//! start from: erasing upward needs to know where it is, and the
//! alternative - an absolute cursor position - would require knowing the
//! screen height, which nothing in this ladder reads.
//!
//! It also decides what a commit costs. From that resting place the
//! sequence is a carriage return, `height` erases with `height - 1`
//! cursor-ups between them, the log lines, and the block. No query, no
//! round trip, nothing that waits for the terminal to answer.
//!
//! # Why erase-and-rewrite rather than a scroll region
//!
//! DECSTBM pins a scrolling area and leaves the rows outside it alone,
//! which is the obvious way to do this and is wrong for two reasons that
//! only show up later. It is global terminal state: a program that dies
//! between setting it and resetting it leaves the operator's shell
//! scrolling in a box. And the rows outside the region never enter
//! scrollback, so the build log the operator wants to scroll back to is
//! the one thing a scroll region guarantees they cannot have. Erasing
//! and rewriting costs a redraw per frame and keeps every log line in
//! the terminal's own history, which is where "the crash frame is
//! evidence" gets to be true.
//!
//! # Why the floor is here and not beside here
//!
//! "Frames MUST NOT be committed more often than `frame.interval`" is a
//! rule about commits, so it lives in the thing that commits. A
//! `Cadence` type the caller was trusted to consult first would be a
//! rule a caller can simply not consult, which is the same shape as the
//! layering rule this whole change exists because nothing enforced.
//!
//! # The four safeguards, and the order they are asked in
//!
//! Task 6.2's four are not independent checks that happen to share a
//! function. They are asked in one order and the order is load-bearing.
//!
//! 1. **Retirement is permanent**, so it is asked first and it is the whole
//!    answer. A retired region is append-only for the rest of the run; nothing
//!    below this point runs again, which is what makes "it does not reappear
//!    later in the same run" a property of the control flow rather than of a
//!    flag every branch remembers to check.
//! 2. **Partial-line grace** is asked before the repaint floor, because it is
//!    not a repaint. A tail that outlives `partial.grace` has to retire the
//!    region on the first commit that notices, and putting the floor first
//!    would let a caller committing every 20ms observe the tail only every
//!    100ms and retire late by up to one interval.
//! 3. **The repaint floor**, which is the cheapest refusal and the one that
//!    happens most, so everything above it is a check and everything below it
//!    is work.
//! 4. **Resize re-check**, which is where the work starts: compose, ask the
//!    terminal again, and only keep a block composed at a size that was still
//!    true after composing it.
//! 5. **Height anchoring**, last, because it is arithmetic over what the
//!    previous four decided: how many rows were drawn before, how many lines
//!    are about to scroll, and how many rows the new block wants.
//!
//! Two of these could plausibly be written in the other order and both
//! of those orders are wrong in a way only a test catches. The floor
//! before the grace retires late, by up to one interval, on a caller
//! that commits faster than the floor allows;
//! `the_grace_is_asked_before_the_repaint_floor` pins that one. The
//! grace before the retirement check calls `retire` on an
//! already-retired region and overwrites the reason it retired for,
//! which is the one piece of state here a caller is told about. The
//! order is written down because neither mistake shows up in a frame.
//!
//! # Why the block is held at its old height
//!
//! > "Shrinking the block immediately lets it drift off the bottom of
//! > the screen."
//!
//! The arithmetic, once, because the symptom is a block one row off the
//! bottom and the cause is three terms. Call `d` the rows the last frame
//! drew, which is [`Region::height`]. The cursor rests at the end of the
//! block's last row, which is the bottom of the screen. The erase walks
//! up `d - 1` rows and leaves the cursor at the top of the erased area,
//! which is `d - 1` rows above the bottom. Writing `n` log lines moves
//! down `n`, writing `h` block rows moves down `h - 1`. The cursor ends
//! back at the bottom only when `n + h` equals `d`.
//!
//! So a block that shrinks from four rows to two, in a frame with no log
//! output, finishes two rows above the bottom and stays there: the next
//! erase starts from the new resting place and the whole region has
//! moved up two rows for good. Holding the old `d` means drawing `d - n`
//! rows when the block wants fewer, the surplus being blank rows above
//! it, so the block stays welded to the bottom and the freed rows are
//! given up one per log line as the log consumes them.
//! `tests/bdd_safeguards.rs` asserts `n + drawn >= d` over every frame
//! rather than asserting the padding, because the inequality is the
//! property and the padding is one way to get it.
//!
//! # Two reservations, which are not the same number
//!
//! The paragraph above is about rows the block *gave back* and the log
//! has not spent yet. [`Region::reserved`] is a different reservation
//! with a different lifetime: the height the plan asked for at open,
//! held for the whole run. The first decays by one per log line and is
//! gone within a frame or two; the second never moves.
//!
//! Both are floors on the same frame, so a commit takes whichever is
//! higher and the block's own height when it is higher than either.
//! Keeping them as one field was tried and is wrong in the direction
//! that matters: a single number that the log can spend down is a final
//! height the log erodes, and the block then drifts upward over a build
//! exactly as it would with no anchoring at all. `src/opening.rs`
//! carries the argument for the second one.
//!
//! # Where a region's life ends
//!
//! Three ways, and only one of them is a failure of the region.
//! [`Region::retire`] is the safeguards' exit: the terminal stopped
//! being able to hold a block, so the block goes and the log carries on.
//! [`Region::settle`] and [`Closing::close`] are the run's exit, and the
//! second is the one that takes an
//! [`Outcome`], because a frame left on the screen is either evidence or
//! litter depending on whether what it describes went wrong. The third
//! is a process that dies without reaching either, and it is why this
//! module emits `CSI ? 25 h` inside every bracket it opens rather than
//! once at the end.

use core::{fmt, time::Duration};

use xi_design_semantic::Motion;
use xi_view::Outcome;

use crate::{
  csi,
  pending::{LogLine, Pending},
  pinned::Pinned,
  retirement::Retirement,
  stall::Stall,
  terminal::{Composer, Terminal},
};

/// How many times a frame is composed before the attempt is abandoned.
///
/// > "The renderer MUST re-check the size and retry, up to three times."
///
/// Three, from the requirement. A fourth would not help: a terminal
/// being resized by a hand on a window edge changes size for as long as
/// the hand is moving, and the answer to that is to abandon this frame
/// and let the next one try, not to spin. Abandoning costs nothing,
/// because the queue is untouched and the floor is not advanced.
const ATTEMPTS: u8 = 3;

/// What a call to [`Region::commit`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use = "a frame the region refused still has to be recommitted later, \
              and a caller that ignores this will not know to"]
pub enum Repaint {
  /// A frame was written and the queue drained.
  Written,
  /// Less than `frame.interval` had passed. Nothing was written and the
  /// queue is untouched.
  Floored,
  /// The terminal's size changed under every one of [`ATTEMPTS`]
  /// compositions. Nothing was written and the queue is untouched, so
  /// the next commit starts from where this one gave up.
  ///
  /// Not a retirement: a window being dragged settles, and a region that
  /// retired because somebody resized their terminal would be gone for
  /// the rest of a build over a gesture that lasted a second.
  Unsettled,
  /// No block was drawn. The queue was written as plain lines with no
  /// cursor movement and no escape byte of any kind.
  ///
  /// Returned by every commit from the retiring one onward, so a caller
  /// cannot distinguish "retired just now" from "retired a minute ago"
  /// by the return value, which is deliberate: there is nothing
  /// different to do about them. [`Region::retirement`] says why, once.
  ///
  /// Also what [`Unopened::append`](crate::Unopened::append) returns,
  /// for the same reason in the other direction: before the plan is
  /// known and after the region has given up are different situations
  /// for the renderer and the same situation for the stream.
  Appended,
}

impl Repaint {
  /// Whether a frame was drawn.
  ///
  /// False for [`Appended`](Self::Appended), which writes log lines but
  /// no block. "Bytes reached the stream" is a different question and
  /// [`drained`](Self::drained) is the one that answers it.
  #[must_use]
  pub const fn wrote(self) -> bool {
    matches!(self, Self::Written)
  }

  /// Whether the pending queue was consumed.
  ///
  /// The one a caller needs: on `false` the lines are still queued and
  /// will be written by a later commit, so there is nothing to do about
  /// it; on `true` they are gone from the queue and in the stream.
  #[must_use]
  pub const fn drained(self) -> bool {
    matches!(self, Self::Written | Self::Appended)
  }
}

/// The synchronised-update bracket a frame writes around itself, or the
/// absence of one.
///
/// # Why this is a type and not an `if` at each of the four sites
///
/// `CSI ? 2026 h` and `CSI ? 2026 l` are written at four places - a
/// frame, a retirement's erase, a successful close's erase, and nothing
/// else - and the hazard they guard against is a transaction that opens
/// and never closes. Four pairs of `if self.synchronised` is four
/// chances to write the `h` behind a condition and the `l` outside it,
/// and the symptom of getting it wrong is a terminal frozen mid-update
/// on somebody else's machine.
///
/// So the condition is asked once, when the region is granted, and the
/// answer is a value both ends read. [`begin`](Self::begin) and
/// [`end`](Self::end) cannot disagree because there is nothing left for
/// them to disagree about.
///
/// # Why a region holds one at all
///
/// It did not, until bead xi-9o4y. The markers were unconditional and
/// that was sound while the cascade granted
/// [`Redraw::Allowed`](xi_design_semantic::Redraw) only above
/// [`Tier::Synchronised`](xi_design_semantic::Tier), so a region could
/// not exist below Tier 2 and the question could not arise. Relaxing the
/// redraw gate to "a tty that is not `dumb`" retires that argument:
/// `xterm-256color` now gets a region at Tier 1 and must not be sent a
/// private mode its tier says it does not advertise.
///
/// The markers carry no content either way - a terminal that ignores
/// them loses the absence of flicker and nothing else - so this is not a
/// fallback path. It is one hint, withheld from terminals that never
/// claimed to read it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bracket(bool);

impl Bracket {
  /// A bracket that writes its markers, or one that writes nothing.
  pub(crate) const fn of(synchronised: bool) -> Self {
    Self(synchronised)
  }

  /// Open the transaction, when there is one to open.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns.
  fn begin(self, out: &mut dyn fmt::Write) -> Result<(), fmt::Error> {
    if self.0 {
      out.write_str(csi::SYNC_BEGIN)?;
    }
    Ok(())
  }

  /// Close it, on exactly the condition [`begin`](Self::begin) opened
  /// it.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns.
  fn end(self, out: &mut dyn fmt::Write) -> Result<(), fmt::Error> {
    if self.0 {
      out.write_str(csi::SYNC_END)?;
    }
    Ok(())
  }
}

/// A live region at the bottom of a terminal.
///
/// Holds how many rows it has reserved, so it knows how many to erase
/// and how far the block may shrink; when it last drew them, so it can
/// refuse to draw again too soon; which half-written line it is timing,
/// if any; whether the terminal advertised synchronised output, which
/// decides whether a frame brackets itself; and whether it has retired,
/// which is the one piece of state here that never changes back.
///
/// Deliberately **not** `Clone`. Every one of those facts is a claim
/// about a physical area of somebody's screen, and two copies of them
/// drift the moment either is committed: the stale copy then erases the
/// wrong number of rows, and the first symptom is a block that walks up
/// the screen a row at a time. A second copy would also hold its own
/// `last`, which is a repaint floor the producer can reset by cloning,
/// and its own `retired`, which is a permanent retirement the producer
/// can undo by cloning.
#[derive(Debug)]
pub struct Region {
  height:   u16,
  reserved: u16,
  interval: Duration,
  grace:    Duration,
  hint:     Duration,
  last:     Option<Duration>,
  partial:  Option<(u64, Duration)>,
  quiet:    Option<(u64, Duration)>,
  spoken:   Option<LogLine>,
  retired:  Option<Retirement>,
  bracket:  Bracket,
}

impl Region {
  /// A region that has not opened yet.
  ///
  /// Not public, and that is the whole of "the region MUST NOT open
  /// before the plan is known": the only way to reach a `Region` is
  /// [`Unopened::open`](crate::Unopened::open), which needs the block
  /// the resolved plan draws. `src/opening.rs` carries the argument,
  /// and [`Unopened::new`](crate::Unopened::new) carries the capability
  /// gate that used to be here.
  ///
  /// `bracket` comes from the same `Capabilities` as that gate, read
  /// once there and carried here. It is an argument rather than a field
  /// a caller sets afterwards for the reason the height is a block: a
  /// region that could be told its bracket later is a region that has
  /// committed a frame before being told.
  pub(crate) const fn fresh(bracket: Bracket) -> Self {
    Self {
      height: 0,
      reserved: 0,
      interval: Motion::FRAME_INTERVAL.get(),
      grace: Motion::PARTIAL_GRACE.get(),
      hint: Motion::STALL_HINT.get(),
      last: None,
      partial: None,
      quiet: None,
      spoken: None,
      retired: None,
      bracket,
    }
  }

  /// Hold `rows` for the rest of the run. Called once, at open.
  pub(crate) const fn reserve(&mut self, rows: u16) {
    self.reserved = rows;
  }

  /// How many rows are on the screen, and therefore how many the next
  /// commit erases.
  ///
  /// Three numbers meet here and they are not the same one. It is at
  /// least [`reserved`](Self::reserved) while the region is live; it is
  /// more than the block's own height whenever a lane has collapsed and
  /// the log has not yet consumed the freed rows; and it is zero once
  /// the region has retired, because a retired region has erased its
  /// block and owns no rows at all.
  #[must_use]
  pub const fn height(&self) -> u16 {
    self.height
  }

  /// The final height, fixed when the region opened and never lowered.
  ///
  /// > "The region ... MUST open at its final height so nothing below it
  /// > jumps."
  ///
  /// The fewest rows a frame may draw. A block that collapses below it
  /// is padded with blank rows above rather than letting the region
  /// shrink, so the log does not jump up when a derivation finishes and
  /// back down when the next one starts. A block taller than it is still
  /// drawn in full; `src/opening.rs` says why this is a floor and not a
  /// ceiling.
  ///
  /// Unchanged by retirement. It is what the plan asked for rather than
  /// what is on the screen, and [`height`](Self::height) is the one that
  /// answers the second question.
  #[must_use]
  pub const fn reserved(&self) -> u16 {
    self.reserved
  }

  /// Why this region retired, or `None` while it is still live.
  ///
  /// Once this is `Some` it stays `Some` and keeps the same value. There
  /// is no method that clears it, which is the whole of "retirement is
  /// permanent, not per frame": a block that flickers in and out is
  /// worse than one that is absent, so the condition is not re-tested
  /// on a later frame that might happen to pass it.
  #[must_use]
  pub const fn retirement(&self) -> Option<Retirement> {
    self.retired
  }

  /// Whether this region has retired.
  #[must_use]
  pub const fn is_retired(&self) -> bool {
    self.retired.is_some()
  }

  /// Write one frame, if the floor admits it and the terminal still
  /// fits it.
  ///
  /// `at` is time elapsed since the region opened, supplied by the
  /// caller because nothing below the composition root reads a clock -
  /// the same reason
  /// [`Environment`](xi_design_semantic::Environment) is a value rather than a
  /// call to `std::env`. It is required to advance; a value that does
  /// not is treated as too soon, so a caller holding a clock that
  /// jumped backwards gets a skipped frame rather than a torn one.
  ///
  /// `composer` is the terminal's size and the block drawn for it, for
  /// the same reason in the other direction: nothing below the
  /// composition root reads an `ioctl` either. It is asked for the size
  /// twice per attempt, which is what makes the resize re-check
  /// possible at all. See [`crate::terminal`].
  ///
  /// On [`Repaint::Written`] and [`Repaint::Appended`] the whole of
  /// `pending`'s completed queue has been consumed and the half-written
  /// tail left where it was. On [`Repaint::Floored`] and
  /// [`Repaint::Unsettled`] nothing was written and nothing consumed.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns. A partial write leaves the
  /// cursor wherever the stream stopped, which no code here can repair
  /// and which the caller cannot either; the region is unusable after
  /// one and `xi-live` says so rather than pretending to recover.
  pub fn commit(
    &mut self,
    out: &mut dyn fmt::Write,
    at: Duration,
    pending: &mut Pending,
    composer: &dyn Composer,
  ) -> Result<Repaint, fmt::Error> {
    // 1. Retirement is permanent. Nothing below this line runs again.
    if self.is_retired() {
      return append(out, pending);
    }

    // 2. The silence timer, below the retirement check and above everything
    //    else that can return early. Below, because a retired region has no row
    //    for a marker to appear in and asks its composer for nothing at all.
    //    Above, because this is the one step here that must run on every commit
    //    rather than on every frame: a floored commit writes nothing and is
    //    still an observation that the producer said nothing.
    let stall = self.observe_silence(at, pending);

    // 3. The grace timer, before the floor, because retiring is not a repaint
    //    and must not be rate-limited by one.
    if let Some(expired) = self.overdue_partial(at, pending) {
      return self.retire(out, pending, expired);
    }

    // 4. The repaint floor.
    if !self.admits(at) {
      return Ok(Repaint::Floored);
    }

    // 5 onward is the work, and it is in `frame` so that `close` can ask
    // for one without going past the floor. See `frame`.
    self.frame(out, at, pending, composer, stall.as_ref())
  }

  /// Steps 5 and 6: compose at a size that held still, and draw.
  ///
  /// Split out of [`commit`](Self::commit) so that [`close`](Self::close)
  /// can draw the frame the floor deferred. The floor stays in `commit`,
  /// which is where this module says it belongs: "a rule about commits,
  /// so it lives in the thing that commits". `close` is not a commit; it
  /// is the end of the region, and there is no later frame for a floor
  /// to protect.
  fn frame(
    &mut self,
    out: &mut dyn fmt::Write,
    at: Duration,
    pending: &mut Pending,
    composer: &dyn Composer,
    stall: Option<&Stall>,
  ) -> Result<Repaint, fmt::Error> {
    // Compose, and keep only a block composed at a size that was still
    // the size afterwards.
    let Some((terminal, block)) = settled(composer, stall) else {
      return Ok(Repaint::Unsettled);
    };

    // The rows the frame will occupy, which is the block's height only when
    // the region is holding no reservation. The fit is judged against this
    // and not against the block, because a terminal that lost rows while the
    // block was shrinking fits the block and does not fit the region. See
    // [`Terminal::admits`](crate::Terminal::admits).
    let scrolled = u16::try_from(pending.queued().len()).unwrap_or(u16::MAX);
    let occupies = self.occupancy(scrolled, block.height());

    if let Err(why) = terminal.admits(&block, occupies) {
      return self.retire(out, pending, why);
    }

    self.draw(out, at, pending, &block, occupies)
  }

  /// Whether a catch-up frame is worth drawing before closing.
  ///
  /// Three refusals, and two of them were found by tests that already
  /// existed rather than by reasoning about it here.
  ///
  /// **A retired region**, asked first, exactly as [`commit`](Self::commit)
  /// asks it first and for the same reason: a retired region is
  /// append-only for the rest of the run and [`frame`](Self::frame) does
  /// not know that, so composing would redraw a block the safeguards
  /// have already taken away.
  ///
  /// **A region that never drew.** `height == 0` is a run that failed
  /// while the plan was still resolving: the rows were reserved and
  /// never taken. There is no frame to be stale, so a catch-up here
  /// would not refresh evidence, it would invent it - a first frame
  /// drawn at the moment of death, describing a build that never
  /// started. `closing_before_the_first_frame_writes_nothing` caught
  /// that, and it was wrong in the worst direction: the block it drew
  /// was composed from a composer the test had declared would never be
  /// asked.
  ///
  /// **Success.** The block is about to be erased, so composing one in
  /// order to erase it is a transaction with no reader, and it is not
  /// invisible: `a_finished_run_takes_its_block_away` counts
  /// transactions and saw six where three were expected. This is also
  /// the reason the outcome is an argument here rather than only on
  /// [`Closing::close`]. Refreshing a frame nobody will read is the
  /// definition of work that should not be done.
  const fn wants_catching_up(&self, outcome: Outcome) -> bool {
    outcome.is_failure() && !self.is_retired() && self.height > 0
  }

  /// Draw the frame the floor deferred, and hand back the only thing
  /// that can end the region.
  ///
  /// Bead xi-uv6i. The repaint floor refuses frames for up to
  /// `frame.interval` at a time, and [`Repaint::Floored`] says in its
  /// own `must_use` what that obliges a caller to do: "a frame the
  /// region refused still has to be recommitted later, and a caller
  /// that ignores this will not know to". Both drivers in the
  /// composition root ignored it, so the frame frozen as crash
  /// evidence was the last frame the floor *admitted* rather than the
  /// last one the region was asked for.
  ///
  /// Measured through the real caller before this existed: a producer
  /// that said three things inside one interval froze a block reading
  /// `doing: building derivation one` and `lines: 1 seen` directly
  /// above log lines reading `building derivation two` and `building
  /// derivation three`. The evidence contradicted the log printed
  /// beneath it.
  ///
  /// The floor is not consulted here, and that is not an escape hatch.
  /// The floor bounds how *often* frames may be committed, and this
  /// frame has none after it to be too close to. That is the argument
  /// [`admits`](Self::admits) already makes at the other end of the
  /// run, where the first frame is always let through because "making
  /// the operator wait 100ms to see that anything is happening at all
  /// would spend the floor's whole budget on the one frame it was
  /// never for".
  ///
  /// Drawn on both outcomes, even though success is about to erase the
  /// block. Branching on the outcome here would mean this method had
  /// to know it, and the outcome is [`Closing::close`]'s to know; the
  /// cost of the other choice is one transaction nobody reads.
  ///
  /// Consuming, for the reason [`Unopened::open`](crate::Unopened::open)
  /// is: a region that has settled has drawn its last frame, and a
  /// commit afterwards would draw past it. "Do not commit after
  /// settling" is therefore not a rule written down anywhere; it is a
  /// borrow error.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns.
  pub fn settle(
    mut self,
    out: &mut dyn fmt::Write,
    at: Duration,
    pending: &mut Pending,
    composer: &dyn Composer,
    outcome: Outcome,
  ) -> Result<Closing, fmt::Error> {
    // `None` for the stall: the producer has stopped, and a silence
    // marker on the last frame would say it went quiet when in fact it
    // finished.
    //
    // The `Repaint` is dropped deliberately. It distinguishes Written
    // from Unsettled, and neither is the question `Closing` asks: that
    // is whether a block is on the screen, which is the height it
    // carries. Unsettled leaves the previous frame displayed, and that
    // frame still wants its terminator.
    if self.wants_catching_up(outcome) {
      let _ = self.frame(out, at, pending, composer, None)?;
    }
    Ok(Closing {
      height: self.height,
      outcome,
      bracket: self.bracket,
    })
  }

  /// How many rows the next frame will occupy: the block's height, or
  /// the reservation the log has not finished consuming, whichever is
  /// larger.
  ///
  /// `scrolled` is counted in log lines and not in screen rows, and the
  /// two differ whenever a line's bytes do something other than advance
  /// the cursor one row.
  ///
  /// **Wrapping overcounts, and that is the safe direction.** A line
  /// wider than the terminal scrolls more rows than it was counted for,
  /// so the frame overshoots the bottom, and a terminal clamps an
  /// overshoot by scrolling - the cursor still comes to rest on the
  /// bottom row, which is the invariant. The cost is that a very wide
  /// log line gives back one freed row rather than the three it could
  /// have, which the next line collects.
  ///
  /// **Vertical cursor motion undercounts, and that is the unsafe
  /// direction.** Task 6.1 wrote that this "cannot undercount", and that
  /// is wrong: a line carrying `CSI A`, `CSI H` or `ESC M` occupies
  /// fewer rows than one, the frame finishes above the bottom, and the
  /// next erase starts from the new resting place - the block has moved
  /// up for good. Nix does not emit any of them, which is why it went
  /// unnoticed; ninja, cmake and docker all do.
  ///
  /// It is not detected, and the reason is the requirement rather than
  /// the difficulty. "Producer bytes pass through unchanged, because xi
  /// never reinterprets another program's control codes" forbids reading
  /// them in order to classify them, and no requirement authorises a
  /// fifth [`Retirement`]. So the undercount is the stated cost of the
  /// passthrough guarantee rather than a defect to patch here.
  /// `tests/bdd_passthrough.rs` pins both halves in
  /// `a_line_that_moves_the_cursor_up_is_passed_through_and_miscounted`,
  /// so the cost is a recorded property and not a surprise.
  ///
  /// # A frame that consumed no log line cannot shrink, by construction
  ///
  /// `scrolled` is zero on a frame driven by a graph change rather than
  /// by output, so `held` is the whole of the last frame's height and no
  /// smaller `body` can win. Across a run of silent frames the height is
  /// therefore monotonic: it is the tallest `body` ever drawn, given back
  /// one row per log line and by nothing else. That is the module
  /// header's arithmetic being obeyed rather than a case it missed -
  /// `n + h = d` with `n = 0` forces `h = d` - so there is no shrink
  /// owing here, and the one that was tried is reverted in 5056bba.
  ///
  /// The part worth saying out loud, because this has already been read
  /// as a defect in this function: a `body` that tracks how many nodes
  /// are live pins its own transient peak for the rest of a quiet build,
  /// so a dozen lanes each drawing a row make a block the two lanes
  /// still running cannot undo. A height that is a function of live node
  /// count was never a final height, and the place to bound it is the
  /// composer that turns nodes into rows, by folding the surplus into a
  /// summary row so `body` never exceeds what the plan's drawing
  /// reserved at open. Lowering the floor here instead unwelds the block
  /// from the bottom of the screen for every caller, which is the thing
  /// the holding exists to prevent.
  const fn occupancy(&self, scrolled: u16, body: u16) -> u16 {
    let held = self.height.saturating_sub(scrolled);
    let anchored = if held > body { held } else { body };
    if self.reserved > anchored {
      self.reserved
    } else {
      anchored
    }
  }

  /// Clear the block, record why, and append from here on.
  ///
  /// The erase is inside the same synchronised-update bracket a frame
  /// would have used, because it is the same hazard: a half-erased block
  /// with the cursor hidden is what an operator is left looking at if
  /// the transaction is not closed. The cursor is shown again before the
  /// bracket ends, so the one thing a retirement must not do - leave a
  /// terminal without a cursor - cannot happen on this path either.
  ///
  /// # The one case where the erase is longer than the screen
  ///
  /// `self.height` was admitted against the terminal as it was measured
  /// at the *last* frame. A window dragged shorter between that frame
  /// and this one leaves a reservation taller than the screen, and the
  /// upward erase then walks past row zero, where `CSI A` clamps: the
  /// surplus erases repeat on the top row. The cost is bounded by the
  /// number of rows the window lost and it is cosmetic - a row of
  /// scrollback whose contents a reflow had already made unpredictable.
  /// The alternative, not erasing, leaves a stale block on the screen
  /// for the rest of the run, which is the outcome retirement exists to
  /// avoid. Not conditioned on the terminal because the grace path
  /// retires without having measured one, and a safeguard that behaves
  /// differently depending on which of four reasons fired is a
  /// safeguard with four behaviours.
  fn retire(
    &mut self,
    out: &mut dyn fmt::Write,
    pending: &mut Pending,
    why: Retirement,
  ) -> Result<Repaint, fmt::Error> {
    self.retired = Some(why);
    if self.height > 0 {
      self.bracket.begin(out)?;
      out.write_str(csi::HIDE_CURSOR)?;
      csi::erase_upward(out, self.height)?;
      out.write_str(csi::SHOW_CURSOR)?;
      self.bracket.end(out)?;
      self.height = 0;
    }
    append(out, pending)
  }

  /// One frame: erase what is there, scroll the log past, redraw the
  /// block at the bottom of the rows the region has reserved.
  fn draw(
    &mut self,
    out: &mut dyn fmt::Write,
    at: Duration,
    pending: &mut Pending,
    block: &Pinned,
    occupies: u16,
  ) -> Result<Repaint, fmt::Error> {
    let lines = pending.take();
    // The freed rows the log has not consumed yet, as blank rows above
    // the block. See this module's documentation for the arithmetic.
    let padding = occupies.saturating_sub(block.height());

    self.bracket.begin(out)?;
    out.write_str(csi::HIDE_CURSOR)?;
    csi::erase_upward(out, self.height)?;
    for line in lines {
      out.write_str(line.as_str())?;
    }
    // `drawn` rows separated by `drawn - 1` terminators, the first
    // `padding` of them empty. No trailing terminator: that is the
    // cursor invariant this whole module rests on.
    let mut written = 0_u16;
    for _ in 0..padding {
      if written > 0 {
        out.write_str("\n")?;
      }
      written = written.saturating_add(1);
    }
    for row in block.rows() {
      if written > 0 {
        out.write_str("\n")?;
      }
      written = written.saturating_add(1);
      out.write_str(row)?;
    }
    out.write_str(csi::SHOW_CURSOR)?;
    self.bracket.end(out)?;

    debug_assert_eq!(written, occupies, "the frame drew rows it did not claim");
    self.height = occupies;
    self.last = Some(at);
    Ok(Repaint::Written)
  }

  /// The grace this tail has outlived, if it has.
  ///
  /// Observes rather than measures: the region is told the time once per
  /// commit, so "when the tail started" is "when this region first saw
  /// it", which lags the producer by at most one commit. Stated rather
  /// than hidden, because the alternative is a clock inside
  /// [`Pending`](crate::Pending) and the reason that type has none is
  /// the reason nothing below the composition root has one.
  fn overdue_partial(
    &mut self,
    at: Duration,
    pending: &Pending,
  ) -> Option<Retirement> {
    if !pending.is_partial() {
      self.partial = None;
      return None;
    }
    let starts = pending.partial_starts();
    match self.partial {
      // The same half-written line this region has been timing.
      Some((seen, since)) if seen == starts => {
        let elapsed = at.checked_sub(since)?;
        (elapsed >= self.grace)
          .then_some(Retirement::PartialLine { grace: elapsed })
      },
      // A tail this region has not seen before, including the case
      // where the one it was timing completed and another began between
      // two commits. Its grace starts now; a tail is never overdue on
      // the first commit that notices it.
      _ => {
        self.partial = Some((starts, at));
        None
      },
    }
  }

  /// The silence this producer has outlived, if it has outlived
  /// `stall.hint`.
  ///
  /// > "After `stall.hint` with no output, a stall marker MUST appear
  /// > naming the last thing seen."
  ///
  /// Observes rather than measures, on exactly the terms
  /// [`overdue_partial`](Self::overdue_partial) does: the region is told
  /// the time once per commit, so the silence runs from when this region
  /// first saw [`Pending::fed`] holding still rather than from the
  /// producer's actual last write. It therefore reports *less* silence
  /// than elapsed, by up to one frame interval. That is the right
  /// direction for a warning - it fires no sooner than it has earned -
  /// and the wrong direction is the one that would announce a stall on a
  /// build that is talking.
  ///
  /// # Why the byte count and not the queue
  ///
  /// [`Pending::queued`] is drained by every frame that draws, so a
  /// producer that wrote ten lines and a producer that wrote none both
  /// present an empty queue on the commit after a draw. Judging silence
  /// on it would start the clock afresh every time a frame succeeded and
  /// the marker would never appear at all. [`Pending::fed`] is monotonic
  /// and is the only observable here that distinguishes the two.
  ///
  /// # Why the last line is latched and not read at the end
  ///
  /// By the time the silence is long enough to report, the line that
  /// preceded it has been written to the terminal and taken out of the
  /// queue, so there is nothing left to read it from. It is kept on each
  /// commit *before* the draw that would consume it, which is why this
  /// runs at the top of [`commit`](Self::commit) and not beside the
  /// composition.
  ///
  /// A tail is output too, and a half-written line keeps the producer
  /// out of silence, because [`Pending::fed`] counts the bytes of a feed
  /// whether or not they ended a line. It does not become the latched
  /// line: "the last line seen" is a complete line, and the region has
  /// no business showing an operator half of one in a marker when the
  /// whole reason [`LogLine`] has no public constructor is that half a
  /// line is not a line.
  fn observe_silence(
    &mut self,
    at: Duration,
    pending: &Pending,
  ) -> Option<Stall> {
    let fed = pending.fed();
    match self.quiet {
      // The same silence this region has been timing.
      Some((seen, since)) if seen == fed => {
        let elapsed = at.checked_sub(since)?;
        if elapsed < self.hint {
          return None;
        }
        self.spoken.clone().map(|last| Stall::new(elapsed, last))
      },
      // The producer has written since the last commit, or this is the
      // first commit and there is no silence to compare against yet.
      // Either way the clock starts here, and nothing is ever stalled on
      // the first commit that notices it.
      //
      // Latching the line is inside this arm rather than above the
      // match, and that is not only thrift. The queue can hold lines
      // while the producer is silent - a floored or unsettled frame
      // leaves them there - so re-reading it every commit would be
      // copying the same line over itself for as long as the silence
      // lasts. New bytes are the only way a new complete line can
      // exist, so this arm is every moment the answer can have changed.
      //
      // A feed that added only a tail leaves `spoken` alone, which is
      // the behaviour the field's name asks for: the last *line* seen
      // is a complete one, and half of one is not a line anywhere else
      // in this crate either.
      _ => {
        if let Some(line) = pending.queued().last() {
          self.spoken = Some(line.clone());
        }
        self.quiet = Some((fed, at));
        None
      },
    }
  }

  /// Whether `frame.interval` has passed since the last frame.
  ///
  /// The first frame of a run is always admitted: there is nothing to
  /// thrash yet, and making the operator wait 100ms to see that
  /// anything is happening at all would spend the floor's whole budget
  /// on the one frame it was never for.
  fn admits(&self, at: Duration) -> bool {
    self.last.is_none_or(|last| {
      at.checked_sub(last)
        .is_some_and(|since| since >= self.interval)
    })
  }
}

/// A region that has drawn its last frame and has only to end.
///
/// The one thing [`Region::settle`] returns and the only thing with a
/// `close`, which is what makes the final frame unskippable. Bead
/// xi-uv6i: the frozen crash frame was the last frame the repaint floor
/// *admitted*, not the last one the region was asked for, so a producer
/// that said three things inside one `frame.interval` froze the first of
/// them as evidence of the third.
///
/// # Why a type and not a rule
///
/// Catching up before closing could have been left to the caller. This
/// module already rejects that shape for the floor itself: "a `Cadence`
/// type the caller was trusted to consult first would be a rule a caller
/// can simply not consult". A caller trusted to settle before closing is
/// the same rule with the same hole, and there are two drivers in the
/// composition root already. So ending a region goes through here, and
/// "settle before you close" is not written down anywhere as a rule; it
/// is the only path the types offer. That is the move
/// [`Region::close`](Self::close)'s own doc describes for commit-after-
/// close: "not a rule written down anywhere; it is a borrow error".
///
/// # Why the frame is drawn in `settle` and not here
///
/// Because [`close`](Self::close) must stay escape-free on failure, and
/// that is a safety property rather than an economy: "no escape byte is
/// emitted at all - which also means a failure path that runs after the
/// terminal has been through something unexpected cannot make it worse".
/// A build's producer passes its own bytes through this crate unchanged,
/// so by the time a build fails the terminal may be mid-sequence, and an
/// erase issued then can erase the wrong rows. Drawing the catch-up in
/// `settle` keeps it inside the live phase, where emitting escape bytes
/// is what the region does anyway, and leaves the failure path as one
/// line terminator.
///
/// Carries the height and nothing else, because the height is the only
/// question left: whether a block is on the screen to freeze or to
/// erase.
#[derive(Debug, Clone, Copy)]
pub struct Closing {
  height:  u16,
  outcome: Outcome,
  bracket: Bracket,
}

impl Closing {
  /// End the run: leave the last frame behind on failure, take it away
  /// on anything else.
  ///
  /// > "on failure MUST freeze its last frame into scrollback rather
  /// > than erasing it, because the state at the moment of the crash is
  /// > evidence an operator will scroll back to"
  ///
  /// # Why freezing is not a redraw
  ///
  /// The frame is already on the screen. Freezing it is one line
  /// terminator: the cursor rests at the end of the block's last row, a
  /// `\n` moves it off that row, and the rows stop being a region and
  /// become ordinary history. Nothing is erased, nothing is rewritten,
  /// and no escape byte is emitted at all - which also means a failure
  /// path that runs after the terminal has been through something
  /// unexpected cannot make it worse.
  ///
  /// Recomposing the block *here* was the other candidate and it is
  /// still wrong, for the second of the two reasons originally given: it
  /// would need a [`Composer`] at a moment when the thing being composed
  /// has just failed. The first reason, that "its last frame" is the
  /// frame on the screen rather than a fresh one, is what
  /// [`Region::settle`] now makes true rather than assumed.
  ///
  /// # What success does instead
  ///
  /// Erases, by the same bytes [`Retirement`] uses. A finished run's
  /// live block is a progress display for work that is over: every
  /// number in it has stopped moving and the summary the caller prints
  /// next says the same thing better. Leaving it would put a stale
  /// `building 142/142` above the real answer in everybody's scrollback
  /// forever.
  ///
  /// The split is on [`Outcome::is_failure`], so `Warn` erases.
  /// Deliberate, and it is the same line the live specification draws
  /// for a stall: "the exit code is success, because the build may
  /// simply have been slow". A run that warned still answered the
  /// question it was asked.
  ///
  /// # The ordering this no longer has to live with
  ///
  /// Queued lines used to be written **after** the freeze, so a line the
  /// producer wrote before the last frame could appear below it. The
  /// catch-up frame in `settle` consumes the queue on its way past, so
  /// the stragglers are the lines that arrived after it and belong below
  /// it. What is left here is the genuinely-after case.
  ///
  /// A retired region has no frame to freeze and no rows to erase, so
  /// this writes the queued lines and nothing else, on either outcome.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns.
  pub fn close(
    self,
    out: &mut dyn fmt::Write,
    pending: &mut Pending,
  ) -> Result<(), fmt::Error> {
    if self.height > 0 {
      if self.outcome.is_failure() {
        out.write_str("\n")?;
      } else {
        self.bracket.begin(out)?;
        out.write_str(csi::HIDE_CURSOR)?;
        csi::erase_upward(out, self.height)?;
        out.write_str(csi::SHOW_CURSOR)?;
        self.bracket.end(out)?;
      }
    }
    drain(out, pending)
  }
}

/// Compose until the terminal holds still, or give up after
/// [`ATTEMPTS`].
///
/// The size is read, the block composed, and the size read again. A
/// block is only usable if the second reading matches the first: a frame
/// composed at 120 columns and written to an 80-column terminal wraps
/// every row, and the wrapped rows occupy more screen rows than the
/// region reserved, which walks the block up the screen exactly as a row
/// containing a newline would.
///
/// Every attempt is given the *same* stall, which is why it is passed in
/// rather than observed here. One commit is one statement about one
/// instant: the region was told the time once, so the silence is one
/// number, and re-observing it per attempt would let a block composed on
/// the third try disagree with the one composed on the first about how
/// long the producer had been quiet.
///
/// A free function and not a method because it touches no region state.
/// That is worth a line: it means a resize re-check cannot leave the
/// region half-updated when it gives up, which is why
/// [`Repaint::Unsettled`] can promise the queue is untouched.
fn settled(
  composer: &dyn Composer,
  stall: Option<&Stall>,
) -> Option<(Terminal, Pinned)> {
  for _ in 0..ATTEMPTS {
    let before = composer.terminal();
    let block = composer.compose(before, stall.cloned());
    if composer.terminal() == before {
      return Some((before, block));
    }
  }
  None
}

/// Write the queued lines as themselves and nothing else.
///
/// The whole of append-only: no synchronised-update bracket, no cursor
/// movement, no erase. A retired region is indistinguishable from a
/// program that never had one, which is the point - the operator is
/// not shown a block flickering back for the one frame that fit.
///
/// The repaint floor does not apply here and is not consulted. It
/// exists to stop a fast producer driving a *redraw*, and there is no
/// redraw left to drive; flooring an append would hold the producer's
/// own output back by up to `frame.interval` for nothing, which is the
/// one thing a fallback must not do.
pub(crate) fn append(
  out: &mut dyn fmt::Write,
  pending: &mut Pending,
) -> Result<Repaint, fmt::Error> {
  drain(out, pending)?;
  Ok(Repaint::Appended)
}

/// The queued lines, and no answer about what that was.
///
/// Split out of [`append`] for [`Region::close`], which writes the same
/// lines and has no [`Repaint`] to report: a closed region cannot be
/// committed again, so "the queue was drained" is not news a caller can
/// act on. Returning one anyway would be a `#[must_use]` value whose
/// only correct use is to ignore it.
fn drain(
  out: &mut dyn fmt::Write,
  pending: &mut Pending,
) -> Result<(), fmt::Error> {
  for line in pending.take() {
    out.write_str(line.as_str())?;
  }
  Ok(())
}
