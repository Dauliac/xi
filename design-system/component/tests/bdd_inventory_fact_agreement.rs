//! Every fact an inventory row carries reaches both renderers.
//!
//! The positive form of a gate this file replaces.
//! `bdd_inventory_fact_parity.rs` pinned the DIVERGENCE: the component
//! tier drew every field an item had, `Plain::write_inventory` drew
//! `- {name}` and optionally ` -- {description}`, and the second is the
//! one production reaches (`Plain::bare()` appears thirty times in the
//! workspace; `Line::on` appears in one file that never names an
//! inventory). Its own instructions said what to do when it failed:
//! teach `Plain` the fact list, port the two consumers that were joining
//! their facts into `description` to get around it, and delete the file.
//! Section 2 of `openspec/changes/xi-package-verbs` did all three, so
//! this is what is left to hold.
//!
//! # Why a test and not a paragraph
//!
//! Because the claim that justified leaving the consumers alone was a
//! paragraph in three doc comments for two waves before anybody executed
//! it, and when it was finally executed it was true. A rule about two
//! renderers that only one renderer's tests can see is a rule that drifts
//! the next time one of them is edited.
//!
//! # What this does NOT assert
//!
//! That the two spellings are identical. They are deliberately not: the
//! component tier writes the qualifier rule and a gap between two flags,
//! `Plain` writes ` -- ` before every fact, and the ONE thing a reader of
//! plain text cannot see is a column. What has to agree is which facts
//! are there and the order they arrive in, because that is the part a
//! model decided.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{Capabilities, Environment};
use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  OutputKind,
  Plain,
  Renderer,
  Report,
  Value,
  View,
  ViewName,
};

/// The same view model, through both renderers.
///
/// A tuple rather than two helpers, for the reason the file this
/// replaces gave: the whole subject is one input drawn twice, and taking
/// the two apart would let a scenario render two different items by
/// accident.
fn both(item: InventoryItem) -> (String, String) {
  let view = View::report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(Inventory::new(vec![
      InventoryGroup::new("generations", "generations", vec![item]),
    ]))),
  );
  let capabilities = Capabilities::detect(&Environment::tty("dumb"));
  (
    Line::on(Surface::new(capabilities)).render_to_string(&view),
    Plain::bare().render_to_string(&view),
  )
}

/// Scenario: a stated fact reaches both renderers.
///
/// GIVEN a generation stating the two cells `xi os info`'s default
/// `--fields` selects
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both carry both cells
///
/// This is the exact model the ported `xi_nixos::info_view` now builds,
/// and the exact assertion the deleted file made in the negative.
#[test]
fn a_stated_fact_reaches_both_renderers() {
  let (line, plain) = both(
    InventoryItem::bare("20 (current)")
      .stating("25.05")
      .stating("kernel 6.12"),
  );

  for (renderer, bytes) in [("Line", &line), ("Plain", &plain)] {
    assert!(
      bytes.contains("25.05") && bytes.contains("kernel 6.12"),
      "{renderer} dropped a stated fact. If this is `Plain`, the two \
       consumers that were joining their facts into `description` to get \
       around exactly that are now relying on it:\n{bytes}"
    );
    assert!(
      bytes.contains("20 (current)"),
      "{renderer} dropped the name:\n{bytes}"
    );
  }
}

/// Scenario: the fields that predate the fact list reach both too.
///
/// GIVEN an item carrying a version, a kind and both flags
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both carry all four
///
/// Sizing the unblock correctly was the point of this one in the file it
/// replaces: a kind has had a field on `InventoryItem` since long before
/// the fact list, and `Plain` drew it no more than it drew the facts. So
/// the work was never "teach `Plain` about `facts`", it was "teach
/// `Plain` the fact list", which is version, kind, default, dirty and
/// facts.
#[test]
fn the_fields_that_predate_the_fact_list_reach_both() {
  let (line, plain) = both(
    InventoryItem::bare("xi")
      .at_version("4.5.0")
      .of_kind(OutputKind::Shell)
      .defaulted()
      .from_dirty_tree(),
  );

  for (renderer, bytes) in [("Line", &line), ("Plain", &plain)] {
    assert!(
      bytes.contains("4.5.0")
        && bytes.contains("nix-shell")
        && bytes.contains("default")
        && bytes.contains("dirty"),
      "{renderer} dropped a field the model carries:\n{bytes}"
    );
  }
}

/// Scenario: a measured size is a fact, not a sentence.
///
/// GIVEN a generation whose closure size is stated as a measurement
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both spell the same rung, and neither consumer picked it
///
/// The fact that forced the list to be typed. A `Vec<String>` would have
/// made a consumer scale and label the byte count before it could state
/// it, which is what `bytes_to_gb_string`, `human_size` and `gib` were
/// each doing in three crates and two unit spellings.
#[test]
fn a_measured_size_is_stated_rather_than_spelled_by_the_consumer() {
  let (line, plain) =
    both(InventoryItem::bare("20").stating(Value::Size(2_254_857_830)));

  for (renderer, bytes) in [("Line", &line), ("Plain", &plain)] {
    assert!(
      bytes.contains("2.1 GiB"),
      "{renderer} did not draw the size on the rung the facade chose:\n{bytes}"
    );
  }
}

/// Scenario: the facts arrive in one order.
///
/// GIVEN an item carrying a flag, a kind, a stated fact and prose
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN each renderer meets them in the same order
///
/// Two renderers that agreed about WHICH facts a row has and disagreed
/// about the order a reader meets them in would be harder to compare
/// than two that disagreed about everything, because the disagreement
/// would read as a different row rather than as a different renderer.
#[test]
fn the_facts_arrive_in_one_order() {
  let (line, plain) = both(
    InventoryItem::described("web", "the public one")
      .of_kind(OutputKind::Configuration)
      .defaulted()
      .stating("running"),
  );

  for (renderer, bytes) in [("Line", &line), ("Plain", &plain)] {
    let at = |needle: &str| {
      bytes
        .find(needle)
        .unwrap_or_else(|| panic!("{renderer} drew no {needle}:\n{bytes}"))
    };
    assert!(
      at("default") < at("configuration")
        && at("configuration") < at("running")
        && at("running") < at("the public one"),
      "{renderer} drew the facts in a different order from its sibling: the \
       order is flags, then the kind, then the stated facts, then the \
       prose:\n{bytes}"
    );
  }
}
