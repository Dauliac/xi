//! The shadow row, asserted as the bytes an operator receives.
//!
//! Task 5.8 of `openspec/changes/xi-package-verbs`. The hard constraint
//! is that no operator-facing output contains a Nix priority integer,
//! and the vocabulary is "shadow". `AtShadow` exists to make the first
//! half structural: the atom has one field, the field is a name, and
//! there is no constructor that takes a number.
//!
//! # Why the assertions compare two runs rather than quote one escape
//!
//! The sibling file `bdd_value_list_inks.rs` records what a token-name
//! assertion is worth: four deliberate ink mutations in one function left
//! the workspace pass count unmoved, because what the source says and
//! what a terminal receives had never been compared. So these scenarios
//! read the SGR run back.
//!
//! What they do NOT do is quote the palette entry. `bdd_size.rs` quotes
//! `38;5;245` because `ink-3` is a recession level and a changed level is
//! a changed decision; a hue is different. What matters about `at-shadow`
//! is not which violet it is, it is that it is the SAME violet
//! `at-flag-dirty` wears - the sharing declared, with its reason, in
//! `design-system/semantic/tests/bdd_corpus_atoms.rs`. So the scenario
//! renders both and compares, which pins the declaration rather than a
//! constant, and keeps this file from being a second place a repaint has
//! to be remembered.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{Capabilities, Environment, Scheme};
use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  KeyVal,
  Plain,
  Renderer,
  Report,
  Value,
  View,
  ViewName,
};

/// The binary the proposal's collision paragraph is about.
const TAKEN: &str = "fd";

/// One `KeyVal` row carrying `value`, through `render`.
fn row(value: Value, render: impl Fn(&View) -> String) -> String {
  let view = View::report(
    ViewName::StatusReport,
    // The key is deliberately not the word any scenario below looks for.
    // `a_shadow_states_no_relation_of_its_own` asserts the VALUE spells no
    // joining word, and a key called "Shadowed" would have made that
    // assertion pass or fail on the capitalisation of a label.
    Report::new().with(Block::KeyVal(KeyVal::new().with("Taken over", value))),
  );
  render(&view)
}

/// The row drawn by `Line` on a surface that can colour.
fn inked(value: Value) -> String {
  row(value, |view| {
    let capabilities =
      Capabilities::detect(&Environment::tty("xterm-256color"));
    Line::on(Surface::new(capabilities).on(Scheme::Dark)).render_to_string(view)
  })
}

/// The row drawn by `Plain`, which is what the production call sites
/// reach.
fn plain(value: Value) -> String {
  row(value, |view| Plain::bare().render_to_string(view))
}

/// The SGR sequence immediately before `text` in `drawn`.
///
/// Panics rather than returning an `Option`, because every scenario here
/// has already asserted that the surface produced colour: a `None` at
/// this point would be a test reporting "no ink" when what happened is
/// "no run", and those call for different fixes.
fn ink_before<'a>(drawn: &'a str, text: &str) -> &'a str {
  let at = drawn
    .find(text)
    .unwrap_or_else(|| panic!("`{text}` was not drawn at all:\n{drawn}"));
  let before = &drawn[..at];
  let start = before
    .rfind("\u{1b}[")
    .unwrap_or_else(|| panic!("`{text}` carries no SGR run:\n{drawn}"));
  &before[start..]
}

/// Scenario: a shadow is inked through its own row.
///
/// GIVEN a `Value::Shadow`, which is a name something else answers to
/// WHEN it is drawn on a surface that can colour
/// THEN the run is wrapped in the ink `at-shadow` resolves, which is the
/// same ink `at-flag-dirty` wears
///
/// The sharing is the assertion. Both are answers to "why is this not
/// what I expected" - one says the artefact corresponds to no commit, the
/// other says the name does not resolve to the thing you installed - and
/// `design-system/semantic/tests/bdd_corpus_atoms.rs` declares them on
/// one palette entry with that reason. A shadow that drifted off it would
/// be a third ink for a question that has two surfaces and one answer.
#[test]
fn a_shadow_is_inked_through_its_own_row() {
  let drawn = inked(Value::Shadow(TAKEN.to_owned()));

  assert!(
    drawn.contains("\u{1b}["),
    "the surface was asked for colour and produced none, so this scenario \
     cannot see the ink it exists to pin:\n{drawn}"
  );

  let shadow_ink = ink_before(&drawn, TAKEN);
  assert!(
    shadow_ink.starts_with("\u{1b}[38;5;"),
    "the shadow is not wrapped in a foreground at all. A bare `{TAKEN}` here \
     is not \"no ink\": on a dark theme it is the loudest ink the terminal \
     has:\n{drawn}"
  );

  // The declared sharer, rendered through the same surface so the
  // comparison is of two runs and not of a run against a constant.
  let dirty = {
    let view = View::report(
      ViewName::InventoryList,
      Report::new().with(Block::Inventory(Inventory::new(vec![
        InventoryGroup::new("elements", "elements", vec![
          InventoryItem::bare("home-manager-path").from_dirty_tree(),
        ]),
      ]))),
    );
    let capabilities =
      Capabilities::detect(&Environment::tty("xterm-256color"));
    Line::on(Surface::new(capabilities).on(Scheme::Dark))
      .render_to_string(&view)
  };
  let dirty_ink = ink_before(&dirty, "dirty");

  assert_eq!(
    shadow_ink, dirty_ink,
    "`at-shadow` and `at-flag-dirty` are declared to share one palette \
     entry, with the reason, and they do not:\n{drawn}\n{dirty}"
  );
}

