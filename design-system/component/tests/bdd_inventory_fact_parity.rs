//! What the two renderers do with the same stated fact, as a test rather
//! than as a paragraph.
//!
//! Bead xi-0jfi gave [`InventoryItem`] a `facts` list so a consumer
//! holding several facts stops joining them and picking the character.
//! The facade half and the component half of that landed together. The
//! two consumers that motivated it did NOT move, and the reason was
//! written into three doc comments:
//! `xi_view::InventoryItem::description`,
//! `xi_nixos::info_view::describe` and `xi_vm::list_view::view` each
//! state, in prose, that moving their cells into `facts` would delete
//! them from the output an operator gets.
//!
//! Three prose claims and nothing executing them. This file executes
//! them, because the claim is the gate on a port and a gate nobody runs
//! is a comment.
//!
//! # Why the divergence exists at all
//!
//! There are two inventory renderers, not one.
//! `xi_design_component::components::write_inventory` draws every field
//! an item has; `xi_view::renderers`'s `Plain::write_inventory` draws
//! `- {name}` and optionally ` -- {description}`, and nothing else. The
//! second is the one production reaches: `xi_nixos::nixos::render` and
//! `xi_vm::vm::write` both render through `Plain::bare()`, and
//! `Line::on` appears in one production file in the workspace
//! (`crates/xi/src/live.rs`), which never names an inventory. Bead
//! xi-xoz7 owns that asymmetry.
//!
//! # What to do when this file fails
//!
//! It fails when `Plain` learns to draw the fact list, which is the
//! unblock. At that point, and not before:
//!
//! 1. port `xi_nixos::info_view::describe` off `parts.join(" - ")` onto
//!    `InventoryItem::stating` per cell,
//! 2. port `xi_vm::list_view::view` off `format!("{} - {}", kind, running)` the
//!    same way,
//! 3. delete this file, because the divergence it pins is gone.
//!
//! Do NOT make it pass by weakening it. A green assertion here with the
//! consumers still joining means the measurement that justified leaving
//! them alone has quietly stopped being true.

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
  Plain,
  Renderer,
  Report,
  View,
  ViewName,
};

/// The same view model, through both renderers.
///
/// A tuple rather than two helpers, because the whole subject of this
/// file is that the two answers differ for one input, and taking them
/// apart would let a scenario render two different items by accident.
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

///  Scenario: a stated fact reaches the component tier and is dropped by
///  the facade's renderer.
///
///  This is `xi os info` as it would be after the port, with the two
///  cells the default `--fields` selects. Under `Line` the generation
///  reads `20 (current)   25.05 :: kernel 6.12`; under `Plain` it reads
///  `- 20 (current)`, and both cells are gone.
///
///  Rendered through both before it was believed, which is the only
///  reason it is stated this precisely: the same claim was first made
///  from reading `facts_of` alone, and reading one renderer is how the
///  other one's behaviour becomes an assumption.
#[test]
fn a_stated_fact_reaches_line_and_is_dropped_by_plain() {
  let (line, plain) = both(
    InventoryItem::bare("20 (current)")
      .stating("25.05")
      .stating("kernel 6.12"),
  );

  assert!(
    line.contains("25.05") && line.contains("kernel 6.12"),
    "the component tier dropped a stated fact, which is the bug xi-0jfi \
     fixed:\n{line}"
  );
  assert!(
    !plain.contains("25.05") && !plain.contains("kernel 6.12"),
    "`Plain` now draws the fact list. That is the unblock: port \
     `xi_nixos::info_view::describe` and `xi_vm::list_view::view` off their \
     hand-typed separators and delete this file. See the module docs.\n{plain}"
  );
  assert!(
    plain.contains("20 (current)"),
    "the name is the one thing `Plain` was supposed to keep:\n{plain}"
  );
}

///  Scenario: a pre-joined description reaches both, which is why the
///  consumers still join.
///
///  The other half, and the half that makes the first one a dilemma
///  rather than a bug: `description` is not dropped. So today a consumer
///  choosing between `stating` and `described` is choosing between the
///  right model and the only field an operator can see, and both
///  consumers correctly chose the second.
///
///  The ` - ` asserted on here is the defect itself, typed at the call
///  site in `xi os info` and again in `xi vm list`. It is pinned so that
///  a port which moves one of them and not the other cannot leave this
///  file green.
#[test]
fn a_pre_joined_description_is_what_both_renderers_still_show() {
  let (line, plain) = both(InventoryItem::described(
    "20 (current)",
    "25.05 - kernel 6.12",
  ));

  for (renderer, bytes) in [("Line", &line), ("Plain", &plain)] {
    assert!(
      bytes.contains("25.05 - kernel 6.12"),
      "{renderer} stopped drawing `description`, so the reason the two \
       consumers have not been ported no longer holds:\n{bytes}"
    );
  }
}

///  Scenario: the facts a consumer has a FIELD for are dropped too, so
///  this is not a quirk of the new list.
///
///  `xi vm list` joins a kind and a state. A kind has had a real home on
///  `InventoryItem` since before xi-0jfi, and `Plain` does not draw it
///  either. That matters for sizing the unblock: it is not "teach
///  `Plain` about `facts`", it is "teach `Plain` the fact list", which
///  is version, kind, default, dirty and facts.
#[test]
fn plain_drops_the_fields_that_predate_the_fact_list() {
  let (line, plain) = both(
    InventoryItem::bare("xi")
      .at_version("4.5.0")
      .defaulted()
      .from_dirty_tree(),
  );

  assert!(
    line.contains("4.5.0")
      && line.contains("default")
      && line.contains("dirty"),
    "the component tier dropped a field it has drawn since 8.1:\n{line}"
  );
  assert!(
    !plain.contains("4.5.0")
      && !plain.contains("default")
      && !plain.contains("dirty"),
    "`Plain` has learned some of the fact list. Finish it and delete this \
     file rather than relaxing this:\n{plain}"
  );
}
