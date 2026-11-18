//! Elision: mandatory on every truncating primitive, and structural
//! rather than remembered.
//!
//! > "An omission the reader cannot see is a lie by volume."
//!
//! # Where the guarantee actually lives
//!
//! Three layers hold one rule between them, and each closes a hole the
//! one above it leaves open.
//!
//! | layer | what it makes impossible |
//! | ----- | ------------------------ |
//! | `xi_view::Listing` | capping without computing the omission |
//! | `xi_design_semantic::ElidedCount` | carrying the count without the reason |
//! | [`Drawn`] here | *drawing* a capped sequence without drawing the omission |
//!
//! The third is the one this crate owes. `Listing::capped` already makes
//! a silent cap unrepresentable in the **model**, but a renderer holding
//! one could still call `listing.shown()`, iterate it, and never look at
//! `listing.elided()` - the model would be honest and the screen would
//! not. So no primitive in this crate takes a slice. They take
//! [`Drawn`], whose only constructor is [`Drawn::of`], which takes a
//! [`Listing`] whole:
//!
//! ```compile_fail
//! use xi_design_component::Drawn;
//! // There is no constructor taking a bare slice, so a renderer cannot
//! // be handed rows that have already lost their omission.
//! let rows = vec![1_u8, 2, 3];
//! let _ = Drawn::of(&rows[..]);
//! ```
//!
//! and whose iterator is paired with an accessor a renderer cannot
//! reach past: [`Drawn::write_elision`] is the single place the note is
//! produced, so the spelling of "and 3 more" is in one place for all
//! fourteen blocks.
//!
//! # Why the reason is printed and not only the count
//!
//! Because "capped at 5", "all pending" and "`--all` shows them" are
//! three different instructions to the reader and exactly one of them
//! tells them how to see the rest. `xi_view::ElisionReason` has no
//! variant without a cause and `xi_design_semantic::ElidedCount::reason` is not
//! an `Option`; this is the last link, where it reaches a terminal.

use core::fmt;

use xi_design_semantic::{ElidedCount, Indent, Molecule as _, Part};
use xi_view::{Elision, Listing, Unit};

use crate::surface::Pen;

/// A sequence a primitive is about to draw, with its omission attached.
///
/// Borrowed from a [`Listing`] and never built from parts. See the
/// module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawn<'a, T> {
  shown:  &'a [T],
  elided: Option<&'a Elision>,
}

impl<'a, T> Drawn<'a, T> {
  /// Borrow a listing whole.
  ///
  /// The only way to obtain a `Drawn`. A listing is the only shape in
  /// the facade that can have been truncated, and it carries its
  /// omission with it, so taking one whole is what makes the omission
  /// impossible to leave behind.
  #[must_use]
  pub fn of(listing: &'a Listing<T>) -> Self {
    Self {
      shown:  listing.shown(),
      elided: listing.elided(),
    }
  }

  /// Pair one component's own shown-and-elided halves.
  ///
  /// Crate-private, and the reason is the rule itself. `StatusList`
  /// keeps its rows and its omission as two fields rather than in a
  /// `Listing`, so [`Drawn::of`] cannot borrow it - but both halves
  /// still come from **one** component, which is the property that
  /// makes the omission impossible to leave behind. A public
  /// constructor of this shape would let a caller supply the rows from
  /// one place and `None` from another, which is the silent cap wearing
  /// a type.
  pub(crate) const fn paired(
    shown: &'a [T],
    elided: Option<&'a Elision>,
  ) -> Self {
    Self { shown, elided }
  }

  /// The items to draw.
  #[must_use]
  pub const fn shown(&self) -> &'a [T] {
    self.shown
  }

  /// Whether anything was left out.
  #[must_use]
  pub const fn is_truncated(&self) -> bool {
    self.elided.is_some()
  }

  /// Write the omission, if there is one, at `indent`.
  ///
  /// A no-op when nothing was dropped, so every primitive calls it
  /// unconditionally and none of them has a branch to get wrong.
  ///
  /// `unit` names what the omitted things were, which the facade does
  /// not carry (a `Listing<String>` of instance details and a
  /// `Listing<StatusRow>` are the same type to it) and the component
  /// placing it does.
  ///
  /// # Errors
  ///
  /// Propagates whatever the pen's writer returns.
  pub fn write_elision(
    &self,
    pen: &mut Pen<'_>,
    indent: Indent,
    unit: Unit,
  ) -> fmt::Result {
    let Some(elision) = self.elided else {
      return Ok(());
    };
    write_elision(pen, elision, indent, unit)
  }
}

/// Write one omission: glyph, count, unit, label, then the reason.
///
/// The first four are [`ElidedCount::PARTS`], in the order the molecule
/// fixes; a call site cannot reorder them because the order is a
/// constant in `xi-design-semantic` and this function is the only reader of it.
/// The reason comes after, in the sentence the *component* writes
/// around the molecule, which is where the molecule's own
/// documentation puts it.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn write_elision(
  pen: &mut Pen<'_>,
  elision: &Elision,
  indent: Indent,
  unit: Unit,
) -> fmt::Result {
  let molecule = ElidedCount::of(elision, unit);
  pen.indent(indent)?;
  for (index, part) in ElidedCount::PARTS.iter().enumerate() {
    if index > 0 {
      pen.plain(" ")?;
    }
    match *part {
      Part::Glyph(role) => pen.glyph(role)?,
      Part::Count => {
        pen.inked(molecule.token(), &molecule.omitted().to_string())?;
      },
      Part::Unit => pen.inked(molecule.token(), molecule.unit().word())?,
      Part::Label => pen.inked(molecule.token(), "elided")?,
      // The molecule's shape has no sign, no duration, and none of the
      // label or qualifier slots. The match is exhaustive rather than
      // wildcarded so that a part added to `xi-design-semantic` cannot
      // be dropped silently here, which is what happened when the flag
      // and qualifier parts landed: this arm failed to compile and said
      // so, which is the arm doing its job.
      Part::Sign
      | Part::Duration
      | Part::Flag
      | Part::Name
      | Part::Separator
      | Part::Target => {},
    }
  }
  pen.plain(" (")?;
  pen.inked(molecule.token(), &molecule.reason().describe())?;
  pen.plain(")")?;
  pen.newline()
}
