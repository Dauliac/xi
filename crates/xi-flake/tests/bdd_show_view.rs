//! `xi show` as an `inventory.list`, and the first caller of
//! `Inventory::hiding`.
//!
//! Bead `xi-hzi2`, the unfinished half of task 2.3. The requirement is
//! in `openspec/changes/xi-output-design-system/specs/xi-output-state/
//! spec.md`:
//!
//! > `inventory.list` MUST announce anything it withheld and name the
//! > flag that reveals it.
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # Why this file exists rather than more unit tests
//!
//! `Inventory::hiding` had no production caller anywhere in the
//! workspace: two tests in `xi-view` and `xi-design-component` called it, and
//! nothing that ships did. A component property proven only by the tests of the
//! crate that defines it is the shape this change has already been
//! wrong about twice, in task 4.3's cascade and section 8's failure
//! renderer, and both times the error was invisible until something
//! downstream tried to use the thing. So these tests drive the real
//! walk over real `nix flake show --json` shapes and assert on the
//! bytes a renderer produced, rather than on a hand-built `Inventory`.
//!
//! # On `(1 derivations)`
//!
//! `InventoryGroup` holds one noun and the renderer writes `{count}
//! {noun}` without pluralising, so a noun is right for one of the two
//! counts. The plural is the one already shipping (`vms (3 VMs)` in
//! `xi vm list`, whose tests never exercise a count of one), so it is
//! the one taken here. These tests assert the string as it renders
//! rather than as it reads, because a test that asserted the nicer
//! string would be asserting a behaviour nothing has. Tracked as bead
//! xi-8bat.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use serde_json::json;
use xi_flake::{
  show,
  show_view::{self, Outputs},
};
use xi_view::{InventoryItem, Plain, Renderer};

/// A flake with two categories an operator asked about and two the
/// `xi show` default withholds.
///
/// `debug` and `allSystems` are on `flake_output`'s hide list, which is
/// what makes them the honest fixture for "internal groups suppressed".
fn flake_with_internals() -> serde_json::Value {
  json!({
    "packages": {
      "x86_64-linux": {
        "hello": {
          "type": "derivation",
          "name": "hello-2.12",
          "description": "a greeting",
        },
      },
    },
    "devShells": {
      "x86_64-linux": {
        "default": { "type": "derivation", "name": "xi-shell" },
      },
    },
    "debug": { "type": "unknown" },
    "allSystems": { "type": "unknown" },
  })
}

fn rendered(flakeref: &str, outputs: &Outputs) -> String {
  Plain::bare().render_to_string(&show_view::view(flakeref, outputs))
}

/// The elision line the `Plain` renderer writes for a hidden-group
/// count, as a needle.
fn hidden_line(count: usize) -> String {
  format!("... {count} group(s) hidden (`--all` shows them)")
}

// ---------------------------------------------------------------------
// The fixture is the shape the walk actually classifies that way
// ---------------------------------------------------------------------

#[test]
fn the_fixture_really_has_hidden_and_shown_categories() {
  // Without this the scenario below could pass on a fixture where
  // nothing was hidden and nothing was shown.
  let outputs = show::collect_outputs(&flake_with_internals(), false);
  assert_eq!(outputs.hidden, 2, "{outputs:#?}");
  assert!(!outputs.categories.is_empty(), "{outputs:#?}");
  assert!(!outputs.is_empty(), "{outputs:#?}");
}

// ---------------------------------------------------------------------
// Requirement: an inventory states what it hid
// ---------------------------------------------------------------------

#[test]
fn hidden_groups_are_counted_and_the_flag_is_named() {
  // GIVEN an inventory with internal groups suppressed
  let outputs = show::collect_outputs(&flake_with_internals(), false);

  // WHEN it is rendered
  let page = rendered(".", &outputs);

  // THEN the count of hidden groups is stated along with `--all`.
  assert!(page.contains(&hidden_line(2)), "{page}");
  assert!(page.contains(show_view::REVEAL), "{page}");

  // AND the groups that were not hidden are still there, which is what
  // stops the assertion above being satisfied by an inventory that hid
  // everything.
  assert!(page.contains("packages (1 derivations)"), "{page}");
  assert!(page.contains("hello"), "{page}");
}

#[test]
fn passing_the_flag_hides_nothing_and_says_nothing_about_hiding() {
  // The positive control. Every assertion above is about a count being
  // present, and a renderer that printed the elision unconditionally
  // would satisfy all of them.
  let outputs = show::collect_outputs(&flake_with_internals(), true);
  assert_eq!(outputs.hidden, 0, "{outputs:#?}");

  let page = rendered(".", &outputs);
  assert!(!page.contains("group(s) hidden"), "{page}");
  assert!(!page.contains(show_view::REVEAL), "{page}");

  // AND the categories that were withheld are now listed, so `--all`
  // reveals what the elision said it would. An elision naming a flag
  // that showed nothing extra would be worse than no elision.
  assert!(page.contains("debug"), "{page}");
  assert!(page.contains("allSystems"), "{page}");
}

