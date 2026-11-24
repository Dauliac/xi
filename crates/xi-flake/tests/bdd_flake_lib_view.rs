//! `xi lib` as an `inventory.list` and two `status.report`s.
//!
//! Bead xi-nrwd.2.1.4, the third and last of the xi-flake consumer
//! ports, and the only one whose command had no view module at all: `xi
//! lib` wrote six raw `sink.line` strings, two of them beginning with a
//! literal carriage return.
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # Four claims, and why two of them are asserted twice
//!
//! * **an attribute is named, not indented.** The replaced walk printed a
//!   branch as its own row and indented its children by two spaces per level,
//!   which is a consumer choosing a glyph and a width. A dotted path carries
//!   the same nesting and is a spelling the operator could type at `nix eval`.
//! * **the count survived the port.** `lib (N attrs)` was a `format_args!` here
//!   and is now an `InventoryGroup` header, and the number is the same number:
//!   `collect_lib_attrs` and `count_lib_attrs` are asserted to agree, which is
//!   what stops the header from drifting away from the count `xi show` prints
//!   for the same tree.
//! * **an absence is an answer.** Beads xi-skg2 and xi-b676 record "no X found"
//!   prose as the pattern that answers with the wrong exit code (SC-ODS-016:
//!   absence is not failure). `xi lib` was already right, since it returned
//!   `Ok(())`, and the scenario below pins it structurally, so a later
//!   recomposition cannot turn the answer into a failure.
//! * **no carriage return reaches a reader.** Asserted twice, which is the
//!   shape `xi-search`'s `bdd_output_surface.rs` uses and for its reason: the
//!   behavioural half says the bytes are right today, the source half says the
//!   file cannot drift back tomorrow, including down the `--eval` path no
//!   honest test can reach without nix.
//!
//! The `--eval` scenarios go through the view functions rather than
//! through `LibArgs::run`, because `run` shells out to `nix eval` and
//! calls `ensure_flake_locked` first. That is exactly the split the view
//! module exists to create: everything that decides what the operator
//! reads is reachable with no flake and no terminal in the test.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  fs,
  path::{Path, PathBuf},
  time::Duration,
};

use serde_json::json;
use xi_flake::{
  flake_lib,
  flake_lib_view::{self, Attrs},
};
use xi_view::{Plain, Renderer};

/// A `lib` tree with every shape the walk has to answer for: a nested
/// branch, a branch nested inside that one, a leaf at the top level, and
/// an attribute set with nothing in it.
fn nested_lib() -> serde_json::Value {
  json!({
    "strings": { "concat": null, "splitString": null },
    "trivial": null,
    "attrsets": { "deep": { "merge": null } },
    "empty": {},
  })
}

fn rendered(view: &xi_view::View) -> String {
  Plain::bare().render_to_string(view)
}

fn listing_of(tree: &serde_json::Value) -> String {
  rendered(&flake_lib_view::listing(
    ".",
    &flake_lib::collect_lib_attrs(tree),
  ))
}

// ---------------------------------------------------------------------
// The fixture is the shape the walk actually has to classify
// ---------------------------------------------------------------------

#[test]
fn the_fixture_really_nests_and_really_has_a_leaf_at_the_top() {
  // Without this the scenarios below could pass on a flat tree, where
  // "a path, not an indent" is not a claim about anything.
  let attrs = flake_lib::collect_lib_attrs(&nested_lib());
  assert!(
    attrs.paths.iter().any(|p| p.matches('.').count() == 2),
    "{attrs:#?}"
  );
  assert!(attrs.paths.iter().any(|p| !p.contains('.')), "{attrs:#?}");
  assert_eq!(attrs.count(), 4, "{attrs:#?}");
}

// ---------------------------------------------------------------------
// Requirement: an attribute is named, not indented
// ---------------------------------------------------------------------

#[test]
fn every_discovered_attribute_is_named_by_a_path_an_operator_could_type() {
  // GIVEN a nested lib tree
  // WHEN it is listed
  let page = listing_of(&nested_lib());

  // THEN each leaf arrives as the dotted path it is reached by.
  assert!(page.contains("- attrsets.deep.merge"), "{page}");
  assert!(page.contains("- strings.concat"), "{page}");
  assert!(page.contains("- strings.splitString"), "{page}");
  assert!(page.contains("- trivial"), "{page}");
}

