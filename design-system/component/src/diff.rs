//! A diff, as one family with two modes.
//!
//! # Why one family and not two components
//!
//! Section 6.6. There are two diffs in this workspace: `xi-develop`
//! compares devshell package sets and `xi-diff` compares store closures,
//! and both carried raw escape sequences before this change, which is how
//! two implementations of one shape drift.
//!
//! The difference between them is not how a change is MARKED. It is what
//! a row covers: a line of text in one, a named package in the other. The
//! marks are identical in both, and they already exist as glyph roles
//! with their inks decided: `delta-added`, `delta-removed`,
//! `delta-changed`. So the family is one function and a mode, and the mode
//! changes only what a row is called.
//!
//! # The model is the facade's
//!
//! [`Diff`] is an `xi-view` type and
//! [`Block::Diff`](xi_view::Block::Diff) is a variant beside the other
//! sixteen. A diff is produced by `xi-develop` and `xi-diff`, neither of
//! which may name this crate, so a model living here would be a family
//! with no possible caller - which is what the dependency-graph view's
//! first draft was, and why that one had to move too.
//!
//! # What is deliberately absent
//!
//! No `Unchanged` mark. A diff that drew a glyph on every context line
//! would spend its loudest channel on the rows that carry no news, and
//! the reader would have to filter the marks to find the changes. A
//! context row is drawn with the gap its mark would have occupied, so the
//! columns still line up and the changed rows are the only ones wearing a
//! glyph.
//!
//! That is the same argument the elision rows make: what is absent has to
//! take up space without claiming attention.
//!
//! # The name column is measured here
//!
//! Not chosen by a caller, and not counted in characters. Only this module
//! sees every row at once, so only it can know how wide the column has to
//! be; and a column padded by character count stops lining up the moment
//! one row holds a two-cell character, which is what the surface's own
//! measure is for.
//!
//! The hardcoded width the two hand-written diffs used was both of those
//! mistakes at once: a number picked per call site, applied by byte count.
//! `xi-develop` used 28 in one of its two formatters and 24 in the other,
//! for the same package names.

use core::fmt;

use xi_design_semantic::{ComponentToken, Gap, GlyphRole, Indent};
use xi_view::{Change, Diff, Unit};

use crate::{Pen, write_elision};

/// The glyph role a change wears, or `None` for context.
///
/// Exhaustive and wildcard-free, so a change added to the facade cannot
/// reach a terminal until somebody decides what marks it.
#[must_use]
const fn role_of_change(change: Change) -> Option<GlyphRole> {
  match change {
    Change::Added => Some(GlyphRole::DeltaAdded),
    Change::Removed => Some(GlyphRole::DeltaRemoved),
    Change::Changed => Some(GlyphRole::DeltaChanged),
    Change::Context => None,
  }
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
  // One column for every name, measured over the rows that will be
  // drawn. This is what "a component owns its alignment" means across
  // rather than downward: the width is this function's to compute,
  // because only it can see every row at once, and a caller that chose a
  // number would be choosing it for rows it has not seen.
  //
  // Measured through the surface rather than counted in `char`s. A
  // package name is usually ASCII and sometimes is not, and a column
  // padded by character count is a column that does not line up the
  // moment one row holds a two-cell character.
  let column = diff
    .rows
    .shown()
    .iter()
    .map(|row| pen.surface().columns(&row.name))
    .max()
    .unwrap_or(0);

  for row in diff.rows.shown() {
    let role = role_of_change(row.change);
    pen.indent(indent)?;
    if let Some(role) = role {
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

    // One side, or both with the transition between them. Which of the
    // three it is belongs to the row: an addition has an after and no
    // before, a removal the reverse, and a modification shows both
    // because showing both is the whole point of calling it a change.
    let ink = |pen: &mut Pen<'_>, text: &str| {
      match role {
        Some(role) => pen.roled(role, text),
        None => pen.inked(ComponentToken::AtProse, text),
      }
    };
    let sides = (row.before.as_deref(), row.after.as_deref());
    if sides != (None, None) {
      pen.pad_to(pen.surface().columns(&row.name), column)?;
      pen.gap(Gap::FACT)?;
    }
    match sides {
      (Some(before), Some(after)) => {
        ink(pen, before)?;
        pen.plain(" ")?;
        // A glyph, not an arrow somebody typed, which is the whole
        // reason `transition` is a row.
        pen.glyph(GlyphRole::Transition)?;
        pen.plain(" ")?;
        ink(pen, after)?;
      },
      (Some(only), None) | (None, Some(only)) => ink(pen, only)?,
      (None, None) => {},
    }
    pen.newline()?;
  }

  if let Some(elision) = diff.rows.elided() {
    write_elision(pen, elision, indent, Unit::Items)?;
  }
  Ok(())
}
