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

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::PathBuf,
};

use xi_design_semantic::{
  AWAITING_A_ROW,
  GlyphRole,
  Scheme,
  WidthClass,
  classify,
};

/// The two fixtures this file reads, listed so the guard below can
/// assert both ship with the crate.
const CAPTURES: &[&str] = &["xi-core-glyph-table.tsv"];

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn corpus(name: &str) -> String {
  fs::read_to_string(corpus_dir().join(name))
    .unwrap_or_else(|e| panic!("corpus capture {name} is readable: {e}"))
}

/// One snapshot row: a meaning, what it prints, and its recorded width.
struct Row {
  name:  String,
  text:  String,
  width: String,
}

fn snapshot() -> Vec<Row> {
  corpus("xi-core-glyph-table.tsv")
    .lines()
    .filter(|line| !line.starts_with('#') && !line.is_empty())
    .skip(1)
    .map(|line| {
      let mut fields = line.split('\t');
      Row {
        name:  fields.next().expect("a row has a name").to_owned(),
        text:  fields.next().expect("a row has text").to_owned(),
        width: fields.next().expect("a row has a width").to_owned(),
      }
    })
    .collect()
}

/// Scenario: the corpus lives inside the crate.
///
/// The rule this guard exists for has broken this change twice. `lab/`
/// is untracked and outside the nix build's source fileset, so a test
/// reading a fixture from there passes on one laptop and aborts inside
/// the build meant to run it.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` or any sibling
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every capture a fixture names is present and non-empty
  for name in CAPTURES {
    assert!(
      !corpus(name).trim().is_empty(),
      "corpus capture {name} is empty; an empty capture proves nothing"
    );
  }

  // AND no fixture reads a capture that is not in that list
  let source =
    fs::read_to_string(manifest.join("tests/bdd_glyph_intentions.rs"))
      .expect("this test file is readable");
  for line in source.lines() {
    if let Some((_, rest)) = line.split_once("corpus(\"") {
      let name = rest.split('"').next().unwrap_or_default();
      assert!(
        CAPTURES.contains(&name),
        "{name} is read by a fixture but not listed in CAPTURES, so nothing \
         checks that it ships with the crate"
      );
    }
  }
}

/// Scenario: nothing prints undefined.
///
/// Every row `xi-core` prints has an intention here. This is the
/// direction that stops a glyph reaching a terminal with nobody having
/// decided what ink it wears - the state the reference document was in
/// when 29 glyphs were printed against a table of 13 rows.
#[test]
fn every_governed_row_has_an_intention() {
  let bound: BTreeSet<&str> =
    GlyphRole::ALL.iter().map(|role| role.row()).collect();
  let mut missing = Vec::new();
  for row in snapshot() {
    if !bound.contains(row.name.as_str()) {
      missing.push(row.name);
    }
  }
  assert!(
    missing.is_empty(),
    "these rows print and no intention is bound to them: {missing:?}"
  );
}

/// Scenario: nothing is defined that is no longer used.
///
/// The other direction, and the one that caught a box-drawing tee left
/// behind when the span pointer stopped needing one. A `GlyphRole` whose
/// row key no longer exists in `xi-core`'s table is an intention bound to
/// a glyph nothing prints.
///
/// The exception list is [`AWAITING_A_ROW`], and it is not a loophole:
/// the next scenario fails if anything in it becomes governed, so adding
/// the rows upstream *forces* the list to shrink.
#[test]
fn every_bound_role_is_a_row_that_prints() {
  let printed: BTreeSet<String> =
    snapshot().into_iter().map(|row| row.name).collect();
  let mut orphaned = Vec::new();
  for role in GlyphRole::ALL {
    if role.is_governed() && !printed.contains(role.row()) {
      orphaned.push(role.row());
    }
  }
  assert!(
    orphaned.is_empty(),
    "these intentions are bound to a glyph no surface prints: {orphaned:?}; \
     either `xi-core` lost the row or it was never there and the role belongs \
     in AWAITING_A_ROW"
  );
}