/// Scenario: a shadow is never spelled as a number.
///
/// GIVEN a `Value::Shadow` built from a binary name
/// WHEN it is drawn by either renderer
/// THEN the run carries the name and no digits
///
/// This is the hard constraint as output rather than as a type. The type
/// half is stronger and lives where it belongs - `Priority` in
/// `xi-profile` implements no `Display`, and this variant holds a
/// `String` - but the type half cannot see a consumer that formats the
/// integer into a name before handing it over. This can.
///
/// The name has no digits in it on purpose. `fd` is what the proposal's
/// collision paragraph is about and it is also the shortest name in the
/// tree that cannot pass this assertion by accident; a `ripgrep-15.1.0`
/// would have made the check unwritable.
#[test]
fn a_shadow_is_never_spelled_as_a_number() {
  let value = Value::Shadow(TAKEN.to_owned());

  for (renderer, drawn) in
    [("Line", inked(value.clone())), ("Plain", plain(value))]
  {
    assert!(
      drawn.contains(TAKEN),
      "{renderer} did not draw the shadowed name at all:\n{drawn}"
    );

    // The escapes carry digits of their own, so the scan is of the
    // visible text; and it is scoped to the value CELL rather than to the
    // whole drawing, because a view's own chrome is not this row's
    // business and a scan of everything would fail on a heading that
    // happened to carry a number.
    let visible = strip_sgr(&drawn);
    let cell = cell_after_the_key(&visible, renderer);
    assert_eq!(
      cell.trim(),
      TAKEN,
      "{renderer} drew something other than the bare name in the value cell. \
       A Nix priority is the one number that must never reach an operator, \
       and a shadow is the row it would reach them through:\n{visible}"
    );
  }
}

/// The text to the right of the key on the row that carries the value.
///
/// Both renderers write `<key>` then a separator then the value, and they
/// are permitted to differ about the separator, so the split is on the
/// last `:` of the line rather than on either renderer's spelling of the
/// gap between them.
fn cell_after_the_key<'a>(visible: &'a str, renderer: &str) -> &'a str {
  let line = visible
    .lines()
    .find(|line| line.contains("Taken over"))
    .unwrap_or_else(|| {
      panic!("{renderer} drew no row for the key at all:\n{visible}")
    });
  line.rsplit_once(':').map_or(line, |(_key, value)| value)
}

/// Scenario: both renderers tell the reader one name.
///
/// GIVEN one `Value::Shadow`
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both carry the name, unchanged
///
/// A shadow has no rung to scale and no precision to round, so there is
/// nothing here the two renderers are permitted to differ about: the
/// value IS the spelling. Asserted anyway, because `Plain` is what thirty
/// production call sites reach and an arm that forgot it would be
/// invisible to every scenario that only renders through `Line`.
#[test]
fn both_renderers_tell_the_reader_one_name() {
  let value = Value::Shadow("ripgrep".to_owned());

  for drawn in [inked(value.clone()), plain(value)] {
    assert!(
      drawn.contains("ripgrep"),
      "one renderer dropped or rewrote the shadowed name:\n{drawn}"
    );
  }
}

/// Scenario: a shadow states no relation of its own.
///
/// GIVEN a shadow drawn on its own
/// WHEN the output is read
/// THEN it carries the name and no joining word
///
/// The atom holds one field, so the sentence around it - "shadowed by",
/// "behind", "answers to" - belongs to the construct that places it. A
/// value that spelled its own relation would make the column's label a
/// decision taken twice, once by the row and once inside every cell, and
/// `Qualifier` is the shape this tier already has for a relation between
/// two names.
#[test]
fn a_shadow_states_no_relation_of_its_own() {
  let visible = strip_sgr(&inked(Value::Shadow(TAKEN.to_owned())));
  let cell = cell_after_the_key(&visible, "Line");

  // Scoped to the value cell on purpose. The qualifier rule is a legal
  // thing for a ROW to draw - it is how a surface showing both sides of a
  // shadow composes them - so a scan of the whole drawing would forbid
  // the composition this type is designed for.
  for word in ["shadowed", "behind", "answers", "::"] {
    assert!(
      !cell.contains(word),
      "the value spelled `{word}` itself; the relation belongs to the row \
       that places it:\n{visible}"
    );
  }
}

/// `drawn` with every SGR sequence removed.
///
/// Narrow on purpose: it handles `ESC [ ... m`, which is the only shape
/// `sgr.rs` emits. A general terminal parser here would be a second
/// implementation of one in `xi-nixlog`, and this file does not need one.
fn strip_sgr(drawn: &str) -> String {
  let mut out = String::with_capacity(drawn.len());
  let mut rest = drawn;
  while let Some(at) = rest.find("\u{1b}[") {
    out.push_str(&rest[..at]);
    let tail = &rest[at + 2..];
    match tail.find('m') {
      Some(end) => rest = &tail[end + 1..],
      None => {
        rest = "";
        break;
      },
    }
  }
  out.push_str(rest);
  out
}
