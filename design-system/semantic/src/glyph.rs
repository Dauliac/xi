//! The glyph-to-intention table, as data and checkable in both
//! directions.
//!
//! # What this file deliberately does not contain
//!
//! A glyph character. Not one. That was true when the characters lived in
//! `xi-core` and it is still true now that they live in
//! `xi-design-primitive`: this tier owns `meaning -> intention`, keyed by
//! the same row names, and carries no characters at all. Nothing is
//! duplicated, so nothing can drift.
//!
//! What changed is that the division is no longer *forced*. It used to be
//! stated as a workaround:
//!
//! > Because `xi-core` depends on `color-eyre` and `inquire`, both of
//! > which are in this crate's banned set ... An edge from the token
//! > layer up into a consumer would be the inversion run backwards and
//! > then a cycle.
//!
//! So the agreement between the two tables was *checked* rather than
//! compiled, against a vendored TSV snapshot. That snapshot is gone. The
//! table is a tier below this one now, named directly, and
//! `tests/bdd_glyph_intentions.rs` reads the real rows. A snapshot that
//! can be replaced by the value it snapshots was only ever a workaround
//! for a layering defect.
//!
//! # The five meanings that had no row
//!
//! `AWAITING_A_ROW` stood here, naming a "work not started" glyph, a
//! "faster than usual" glyph, the two transfer directions and a *column*
//! elision, each bound to an intention here and carrying no character
//! anywhere. Its own documentation called it "a migration note with a
//! deadline attached".
//!
//! The deadline was task 3.3. The list could not shrink on its own terms,
//! because the table lived in a consumer crate that had no reason to grow
//! rows a renderer needed; moving the table removed the reason rather
//! than the symptom, and the five rows landed in the same edit. The
//! constant is deleted rather than emptied, along with the `is_governed`
//! predicate that read it, because an empty exception list is an
//! invitation to refill it.
//!
//! # The one that is worth reading twice
//!
//! The fifth of those five is the defect this layer exists to prevent,
//! wearing the layer's own clothes. The reference design has **two**
//! elision glyphs with two documented meanings: U+2026 is "text was long,
//! so it was truncated *in a line*" and U+22EE is "rows were dropped
//! *from a column*".
//!
//! The old table carried one row named `elision`, the in-line one.
//! Binding the `mol-elision` molecule to it joins cleanly in *both*
//! directions, the name exists and nothing is orphaned, and still renders
//! the wrong character, because the join is on a name and that name
//! carried two meanings. A completeness check cannot see that. So
//! [`GlyphRole::Elision`] stays the in-line one,
//! [`GlyphRole::ColumnElision`] is its own meaning with its own row, and
//! a test asserts the two print different characters so that merging them
//! means deciding again rather than tidying up.

use xi_design_primitive::glyph;

use crate::intention::Intention;

/// A glyph's meaning, keyed by the value tier's table row names.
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
  /// Work that has not started, and is not blocked.
  WorkWaiting,
  /// Faster than its usual, by a measured amount.
  DeltaFaster,
  /// Content arriving from somewhere else.
  TransferPull,
  /// Content leaving for somewhere else.
  TransferPush,
  /// Rows were dropped from a column.
  ///
  /// The design prints U+22EE for this and U+2026 for
  /// [`Self::Elision`]. A dropped-rows note wearing the truncation
  /// ellipsis says the wrong thing about what was lost.
  ColumnElision,
  /// Opens a delimited label.
  LabelOpen,
  /// Closes one.
  LabelClose,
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
    Self::LabelOpen,
    Self::LabelClose,
  ];

  /// The row key this role resolves in the value tier's table.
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
      Self::LabelOpen => "label-open",
      Self::LabelClose => "label-close",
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
      // What is live. Amber, because an operator reading a running
      // build reads amber as the thing working right now, which is what
      // every build tool they use spends amber on.
      Self::OutcomeInFlight => Intention::IN_FLIGHT,
      // What moves. Deliberately NOT the same hue as what is live: a
      // node building and bytes arriving are two different facts, and
      // the surface this change is measured against shows them in one
      // frame. Transfer keeps the accent.
      Self::TransferPull | Self::TransferPush => Intention::ACCENT,
      // Identity and relation: which thing, not how it is going.
      Self::StateStated => Intention::INK_2,
      // Relation, and the delimiters that wrap a label. Both are
      // structure, so both recede and what they frame wins. A label's
      // own word takes the flag atom's ink, which is how one label
      // carries a recessed `default` and a warning `dirty`.
      Self::Transition | Self::Aside | Self::LabelOpen | Self::LabelClose => {
        Intention::INK_3
      },
      // Structure and absence, both recessed so the content wins.
      Self::Elision
      | Self::ColumnElision
      | Self::Rule
      | Self::TreeLastChild
      | Self::FieldSeparator
      | Self::WorkWaiting => Intention::INK_4,
    }
  }

  /// The character this role prints.
  ///
  /// Resolved from `xi-design-primitive`'s table by this role's own
  /// [`row`](Self::row) key, so the character and the intention are
  /// answered by the same value and cannot be chosen in two places. That
  /// is the whole repair: `xi-ui` used to answer the first and this crate
  /// the second, with a vendored snapshot keeping them in step.
  ///
  /// # Why this returns a string and not the table's row type
  ///
  /// Because a tier may not hand out the tier below it. A `Glyph` handed
  /// out here would put an `xi-design-primitive` type in this crate's
  /// public API, which is the one move a crate graph cannot see and which
  /// `layer-reexport-leak` exists to catch. A character is an *answer*:
  /// it offers no route back to the table it came from, exactly as
  /// `UNICODE_VERSION` does.
  ///
  /// # Panics
  ///
  /// Never, and structurally rather than hopefully: [`row`](Self::row) is
  /// exhaustive over `GlyphRole`, the table is keyed by those same row
  /// names, and `tests/bdd_glyph_intentions.rs` asserts the two sets are
  /// equal in both directions. A missing row is a failing test rather
  /// than a runtime panic.
  #[must_use]
  pub const fn text(self) -> &'static str {
    glyph::text_of(self.row())
  }
}

// `AWAITING_A_ROW` stood here: the five roles this crate bound an
// intention to and `xi-core`'s table carried no character for. It is
// deleted rather than emptied, because an empty exception list is an
// invitation to refill it.
//
// Its own documentation described it as "a migration note with a
// deadline attached", and the deadline was task 3.3. The list could not
// shrink on its own terms: it existed because the table lived in a
// CONSUMER crate, which a renderer may not name and which had no reason
// to grow rows a renderer needed. Moving the table into the value tier
// removed the reason rather than the symptom, and the five rows landed
// in the same edit.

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
