//! The space and measure families, as types that cannot be swapped.
//!
//! > "`indent`, `gap` and `block` MUST be distinct types even at equal
//! > values, because retuning one is not retuning another."
//!
//! [`Indent`], [`Gap`] and [`VerticalSpace`] are three newtypes with no
//! conversion between them, so passing a gap where an indent is wanted is
//! a compile error rather than a surface that looks almost right. The
//! equal-values half of the rule is the interesting one: `indent.entry`
//! and `gap.fact` are both two cells today, and a single `Spacing(2)`
//! would make the day they stop being equal into a hunt rather than an
//! edit.
//!
//! ```compile_fail
//! use xi_design_semantic::{Gap, Indent, Measure};
//! // A gap is not an indent, even at the same number of cells.
//! let _ = Measure::LIVE.wrap_limit(Gap::FACT);
//! ```

use xi_design_primitive::scale;

/// Leading space before a line's content, in terminal cells.
///
/// Subtracted from the measure to find the wrap limit, never added to
/// it. See [`Measure::wrap_limit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Indent(u16);

impl Indent {
  /// No indent.
  pub const NONE: Self = Self(scale::STEP_0);
  /// One nesting step: a row under its heading.
  pub const ENTRY: Self = Self(scale::STEP_2);
  /// Evidence under the finding it belongs to.
  pub const EVIDENCE: Self = Self(scale::STEP_4);

  /// An indent of `cells`.
  #[must_use]
  pub const fn cells(cells: u16) -> Self {
    Self(cells)
  }

  /// How many cells.
  #[must_use]
  pub const fn get(self) -> u16 {
    self.0
  }

  /// One step deeper.
  #[must_use]
  pub const fn nested(self) -> Self {
    Self(self.0.saturating_add(Self::ENTRY.0))
  }
}

/// Horizontal space *between* two things on one line, in terminal cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gap(u16);

impl Gap {
  /// Between two facts packed into one line.
  pub const FACT: Self = Self(scale::STEP_2);
  /// Between two aligned columns.
  pub const COLUMN: Self = Self(scale::STEP_3);

  /// A gap of `cells`.
  #[must_use]
  pub const fn cells(cells: u16) -> Self {
    Self(cells)
  }

  /// How many cells.
  #[must_use]
  pub const fn get(self) -> u16 {
    self.0
  }
}

/// Vertical space between two blocks, in blank lines. The design
/// document spells this token `block`.
///
/// Counted in *lines*, which is the other reason this cannot share a
/// type with [`Indent`] and [`Gap`]: it is not even the same unit.
///
/// # Why the type is not called `Block`
///
/// Because `xi_view::Block` already is one, and it is a *drawable
/// region* - `Frame`, `Tree`, `StatusList`, `Bar`. Two crates on either
/// side of one boundary exporting `Block` for "a region" and "the blank
/// lines between regions" is the vocabulary split this whole change
/// exists to end, reappearing as a naming split: `xi-design-component` depends
/// on both, so it would meet the ambiguity on every import. The design
/// token keeps its spelling in the sentence above; the Rust name says
/// which of the two things it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VerticalSpace(u16);

impl VerticalSpace {
  /// Between two sections of one report.
  pub const SECTION: Self = Self(scale::STEP_1);
  /// Between two groups of sections.
  pub const GROUP: Self = Self(scale::STEP_2);

  /// A block of `lines`.
  #[must_use]
  pub const fn lines(lines: u16) -> Self {
    Self(lines)
  }

  /// How many blank lines.
  #[must_use]
  pub const fn get(self) -> u16 {
    self.0
  }
}

/// The width of a surface, in display columns.
///
/// > "`measure` is one value per surface, and the wrap limit MUST
/// > subtract the indent rather than add it."
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Measure(u16);

impl Measure {
  /// The live region's measure.
  ///
  /// "The live measure is measured, not chosen": it is the widest row
  /// the live components actually produce, and `audit_measure.py`
  /// re-checks it on every edit. Changing this number without having
  /// measured is the defect that check exists to catch.
  pub const LIVE: Self = Self(scale::COLUMNS_63);
  /// What a surface falls back to when the terminal's width is unknown.
  pub const FALLBACK: Self = Self(scale::COLUMNS_80);
  /// Prose, which reads badly much wider than this.
  pub const PROSE: Self = Self(scale::COLUMNS_68);
  /// A framed block, the widest surface xi draws.
  pub const FRAME: Self = Self(scale::COLUMNS_100);

  /// A measure of `columns`.
  #[must_use]
  pub const fn columns(columns: u16) -> Self {
    Self(columns)
  }

  /// How many columns.
  #[must_use]
  pub const fn get(self) -> u16 {
    self.0
  }

  /// The column content must wrap at, given the indent it sits under.
  ///
  /// `M - I`, so the right edge lands on the same column at any nesting
  /// depth. Adding the indent instead is what makes a deeply nested note
  /// run off the far side of the terminal while a shallow one does not,
  /// and it is the arithmetic the requirement names explicitly.
  #[must_use]
  pub const fn wrap_limit(self, indent: Indent) -> u16 {
    self.0.saturating_sub(indent.0)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_right_edge_does_not_move_with_nesting() {
    // GIVEN a surface with measure M and content at indent I
    let measure = Measure::FALLBACK;
    for indent in [Indent::NONE, Indent::ENTRY, Indent::EVIDENCE] {
      // WHEN the wrap limit is computed
      let limit = measure.wrap_limit(indent);
      // THEN the right edge is the same column at every depth
      assert_eq!(u32::from(limit) + u32::from(indent.get()), 80);
    }
  }

  #[test]
  fn a_wrap_limit_cannot_go_negative() {
    assert_eq!(Measure::columns(2).wrap_limit(Indent::EVIDENCE), 0);
  }

  #[test]
  fn equal_values_are_still_different_families() {
    // `Indent::ENTRY` and `Gap::FACT` are both two cells today. They are
    // not the same token, and nothing here lets one stand in for the
    // other.
    assert_eq!(Indent::ENTRY.get(), Gap::FACT.get());
  }
}
