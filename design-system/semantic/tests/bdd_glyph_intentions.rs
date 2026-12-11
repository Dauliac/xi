//! Task 4.4: the glyph-to-intention table as data, complete in **both**
//! directions.
//!
//! `lab/nix-error-dx/design/audit_glyph_table.py` asks a document two
//! questions, because they are two different completeness claims:
//!
//! * every glyph a surface prints has a row the reader can look up, and
//! * every row has a surface that prints it.
//!
//! "A glyph with no entry and an entry no surface prints are both
//! errors." This file asks both of the *join* between
//! `xi_core::glyph::TABLE` and [`xi_design_semantic::GlyphRole`], because that
//! join is where this change's version of the question lives: the first
//! table owns `meaning -> characters`, the second owns
//! `meaning -> intention`, and a row in either with no partner in the
//! other is a glyph nobody has decided the ink for or an ink nobody
//! prints.
//!
//! # Why the snapshot
//!
//! `xi-design-semantic` does not and must not depend on `xi-core`: `xi-core`
//! carries `color-eyre` and `inquire`, both banned here, and it will
//! depend on `xi-design-semantic` as soon as the ports land. Reading
//! `../xi-core/src/glyph.rs` from disk is worse than a dependency rather
//! than better: `nix/crane.nix` builds each member from its own
//! dependency closure and replaces every other crate with a stub, so
//! inside `nix flake check` that path holds an empty `lib.rs` and the
//! test would pass while checking nothing. `tests/corpus/` is vendored
//! for exactly that reason. See its README.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::collections::{BTreeMap, BTreeSet};

use xi_design_primitive::glyph;
use xi_design_semantic::{GlyphRole, Scheme, WidthClass, classify};

/// Every meaning the one table carries.
///
/// This used to parse a vendored TSV snapshot of `xi-core`'s table,
/// because `xi-core` was a consumer and a crate on the renderer side
/// could not name it. The table now lives in `xi-design-primitive`,
/// which this crate already depends on, so the test reads the real
/// thing. A snapshot that can be replaced by the value it snapshots was
/// only ever a workaround for a layering defect, and the defect is the
/// one task 3.1 removed.
fn printed() -> BTreeSet<&'static str> {
  glyph::TABLE.iter().map(|row| row.name).collect()
}

/// Scenario: the table is complete in both directions.
///
/// Task 3.5. Two assertions that used to be two tests with an exception
/// list between them.
///
/// A role with no row is an intention bound to a glyph nothing prints.
/// A row with no role is a character no surface can ask for. Before task
/// 3.1 only the first direction could be checked, and only against an
/// exception list named `AWAITING_A_ROW`, because the table lived in a
/// consumer crate that had no reason to grow rows a renderer needed.
///
/// The list is gone. Not emptied: deleted, along with the
/// `is_governed` predicate that read it, because an empty exception
/// list is an invitation to refill it. Both directions are now total.
#[test]
fn the_table_and_the_roles_cover_each_other_exactly() {
  let printed = printed();
  let bound: BTreeSet<&str> =
    GlyphRole::ALL.iter().map(|role| role.row()).collect();

  let orphaned: Vec<&str> = bound.difference(&printed).copied().collect();
  assert!(
    orphaned.is_empty(),
    "these intentions are bound to a glyph no surface prints: {orphaned:?}"
  );

  let unreachable: Vec<&str> = printed.difference(&bound).copied().collect();
  assert!(
    unreachable.is_empty(),
    "these rows carry a character no role can ask for: {unreachable:?}"
  );
}

/// Scenario: the column elision stayed a meaning of its own.
///
/// The one failure the counting above cannot see. `elision` is the
/// in-LINE truncation; `elision-column` is the dropped-rows note. They
/// join cleanly in both directions whichever way they are bound, so a
/// merge would pass every check here and still print an ellipsis where
/// the design prints a vertical one.
///
/// It was the fifth and last entry in `AWAITING_A_ROW`, taken as a
/// deliberate decision rather than a gap. Asserted here so that merging
/// them means deciding again rather than tidying up.
#[test]
fn the_column_elision_is_not_a_spelling_of_the_in_line_one() {
  assert_ne!(GlyphRole::ColumnElision.row(), GlyphRole::Elision.row());
  assert_ne!(GlyphRole::ColumnElision.text(), GlyphRole::Elision.text());
}

