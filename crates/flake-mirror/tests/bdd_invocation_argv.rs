//! The argv contract, asserted word by word.
//!
//! Three facts, and `design.md` lists them as one of the five things
//! that reappear scattered if this crate is deleted: the attribute is
//! `#default`, the input is named `flake`, and the wrapped flake arrives
//! as that input's value. They are spelled in `xi-flake` today as four
//! consecutive `.arg()` calls on a command builder, where nothing can
//! read them except the reader of that statement.
//!
//! The last scenario asserts an ABSENCE, and it is the one most worth
//! having: `--no-link` sits in that same statement today, and an `xi ci`
//! that stops passing it starts leaving a `result` symlink in the user's
//! working directory. Recording here that the mirror does not emit it is
//! how the wiring task finds out it has to.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

use flake_mirror::{
  Mirror,
  Override,
  invocation::{ATTRIBUTE, INPUT},
  overrides::FLAG,
};

/// A mirror prepared at a root, with no cache involved.
///
/// The literal is shaped like the store path the Nix packaging supplies,
/// because that is the only root a released xi ever uses.
fn prepared() -> flake_mirror::MirrorRef {
  let packaged =
    Path::new("/nix/store/00000000000000000000000000000000-mirror");
  Mirror::generated()
    .prepare_from(Some(packaged), Path::new("/nowhere"))
    .expect("a packaged root prepares without touching anything")
}

#[test]
fn the_installable_is_the_mirror_at_the_default_attribute() {
  let invocation = prepared().invocation("github:owner/repo", &[]);

  assert_eq!(
    invocation.installable(),
    "path:/nix/store/00000000000000000000000000000000-mirror#default",
    "a bare `#default` is what nix resolves through \
     `packages.<currentSystem>`, which is the attribute `mirror.nix` builds"
  );
  assert_eq!(ATTRIBUTE, "default");
}

#[test]
fn the_reference_is_a_path_flake_ref_and_not_a_bare_directory() {
  assert_eq!(
    prepared().flake_ref(),
    "path:/nix/store/00000000000000000000000000000000-mirror",
    "nix reads a bare directory as a possible git work tree; `path:` says \
     what this is. It is also the spelling nix uses in the lock warning task \
     5.5 filters"
  );
}

#[test]
fn the_wrapped_flake_arrives_as_the_input_named_flake() {
  let invocation = prepared().invocation("github:owner/repo", &[]);
  let args = invocation.args();

  assert_eq!(INPUT, "flake");
  assert_eq!(args[1], FLAG);
  assert_eq!(args[2], "flake");
  assert_eq!(
    args[3], "github:owner/repo",
    "the target is the value of that one input, and that is the whole \
     mechanism: the mirror is aimed, not rewritten"
  );
}

#[test]
fn an_invocation_with_no_overrides_is_four_words() {
  let invocation = prepared().invocation(".", &[]);

  assert_eq!(invocation.args().len(), 4, "{:?}", invocation.args());
}

#[test]
fn every_override_reaches_the_wrapped_flake_namespaced() {
  let invocation = prepared().invocation(".", &[
    Override::new("nixpkgs", "github:NixOS/nixpkgs/unstable"),
    Override::new("crane", "github:ipetkov/crane"),
  ]);

  assert_eq!(invocation.args()[4..], [
    FLAG.to_owned(),
    "flake/nixpkgs".to_owned(),
    "github:NixOS/nixpkgs/unstable".to_owned(),
    FLAG.to_owned(),
    "flake/crane".to_owned(),
    "github:ipetkov/crane".to_owned(),
  ]);
}

#[test]
fn the_mirrors_own_input_is_not_namespaced() {
  let invocation = prepared().invocation(".", &[Override::new("nixpkgs", "x")]);

  assert_eq!(
    invocation
      .args()
      .iter()
      .filter(|word| word.as_str() == "flake")
      .count(),
    1,
    "exactly one word is the bare input name - the mirror's own - and \
     everything else that names an input names it under `flake/`: {:?}",
    invocation.args()
  );
}

#[test]
fn the_invocation_carries_no_submission_policy() {
  let invocation = prepared().invocation(".", &[Override::new("a", "b")]);

  for policy in [
    "--no-link",
    "--dry-run",
    "--keep-going",
    "--log-format",
    "--print-build-logs",
    "--impure",
  ] {
    assert!(
      !invocation.args().iter().any(|word| word == policy),
      "`{policy}` says what the caller wants DONE with the result, not how \
       the mirror is aimed, so it is the composition root's to emit. \
       `--no-link` is the one this absence is a warning about: it sits in the \
       same statement as the override in `xi-flake` today"
    );
  }
}
