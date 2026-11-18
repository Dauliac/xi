//! A diff, as one family with two modes.
//!
//! # Why one family and not two components
//!
//! Section 6.6. There are two diffs in this workspace today -
//! `xi-develop/src/diff.rs` compares environments and `xi-diff` compares
//! store closures - and both carry raw escape sequences, which is how
//! two implementations of one shape drift.
//!
//! The difference between them is not how a change is MARKED. It is what
//! a row covers: a line of text in one, a named field in the other. The
//! marks are identical in both, and they already exist as glyph roles
//! with their inks decided: `delta-added`, `delta-removed`,
//! `delta-changed`. So the family is one function and a mode, and the
//! mode changes only what a row is called.
//!
//! # What is deliberately absent
//!
//! No `Unchanged` mark. A diff that drew a glyph on every context line
//! would spend its loudest channel on the rows that carry no news, and
//! the reader would have to filter the marks to find the changes. A
//! context row is drawn with the gap its mark would have occupied, so
//! the columns still line up and the changed rows are the only ones
//! wearing a glyph.
//!
//! That is the same argument the elision rows make: what is absent has
//! to take up space without claiming attention.

use core::fmt;

use xi_design_semantic::{ComponentToken, GlyphRole, Indent};

use crate::Pen;

/// What a diff's rows cover.
///
/// The only thing that differs between the two modes, which is why they
/// are one family. A mode decides what a row is CALLED, never how a
/// change is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
  /// Each row is a line of text. `xi-develop`'s environment diff.
  Code,
  /// Each row is a named field. `xi-diff`'s closure comparison.
  Data,
}

/// What happened to one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
  /// Present here, absent there.
  Added,
  /// Absent here, present there.
  Removed,
  /// Present on both sides, and different.
  Changed,
  /// Present on both sides, and the same.
  ///
  /// Carries no glyph, on purpose. See the module documentation.
  Context,
}

impl Change {
  /// The glyph role this change wears, or `None` for context.
  ///
  /// Exhaustive and wildcard-free, so a change added here cannot reach a
  /// terminal until somebody decides what marks it.
  #[must_use]
  const fn role(self) -> Option<GlyphRole> {
    match self {
      Self::Added => Some(GlyphRole::DeltaAdded),
      Self::Removed => Some(GlyphRole::DeltaRemoved),
      Self::Changed => Some(GlyphRole::DeltaChanged),
      Self::Context => None,
    }
  }
}

/// One row of a diff.
#[derive(Debug, Clone)]
pub struct Row {
  /// What happened to it.
  pub change: Change,
  /// What it is called: a line's text, or a field's name.
  pub name:   String,
  /// What it became, when the mode shows both sides.
  pub value:  Option<String>,
}

/// A diff: a mode and its rows.
#[derive(Debug, Clone)]
pub struct Diff {
  /// What the rows cover.
  pub mode: Mode,
  /// The rows, in the order they should be read.
  pub rows: Vec<Row>,
}

/// Draw it.
///
/// Every mark is a glyph role and every ink comes from one, so the two
/// modes are identical on both channels and a reader who has learned one
/// has learned the other.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn diff(pen: &mut Pen<'_>, diff: &Diff, indent: Indent) -> fmt::Result {
  for row in &diff.rows {
    pen.indent(indent)?;
    if let Some(role) = row.change.role() {
      pen.glyph(role)?;
      pen.plain(" ")?;
      pen.roled(role, &row.name)?;
    } else {
      // The gap a mark would have occupied, so the columns line up and a
      // context row still reads as part of the same table. The name
      // takes the recessed ink, because a row that did not change is the
      // one carrying no news.
      pen.plain("  ")?;
      pen.inked(ComponentToken::AtProse, &row.name)?;
    }

    if let Some(value) = row.value.as_ref() {
      // A data diff names a field and then shows what it became. The
      // transition between the two is a glyph, not an arrow somebody
      // typed, which is the whole reason `transition` is a row.
      pen.plain(" ")?;
      pen.glyph(GlyphRole::Transition)?;
      pen.plain(" ")?;
      if let Some(role) = row.change.role() {
        pen.roled(role, value)?;
      } else {
        pen.inked(ComponentToken::AtProse, value)?;
      }
    }
    pen.newline()?;
  }
  Ok(())
}
