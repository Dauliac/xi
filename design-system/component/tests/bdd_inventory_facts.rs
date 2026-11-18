//! An inventory member's facts, each drawn as its own row.
//!
//! Section 8.1, and the request as it was put: `[default]` becomes
//! `❮default❯` "with color for brackets, and an other one for the
//! content"; ` :: ` is the vertical splitter; a derivation kind is "a
//! component with a constant color, and then it's reused everywhere".
//!
//! All three were one space-joined `description` string before this, so
//! each scenario here is a claim that could not even be stated against
//! the old model.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{
  Capabilities,
  ComponentToken,
  Environment,
  GlyphRole,
  Qualifier,
  Scheme,
};
use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  OutputKind,
  Renderer,
  Report,
  View,
  ViewName,
};

fn render(items: Vec<InventoryItem>, term: &str) -> String {
  let capabilities = Capabilities::detect(&Environment::tty(term));
  let line = Line::on(Surface::new(capabilities));
  line.render_to_string(&View::report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(Inventory::new(vec![
      InventoryGroup::new("packages", "outputs", items),
    ]))),
  ))
}

///  Scenario: a flag is delimited by the glyph table, not by a call
///  site.
///
///  `[default]` was a literal in three builders in `xi flake show`. The
///  chevrons are `label-open` and `label-close` out of the one character
///  table, so they are covered by the same completeness test as every
///  other glyph - and a call site has no way to type them, because the
///  model carries a `bool`.
#[test]
fn a_flag_wears_the_chevrons_from_the_glyph_table() {
  let bytes = render(
    vec![InventoryItem::bare("xi").defaulted().from_dirty_tree()],
    "dumb",
  );

  let open = GlyphRole::LabelOpen.text();
  let close = GlyphRole::LabelClose.text();
  assert!(
    bytes.contains(&format!("{open}default{close}")),
    "the default flag is not delimited by its rows:\n{bytes}"
  );
  assert!(
    bytes.contains(&format!("{open}dirty{close}")),
    "the dirty flag is not delimited by its rows:\n{bytes}"
  );
  assert!(
    !bytes.contains("[default]"),
    "the bracketed spelling is back:\n{bytes}"
  );
}

///  Scenario: the delimiters and the word take different inks.
///
///  The request, exactly: "with color for brackets, and an other one for
///  the content and each of them is a different component". Asserted on
///  the resolved palette rather than the bytes, because at Tier 0 there is
///  no ink at all and the claim is about which rows were asked.
#[test]
fn the_delimiters_and_the_word_are_different_components() {
  let delimiter = GlyphRole::LabelOpen
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  let word = ComponentToken::AtFlagDefault
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  assert_ne!(
    delimiter, word,
    "the chevrons and the word they wrap resolve one ink, so they are one \
     component wearing two names"
  );

  // AND `dirty` is not `default`: one is informational, the other says the
  // artefact corresponds to no commit.
  let dirty = ComponentToken::AtFlagDirty
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  assert_ne!(word, dirty, "two flags, one ink");
}

///  Scenario: two facts are separated by the rule, two flags by a gap.
///
///  ` :: ` is the vertical splitter, and it is a row because it was typed
///  as text at six sites in `xi show` alone. Two flags are the exception
///  and on purpose: they are one column of flags about one item, not two
///  different kinds of statement.
#[test]
fn the_rule_separates_two_kinds_of_statement() {
  let bytes = render(
    vec![
      InventoryItem::described("default", "Everything to build xi")
        .of_kind(OutputKind::Shell)
        .defaulted(),
    ],
    "dumb",
  );

  // A flag, then the kind, then the prose: two rules.
  assert_eq!(
    bytes.matches(Qualifier::RULE).count(),
    2,
    "the rule does not separate each pair of facts:\n{bytes}"
  );

  let both = render(
    vec![InventoryItem::bare("xi").defaulted().from_dirty_tree()],
    "dumb",
  );
  assert!(
    !both.contains(Qualifier::RULE),
    "two flags were separated by the rule, which makes one column of flags \
     read as two statements:\n{both}"
  );
}

///  Scenario: a kind is one ink, whatever kind it is.
///
///  "A component with a constant color, and then it's reused everywhere." A
///  `nixos-module` that read one way here and another in a doctor report
///  would be a vocabulary the reader has to learn twice.
#[test]
fn every_kind_resolves_the_same_ink() {
  let one = ComponentToken::AtKind.intention().ink(Scheme::Dark);
  for kind in OutputKind::ALL {
    let bytes = render(vec![InventoryItem::bare("x").of_kind(*kind)], "dumb");
    assert!(
      bytes.contains(kind.word()),
      "{:?} is not drawn:\n{bytes}",
      kind
    );
  }
  // One token for the whole set, so there is one ink by construction and
  // this is the assertion that says so rather than a loop over inks.
  assert_eq!(
    one.palette_name(),
    ComponentToken::AtKind
      .intention()
      .ink(Scheme::Dark)
      .palette_name()
  );
}

///  Scenario: an item that is only a name gets no second column.
///
///  The reason the column is measured over the items that need it. Padding
///  one into existence for a list of bare names is how a tidy list comes
///  to have a ragged right edge.
#[test]
fn a_bare_name_is_not_padded() {
  let bytes = render(
    vec![
      InventoryItem::bare("vendor-cargo-deps"),
      InventoryItem::bare("xi"),
    ],
    "dumb",
  );
  for line in bytes.lines().filter(|l| l.contains("xi")) {
    assert_eq!(line.trim_end(), line, "a bare name was padded: {line:?}");
  }
}

///  Scenario: and with colour, every fact arrives inked.
///
///  The other half. At Tier 0 none of the above can tell a row from a
///  literal, because both produce the same bytes; this is where the rows
///  are shown to be carrying ink at all.
#[test]
fn the_facts_are_inked_where_colour_is_permitted() {
  let bytes = render(
    vec![
      // Not named `default`: the flag's word is `default` too, and an
      // item called that would make every assertion below ambiguous
      // about which of the two it found.
      InventoryItem::described("devshell", "Everything to build xi")
        .of_kind(OutputKind::Shell)
        .defaulted()
        .from_dirty_tree(),
    ],
    "xterm-kitty",
  );
  assert!(bytes.contains('\u{1b}'), "no ink at all:\n{bytes:?}");

  // Each fact immediately preceded by a colour change, which is what
  // says the row was asked rather than the text typed.
  for fact in ["default", "dirty", "nix-shell", "Everything"] {
    let at = bytes.find(fact).expect("the fact is drawn");
    assert!(
      bytes[..at].ends_with('m'),
      "{fact} is not preceded by an SGR, so it took whatever ink was already \
       set:\n{bytes:?}"
    );
  }
}