/// Scenario: the escape hatch retires itself.
///
/// An entry in [`AWAITING_A_ROW`] is a claim that `xi-core` has no row
/// for that meaning *yet*. The moment it does, this fails, and the only
/// way to make it pass is to remove the entry - at which point the
/// previous scenario starts governing it. An escape hatch that cannot be
/// left open is a migration note with a deadline attached, which is a
/// different thing from an exception list.
#[test]
fn nothing_awaits_a_row_that_already_exists() {
  let printed: BTreeSet<String> =
    snapshot().into_iter().map(|row| row.name).collect();
  for role in AWAITING_A_ROW {
    assert!(
      !printed.contains(role.row()),
      "`{}` now has a row in xi-core's table; remove it from AWAITING_A_ROW \
       so the two-directional check starts governing it",
      role.row()
    );
  }
  // And the list is a short, named set rather than a growing one.
  assert_eq!(
    AWAITING_A_ROW.len(),
    5,
    "five meanings the molecule inventory needs and task 14.5's fourteen rows \
     do not carry; a sixth is a decision, not a drive-by"
  );
  // The fifth was that decision, taken deliberately: `elision-column`.
  // `xi-core`'s `elision` row is the in-LINE truncation, and binding
  // `mol-elision` to it renders the ellipsis for a dropped-rows note
  // while joining cleanly in both directions, which is the one failure
  // this file cannot see by counting. Named here so that removing it
  // means deciding again rather than tidying up.
  assert!(
    AWAITING_A_ROW.contains(&GlyphRole::ColumnElision),
    "the column elision is a meaning of its own, not a spelling of the \
     in-line one"
  );
  assert_ne!(GlyphRole::ColumnElision.row(), GlyphRole::Elision.row());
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
  let mut by_text: BTreeMap<String, Vec<String>> = BTreeMap::new();
  for row in snapshot() {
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
  for row in snapshot() {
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
  let recorded = |name: &str| {
    match name {
      "Narrow" => WidthClass::Narrow,
      "Ambiguous" => WidthClass::Ambiguous,
      "Wide" => WidthClass::Wide,
      "Fullwidth" => WidthClass::Fullwidth,
      other => panic!("unknown recorded width class {other}"),
    }
  };
  for row in snapshot() {
    let expected = recorded(&row.width);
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

/// Scenario: the snapshot is still a snapshot *of* something.
///
/// The one hole a vendored fixture leaves. Every scenario above joins
/// `GlyphRole` against `xi-core`'s table *as this file last recorded
/// it*, so a row added upstream tomorrow is invisible to all of them:
/// the two-directional check would keep passing while the vocabulary and
/// the intentions had quietly parted.
///
/// This closes it opportunistically rather than structurally, and the
/// difference matters enough to state. `nix/crane.nix` builds each
/// member from its own dependency closure and stubs every other crate,
/// so inside `nix flake check` the path below does not exist and this
/// scenario *skips*. A skip is not a pass: it is why the snapshot
/// remains the authority there, and why the structural fix is the
/// workspace-wide architecture gate of task 15.5, which reads the git
/// tree and can see both crates at once. What this buys is that the
/// drift is caught on the first `cargo test` after the upstream edit,
/// which is the moment it is cheapest to fix.
#[test]
fn the_snapshot_still_matches_xi_core_when_its_source_is_visible() {
  // GIVEN `xi-core`'s glyph table, if this build can see it at all
  let source =
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../xi-core/src/glyph.rs");
  let Ok(text) = fs::read_to_string(&source) else {
    return;
  };
  let Some((_, table)) = text.split_once("pub const TABLE") else {
    return;
  };
  let table = table.split("];").next().unwrap_or_default();

  // WHEN its rows are read back out
  let field = |block: &str, key: &str| -> Option<String> {
    block
      .split_once(&format!("{key}:"))
      .and_then(|(_, rest)| rest.split_once('"'))
      .and_then(|(_, rest)| rest.split_once('"'))
      .map(|(value, _)| value.to_owned())
  };
  let mut upstream: BTreeMap<String, (String, String)> = BTreeMap::new();
  for block in table.split("Glyph {").skip(1) {
    let (Some(name), Some(glyph)) =
      (field(block, "name"), field(block, "text"))
    else {
      continue;
    };
    let width = block
      .split_once("width:")
      .and_then(|(_, rest)| rest.split_once("Width::"))
      .and_then(|(_, rest)| rest.split(',').next())
      .map(str::trim)
      .unwrap_or_default()
      .to_owned();
    upstream.insert(name, (glyph, width));
  }
  assert!(
    !upstream.is_empty(),
    "{} was readable and no row came out of it, which means this parser \
     stopped matching the table rather than the table being empty",
    source.display()
  );

  // THEN the vendored snapshot says exactly the same thing
  let vendored: BTreeMap<String, (String, String)> = snapshot()
    .into_iter()
    .map(|row| (row.name, (row.text, row.width)))
    .collect();
  assert_eq!(
    vendored, upstream,
    "tests/corpus/xi-core-glyph-table.tsv has drifted from \
     xi_core::glyph::TABLE; regenerate it, and decide an intention for any \
     new row"
  );
}
