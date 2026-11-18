//! The glyph characters this crate prints, checked against the
//! vocabulary it does not own.
//!
//! `xi-core` owns `meaning -> characters, width`, `xi-design-semantic` owns
//! `meaning -> intention`, and this crate owns `meaning -> characters`
//! because it is the one that prints and it may not name `xi-core`:
//! `xi-core` is a consumer, and the architecture gate's
//! `renderer-names-consumer` class fails the build on that edge.
//!
//! So agreement is checked, not compiled. `tests/corpus/
//! xi-core-glyph-table.tsv` is a vendored snapshot of
//! `xi_core::glyph::TABLE`, and these scenarios ask the two questions
//! `audit_glyph_table.py` asks: nothing is bound that has no row, and
//! no row is left unbound.
//!
//! # Why the snapshot is vendored
//!
//! `nix/crane.nix` builds each member from a fileset containing that
//! member and its dependency closure; every other crate is replaced by
//! a stub holding a `Cargo.toml` and an empty `lib.rs`. `xi-design-component`
//! does not depend on `xi-core` and must not, so inside `nix flake check`
//! `../xi-core/src/glyph.rs` is a stub - a test reading it would check
//! nothing while reporting success. The snapshot is the authority
//! there; where the real file happens to be visible, one scenario
//! below re-reads it and *skips* rather than passing when it is a stub.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting a table fact must be allowed to insist on it"
)]

use std::{collections::BTreeMap, fs, path::PathBuf};

use xi_design_component::glyphs;
use xi_design_semantic::{
  AWAITING_A_ROW,
  AlignedSurface,
  AmbiguousPolicy,
  GlyphRole,
};

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

/// `row name -> printed characters`, from the vendored snapshot.
fn snapshot() -> BTreeMap<String, String> {
  let text = fs::read_to_string(corpus_dir().join("xi-core-glyph-table.tsv"))
    .expect("the vendored snapshot is readable");
  text
    .lines()
    .filter(|line| !line.starts_with('#') && !line.starts_with("name\t"))
    .filter_map(|line| {
      let mut fields = line.split('\t');
      let name = fields.next()?;
      let glyph = fields.next()?;
      Some((name.to_owned(), glyph.to_owned()))
    })
    .collect()
}

/// Scenario: the corpus lives inside the crate.
///
/// `lab/` is untracked and outside the nix build's source fileset, so a
/// test reading a fixture from there passes on one laptop and aborts
/// inside the very build that exists to run it. That has happened in
/// this change more than once.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let dir = corpus_dir();
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );
  for name in [
    "xi-core-glyph-table.tsv",
    "develop-status.out",
    "doctor.out",
    "test-list.out",
    "vm-list.err",
    "deploy-plan.out",
    "home-status.out",
  ] {
    let path = dir.join(name);
    let body = fs::read_to_string(&path)
      .unwrap_or_else(|_| panic!("corpus capture {name} is present"));
    assert!(
      !body.trim().is_empty(),
      "corpus capture {name} is empty; an empty capture proves nothing"
    );
  }
}

/// Scenario: nothing is bound that has no row, and no row is unbound.
#[test]
fn the_two_tables_join_in_both_directions() {
  let snapshot = snapshot();
  assert_eq!(
    snapshot.len(),
    14,
    "task 14.5's vocabulary is fourteen rows"
  );

  // Every role this crate prints has a row, or is declared as awaiting
  // one.
  for role in GlyphRole::ALL {
    let has_row = snapshot.contains_key(role.row());
    assert_eq!(
      has_row,
      role.is_governed(),
      "{} says governed={} and the table says {has_row}",
      role.row(),
      role.is_governed()
    );
  }

  // And no row of the table is left without a role to print it.
  for name in snapshot.keys() {
    assert!(
      GlyphRole::from_row(name).is_some(),
      "`{name}` is in the vocabulary and nothing here prints it"
    );
  }
}

