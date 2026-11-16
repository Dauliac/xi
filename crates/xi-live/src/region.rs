//! The commit protocol.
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

use core::{fmt, time::Duration};

use xi_tokens::{Capabilities, Motion};

use crate::{csi, pending::Pending, pinned::Pinned};

/// What a call to [`Region::commit`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use = "a frame refused by the repaint floor still has to be recommitted \
              later, and a caller that ignores this will not know to"]
pub enum Repaint {
  /// A frame was written and the queue drained.
  Written,
  /// Less than `frame.interval` had passed. Nothing was written and the
  /// queue is untouched.
  Floored,
}

impl Repaint {
  /// Whether bytes reached the stream.
  #[must_use]
  pub const fn wrote(self) -> bool {
    matches!(self, Self::Written)
  }
}

/// A live region at the bottom of a terminal.
///
/// Holds two facts and no more: how many rows it last drew, so it knows
/// how many to erase, and when it last drew them, so it can refuse to do
/// it again too soon.
///
/// Deliberately **not** `Clone`. Both facts are claims about a physical
/// area of somebody's screen, and two copies of them drift the moment
/// either is committed: the stale copy then erases the wrong number of
/// rows, and the first symptom is a block that walks up the screen a row
/// at a time. A second copy would also hold its own `last`, which is a
/// repaint floor the producer can reset by cloning.
#[derive(Debug)]
pub struct Region {
  height:   u16,
  interval: Duration,
  last:     Option<Duration>,
}

impl Region {
  /// A region, if `capabilities` permit one.
  ///
  /// Returns `None` under [`Redraw::AppendOnly`](xi_tokens::Redraw),
  /// which is the only condition. A pipe, a file and a CI log have no
  /// cursor to move, and the append-only surface they get instead is
  /// not a degraded region - it is a different renderer, and one that
  /// would be worse for having a half-disabled region in it.
  ///
  /// # On the synchronised-update markers, which are not conditional
  ///
  /// [`commit`](Self::commit) emits `CSI ? 2026 h` and `CSI ? 2026 l`
  /// around every frame without consulting the tier. That is sound and
  /// it is not an assumption: the cascade returns
  /// [`Redraw::Allowed`](xi_tokens::Redraw) only above
  /// [`Tier::Synchronised`](xi_tokens::Tier), so a `Region` that exists
  /// at Tier 0 or 1 cannot be constructed.
  /// `tests/bdd_commit_protocol.rs` pins that implication against the
  /// whole environment space rather than citing it, because it belongs
  /// to another crate and could be relaxed there without anyone here
  /// noticing.
  ///
  /// The markers are a hint either way. A terminal on the list that
  /// ignores them - the list is a list and not a probe - loses nothing
  /// but the absence of flicker, because neither marker carries any
  /// content.
  #[must_use]
  pub fn new(capabilities: Capabilities) -> Option<Self> {
    capabilities.redraw().is_allowed().then(|| {
      Self {
        height:   0,
        interval: Motion::FRAME_INTERVAL.get(),
        last:     None,
      }
    })
  }

  /// How many rows the block currently occupies, and therefore how many
  /// the next commit erases.
  #[must_use]
  pub const fn height(&self) -> u16 {
    self.height
  }

  /// Write one frame, if the floor admits it.
  ///
  /// `at` is time elapsed since the region opened, supplied by the
  /// caller because nothing below the composition root reads a clock -
  /// the same reason
  /// [`Environment`](xi_tokens::Environment) is a value rather than a
  /// call to `std::env`. It is required to advance; a value that does
  /// not is treated as too soon, so a caller holding a clock that
  /// jumped backwards gets a skipped frame rather than a torn one.
  ///
  /// On [`Repaint::Written`] the whole of `pending`'s completed queue
  /// has been consumed and the half-written tail left where it was. On
  /// [`Repaint::Floored`] nothing was written and nothing consumed.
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
    pinned: &Pinned,
  ) -> Result<Repaint, fmt::Error> {
    if !self.admits(at) {
      return Ok(Repaint::Floored);
    }

    out.write_str(csi::SYNC_BEGIN)?;
    out.write_str(csi::HIDE_CURSOR)?;
    csi::erase_upward(out, self.height)?;
    for line in pending.take() {
      out.write_str(line.as_str())?;
    }
    for (index, row) in pinned.rows().iter().enumerate() {
      if index > 0 {
        out.write_str("\n")?;
      }
      out.write_str(row)?;
    }
    out.write_str(csi::SHOW_CURSOR)?;
    out.write_str(csi::SYNC_END)?;

    // The block's new height, taken as drawn. Holding a shrunken
    // block's old height until log output has consumed the freed rows -
    // "the block does not drift" - is task 6.2's, and anticipating it
    // here with a `max` would have been a guess at which of the two
    // heights the erase should then use.
    self.height = pinned.height();
    self.last = Some(at);
    Ok(Repaint::Written)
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
