//! The terminal's size, measured at an instant, and the thing that
//! composes a block for it.
//!
//! > "A resize between composing and writing leaves the block
//! > mispositioned. The renderer MUST re-check the size and retry, up to
//! > three times."
//!
//! # Why the size is a parameter and not a capability
//!
//! Task 6.1 recorded the opposite conclusion - "the width belongs in the
//! capability cascade with the tier, the colour and the redraw axis" -
//! and it does not survive this requirement. [`Capabilities`] is a
//! `Copy` snapshot taken once from an [`Environment`], and the whole of
//! the resize requirement is that the size **changes between two
//! statements of the same frame**. A value detected once cannot be
//! re-checked; a `Capabilities` carrying a width would be a width that
//! is already stale the first time a `SIGWINCH` arrives, and the region
//! would compare it against itself and find it unchanged forever.
//!
//! So the size arrives the way the clock does. `Region::commit` takes
//! `at: Duration` because nothing below the composition root reads a
//! clock; it takes a [`Composer`] because nothing below the composition
//! root reads an `ioctl`. The discipline is identical and so is the
//! reason: both are facts about the host, and a renderer that fetches
//! one for itself is the composition root smuggled a layer down. The
//! manifest still names no `terminal_size`, which was the part of task
//! 6.1's note that was about the dependency rather than about the shape.
//!
//! [`Capabilities`]: xi_design_semantic::Capabilities
//! [`Environment`]: xi_design_semantic::Environment
//!
//! # Why the trait has two methods and not one
//!
//! A caller that handed over a finished [`Pinned`] would have composed
//! it at a width the region cannot ask about again, so "re-check the
//! size and retry" would have nothing to re-check and nothing to
//! recompose with. Both halves have to be callable twice, which is what
//! makes them methods rather than arguments.
//!
//! There is deliberately **no** `Composer` implementation in this crate
//! for the steady case - no `Fixed`, no `Steady`, no adapter that wraps
//! a `Pinned` and reports one unchanging size. Such a type answers
//! [`Composer::terminal`] with the same value every time by
//! construction, so the re-check can never fire, and a caller on a
//! terminal that really did resize would get the mispositioned block the
//! requirement exists to prevent. That is the bar-cell mistake exactly:
//! `xi-design-component` made a fabricated progress fill unrepresentable
//! through `Fill::of` and then exported the cell glyphs, so a caller could draw
//! one anyway. An invariant with a convenience beside it that opts out
//! of the invariant is a comment.

use xi_design_semantic::{AmbiguousPolicy, Measure};

use crate::{
  csi::styled_columns,
  pinned::Pinned,
  retirement::Retirement,
  stall::Stall,
};

/// The terminal, as measured at one instant.
///
/// Three facts, and all three can change under a running build: a
/// window is resized, and a locale that doubles ambiguous width is a
/// property of the terminal's configuration rather than of the process
/// that started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Terminal {
  columns:   Measure,
  rows:      u16,
  ambiguity: AmbiguousPolicy,
}

impl Terminal {
  /// A terminal of `columns` by `rows`, under the ordinary ambiguity
  /// policy.
  ///
  /// [`Measure`] rather than a bare `u16` so that the width the region
  /// compares against and the width the components are drawn to are the
  /// same type. `Measure::FALLBACK` is already documented as "what a
  /// surface falls back to when the terminal's width is unknown", which
  /// is this value when the host cannot answer.
  #[must_use]
  pub const fn of(columns: Measure, rows: u16) -> Self {
    Self {
      columns,
      rows,
      ambiguity: AmbiguousPolicy::OneCell,
    }
  }

  /// The same terminal, under a stated ambiguity policy.
  #[must_use]
  pub const fn under(self, ambiguity: AmbiguousPolicy) -> Self {
    Self { ambiguity, ..self }
  }

  /// How wide, in display columns.
  #[must_use]
  pub const fn columns(self) -> Measure {
    self.columns
  }

  /// How tall, in rows.
  #[must_use]
  pub const fn rows(self) -> u16 {
    self.rows
  }

  /// What this terminal does with an ambiguous-width character.
  #[must_use]
  pub const fn ambiguity(self) -> AmbiguousPolicy {
    self.ambiguity
  }