#[test]
fn a_branch_is_no_longer_a_row_of_its_own() {
  // The control for the scenario above: a renderer that still printed a
  // branch and then indented its children would satisfy every
  // `contains` there, because `attrsets.deep.merge` contains
  // `attrsets`. A branch is a path segment now and not a row.
  //
  // The list marker comes off before the comparison, and that is the
  // whole of what makes this a control. `Plain` writes every inventory
  // member as `    - {name}`, so a trimmed line is `- strings` and
  // never `strings`: comparing the trimmed line to the bare branch name
  // compares two values that cannot be equal, and the scenario passed
  // under a revert that did emit those branches as rows of their own.
  // Bead xi-nrwd.2.1.6. The `trim` still runs first, so a revert that
  // printed a branch with no marker at all is caught too.
  let page = listing_of(&nested_lib());
  for branch in ["strings", "attrsets", "deep", "empty"] {
    assert!(
      page.lines().all(|line| {
        let row = line.trim();
        row.strip_prefix("- ").unwrap_or(row) != branch
      }),
      "`{branch}` is still a row of its own: {page}"
    );
  }
}

#[test]
fn an_attribute_set_with_nothing_in_it_contributes_no_row() {
  // `empty` is in the fixture and in neither the rows nor the count.
  // The replaced walk agreed, and so does `count_lib_attrs`, which is
  // what the parity scenario below depends on.
  let attrs = flake_lib::collect_lib_attrs(&nested_lib());
  assert!(
    !attrs.paths.iter().any(|p| p.starts_with("empty")),
    "{attrs:#?}"
  );
}

// ---------------------------------------------------------------------
// Requirement: the count survived the port
// ---------------------------------------------------------------------

#[test]
fn the_group_header_states_the_count_the_replaced_line_stated() {
  // GIVEN a lib tree with four attributes
  // WHEN it is listed
  let page = listing_of(&nested_lib());

  // THEN the header is the `lib (N attrs)` the replaced `format_args!`
  // wrote, now assembled by the component that owns the count.
  assert!(page.contains("lib (4 attrs)"), "{page}");
}

#[test]
fn the_walk_and_the_counter_never_disagree_about_how_many_there_are() {
  // `xi show` prints `lib (N attrs)` for the same tree through
  // `count_lib_attrs`, so the two definitions of "an attribute" have to
  // be one definition. Several shapes, because the interesting case is
  // the empty attribute set, which both of them drop.
  for tree in [
    nested_lib(),
    json!({}),
    json!({ "a": null }),
    json!({ "a": { "b": {} } }),
    json!({ "a": { "b": { "c": { "d": null } } } }),
  ] {
    let walked = flake_lib::collect_lib_attrs(&tree);
    assert_eq!(
      walked.count(),
      flake_lib::count_lib_attrs(&tree),
      "the walk and the counter disagree about {tree}: {walked:#?}"
    );
  }
}

#[test]
fn a_flake_with_hundreds_of_attributes_still_lists_them_all() {
  // The deliberate deviation from `show_view`, which caps a group. `xi
  // lib`'s whole product is the list; a cap at `MEMBER_LIMIT` would
  // elide the answer. nixpkgs' `lib` is this size.
  let mut tree = serde_json::Map::new();
  for n in 0..300 {
    tree.insert(format!("fn{n}"), serde_json::Value::Null);
  }
  let page = listing_of(&serde_json::Value::Object(tree));

  assert!(page.contains("lib (300 attrs)"), "{page}");
  assert!(page.contains("- fn299"), "{page}");
  assert!(!page.contains("capped at"), "{page}");
}

// ---------------------------------------------------------------------
// Requirement: an absence is an answer, and an answer exits zero
// ---------------------------------------------------------------------

#[test]
fn the_absence_of_a_lib_output_is_not_a_failure() {
  // GIVEN a flake that declares no `lib`
  let view = flake_lib_view::absent(".");

  // THEN the view a composition root would turn into an exit code says
  // nothing failed. SC-ODS-016, and the guard that keeps `LibArgs::run`
  // returning `Ok(())` down this path however it is later recomposed.
  assert!(!view.is_failure(), "{}", rendered(&view));

  // AND the fact is stated as an absence rather than as prose, so a
  // reader who does not know the schema can tell a missing answer from
  // a dropped row.
  let page = rendered(&view);
  assert!(page.contains("lib: absent --"), "{page}");
  assert!(
    page.contains("this flake declares no `lib` output"),
    "{page}"
  );
}

#[test]
fn the_absence_names_a_command_the_operator_can_run() {
  // An absence with nothing to do about it leaves the operator where
  // the replaced prose left them. `status.report` is KeyVal, Absence
  // and Remedies, and this is the third of the three.
  let page = rendered(&flake_lib_view::absent("."));
  assert!(page.contains("remedy: `xi show`"), "{page}");
  assert!(page.contains(flake_lib_view::SHOW_OUTPUTS), "{page}");
}