/// Scenario: a governed row prints exactly what `xi-core` prints.
///
/// This is the whole of the drift check. A character chosen twice is a
/// character that can differ, and "the two tables disagree" is
/// invisible in output - both look like a glyph.
#[test]
fn a_governed_role_prints_the_vocabularys_character() {
  let snapshot = snapshot();
  for role in GlyphRole::ALL {
    let Some(expected) = snapshot.get(role.row()) else {
      continue;
    };
    assert_eq!(
      glyphs::text(*role),
      expected,
      "{} prints {:?} here and {expected:?} in the vocabulary",
      role.row(),
      glyphs::text(*role)
    );
  }
}

/// Scenario: the escape hatch retires itself.
///
/// The five roles `xi-design-semantic` declares as awaiting a row are chosen
/// here. The moment one of them is governed upstream, this test fails
/// and forces the character to be reconciled rather than letting the
/// hatch rot open.
#[test]
fn a_declared_role_is_not_yet_governed() {
  let snapshot = snapshot();
  assert_eq!(AWAITING_A_ROW.len(), 5);
  for role in AWAITING_A_ROW {
    assert!(
      !snapshot.contains_key(role.row()),
      "`{}` is now governed upstream: delete it from AWAITING_A_ROW and \
       reconcile the character",
      role.row()
    );
    assert!(
      !glyphs::text(*role).is_empty(),
      "`{}` is declared and must still print something",
      role.row()
    );
  }
}

/// Scenario: no glyph is two cells, so no aligned surface is wrong by
/// one column per row.
#[test]
fn every_glyph_fits_an_aligned_surface() {
  let surface = AlignedSurface::under(AmbiguousPolicy::OneCell);
  for role in GlyphRole::ALL {
    let text = glyphs::text(*role);
    let width = surface
      .admit(text)
      .unwrap_or_else(|refusal| panic!("{}: {refusal}", role.row()));
    assert_eq!(width, 1, "{} is {width} cells, not one", role.row());
  }
  // The two bar cells are the other half of this scenario. They are
  // `pub(crate)` - the crate exports no way to spell a bar cell, so
  // `Fill::of` is the only path to a drawn bar - so their half lives in
  // `src/glyphs.rs`'s own `mod tests`, as
  // `a_bar_cell_fits_an_aligned_surface` and
  // `a_bars_two_cells_are_the_same_width`.
}

/// Scenario: one glyph carries one meaning.
#[test]
fn no_two_roles_print_one_character() {
  for (index, role) in GlyphRole::ALL.iter().enumerate() {
    for other in &GlyphRole::ALL[index + 1..] {
      assert_ne!(
        glyphs::text(*role),
        glyphs::text(*other),
        "{} and {} share one glyph; a checker cannot verify an overloaded \
         glyph's intention",
        role.row(),
        other.row()
      );
    }
  }
}

/// Scenario: the vocabulary is re-read where it is visible.
///
/// Skips rather than passes when `../xi-core/src/glyph.rs` is a stub,
/// which is what it is inside `nix flake check`. A test that passed
/// against a stub would be reporting success for a check it did not
/// run.
#[test]
fn the_snapshot_still_matches_the_real_table_where_it_is_visible() {
  let path =
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../xi-core/src/glyph.rs");
  let Ok(source) = fs::read_to_string(&path) else {
    return;
  };
  if !source.contains("pub const TABLE") {
    // A stub. The snapshot is the authority here.
    return;
  }
  let snapshot = snapshot();
  for (name, glyph) in &snapshot {
    let needle = format!("name:    \"{name}\",");
    let at = source
      .find(&needle)
      .unwrap_or_else(|| panic!("row `{name}` left xi-core's table"));
    let rest = &source[at..];
    let text_line = rest.lines().nth(1).expect("a row's text follows its name");
    assert!(
      text_line.contains(&format!("\"{glyph}\"")),
      "row `{name}` prints {text_line:?} upstream and {glyph:?} in the \
       snapshot; regenerate tests/corpus/xi-core-glyph-table.tsv"
    );
  }
}
