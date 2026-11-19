//! Task 8.1c: nobody new joins a name to a version.
//!
//! # What this pins, and why it is not the test the task asked for
//!
//! Task 8.1c asked for "the byte-pinning test", whose stated purpose was
//! "the cross-view identity between `xi flake show` and `xi search`". It
//! was deferred because half of that was not ported. Both halves have
//! landed now, and the identity it wanted DOES NOT EXIST - not because
//! anything is unfinished, but because the two surfaces were measured
//! and found to be different shapes carrying different facts:
//!
//! | surface          | block              | facts on the row            |
//! |------------------|--------------------|-----------------------------|
//! | `xi flake show`  | `Block::Inventory` | name, kind, description     |
//! | `xi search`      | `Block::KeyVal`    | version, description        |
//!
//! `crates/xi-flake/src/show_view.rs` sets NO version at all, so there
//! is no name-and-version pairing on that surface to be identical to.
//! And `xi search` could not use `Block::Inventory`: it renders through
//! `Plain`, and `Plain::write_inventory` prints `- {name}` with its
//! description and drops the version, so an `Inventory` there would have
//! deleted the package versions from the only output an operator gets.
//! That is bead `xi-xoz7`, and it is a design decision rather than a
//! port.
//!
//! So byte-pinning an identity would mean inventing one. What IS worth
//! pinning is the discipline the task was protecting: that the join
//! itself does not come back, and does not spread.
//!
//! # Why a workspace scan rather than a behavioural test
//!
//! `crates/xi-search/tests/bdd_output_surface.rs` already asserts this
//! for its own crate, and records why it cannot do so behaviourally:
//! `render` and `types` are private modules, so an integration test can
//! neither construct a `PackageSearchResult` nor call `packages::print`,
//! and that function shells out to `nix eval` before it writes a byte.
//! The same is true of the xi-repl sites.
//!
//! But that test is crate-local, and the function it polices is declared
//! HERE, in `xi_core::nix_value`. So a seventh crate could start calling
//! it tomorrow and nothing in the workspace would notice. This file is
//! the workspace half, and it follows the precedent
//! `tests/bdd_glyph_table.rs` set: a ratchet in `xi-core`'s own tests
//! policing every other crate's use of something `xi-core` declares.
//!
//! # The two callers that remain, and why they are not a failure
//!
//! `render_name_version` has exactly two production callers left, both
//! in `xi-repl`:
//!
//! * `crates/xi-repl/src/render.rs`, the LIVE path via `session.rs`
//! * `crates/xi-repl/src/doc.rs`
//!
//! Both are blocked on the same thing, recorded as bead `xi-oqbm`:
//! `ReplArgs::run` is handed a `crate::theme::Palette` rather than a
//! `&dyn Renderer`, so no renderer reaches these call sites at all, and
//! `Block` has no shape for ONE typed value - `Block::Inventory` drags
//! an `inventory:` heading and a group header above the row, which a
//! one-value-per-line REPL has nowhere to put.
//!
//! This test therefore allows those two and forbids a third. It is a
//! ratchet, not a clean bill of health: when `xi-oqbm` lands, the
//! allowance below should shrink to nothing and this file should assert
//! zero.
//!
//! # The direction of the assertion
//!
//! It forbids an UNKNOWN caller rather than requiring the known ones to
//! be present, and that is deliberate for the reason
//! `bdd_glyph_table.rs` states about its own scan: the Nix build
//! assembles per-member source trees in which sibling crates are stubs,
//! so a test that required `xi-repl` to be there would fail in a build
//! where it legitimately is not.

use std::{
  fs,
  path::{Path, PathBuf},
};

/// The join this file polices, as it appears in calling code.
const JOIN: &str = "render_name_version";

/// Call sites allowed to spell [`JOIN`], as workspace-relative paths.
///
/// Each entry is a site some bead is going to remove, the same contract
/// `crates/xtask/arch-allowlist.json` holds for the architecture gate.
/// Adding a line here is a hand edit with a reason, which is what keeps
/// it visible in review.
const ALLOWED: &[(&str, &str)] = &[
  (
    "crates/xi-core/src/nix_value.rs",
    "the declaration itself, plus its own unit tests",
  ),
  (
    "crates/xi-repl/src/render.rs",
    "bd:xi-oqbm - the live repl path; no renderer is threaded to \
     `ReplArgs::run`, which is handed a `Palette`",
  ),
  (
    "crates/xi-repl/src/doc.rs",
    "bd:xi-oqbm - same crate, same missing renderer",
  ),
];