#[test]
fn the_count_is_the_walks_count_and_not_a_constant() {
  // The second control: `hiding` is handed a measured number. Three
  // internal categories must state three.
  let mut json = flake_with_internals();
  json["nixpkgs"] = json!({ "type": "unknown" });
  let outputs = show::collect_outputs(&json, false);
  assert_eq!(outputs.hidden, 3, "{outputs:#?}");
  assert!(rendered(".", &outputs).contains(&hidden_line(3)));

  // AND a flake with nothing internal states nothing.
  let plain = json!({
    "packages": { "x86_64-linux": { "hello": { "type": "derivation" } } },
  });
  let outputs = show::collect_outputs(&plain, false);
  assert_eq!(outputs.hidden, 0);
  assert!(!rendered(".", &outputs).contains("group(s) hidden"));
}

#[test]
fn a_flake_whose_every_output_is_internal_does_not_claim_to_have_none() {
  // The two sentences contradict each other if both are printed, and
  // "no outputs" beside "2 group(s) hidden" is the contradiction.
  let json = json!({
    "debug": { "type": "unknown" },
    "allSystems": { "type": "unknown" },
  });
  let outputs = show::collect_outputs(&json, false);
  assert_eq!(outputs.hidden, 2);

  let page = rendered(".", &outputs);
  assert!(page.contains(&hidden_line(2)), "{page}");
  assert!(!page.contains("declares no outputs"), "{page}");
  assert!(page.contains("every output this flake declares is internal"));
}

#[test]
fn a_capped_result_set_says_how_many_were_dropped() {
  // GIVEN a category with more members than the component shows
  let members: Vec<InventoryItem> = (0..14)
    .map(|n| InventoryItem::bare(format!("pkg{n}")))
    .collect();
  let outputs = Outputs {
    categories: vec![show_view::Category::new("packages", "packages", members)],
    hidden:     0,
    malformed:  false,
  };

  // WHEN results are rendered
  let page = rendered(".", &outputs);

  // THEN the number not shown is stated, because a silent cap
  // misrepresents the result set.
  assert!(page.contains("packages (14 packages)"), "{page}");
  assert!(page.contains("... 4 more (capped at 10)"), "{page}");

  // The control: a category inside the limit states no cap.
  let small = Outputs {
    categories: vec![show_view::Category::new("packages", "packages", vec![
      InventoryItem::bare("hello"),
    ])],
    hidden:     0,
    malformed:  false,
  };
  assert!(!rendered(".", &small).contains("more (capped"));
}

#[test]
fn an_absent_description_is_not_a_dangling_separator() {
  // GIVEN an output with no description. `nix flake show` reports
  // `"description": ""` for an output whose meta has none, which is how
  // `xi show` printed `nix-lib-docs - ` with nothing following.
  let json = json!({
    "packages": {
      "x86_64-linux": {
        "nix-lib-docs": {
          "type": "derivation",
          "name": "nix-lib-docs",
          "description": "",
        },
        "hello": {
          "type": "derivation",
          "name": "hello",
          "description": "a greeting",
        },
      },
    },
  });

  // WHEN its row is rendered
  let outputs = show::collect_outputs(&json, false);
  let page = rendered(".", &outputs);

  // THEN the description cell is explicitly empty rather than a
  // trailing separator with nothing after it.
  for line in page.lines() {
    let trimmed = line.trim_end();
    assert!(
      !trimmed.ends_with("--") && !trimmed.ends_with('-'),
      "a row ends with a dangling separator: {line:?}"
    );
  }
  assert!(page.contains("- nix-lib-docs"), "{page}");

  // AND the control: a description that exists still reaches the page
  // with its separator, so the assertion above is not satisfied by a
  // renderer that dropped every description.
  assert!(page.contains("a greeting"), "{page}");
  assert!(
    page.lines().any(|line| line.contains(" -- ")),
    "no row carries a description at all: {page}"
  );
}

#[test]
fn a_malformed_answer_is_said_rather_than_rendered_as_emptiness() {
  let outputs = show::collect_outputs(&json!("not an object"), false);
  assert!(outputs.malformed);
  let page = rendered(".", &outputs);
  assert!(page.contains("did not answer with an object"), "{page}");

  // The control: a well-formed empty answer says something different.
  let outputs = show::collect_outputs(&json!({}), false);
  assert!(!outputs.malformed);
  let page = rendered(".", &outputs);
  assert!(page.contains("declares no outputs"), "{page}");
}