#[test]
fn an_empty_attribute_set_is_not_the_same_answer_as_no_lib_output() {
  // `lib = {}` and a flake with no `lib` are different facts, and a
  // count of zero cannot tell them apart. Both exit zero; only one of
  // them suggests `xi show`.
  let declared = rendered(&flake_lib_view::listing(".", &Attrs::default()));
  assert!(declared.contains("lib (0 attrs)"), "{declared}");
  assert!(
    declared.contains("this flake declares `lib` but it has no attributes"),
    "{declared}"
  );
  assert!(!declared.contains("declares no `lib` output"), "{declared}");

  let missing = rendered(&flake_lib_view::absent("."));
  assert!(!missing.contains("0 attrs"), "{missing}");

  // AND the control: a tree with attributes in it says neither.
  let page = listing_of(&nested_lib());
  assert!(!page.contains("no attributes"), "{page}");
}

// ---------------------------------------------------------------------
// Requirement: progress is a measured timing, not a carriage return
// ---------------------------------------------------------------------

#[test]
fn a_settled_evaluation_states_how_long_it_took() {
  // GIVEN a deep evaluation that finished
  let view = flake_lib_view::evaluated(".", Duration::from_millis(1234));

  // THEN its row carries the duration as a timing the renderer spells,
  // rather than as a `{:.1}s` the consumer formatted.
  let page = rendered(&view);
  assert!(page.contains("ok lib (deepSeq) 1.234s"), "{page}");
  assert!(!view.is_failure(), "{page}");
}

#[test]
fn a_failed_evaluation_is_a_failure_the_view_itself_reports() {
  // The replaced line was the word `FAIL` inside a string. The state is
  // semantic now, so the exit code and the word an operator reads come
  // from one fact.
  let view = flake_lib_view::evaluation_failed(".");
  let page = rendered(&view);
  assert!(page.contains("fail lib (deepSeq)"), "{page}");
  assert!(view.is_failure(), "{page}");

  // AND no duration is invented for it: `eval_lib` reports one only on
  // success, and a second clock here would be a different number for
  // the same fact. The row is the whole row.
  assert!(
    page.lines().any(|line| line.trim() == "fail lib (deepSeq)"),
    "{page}"
  );
}

#[test]
fn no_view_xi_lib_renders_carries_a_carriage_return() {
  // The behavioural half. Every view the command can produce, through
  // both renderers this crate can reach, because the header is the only
  // thing that differs between them.
  let attrs = flake_lib::collect_lib_attrs(&nested_lib());
  let views = [
    flake_lib_view::listing(".", &attrs),
    flake_lib_view::listing(".", &Attrs::default()),
    flake_lib_view::absent("."),
    flake_lib_view::evaluated(".", Duration::from_millis(1234)),
    flake_lib_view::evaluation_failed("."),
  ];
  for view in &views {
    for renderer in [Plain::bare(), Plain::new()] {
      let page = renderer.render_to_string(view);
      assert!(!page.contains('\r'), "{page:?}");
    }
  }
}

// ---------------------------------------------------------------------
// The source half: the file cannot drift back
// ---------------------------------------------------------------------

/// The code half of a source line, with any `//` comment removed.
///
/// Textual, like the equivalent scans in `xi-core` and `xi-search`: a
/// `//` inside a string literal truncates the line early, which can only
/// ever hide a match. It is what lets the comment in `LibArgs::run` name
/// the carriage return it removed without tripping the scan below.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

fn source(name: &str) -> String {
  let path: PathBuf =
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(name);
  fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn the_source_of_xi_lib_types_no_carriage_return_of_its_own() {
  // The source half of the scenario above, and the one that reaches the
  // `--eval` path. A bare `\r` in a consumer is live-region work done by
  // hand: `xi-live` owns the commit protocol a redraw needs, and with
  // stdout on a pipe the replaced pair left both halves in the log.
  for name in ["flake_lib.rs", "flake_lib_view.rs"] {
    let body = source(name);
    for (n, line) in body.lines().enumerate() {
      let code = code_of(line);
      assert!(
        !code.contains("\\r"),
        "{name}:{} types a carriage return: {line}",
        n + 1
      );
      assert!(
        !code.contains("sink.fragment"),
        "{name}:{} redraws a line by hand: {line}",
        n + 1
      );
    }
  }
}

#[test]
fn the_only_byte_xi_lib_writes_is_one_a_renderer_produced() {
  // The claim the whole port is for. One `sink` call site, and it writes
  // a line a `Renderer` handed over; a hand-formatted string anywhere
  // else in the file fails this.
  let body = source("flake_lib.rs");
  let sites: Vec<&str> = body
    .lines()
    .map(code_of)
    .filter(|code| code.contains("sink."))
    .map(str::trim)
    .collect();

  assert_eq!(sites, vec!["sink.line(Stream::Out, line);"], "{sites:#?}");

  // AND the indent the replaced walk chose for itself is gone with it.
  assert!(!body.contains("\"  \".repeat("), "{body}");
}