  /// Whether `block`, occupying `rows` of this screen, can be drawn
  /// here, or the reason it cannot.
  ///
  /// Named to echo
  /// [`AlignedSurface::admit`](xi_design_semantic::AlignedSurface::admit),
  /// because it is the same decision one level up: that one asks whether
  /// a string can be placed in a surface that aligns by counting
  /// columns, this one asks whether a block of such strings can be
  /// placed on this screen.
  ///
  /// # Why `rows` is a separate argument and not `block.height()`
  ///
  /// They differ exactly when the region is holding a reservation a
  /// shrunken block has not yet given back, and that is the case this
  /// argument exists for. A twenty-row block on a twenty-four-row
  /// terminal is admitted; the window is then dragged down to ten rows
  /// and the block collapses to five. `block.height()` is 5, which fits
  /// ten rows comfortably - and the region would still draw twenty,
  /// because fifteen of its rows are a reservation it is holding, and
  /// the upward erase would walk ten rows off the top of the screen.
  /// Passing `block.height()` here is therefore not a conservative
  /// approximation, it is the wrong number in the one direction that
  /// matters.
  ///
  /// # Errors
  ///
  /// [`Retirement::AmbiguityDoubles`] when the policy doubles ambiguous
  /// characters. Stated for the whole surface rather than per row, and
  /// that is the requirement's own wording - "every box-drawing
  /// character doubles at once and no per-glyph substitution helps". The
  /// live block is an aligned surface by construction: it is drawn to
  /// [`Measure::LIVE`], which is a measured column count and therefore a
  /// promise about alignment. A block that happens to carry no ambiguous
  /// character in this one frame will carry one in the next, so deciding
  /// per frame would make the region flicker in and out, which is the
  /// thing "retirement is permanent" exists to forbid.
  ///
  /// [`Retirement::TooNarrow`] when a row needs more columns than the
  /// terminal has, measured in display columns rather than bytes.
  ///
  /// [`Retirement::TooShort`] when the region would occupy every row the
  /// terminal has. `>=` and not `>`: a block filling the screen leaves
  /// no row for the log to scroll through, and the upward erase would
  /// walk off the top of the screen, where `CSI A` clamps instead of
  /// wrapping and the erase silently repeats on row zero.
  pub fn admits(self, block: &Pinned, rows: u16) -> Result<(), Retirement> {
    if self.ambiguity == AmbiguousPolicy::TwoCells {
      return Err(Retirement::AmbiguityDoubles);
    }
    let available = self.columns.get();
    for row in block.rows() {
      // `styled_columns`, not `columns`. These rows come from a
      // renderer and carry the SGR the renderer chose, and every byte of
      // an SGR sequence but the `ESC` is printable ASCII, so `columns`
      // counts a coloured glyph as fourteen cells rather than one. That
      // was unobservable while the only block was drawn by `Plain`,
      // which writes no escape; bead xi-dqc4 made the root select `Line`
      // and a block displaying in ten columns was then refused at twenty
      // with `TooNarrow { needed: 23, available: 20 }`.
      let needed = styled_columns(row, self.ambiguity);
      if needed > usize::from(available) {
        return Err(Retirement::TooNarrow { needed, available });
      }
    }
    if rows >= self.rows {
      return Err(Retirement::TooShort {
        needed:    rows,
        available: self.rows,
      });
    }
    Ok(())
  }
}

/// Something that can state the terminal's size now, and draw the
/// pinned block for a stated size.
///
/// Implemented by the composition root, which is the only layer that may
/// read an `ioctl`. See this module's documentation for why both halves
/// are methods and why this crate ships no implementation of its own.
pub trait Composer {
  /// The terminal's size, right now.
  ///
  /// Called twice per attempt - once before composing and once after -
  /// so an implementation that caches a size across the two calls
  /// defeats the re-check. It should read the host each time; the cost
  /// is one `ioctl` per frame against a 100ms repaint floor.
  fn terminal(&self) -> Terminal;

  /// The block, drawn for a terminal of this size, telling the
  /// composer what the region knows about time that it cannot.
  ///
  /// `stall` is `Some` once the producer has been quiet for longer than
  /// `stall.hint`, carrying how long and what it last said. It is an
  /// argument rather than something the composer could read off the
  /// region for the reason the whole trait exists in this direction:
  /// the region is the only thing here that is told the clock, the
  /// composer is the only thing that draws rows, and the requirement
  /// says the marker MUST appear. A value handed over is one an
  /// implementation has to decide about; a value available beside it is
  /// one an implementation forgets. See [`crate::stall`].
  ///
  /// Which row wears the marker is this method's decision and not the
  /// region's. `xi-live` sees a stream of lines and no model, so it can
  /// say the producer went quiet and what it last said, and cannot say
  /// which derivation that was.
  fn compose(&self, terminal: Terminal, stall: Option<Stall>) -> Pinned;
}
