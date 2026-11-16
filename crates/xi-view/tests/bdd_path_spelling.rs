//! Task 8.3: the `./` prefix for a working-tree path, the input prefix
//! for a path from an input, and never both.
//!
//! Every spelling a path can take answers one question: *relative to
//! what?* `./` answers "to where you are standing". `nixpkgs:/` answers
//! "to that input's root". A store path and an absolute path carry their
//! root in the text. `argv:` answers "to the command line". A path makes
//! exactly one of those claims, which is what "never both" means.
//!
//! Before this task the rule lived in two renderers, as two `match`
//! arms, and they had already drifted: a span of argv printed `argv:`
//! through `Plain` and bare through `Line`, and a path from an input
//! printed `nixpkgs:lib/modules.nix` from both while the reference
//! document, the token's own example and the vendored span corpus all
//! print `nixpkgs:/lib/modules.nix`.
//!
//! The scenario names are the specification's, verbatim:
//! `openspec/changes/xi-output-design-system/specs/xi-output-diagnostics`.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use xi_view::{
  Block,
  Frame,
  Listing,
  Location,
  PathKind,
  PathRef,
  Plain,
  Renderer as _,
  Report,
  SourceLine,
  StoreRewrite,
  View,
  ViewName,
};

// ---------------------------------------------------------------------
// Relative is the special case and says so
// ---------------------------------------------------------------------

#[test]
fn relative_is_the_special_case_and_says_so() {
  // GIVEN a path resolved inside the working tree
  let located = StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/modules/base.nix",
    7,
    None,
  );

  // THEN it carries an explicit `./` prefix. "Relative to where you are
  // standing" is a claim, and a bare `modules/base.nix` makes it
  // silently.
  assert_eq!(located.path().spelled(), "./modules/base.nix");
  assert!(
    render(located).contains("--> ./modules/base.nix:7"),
    "the claim must survive to the screen"
  );
}

#[test]
fn the_claim_is_a_spelling_and_never_the_value() {
  // The `./` belongs to the rendering, so it is not in the path. A
  // caller who writes it in anyway does not get it twice: both halves
  // of `.//modules/base.nix` were a claim, and only one is the
  // renderer's to make.
  for written in ["modules/base.nix", "./modules/base.nix", ".././x"] {
    let reference = PathRef::worktree(written);
    assert!(
      !reference.path().starts_with("./"),
      "the value carries no claim, {written:?} gave {:?}",
      reference.path()
    );
    assert!(
      !reference.spelled().starts_with(".//"),
      "{written:?} spelled {:?}",
      reference.spelled()
    );
  }
  assert_eq!(
    PathRef::worktree("./modules/base.nix").spelled(),
    PathRef::worktree("modules/base.nix").spelled(),
    "the two spellings of one path are one value"
  );
}

#[test]
fn an_absolute_path_makes_no_second_rooting_claim() {
  // `/etc/nix/nix.conf` already names its own root. `.//etc/nix/nix.conf`
  // is a second claim over the first, and it opens nothing.
  let reference = PathRef::worktree("/etc/nix/nix.conf");
  assert_eq!(reference.spelled(), "/etc/nix/nix.conf");
  assert!(
    !render(Location::on_disk("/etc/nix/nix.conf", 4, None)).contains(".//")
  );
}

// ---------------------------------------------------------------------
// A path from an input is prefixed by that input
// ---------------------------------------------------------------------

#[test]
fn a_path_from_an_input_is_prefixed_by_that_input() {
  // GIVEN a location inside a flake input rather than the working tree
  let located = Location::in_input(
    "nixpkgs",
    "/nix/store/1111111111111111111111111111111z-source/lib/modules.nix",
    42,
    None,
  );

  // THEN it is prefixed with the input, and never with `./`.
  assert_eq!(located.path().spelled(), "nixpkgs:/lib/modules.nix");

  let rendered = render(located);
  assert!(
    rendered.contains("--> nixpkgs:/lib/modules.nix:42"),
    "{rendered}"
  );
  assert!(
    !rendered.contains("./lib/modules.nix"),
    "a `./` here would claim the input's file is the operator's own, which is \
     the one thing it is not:\n{rendered}"
  );
}

