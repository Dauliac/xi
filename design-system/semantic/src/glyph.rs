//! The glyph-to-intention table, as data and checkable in both
//! directions.
//!
//! # What this file deliberately does not contain
//!
//! A glyph character. Not one.
//!
//! Task 14.5 landed the glyph vocabulary - fourteen rows keyed by what a
//! glyph *means* rather than by what it looks like - in
//! `xi_core::glyph`, because `xi-design-semantic` did not exist yet. Task 4.4
//! asks for "the glyph-to-intention table as data", and the obvious reading of
//! that is a second table here. The obvious reading is wrong: two tables
//! of glyph characters is exactly the drift the whole change exists to
//! end, and it would break `crates/xi-core/tests/bdd_glyph_table.rs`'s
//! second question the moment the two disagreed.
//!
//! So the division is by *column*, not by row. `xi-core` owns
//! `meaning -> characters, width`. This file owns
//! `meaning -> intention`, keyed by the same row names, and carries no
//! characters at all. Nothing is duplicated, so nothing can drift.
//!
//! # Why the table is not read from `xi-core` at compile time
//!
//! Because `xi-core` depends on `color-eyre` and `inquire`, both of which
//! are in this crate's banned set, and because `xi-core` will depend on
//! `xi-design-semantic` as soon as the ports land. An edge from the token layer
//! up into a consumer would be the inversion run backwards and then a cycle.
//!
//! The agreement between the two tables is therefore checked rather than
//! compiled: `tests/corpus/xi-core-glyph-table.tsv` is a vendored
//! snapshot of `xi_core::glyph::TABLE`'s names and widths, and
//! `tests/bdd_glyph_intentions.rs` asks both of
//! `audit_glyph_table.py`'s questions of it.
//!
//! # The five meanings `xi-core`'s table does not yet carry
//!
//! The molecule inventory needs a "work not started" glyph, a "faster
//! than usual" glyph, the two transfer directions and a *column*
//! elision, and `xi_core::glyph::TABLE` has a row for none of them. Its
//! fourteen rows were sized by the glyph literals task 14.5 found in
//! the workspace's *current* sources, which is a different set from the
//! vocabulary the design calls for - and that difference is the
//! finding, not a defect in either table. They are declared here in
//! [`AWAITING_A_ROW`] rather than invented, and the check that keeps
//! that honest is the one that *fails* when `xi-core` grows a row for
//! them: an entry may not sit in [`AWAITING_A_ROW`] once it is
//! governed, so the escape hatch retires itself instead of becoming a
//! second vocabulary.
//!
//! The fifth of them is worth reading twice, because it is the defect
//! this layer exists to prevent wearing the layer's own clothes. The
//! reference design has **two** elision glyphs with two documented
//! meanings: U+2026 is "text was long, so it was truncated *in a line*"
//! and U+22EE is "rows were dropped *from a column*". `xi-core`'s table
//! carries one row, named `elision`, and it is the in-line one. Binding
//! the `mol-elision` molecule to that row joins cleanly in *both*
//! directions - the name exists, and nothing is orphaned - and still
//! renders the wrong character, because the join is on a name and that
//! name carries two meanings. So [`GlyphRole::Elision`] is the in-line
//! one it has always been, and the column elision the molecule actually
//! needs is [`GlyphRole::ColumnElision`], declared and not yet
//! governed.

use crate::intention::Intention;

/// A glyph's meaning, keyed by `xi_core::glyph::TABLE`'s row names.
///
/// Named for what the glyph *means*, never for its shape, for the reason
/// task 14.5 gives: "a name that describes the shape invites a second,
/// unrelated use of the same shape, and then there is nothing left to
/// check".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GlyphRole {
  /// The step finished as it was asked to.
  OutcomeOk,
  /// The step did not finish, and the run has an error to report.
  OutcomeFailed,
  /// Work is still running and no outcome is known yet.
  OutcomeInFlight,
  /// The run continued, and the operator has to look at this.
  NeedsAttention,
  /// A state reported with no verdict attached to it.
  StateStated,
  /// The left-hand side became the right-hand side.
  Transition,
  /// Text was too long for the line, so it was truncated. `xi-core`'s
  /// `elision` row, which prints U+2026.
  ///
  /// Not the column elision: see [`Self::ColumnElision`]. Two meanings
  /// on one row key is precisely the drift a glyph table prevents, and
  /// a join that is complete in both directions does not notice it.
  Elision,
  /// One cell of a horizontal rule separating two blocks.
  Rule,
  /// The final child of a tree node, closing its branch.
  TreeLastChild,
  /// An aside inside one line of prose.
  Aside,
  /// Separates two fields packed into one line.
  FieldSeparator,
  /// Present on this side and absent on the other.
  DeltaAdded,
  /// Absent on this side and present on the other.
  DeltaRemoved,
  /// Present on both sides, and different.
  DeltaChanged,
  /// Declared, not yet governed: work that has not started.
  WorkWaiting,
  /// Declared, not yet governed: faster than its usual.
  DeltaFaster,
  /// Declared, not yet governed: content arriving from elsewhere.
  TransferPull,
  /// Declared, not yet governed: content leaving for elsewhere.
  TransferPush,
  /// Declared, not yet governed: rows were dropped from a column.
  ///
  /// The design prints U+22EE for this and U+2026 for
  /// [`Self::Elision`]. A dropped-rows note wearing the truncation
  /// ellipsis says the wrong thing about what was lost.
  ColumnElision,
}