/// Scenario: no crate outside the allowance joins a name to a version.
///
/// GIVEN that a version is a fact ABOUT the thing named rather than part
/// of its name, so that once the two are one string no renderer can lay
/// them out, align them, or leave one of them out
/// WHEN every `crates/<name>/src/**/*.rs` present in this checkout is
/// scanned for a call to `render_name_version`
/// THEN every file that calls it is one of the three named above
#[test]
fn no_crate_outside_the_allowance_joins_a_name_to_a_version() {
  let mut offenders = Vec::new();

  for path in workspace_sources() {
    let rel = relative(&path);
    if ALLOWED.iter().any(|(allowed, _)| *allowed == rel) {
      continue;
    }
    let text = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    for (number, line) in text.lines().enumerate() {
      if mentions(code_of(line), JOIN) {
        offenders.push(format!("{rel}:{}", number + 1));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a new call site joins a name to a version:\n  {}\n\nA version is a fact \
     about the thing named, not part of its name. Build a view model with the \
     two as separate fields - `InventoryItem` has `name` and `version` with \
     builders, and `xi_view::KeyVal` carries a labelled row - and let the \
     renderer decide what sits between them. If this site genuinely cannot \
     reach a renderer, add it to ALLOWED with the bead that will remove it.",
    offenders.join("\n  ")
  );
}

/// Scenario: the allowance does not outlive the sites it names.
///
/// GIVEN that an allowance entry is a statement that a specific file
/// still calls the join
/// WHEN a listed file is present in this checkout and no longer calls it
/// THEN the entry is stale and must be deleted, so that the allowance
/// shrinks as the ports land instead of quietly permitting a regression
///
/// Only files that are PRESENT are checked, for the stub-sibling reason
/// in this module's docs. A listed crate that is absent from this
/// checkout proves nothing either way.
#[test]
fn the_allowance_names_no_site_that_has_already_been_ported() {
  let root = workspace_root();
  let mut stale = Vec::new();

  for (rel, why) in ALLOWED {
    let path = root.join(rel);
    if !path.is_file() {
      continue;
    }
    let text = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    if !text.lines().any(|line| mentions(code_of(line), JOIN)) {
      stale.push(format!("{rel}  ({why})"));
    }
  }

  assert!(
    stale.is_empty(),
    "these allowance entries name a file that no longer joins a name to a \
     version, so the port landed and the entry should go:\n  {}",
    stale.join("\n  ")
  );
}

// ---------------------------------------------------------------------------
// The filesystem shell
// ---------------------------------------------------------------------------

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/crates/<name>")
    .to_path_buf()
}

fn relative(path: &Path) -> String {
  path
    .strip_prefix(workspace_root())
    .unwrap_or(path)
    .to_string_lossy()
    .replace('\\', "/")
}

/// Every `crates/<name>/src/**/*.rs` present in this checkout.
///
/// Present, not expected, for the reason this module's docs give: a Nix
/// per-member build stubs the siblings.
fn workspace_sources() -> Vec<PathBuf> {
  let crates_dir = workspace_root().join("crates");
  let mut out = Vec::new();
  let entries =
    fs::read_dir(&crates_dir).expect("the workspace has a crates/ directory");
  for entry in entries {
    let dir = entry.expect("readable directory entry").path();
    if dir.is_dir() {
      out.extend(rust_sources(&dir.join("src")));
    }
  }
  out.sort();
  out
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return out;
  }
  let entries = fs::read_dir(dir)
    .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    if path.is_dir() {
      out.extend(rust_sources(&path));
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      out.push(path);
    }
  }
  out.sort();
  out
}

/// The code half of a line, with any `//` comment removed.
///
/// Doc comments are where most mentions of this function live - the
/// ports that removed a call site recorded what they removed - so a scan
/// that read them would report the very notes written to explain the
/// absence.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Does `code` call `name`, rather than merely containing its letters
/// inside a longer identifier?
fn mentions(code: &str, name: &str) -> bool {
  let bytes = code.as_bytes();
  let mut from = 0;
  while let Some(rel) = code[from..].find(name) {
    let at = from + rel;
    let prev = at.checked_sub(1).map(|k| bytes[k]);
    if !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
      return true;
    }
    from = at + name.len();
  }
  false
}