#[test]
fn never_both() {
  // The failure mode the rule is named for: a path wearing the input
  // prefix *and* the relative claim. `nixpkgs:./lib/modules.nix` says
  // the file is in the input and in the local tree at once.
  //
  // It has no spelling because it has no value: whatever a caller
  // writes, the claim is stripped before it is stored.
  for written in ["lib/modules.nix", "./lib/modules.nix", "/lib/modules.nix"] {
    let reference = PathRef::input("nixpkgs", written);
    assert_eq!(
      reference.spelled(),
      "nixpkgs:/lib/modules.nix",
      "{written:?} must reach one spelling"
    );
    assert!(
      !reference.spelled().contains(":./"),
      "{written:?} wore both claims: {:?}",
      reference.spelled()
    );
  }
}

#[test]
fn an_input_path_is_rooted_at_the_input_and_not_at_the_operator() {
  // The `/` after the input is the counterpart of `./`: it says the
  // path is relative to the input's root rather than to the directory
  // the operator is standing in. Without it `nixpkgs:lib/modules.nix`
  // answers "relative to what?" with nothing, which is the gap the
  // working-tree rule exists to close.
  let reference = PathRef::input("nixpkgs", "lib/modules.nix");
  assert!(reference.spelled().starts_with("nixpkgs:/"));
  // And the root marker is not in the value, for the same reason the
  // `./` is not.
  assert_eq!(reference.path(), "lib/modules.nix");
}

// ---------------------------------------------------------------------
// One speller, so the rule cannot mean two things
// ---------------------------------------------------------------------

#[test]
fn every_kind_reaches_the_one_speller() {
  // A census, so that a kind added later cannot quietly inherit "no
  // prefix" by never being written down. Each row is the kind, a value
  // with no claim in it, and the one claim its spelling makes.
  let census = [
    (PathRef::worktree("modules/base.nix"), "./modules/base.nix"),
    (
      PathRef::input("nixpkgs", "lib/modules.nix"),
      "nixpkgs:/lib/modules.nix",
    ),
    (
      PathRef::store("/nix/store/0rw4-source/modules/base.nix"),
      "/nix/store/0rw4-source/modules/base.nix",
    ),
    (PathRef::argv("xi buidl"), "argv:xi buidl"),
  ];
  for (reference, expected) in census {
    assert_eq!(
      reference.spelled(),
      expected,
      "{:?} is spelled by the kind, not by the caller",
      reference.kind()
    );
    // AND the claim is never doubled: whatever prefix the kind adds,
    // the value it was built from did not already carry one.
    assert!(
      expected.ends_with(reference.path()),
      "the spelling is the value plus one claim: {expected:?} over {:?}",
      reference.path()
    );
  }
}

#[test]
fn the_renderer_spells_nothing_of_its_own() {
  // The regression for the drift this task removes. Every path the
  // model can hold goes through the frame that prints it, and the text
  // on the `-->` row is the model's own spelling rather than a second
  // one the renderer composed.
  let cases = [
    Location::on_disk("modules/base.nix", 1, None),
    Location::in_input(
      "nixpkgs",
      "/nix/store/1111111111111111111111111111111z-source/lib/x.nix",
      1,
      None,
    ),
    Location::in_argv("xi buidl", Some(4)),
    StoreRewrite::fetched().locate(
      "/nix/store/1111111111111111111111111111111z-source/f.nix",
      1,
      None,
    ),
  ];
  for location in cases {
    let expected = location.path().spelled();
    let rendered = render(location);
    assert!(
      rendered.contains(&format!("--> {expected}:")),
      "the renderer must print the model's spelling, not its own: wanted \
       {expected:?} in\n{rendered}"
    );
  }
}

#[test]
fn a_store_path_and_a_span_of_argv_keep_their_own_claims() {
  // The two kinds the `./` rule must not touch, asserted in the
  // direction that catches a speller that prefixes everything.
  assert!(
    !PathRef::store("/nix/store/0rw4-source/f.nix")
      .spelled()
      .starts_with("./")
  );
  assert_eq!(
    PathRef::argv("xi buidl").spelled(),
    "argv:xi buidl",
    "argv is rooted in the command line, and says so"
  );
  assert_eq!(PathRef::argv("xi buidl").kind(), &PathKind::Argv);
}

// ---------------------------------------------------------------------
// Rendering helper
// ---------------------------------------------------------------------

/// One location, through the frame that prints it.
fn render(location: Location) -> String {
  let frame = Frame {
    location,
    lines: Listing::all(vec![SourceLine {
      number: 1,
      text:   "{ }".to_owned(),
    }]),
    span: None,
    notes: Vec::new(),
  };
  Plain::new().render_to_string(&View::report(
    ViewName::StatusReport,
    Report::new().with(Block::Frame(frame)),
  ))
}
