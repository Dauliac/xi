//! Corpus plumbing shared by every fixture in this crate.
//!
//! The 44 captures live in `tests/corpus/`, **inside this crate**, not in
//! `lab/`. `lab/` is a scratch directory: it is untracked and it is
//! outside `nix/crane.nix`'s build fileset, which builds from the git
//! tree. A fixture reading a file from there passes on the laptop that
//! made it and aborts inside `nix flake check` - in the very build meant
//! to run it. `the_corpus_lives_inside_the_crate` in
//! `bdd_corpus_golden.rs` is the guard that keeps it that way.

#![allow(dead_code, clippy::expect_used, clippy::missing_panics_doc)]

use std::{fs, path::PathBuf};

use xi_nixlog::Session;

/// Every capture this crate ships, in the order `ls` gives them.
pub const CAPTURES: &[&str] = &[
  "b01-exit-one",
  "b02-command-not-found",
  "b03-compile-error",
  "b04-no-output",
  "b05-hash-mismatch",
  "b06-network-in-sandbox",
  "b07-long-log",
  "b08-check-phase",
  "b09-timeout",
  "b10-collision",
  "b11-wrong-system",
  "c01-success",
  "e01-syntax-error",
  "e02-undefined-variable",
  "e03-type-error",
  "e04-missing-attribute",
  "e05-infinite-recursion",
  "e06-assert-failed",
  "e07-throw",
  "e08-abort",
  "e09-deep-trace",
  "e10-arity-mismatch",
  "e11-coerce-error",
  "e12-stack-overflow",
  "f01-no-such-output",
  "f02-not-a-derivation",
  "f03-bad-input",
  "f04-missing-source-file",
  "m01-undefined-option",
  "m02-conflict",
  "m03-module-recursion",
  "m04-option-type-mismatch",
  "m05-assertion",
  "m06-nixos-undefined-option",
  "p01-unfree",
  "p02-broken",
  "p03-insecure",
  "p04-unsupported-platform",
  "s01-substitute-local",
  "s02-substitute-remote",
  "s04-substitute-build",
  "x01-flake-show",
  "x02-flake-check",
  "x03-bad-installable",
];

/// `crates/xi-nixlog/tests/corpus`.
pub fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

/// `crates/xi-nixlog/tests/golden`.
pub fn golden_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// One file of one capture, as text.
pub fn read(capture: &str, file: &str) -> String {
  let path = corpus_dir().join(capture).join(file);
  fs::read_to_string(&path).unwrap_or_else(|error| {
    let path = path.display();
    panic!(
      "the committed capture {path} must stay in the tree - it is the oracle \
       these fixtures are measured against ({error})"
    )
  })
}

/// One file of one capture, as bytes.
pub fn read_bytes(capture: &str, file: &str) -> Vec<u8> {
  let path = corpus_dir().join(capture).join(file);
  fs::read(&path).unwrap_or_else(|error| {
    let path = path.display();
    panic!("{path} must stay in the tree ({error})")
  })
}

/// One capture's `internal.jsonl`, folded.
pub fn session(capture: &str) -> Session {
  Session::read(&read(capture, "internal.jsonl"))
}

/// Every capture, folded, paired with its id.
pub fn every_session() -> Vec<(&'static str, Session)> {
  CAPTURES
    .iter()
    .map(|capture| (*capture, session(capture)))
    .collect()
}
