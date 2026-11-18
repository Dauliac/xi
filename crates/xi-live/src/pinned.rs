//! The block that stays at the bottom of the screen.
//!
//! # Why there is no `Pinned::of_rows`
//!
//! The commit protocol erases exactly as many rows as it last drew. If
//! one "row" contained a newline it would occupy two, the next erase
//! would be short by one, and the block would walk up the screen one row
//! per frame while every individual write looked correct. That is the
//! kind of defect that reproduces only after a minute of building.
//!
//! So a row is never handed in. The only public constructor is
//! [`Pinned::rendered`], which takes a `&dyn Renderer` and a `View` and
//! does the splitting itself: rows come out of a `\n` split, so by
//! construction none contains one. A `of_rows(&[&str])` beside it would
//! make the invariant a convention again, which is the bar-cell mistake
//! `xi-design-component` already made once - a fabricated fill was
//! unrepresentable through `Fill::of` and the cell glyphs were exported anyway.
//!
//! This is also the edge that makes `xi-live` a renderer rather than a
//! terminal utility. The block is a rendered view; the region owns
//! *when* and *where* it is drawn and owns nothing about what it says.
//!
//! # What a trailing newline means
//!
//! A renderer that ends its output with `\n` has drawn its last row, not
//! an empty row after it. The split's trailing empty segment is dropped
//! for that reason. An operator-visible blank row inside the block is a
//! row the renderer emitted as `"\n\n"`, and that one is kept, because
//! vertical space is a thing `xi-design-semantic` has a token for.

use xi_view::{Renderer, View};

/// The rows of the pinned block, in top-to-bottom order, none of them
/// containing a line terminator.
///
/// No derived `Default`, for the reason above: "the only public
/// constructor is [`Pinned::rendered`]" has to be literally true to be
/// worth anything, and a derive is a constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
  rows: Vec<String>,
}

impl Pinned {
  /// The block `renderer` draws for `view`.
  ///
  /// The one way to make a `Pinned`. See this module's documentation for
  /// why it is the only one.
  #[must_use]
  pub fn rendered(renderer: &dyn Renderer, view: &View) -> Self {
    let drawn = renderer.render_to_string(view);
    let mut rows: Vec<String> =
      drawn.split('\n').map(ToOwned::to_owned).collect();
    // `split` on a string ending in the separator yields a trailing
    // empty segment. That is the terminator of the last row, not a row.
    if rows.last().is_some_and(String::is_empty) {
      rows.pop();
    }
    Self { rows }
  }

  /// The rows, top to bottom.
  #[must_use]
  pub fn rows(&self) -> &[String] {
    &self.rows
  }

  /// How many rows the block occupies.
  ///
  /// Saturating rather than wrapping or panicking. A block of more than
  /// 65535 rows is already past any terminal, and the honest answer at
  /// that point is "more than the screen", which is the case task 6.2
  /// retires the region for.
  #[must_use]
  pub fn height(&self) -> u16 {
    u16::try_from(self.rows.len()).unwrap_or(u16::MAX)
  }

  /// Whether the block draws nothing.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.rows.is_empty()
  }
}
