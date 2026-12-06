//! BDD: one crate performs git operations.
//!
//! Capability `xi-git-one-seam`, requirement GS-001, tasks 3.1 to 3.3.
//! Modeled on `no_consumer_manifest_names_a_renderer` in
//! `bdd_architecture_edges.rs`, the precedent for a textual
//! architecture rule in this repository: the sources are read directly,
//! because a gate checked only by itself can agree with its own bug.
//!
//! The gate lands BEFORE the call sites move (tasks 5.x), so it carries
//! a grandfather list of the files that invoked git when it was written.
//! Each 5.x slice deletes its entry; a file that is not on the list and
//! names the binary fails the build the day it is written, which is the
//! point of landing the rule first. The list may only ever shrink.
//!
//! What counts as "naming the binary" is the three spawn spellings the
//! call-site survey actually found: `Command::new("git")`, a `"git"`
//! heading a `&str` argv list, and bootstrap's owned-`String` argv form
//! (`"git".to_owned()` handed to its `Runner`).
//! `tests/` trees are exempt: a fixture that builds a real repository
//! with raw git is what makes the seam's own tests honest, and a test
//! cannot leak an unreproducible git into production.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  fs,
  path::{Path, PathBuf},
};

/// Source files (relative to the workspace root) that named the binary
/// before the seam existed. Tasks 5.1 to 5.11 drain this list; nothing
/// may ever be added.
const GRANDFATHERED_SOURCES: &[&str] = &[
  "crates/xi-agent/src/context.rs",
  "crates/xi-agent/src/stage.rs",
  "crates/xi-core/src/cache_match.rs",
  "crates/xi-core/src/sources/bootstrap.rs",
  "crates/xi-core/src/sources/conflict.rs",
  "crates/xi-core/src/sources/repair.rs",
  "crates/xi-core/src/sources/shadow.rs",
  "crates/xi-core/src/sources/switch.rs",
  "crates/xi-deploy/src/push/orchestrate.rs",
  "crates/xi-flake/src/doctor.rs",
  "crates/xi-sources-daemon/src/fetch.rs",
  "crates/xi-sources-daemon/src/signing.rs",
  "crates/xi-sources-daemon/src/tick.rs",
  "crates/xi-sources-daemon/src/control.rs",
];

/// Manifests that declared a git library before the seam existed.
/// Task 5.11 deletes the one entry; nothing may ever be added.
const GRANDFATHERED_MANIFESTS: &[&str] = &["crates/xi-develop/Cargo.toml"];

/// The one crate allowed to name the binary.
const SEAM: &str = "xi-git";