impl GlyphRole {
  /// Every role, governed and declared alike.
  pub const ALL: &'static [Self] = &[
    Self::OutcomeOk,
    Self::OutcomeFailed,
    Self::OutcomeInFlight,
    Self::NeedsAttention,
    Self::StateStated,
    Self::Transition,
    Self::Elision,
    Self::Rule,
    Self::TreeLastChild,
    Self::Aside,
    Self::FieldSeparator,
    Self::DeltaAdded,
    Self::DeltaRemoved,
    Self::DeltaChanged,
    Self::WorkWaiting,
    Self::DeltaFaster,
    Self::TransferPull,
    Self::TransferPush,
    Self::ColumnElision,
  ];

  /// The row key this role expects to find in `xi_core::glyph::TABLE`.
  ///
  /// Mechanical, and the same kebab-case spelling task 14.5 chose, so
  /// the two tables are joined on a key rather than on a convention.
  #[must_use]
  pub const fn row(self) -> &'static str {
    match self {
      Self::OutcomeOk => "outcome-ok",
      Self::OutcomeFailed => "outcome-failed",
      Self::OutcomeInFlight => "outcome-in-flight",
      Self::NeedsAttention => "needs-attention",
      Self::StateStated => "state-stated",
      Self::Transition => "transition",
      Self::Elision => "elision",
      Self::Rule => "rule",
      Self::TreeLastChild => "tree-last-child",
      Self::Aside => "aside",
      Self::FieldSeparator => "field-separator",
      Self::DeltaAdded => "delta-added",
      Self::DeltaRemoved => "delta-removed",
      Self::DeltaChanged => "delta-changed",
      Self::WorkWaiting => "work-waiting",
      Self::DeltaFaster => "delta-faster",
      Self::TransferPull => "transfer-pull",
      Self::TransferPush => "transfer-push",
      Self::ColumnElision => "elision-column",
    }
  }

  /// The role whose row key is exactly `row`.
  #[must_use]
  pub fn from_row(row: &str) -> Option<Self> {
    Self::ALL.iter().copied().find(|role| role.row() == row)
  }

  /// The one intention this glyph is always drawn in.
  ///
  /// > "A renderer MUST NOT emit a glyph in an ink the glyph table does
  /// > not assign it."
  ///
  /// Exhaustive and wildcard-free, so a new role cannot be added without
  /// its ink being decided in the same edit as its meaning. That is the
  /// structural form of "a glyph and its ink always agree": they cannot
  /// be chosen in two places, so they cannot disagree.
  #[must_use]
  pub const fn intention(self) -> Intention {
    match self {
      Self::OutcomeOk | Self::DeltaAdded | Self::DeltaFaster => {
        Intention::SUCCESS
      },
      Self::OutcomeFailed | Self::DeltaRemoved => Intention::DANGER,
      // "A warning is never rendered as ignorable": the warning glyph
      // carries the warning intention, never a recessed ink level.
      Self::NeedsAttention | Self::DeltaChanged => Intention::WARNING,
      // What is live, and what moves.
      Self::OutcomeInFlight | Self::TransferPull | Self::TransferPush => {
        Intention::ACCENT
      },
      // Identity and relation: which thing, not how it is going.
      Self::StateStated => Intention::INK_2,
      Self::Transition | Self::Aside => Intention::INK_3,
      // Structure and absence, both recessed so the content wins.
      Self::Elision
      | Self::ColumnElision
      | Self::Rule
      | Self::TreeLastChild
      | Self::FieldSeparator
      | Self::WorkWaiting => Intention::INK_4,
    }
  }

  /// Whether `xi_core::glyph::TABLE` is expected to carry a row for this
  /// role.
  #[must_use]
  pub fn is_governed(self) -> bool {
    !AWAITING_A_ROW.contains(&self)
  }
}

/// The roles this crate binds an intention to and `xi-core`'s table does
/// not yet carry a glyph for.
///
/// Not an exception list. The check in
/// `tests/bdd_glyph_intentions.rs` fails if any of these turns out to be
/// governed, so adding the rows upstream *forces* this list to shrink
/// rather than letting it rot. An escape hatch that cannot be left open
/// is a migration note with a deadline attached.
pub const AWAITING_A_ROW: &[GlyphRole] = &[
  GlyphRole::WorkWaiting,
  GlyphRole::DeltaFaster,
  GlyphRole::TransferPull,
  GlyphRole::TransferPush,
  GlyphRole::ColumnElision,
];

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_row_key_round_trips() {
    for role in GlyphRole::ALL {
      assert_eq!(GlyphRole::from_row(role.row()), Some(*role));
    }
  }

  #[test]
  fn no_two_roles_share_a_row_key() {
    for (index, role) in GlyphRole::ALL.iter().enumerate() {
      for other in &GlyphRole::ALL[index + 1..] {
        assert_ne!(
          role.row(),
          other.row(),
          "one row key cannot carry two meanings"
        );
      }
    }
  }

  #[test]
  fn a_role_is_keyed_by_meaning_and_not_by_shape() {
    // The same tripwire task 14.5 wrote, asked of this table's keys, so
    // the two halves of one vocabulary cannot drift in naming either.
    const SHAPES: &[&str] = &[
      "check", "cross", "tick", "ballot", "circle", "triangle", "arrow",
      "dash", "dot", "ellipsis", "box", "corner", "plus", "minus", "tilde",
      "bar", "block",
    ];
    for role in GlyphRole::ALL {
      for shape in SHAPES {
        assert!(
          !role.row().contains(shape),
          "row {} is keyed by its shape ({shape})",
          role.row()
        );
      }
    }
  }

  #[test]
  fn a_severity_glyph_never_takes_a_recessed_ink() {
    for role in [
      GlyphRole::OutcomeOk,
      GlyphRole::OutcomeFailed,
      GlyphRole::NeedsAttention,
    ] {
      assert!(
        role.intention().is_hue(),
        "{} carries severity, so it cannot resolve an ink level",
        role.row()
      );
    }
  }
}
