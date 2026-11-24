//! The `flake/` rewrite, as a regression rather than a port note.
//!
//! The rewrite is one `format!` and the reason for it is one sentence -
//! the caller names an input of THEIR flake, and the build is aimed at
//! the mirror, whose only input is `flake`. What earns a file of
//! scenarios is not the formatting: it is that the rewrite's input is a
//! flat word list, so every scenario here is a question about where one
//! `--override-input` ends and the next word begins.
//!
//! Three of these assert a DIVERGENCE from
//! `xi_flake::transform_override_inputs`, which this crate replaces.
//! Each divergence is argued at `src/overrides.rs`; the tests name which
//! one they pin so that a future reader comparing the two functions finds
//! the difference recorded rather than discovers it.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use flake_mirror::{
  Override,
  overrides::{FLAG, PREFIX, split_argv},
};

/// The words of an argv, spelled the way a caller hands them over.
fn argv(words: &[&str]) -> Vec<String> {
  words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn an_override_names_the_input_under_the_flake_the_mirror_wraps() {
  let over = Override::new("nixpkgs", "github:NixOS/nixpkgs/unstable");

  assert_eq!(
    over.input(),
    "nixpkgs",
    "the caller's own spelling is what the override holds"
  );
  assert_eq!(
    over.mirrored_input(),
    "flake/nixpkgs",
    "and the mirror's spelling is that name under its one input"
  );
}

#[test]
fn the_value_of_an_override_crosses_the_mirror_unchanged() {
  let over = Override::new("nixpkgs", "github:NixOS/nixpkgs/unstable");

  assert_eq!(
    over.value(),
    "github:NixOS/nixpkgs/unstable",
    "a flake reference means the same thing from either side of the mirror, \
     so only the NAME is namespaced"
  );
}

#[test]
fn the_separated_argv_spelling_becomes_one_override() {
  let (overrides, residue) =
    split_argv(&argv(&[FLAG, "nixpkgs", "github:NixOS/nixpkgs/unstable"]));

  assert_eq!(overrides, vec![Override::new(
    "nixpkgs",
    "github:NixOS/nixpkgs/unstable"
  )]);
  assert!(
    residue.is_empty(),
    "all three words belonged to the override: {residue:?}"
  );
}

#[test]
fn the_equals_argv_spelling_becomes_one_override_too() {
  // DIVERGENCE 1 from `transform_override_inputs`, which compares the
  // whole word against `--override-input` and therefore passes this
  // spelling through untouched - naming an input of the MIRROR, which
  // nix then refuses with "input 'nixpkgs' does not exist".
  let (overrides, residue) = split_argv(&argv(&[
    "--override-input=nixpkgs",
    "github:NixOS/nixpkgs/unstable",
  ]));

  assert_eq!(overrides, vec![Override::new(
    "nixpkgs",
    "github:NixOS/nixpkgs/unstable"
  )]);
  assert!(residue.is_empty(), "and no word was left over: {residue:?}");
}

#[test]
fn two_overrides_are_two_overrides_in_the_order_given() {
  let (overrides, residue) = split_argv(&argv(&[
    FLAG,
    "nixpkgs",
    "github:NixOS/nixpkgs/unstable",
    FLAG,
    "crane",
    "github:ipetkov/crane",
  ]));

  assert_eq!(overrides, vec![
    Override::new("nixpkgs", "github:NixOS/nixpkgs/unstable"),
    Override::new("crane", "github:ipetkov/crane"),
  ]);
  assert!(residue.is_empty(), "{residue:?}");
}

#[test]
fn an_argument_that_is_not_an_override_keeps_its_place_in_the_residue() {
  let (overrides, residue) = split_argv(&argv(&[
    "--verbose",
    FLAG,
    "nixpkgs",
    "github:NixOS/nixpkgs",
    "--keep-going",
  ]));

  assert_eq!(overrides, vec![Override::new(
    "nixpkgs",
    "github:NixOS/nixpkgs"
  )]);
  assert_eq!(
    residue,
    argv(&["--verbose", "--keep-going"]),
    "the words around an override are the caller's and stay the caller's, in \
     order"
  );
}

#[test]
fn a_truncated_override_is_left_for_nix_to_refuse() {
  // NOT a divergence: today's function also leaves it in argv, because
  // its `get_mut(i + 1)` returns `None` and the index walks past the
  // end. Refusing it here would mean this crate inventing an error
  // message for an argument nix already has one for.
  let (overrides, residue) = split_argv(&argv(&["--verbose", FLAG]));

  assert!(
    overrides.is_empty(),
    "there is no input name to override: {overrides:?}"
  );
  assert_eq!(residue, argv(&["--verbose", FLAG]));
}

#[test]
fn an_override_missing_only_its_value_is_left_for_nix_to_refuse() {
  let (overrides, residue) = split_argv(&argv(&[FLAG, "nixpkgs"]));

  assert!(overrides.is_empty(), "{overrides:?}");
  assert_eq!(
    residue,
    argv(&[FLAG, "nixpkgs"]),
    "a half-written override is two ordinary words until nix reads them"
  );
}

#[test]
fn splitting_an_argv_twice_does_not_namespace_it_twice() {
  // DIVERGENCE 2. `transform_override_inputs` rewrites argv in place, so
  // feeding it its own output yields `flake/flake/nixpkgs`. Here the
  // namespace is applied where argv is BUILT, to a value that never
  // carries it, so a second pass has nothing to find.
  let once = split_argv(&argv(&[FLAG, "nixpkgs", "github:NixOS/nixpkgs"]));
  let twice = split_argv(&once.1);

  assert_eq!(once.0.len(), 1);
  assert!(
    twice.0.is_empty(),
    "the residue of a split carries no override to find again: {:?}",
    twice.0
  );
  assert!(
    !once.0[0].input().starts_with(PREFIX),
    "and what it does carry is the caller's name, unprefixed: {}",
    once.0[0].input()
  );
}

#[test]
fn an_empty_argv_carries_no_override_and_no_residue() {
  let (overrides, residue) = split_argv(&[]);

  assert!(overrides.is_empty());
  assert!(residue.is_empty());
}

#[test]
fn a_word_that_merely_starts_like_the_flag_is_not_one() {
  let (overrides, residue) =
    split_argv(&argv(&["--override-inputs", "nixpkgs", "x"]));

  assert!(
    overrides.is_empty(),
    "`--override-inputs` is not `--override-input`, and inventing an override \
     from it would silently rewrite an argument nix would have refused: \
     {overrides:?}"
  );
  assert_eq!(residue, argv(&["--override-inputs", "nixpkgs", "x"]));
}