/// Whether `text` names the git binary in any spawn spelling the
/// call-site survey found: a direct `Command::new`, a `&str` argv list,
/// or bootstrap's owned-`String` argv list.
///
/// The decision is this one function so the live scenarios and the
/// deliberate-violation controls cannot drift apart.
fn names_git_binary(text: &str) -> bool {
  text.contains(r#"Command::new("git")"#)
    || text.contains(r#"["git""#)
    || text.contains(r#""git".to_owned()"#)
}

/// Whether a manifest `text` declares a git library.
fn declares_git_library(text: &str) -> bool {
  ["git2", "gix", "libgit2"]
    .iter()
    .any(|library| text.contains(library))
}

fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("workspace root")
    .to_path_buf()
}

/// Every `.rs` file under `dir`, recursively.
fn rust_sources(dir: &Path, into: &mut Vec<PathBuf>) {
  let Ok(entries) = fs::read_dir(dir) else {
    return;
  };
  for entry in entries.flatten() {
    let path = entry.path();
    if path.is_dir() {
      rust_sources(&path, into);
    } else if path.extension().is_some_and(|e| e == "rs") {
      into.push(path);
    }
  }
}

// ---------------------------------------------------------------------
// Requirement: [GS-001] One crate performs git operations
// ---------------------------------------------------------------------

/// Scenario: No crate outside the seam names the binary.
#[test]
fn no_source_outside_the_seam_names_the_git_binary() {
  let root = workspace_root();
  let crates = root.join("crates");

  for entry in fs::read_dir(&crates)
    .expect("crates/ is readable")
    .flatten()
  {
    let name = entry.file_name().to_string_lossy().into_owned();
    if name == SEAM {
      continue;
    }
    let src = entry.path().join("src");
    let mut sources = Vec::new();
    rust_sources(&src, &mut sources);

    for file in sources {
      let relative = file
        .strip_prefix(&root)
        .expect("under the root")
        .to_string_lossy()
        .replace('\\', "/");
      if GRANDFATHERED_SOURCES.contains(&relative.as_str()) {
        continue;
      }
      let text = fs::read_to_string(&file).expect("a source is readable");
      assert!(
        !names_git_binary(&text),
        "{relative} names the git binary; call `xi-git` instead \
         (xi-git-one-seam GS-001)"
      );
    }
  }
}

/// Scenario: No manifest outside the seam declares a git library.
///
/// This is what keeps `git2` from returning once task 5.11 removes it.
#[test]
fn no_manifest_outside_the_seam_declares_a_git_library() {
  let root = workspace_root();
  let crates = root.join("crates");

  for entry in fs::read_dir(&crates)
    .expect("crates/ is readable")
    .flatten()
  {
    let name = entry.file_name().to_string_lossy().into_owned();
    if name == SEAM {
      continue;
    }
    let manifest = entry.path().join("Cargo.toml");
    if !manifest.is_file() {
      continue;
    }
    let relative = format!("crates/{name}/Cargo.toml");
    if GRANDFATHERED_MANIFESTS.contains(&relative.as_str()) {
      continue;
    }
    let text = fs::read_to_string(&manifest).expect("a manifest is readable");
    assert!(
      !declares_git_library(&text),
      "{relative} declares a git library; the seam delegates to the real \
       binary instead (xi-git-one-seam GS-001)"
    );
  }
}

/// The grandfather lists shrink; they never gain ghosts. An entry whose
/// file no longer exists, or exists and no longer names git, is an
/// entry a drained 5.x slice forgot to delete, and leaving it would let
/// the invocation quietly come back.
#[test]
fn every_grandfathered_entry_still_earns_its_exemption() {
  let root = workspace_root();
  for relative in GRANDFATHERED_SOURCES {
    let text = fs::read_to_string(root.join(relative))
      .unwrap_or_else(|e| panic!("{relative} vanished from the list: {e}"));
    assert!(
      names_git_binary(&text),
      "{relative} no longer names git; delete its grandfather entry"
    );
  }
  for relative in GRANDFATHERED_MANIFESTS {
    let text = fs::read_to_string(root.join(relative))
      .unwrap_or_else(|e| panic!("{relative} vanished from the list: {e}"));
    assert!(
      declares_git_library(&text),
      "{relative} no longer declares a git library; delete its entry"
    );
  }
}

/// Scenario (task 3.3): both rules fail on a deliberate violation. A
/// gate nobody has seen fail is a gate nobody knows works, so the
/// controls drive the same decision functions the live scenarios use.
#[test]
fn both_rules_fail_on_a_deliberate_violation() {
  let spawn = r#"let out = Command::new("git").arg("-C").output();"#;
  let argv = r#"runner.run_streaming(&["git", "clone", url])?;"#;
  assert!(names_git_binary(spawn), "the direct spawn must be caught");
  assert!(names_git_binary(argv), "the argv spelling must be caught");

  let manifest = "[dependencies]\ngit2 = { version = \"0.20\" }\n";
  assert!(
    declares_git_library(manifest),
    "a declared git library must be caught"
  );

  let clean = r#"let tip = git.tip(repo); // via xi-git"#;
  assert!(
    !names_git_binary(clean),
    "a seam call must pass, or the rule bans the fix"
  );
}
