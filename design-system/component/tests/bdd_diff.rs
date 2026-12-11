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

use xi_design_component::{Line, Pen, Surface, diff};
use xi_design_semantic::{
  Capabilities,
  Environment,
  GlyphRole,
  Indent,
  Scheme,
};
use xi_view::{
  Block,
  Diff,
  DiffMode,
  DiffRow,
  Listing,
  Renderer,
  Report,
  View,
  ViewName,
};

/// Four rows, one per change, with or without the sides.
///
/// `with_values` is what tells the two halves of the suite apart: the
/// marks are asserted on rows that carry no sides, so a claim about how a
/// change is marked cannot pass because of what is beside it.
fn rows(with_values: bool) -> Vec<DiffRow> {
  let side = |text: &str| with_values.then(|| text.to_owned());
  vec![
    DiffRow::added("PATH", side("/usr/bin")),
    DiffRow::removed("LD_PRELOAD", None),
    if with_values {
      DiffRow::changed("CC", "gcc", "clang")
    } else {
      DiffRow {
        change: xi_view::Change::Changed,
        name:   "CC".to_owned(),
        before: None,
        after:  None,
      }
    },
    DiffRow::context("HOME"),
  ]
}

fn render(mode: DiffMode, with_values: bool, term: &str) -> String {
  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty(term));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    diff(
      &mut pen,
      &Diff {
        mode,
        rows: Listing::all(rows(with_values)),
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
  let code = render(DiffMode::Code, false, "dumb");
  let data = render(DiffMode::Data, false, "dumb");
  assert_eq!(
    code, data,
    "the modes differ on how a change is marked, so they are not one family"
  );
}

/// Scenario: and the marks are the glyph rows, not characters.
#[test]
fn every_mark_is_a_glyph_row() {
  let bytes = render(DiffMode::Data, false, "dumb");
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
  let bytes = render(DiffMode::Data, false, "dumb");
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

/// Scenario: the transition is drawn between two sides, and only then.
///
/// `->` typed at a call site is the shape this whole change exists to
/// remove, and `transition` has been a glyph row since before it.
///
/// The second half is the part the one-value model got wrong. An addition
/// has an after and no before, so `python 3.12` is the row; drawing a
/// transition there would read as `python -> 3.12`, which says something
/// false about a package that was simply added. The mark belongs to the
/// row, not to the mode.
#[test]
fn the_transition_separates_two_sides_and_nothing_else() {
  let both = render(DiffMode::Data, true, "dumb");
  assert!(
    both.contains(GlyphRole::Transition.text()),
    "the transition glyph is missing:\n{both}"
  );
  assert!(
    !both.contains("->"),
    "the diff typed an arrow instead of naming the row:\n{both}"
  );

  // The changed row has both sides and wears it...
  let changed = both
    .lines()
    .find(|line| line.contains("CC"))
    .expect("the changed row is drawn");
  assert!(
    changed.contains(GlyphRole::Transition.text()),
    "{changed:?}"
  );

  // ...and the added row has only an after, so it does not.
  let added = both
    .lines()
    .find(|line| line.contains("PATH"))
    .expect("the added row is drawn");
  assert!(
    !added.contains(GlyphRole::Transition.text()),
    "an added row was drawn as a transition from nothing: {added:?}"
  );
  assert!(added.contains("/usr/bin"), "{added:?}");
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
        mode: DiffMode::Code,
        rows: Listing::all(Vec::new()),
      },
      Indent::NONE,
    )
    .expect("an empty diff draws");
  }
  assert!(text.is_empty(), "an empty diff drew {text:?}");
}

/// Scenario: a consumer that cannot name this crate still builds one.
///
/// The reason the model moved into the facade. Both diffs in this
/// workspace are produced by consumers - `xi-develop` compares devshell
/// package sets, `xi-diff` compares store closures - and neither may
/// depend on `xi-design-component`. A family living here would have had
/// no possible caller but its own test.
///
/// So this builds the value out of facade types only and renders it
/// through a `&dyn Renderer`, which is the surface a consumer holds.
#[test]
fn the_diff_reaches_a_renderer_as_a_block() {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::Diff(Diff {
      mode: DiffMode::Data,
      rows: Listing::all(rows(true)),
    })),
  );

  let renderer: &dyn Renderer = &Line::on(Surface::plain());
  let bytes = renderer.render_to_string(&view);

  for fact in ["PATH", "LD_PRELOAD", "CC", "gcc", "clang"] {
    assert!(bytes.contains(fact), "{fact} is missing:\n{bytes}");
  }
}

/// Scenario: a diff of two identical things reports itself empty.
///
/// Asked rather than inferred from the row count, because a diff can be
/// all context rows and still have nothing to report - which is exactly
/// what a closure diff of two identical generations is.
#[test]
fn a_diff_of_context_rows_is_empty() {
  let same = Diff {
    mode: DiffMode::Code,
    rows: Listing::all(vec![
      DiffRow::context("HOME"),
      DiffRow::context("PATH"),
    ]),
  };
  assert!(same.is_empty(), "two identical things read as a change");

  let moved = Diff {
    mode: DiffMode::Code,
    rows: Listing::all(vec![DiffRow::added("PATH", None)]),
  };
  assert!(!moved.is_empty());

  // AND neither is a failure. A comparison is not a verdict: what makes
  // a difference a problem is stated beside it.
  assert!(!Block::Diff(moved).is_failure());
}

/// Scenario: a diff too long to draw states what it folded.
///
/// The same reason the dependency graph holds a `Listing`: the row count
/// belongs to the thing being compared, and a closure diff of nine hundred
/// paths has to be able to say so rather than printing nine hundred rows.
#[test]
fn a_folded_diff_states_what_it_folded() {
  let many: Vec<DiffRow> = (0..20)
    .map(|n| DiffRow::added(format!("pkg-{n}"), None))
    .collect();
  let folded = Diff {
    mode: DiffMode::Data,
    rows: Listing::capped(many, 3),
  };

  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty("dumb"));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    diff(&mut pen, &folded, Indent::NONE).expect("the diff draws");
  }

  assert!(text.contains("pkg-0"), "{text}");
  assert!(!text.contains("pkg-19"), "a capped row was drawn:\n{text}");
  assert!(text.contains("17"), "the omission is not counted:\n{text}");
}
