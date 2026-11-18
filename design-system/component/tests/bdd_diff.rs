//! A diff, as one family with two modes.
//!
//! Section 6.6. The claim under test is that the two diffs in this
//! workspace differ only in what a row COVERS, never in how a change is
//! marked, so one family serves both.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Change, Diff, Mode, Pen, Row, Surface, diff};
use xi_design_semantic::{
  Capabilities,
  Environment,
  GlyphRole,
  Indent,
  Scheme,
};

fn rows(with_values: bool) -> Vec<Row> {
  vec![
    Row {
      change: Change::Added,
      name:   "PATH".to_owned(),
      value:  with_values.then(|| "/nix/store/aaa-bin".to_owned()),
    },
    Row {
      change: Change::Removed,
      name:   "LD_PRELOAD".to_owned(),
      value:  None,
    },
    Row {
      change: Change::Changed,
      name:   "CC".to_owned(),
      value:  with_values.then(|| "clang".to_owned()),
    },
    Row {
      change: Change::Context,
      name:   "HOME".to_owned(),
      value:  None,
    },
  ]
}

fn render(mode: Mode, with_values: bool, term: &str) -> String {
  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty(term));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    diff(
      &mut pen,
      &Diff {
        mode,
        rows: rows(with_values),
      },
      Indent::NONE,
    )
    .expect("the diff draws");
  }
  text
}

/// Scenario: both modes mark a change identically.
///
/// The whole claim of the family. If a code diff and a data diff marked
/// an addition differently, they would be two components wearing one
/// name, and a reader who had learned one would not have learned the
/// other.
#[test]
fn the_two_modes_mark_a_change_the_same_way() {
  let code = render(Mode::Code, false, "dumb");
  let data = render(Mode::Data, false, "dumb");
  assert_eq!(
    code, data,
    "the modes differ on how a change is marked, so they are not one family"
  );
}

/// Scenario: and the marks are the glyph rows, not characters.
#[test]
fn every_mark_is_a_glyph_row() {
  let bytes = render(Mode::Data, false, "dumb");
  for role in [
    GlyphRole::DeltaAdded,
    GlyphRole::DeltaRemoved,
    GlyphRole::DeltaChanged,
  ] {
    assert!(
      bytes.contains(role.text()),
      "{:?}'s mark is missing:\n{bytes}",
      role
    );
  }
}

/// Scenario: a context row carries no mark and still lines up.
///
/// A diff that drew a glyph on every line would spend its loudest
/// channel on the rows carrying no news, and a reader would have to
/// filter the marks to find the changes. So an unchanged row takes the
/// space a mark would have occupied and no glyph.
#[test]
fn a_context_row_takes_the_gap_and_no_glyph() {
  let bytes = render(Mode::Data, false, "dumb");
  let context = bytes
    .lines()
    .find(|line| line.contains("HOME"))
    .expect("the context row is drawn");

  for role in [
    GlyphRole::DeltaAdded,
    GlyphRole::DeltaRemoved,
    GlyphRole::DeltaChanged,
  ] {
    assert!(
      !context.contains(role.text()),
      "a context row wears {:?}: {context:?}",
      role
    );
  }

  // AND it starts where a marked row's name starts, so the column holds.
  let marked = bytes
    .lines()
    .find(|line| line.contains("PATH"))
    .expect("the added row is drawn");
  let column = |line: &str| {
    line
      .char_indices()
      .find(|(_, c)| c.is_ascii_uppercase())
      .map(|(i, _)| line[..i].chars().count())
  };
  assert_eq!(
    column(context),
    column(marked),
    "a context row does not line up with a marked \
     one:\n{context:?}\n{marked:?}"
  );
}

/// Scenario: the transition between two sides is a glyph, not an arrow.
///
/// `->` typed at a call site is the shape this whole change exists to
/// remove, and `transition` has been a glyph row since before it.
#[test]
fn the_transition_is_a_row() {
  let bytes = render(Mode::Data, true, "dumb");
  assert!(
    bytes.contains(GlyphRole::Transition.text()),
    "the transition glyph is missing:\n{bytes}"
  );
  assert!(
    !bytes.contains("->"),
    "the diff typed an arrow instead of naming the row:\n{bytes}"
  );
}

/// Scenario: added, removed and changed resolve three different inks.
///
/// Asserted on the resolved palette entries rather than the bytes,
/// because at Tier 0 there is no ink at all and at higher tiers the
/// escape runs are not what the claim is about.
#[test]
fn the_three_changes_resolve_three_inks() {
  let entries: Vec<&str> = [
    GlyphRole::DeltaAdded,
    GlyphRole::DeltaRemoved,
    GlyphRole::DeltaChanged,
  ]
  .iter()
  .map(|role| role.intention().ink(Scheme::Dark).palette_name())
  .collect();

  assert_eq!(
    entries.len(),
    entries
      .iter()
      .collect::<std::collections::BTreeSet<_>>()
      .len(),
    "two changes share an ink, so they are distinguishable only by glyph: \
     {entries:?}"
  );
}

/// Scenario: the family draws nothing when there is nothing to show.
///
/// An empty diff is a real answer - two things that are the same - and a
/// component that emitted a blank line for it would make "no changes"
/// look like a rendering fault.
#[test]
fn an_empty_diff_draws_nothing() {
  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty("dumb"));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    diff(
      &mut pen,
      &Diff {
        mode: Mode::Code,
        rows: Vec::new(),
      },
      Indent::NONE,
    )
    .expect("an empty diff draws");
  }
  assert!(text.is_empty(), "an empty diff drew {text:?}");
}