/// Scenario: a glyph and its ink always agree.
///
/// The binding is a `match` with no wildcard arm, so the interesting
/// property is not that every role *has* an intention - it cannot
/// compile otherwise - but that the severity ones took a hue. "A warning
/// is never rendered as ignorable."
#[test]
fn a_severity_glyph_never_takes_a_recessed_ink() {
  for role in [
    GlyphRole::OutcomeOk,
    GlyphRole::OutcomeFailed,
    GlyphRole::NeedsAttention,
    GlyphRole::DeltaAdded,
    GlyphRole::DeltaRemoved,
    GlyphRole::DeltaChanged,
  ] {
    let intention = role.intention();
    assert!(
      intention.is_hue(),
      "{} carries severity and resolved {}, an ink level",
      role.row(),
      intention.ink(Scheme::Dark).palette_name()
    );
    assert_eq!(intention.recession(), None);
  }
}

/// Scenario: structure recedes so content wins.
#[test]
fn a_structural_glyph_never_takes_a_hue() {
  for role in [
    GlyphRole::Rule,
    GlyphRole::TreeLastChild,
    GlyphRole::FieldSeparator,
    GlyphRole::Elision,
  ] {
    assert!(
      !role.intention().is_hue(),
      "{} is scaffolding; a hue on it competes with what it holds",
      role.row()
    );
  }
}

/// Scenario: one glyph carries one meaning.
///
/// Checked over the snapshot's characters rather than over the role
/// names, because the overloading this forbids is of the *shape*: `.`
/// doubling as a fact separator and a bar's empty cell, or a triangle
/// doubling as "then" and "you are here".
#[test]
fn no_character_carries_two_meanings() {
  let mut by_text: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
  for row in glyph::TABLE {
    by_text.entry(row.text).or_default().push(row.name);
  }
  for (text, names) in by_text {
    assert_eq!(
      names.len(),
      1,
      "{names:?} share one character ({}); a checker cannot verify an \
       overloaded glyph's intention",
      text.escape_unicode()
    );
  }
}

/// Scenario: and this crate's own classifier agrees that none of them is
/// two cells.
///
/// `audit_width.py` finds zero Wide or Fullwidth glyphs across 1 668
/// non-ASCII occurrences. The same question, asked of the vocabulary by
/// the classifier that will actually be aligning output.
#[test]
fn no_governed_glyph_is_two_cells() {
  for row in glyph::TABLE {
    for ch in row.text.chars() {
      let class = classify(ch);
      assert!(
        class.fits_an_aligned_surface(),
        "{} prints U+{:04X}, classified {class:?}: two cells under every \
         configuration",
        row.name,
        u32::from(ch)
      );
    }
  }
}

/// Scenario: the classifier is never more permissive than the recorded
/// width.
///
/// Deliberately an inequality and not an equality. The two tables were
/// built from different Unicode editions and by different means - one by
/// hand per row, one generated - and demanding they agree exactly would
/// turn a harmless edition difference into a build failure. What must
/// never happen is this crate calling something *narrower* than
/// `xi-core` recorded, because that is the direction that silently
/// misaligns a column.
#[test]
fn the_classifier_is_never_more_permissive_than_the_snapshot() {
  let risk = |class: WidthClass| {
    match class {
      WidthClass::Zero => 0_u8,
      WidthClass::Narrow => 1,
      WidthClass::Ambiguous => 2,
      WidthClass::Wide | WidthClass::Fullwidth => 3,
    }
  };
  // The table's own width class, mapped across rather than parsed out
  // of a snapshot's text column. Exhaustive, so a new variant in
  // `xi-design-primitive` stops this compiling instead of reaching the
  // `other => panic!` arm the string version needed.
  let recorded = |width: glyph::Width| {
    match width {
      glyph::Width::Narrow => WidthClass::Narrow,
      glyph::Width::Ambiguous => WidthClass::Ambiguous,
      glyph::Width::Wide => WidthClass::Wide,
      glyph::Width::Fullwidth => WidthClass::Fullwidth,
    }
  };
  for row in glyph::TABLE {
    let expected = recorded(row.width);
    for ch in row.text.chars() {
      assert!(
        risk(classify(ch)) >= risk(expected),
        "{} records {expected:?} and this crate classifies U+{:04X} as {:?}, \
         which is narrower; that is the direction that misaligns a column \
         without anybody noticing",
        row.name,
        u32::from(ch),
        classify(ch)
      );
    }
  }
}
