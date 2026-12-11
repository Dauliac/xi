//! One byte ladder in the workspace, and it is the facade's.
//!
//! Section 2 of `openspec/changes/xi-package-verbs` deleted three byte
//! formatters that had been written in three consumer crates, spelling
//! one quantity two ways:
//!
//! | site | `12_884_901_888` read |
//! | ---- | --------------------- |
//! | `xi_nixos::generations::bytes_to_gb_string` | `12.0 GB` |
//! | `xi_core::sources::deployment::ClosureStats::human_size` | `12.0 GiB` |
//! | `xi_deploy::push::preflight::gib` | `12.0 GiB` |
//!
//! Deleting them is one commit. Keeping them deleted is this file.
//!
//! # Why a grep and not a type
//!
//! Because there is no type to make this unrepresentable. A consumer
//! holding a `u64` can always divide it, and `ByteSize` cannot stop that
//! any more than `Qualifier::RULE` can stop a call site typing `" :: "`.
//! The workspace's answer to that class of rule is a ratchet over its own
//! source, which is what `design-system/component`'s
//! `bdd_everything_is_a_token.rs` already is, and this is the same
//! instrument pointed at a different decision.
//!
//! # What it can and cannot see
//!
//! It reads line comments out before matching, because the argument for
//! deleting a formatter is usually written beside where it used to be
//! and a gate that fired on its own rationale would be turned off. It
//! does NOT strip block comments or string literals, which is a real
//! limit and is stated rather than hidden: `xtask`'s gate classes have a
//! lexer for that (`crate::inventory::lex`), and the day a false
//! positive here needs one, the rule belongs over there as a class
//! rather than growing a second lexer in a test.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  fs,
  path::{Path, PathBuf},
};

/// The shapes a byte ladder takes when somebody writes one.
///
/// A float 1024, or a literal power of it, which is what scaling a byte
/// count onto a rung IS. Nothing else in this workspace divides by 1024
/// in floating point: a rate is bytes per second and a duration is a
/// `Duration`, so the needle is specific without having to name the
/// operator.
///
/// Integer `1024 * 1024` is deliberately NOT here. `MIN_FREE_NIX_KIB` in
/// `xi-deploy` is a threshold expressed in the unit `df -kP` reports,
/// and a threshold is not a spelling; forbidding it would forbid stating
/// the requirement at all.
///
/// The bare float is the needle the POSITIVE scenario below demanded.
/// The first draft of this list named only the division operators, and
/// the exempt file carries its step as a named constant rather than a
/// literal at the division - so the ratchet was green over a workspace
/// where nothing at all matched, including the one site it exists to
/// protect. Found by the second scenario, which is the whole reason it
/// is there.
const LADDERS: &[&str] = &["1024.0", "1024_f64", "1_073_741_824", "1073741824"];

/// The one file allowed to carry one.
///
/// `ByteSize::spelled` is the ladder, and its own documentation says why
/// it is here and not in the component tier: which rung a size lands on
/// is not styling, so both renderers have to read one answer.
const THE_LADDER: &str = "crates/xi-view/src/semantics.rs";

/// The workspace root, from this crate's manifest.
fn workspace() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("xi-view sits two levels under the workspace root")
    .to_path_buf()
}

/// Every `.rs` file under `dir`, recursively.
fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
  let Ok(entries) = fs::read_dir(dir) else {
    return;
  };
  for entry in entries.flatten() {
    let path = entry.path();
    if path.is_dir() {
      rust_files(&path, into);
    } else if path.extension().is_some_and(|e| e == "rs") {
      into.push(path);
    }
  }
}

/// Every production source file in the workspace, as a root-relative
/// path and its text with line comments removed.
fn sources() -> Vec<(String, String)> {
  let root = workspace();
  let mut paths = Vec::new();
  for tier in ["crates", "design-system"] {
    let Ok(members) = fs::read_dir(root.join(tier)) else {
      continue;
    };
    for member in members.flatten() {
      rust_files(&member.path().join("src"), &mut paths);
    }
  }
  assert!(
    paths.len() > 50,
    "the scan found {} source files, which is not this workspace. The \
     relative walk is wrong, and a gate that scans nothing passes everything.",
    paths.len()
  );
  paths
    .into_iter()
    .map(|path| {
      let text = fs::read_to_string(&path).expect("a readable source file");
      let stripped = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
      let relative = path
        .strip_prefix(&root)
        .expect("a path under the root it was walked from")
        .to_string_lossy()
        .replace('\\', "/");
      (relative, stripped)
    })
    .collect()
}

/// Scenario: no crate but the facade scales a byte count.
///
/// GIVEN every production source file in the workspace
/// WHEN it is searched for a float ladder over a power of 1024
/// THEN only the facade's own `ByteSize` carries one
///
/// The three formatters this replaces were each written because a size
/// had nowhere to land: `Value` had seven variants and none held a byte
/// count, so a consumer that wanted to show one had to make a string. A
/// fourth appearing now would mean `Value::Size` is not reachable from
/// wherever it appeared, which is a finding about the facade rather than
/// about the author, and the failure message says so.
#[test]
fn only_the_facade_scales_a_byte_count() {
  let mut offenders = Vec::new();
  for (path, text) in sources() {
    if path == THE_LADDER {
      continue;
    }
    for ladder in LADDERS {
      if text.contains(ladder) {
        offenders.push(format!("{path}: {ladder}"));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a byte ladder has reappeared outside `xi_view::ByteSize`. If a size \
     needs to reach an operator, `Value::Size(bytes)` is the way and the \
     renderers pick the rung; if `Value::Size` could not be reached from \
     here, that is the finding and the facade is where to fix it.\n{}",
    offenders.join("\n")
  );
}

/// Scenario: the facade really does carry the ladder.
///
/// GIVEN the one exempt file
/// WHEN it is searched for the same shapes
/// THEN it carries one
///
/// The negative above would also pass if `ByteSize::spelled` stopped
/// scaling at all, or if the exemption outlived the file it names. This
/// is the half that makes the exemption load-bearing rather than
/// decorative.
#[test]
fn the_facade_carries_the_ladder_the_exemption_is_for() {
  let text = sources()
    .into_iter()
    .find(|(path, _)| path == THE_LADDER)
    .map(|(_, text)| text)
    .unwrap_or_else(|| panic!("the exempt file {THE_LADDER} does not exist"));

  assert!(
    LADDERS.iter().any(|ladder| text.contains(ladder)),
    "the exempt file carries no ladder, so either the scaling moved and the \
     exemption should move with it, or nothing scales any more and every size \
     now reads in bytes"
  );
}
