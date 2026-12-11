//! Task 14.3, as a regression rather than a note in a changelog.
//!
//! The four `indicatif` bars are gone and the dependency is gone with them.
//! Three of the four covered work with no measured denominator, which is the
//! defect `Bar` exists to prevent, so they were deleted rather than ported.
//!
//! A deletion that is only recorded in a commit message comes back the next
//! time someone wants a spinner. These scenarios read the workspace's own
//! manifests and sources and fail the build if it does.
//!
//! This is the narrow, local half of the same idea as `xtask inventory`'s
//! `indicatif` class: the gate ratchets a count, this pins it at zero and
//! says why. The two are deliberately redundant - the gate can be blessed,
//! a failing test cannot.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  fs,
  path::{Path, PathBuf},
};

/// The crate that used to own the bars. Named here only so the failure
/// message can point at the history instead of at a bare assertion.
const FORMER_DEFINITION_SITE: &str = "xi-core";

/// Crates whose job is to *name* the banned vocabulary, and which would
/// therefore report themselves. `xtask` is the inventory gate, which has to
/// spell out every symbol it counts; `xi-view` is the facade, and
/// `xi-design-component`, `xi-nixlog`, `xi-design-semantic`, `xi-live` and
/// `xi-timings` sit beside it, each carrying the same banned list in its own
/// `tests/bdd_manifest_discipline.rs`. They are exempt from this source
/// scan and from nothing else - the manifest scenarios still cover them,
/// and each crate's own `no_source_line_names_a_presentation_crate` scans
/// its `src/` against a strictly larger banned set than this file's. The
/// same names are already exempt by name in the inventory gate and the
/// arch gate, where every crate beside the facade currently measures zero.
///
/// `xi-live` joined the list when it was created, in task 6.1. It is the
/// crate with the strongest case for an `indicatif` dependency of any in
/// the workspace, which is precisely why its own discipline test has to be
/// allowed to write the word down and argue against it.
///
/// `xi-timings` joined in task 7.1, and is the first entry that is neither
/// the inventory gate nor part of the UI definition. It is a consumer, and
/// its discipline test carries the same banned list for the same reason:
/// a crate that argues in writing against a dependency has to be allowed
/// to spell its name. The exemption buys it nothing beyond that. The arch
/// gate still reads its manifest, and its own source scan still runs
/// against the strictly larger set.
///
/// `xi-profile` joined in task 5.1 of `xi-package-verbs`, on exactly
/// `xi-timings`' argument and for a reason worth stating rather than
/// inheriting: the crate was created with its discipline test, so the
/// first commit that declared a dependency table was also the first one
/// that wrote this word down. The alternative - assembling the banned
/// names from fragments so this scan cannot see them - is the
/// string-matched guard this workspace has already repaired three times,
/// and it would make the sibling test unreadable in order to keep one
/// line out of a list. The exemption buys nothing else: the manifest
/// scenarios still cover it, and its own
/// `no_source_line_names_a_presentation_crate` scans its `src/` against a
/// strictly larger set.
const EXEMPT_CRATES: &[&str] = &[
  "xtask",
  "xi-view",
  "xi-design-component",
  "xi-nixlog",
  "xi-design-semantic",
  "xi-live",
  "xi-timings",
  "xi-profile",
];

/// `indicatif`'s public surface. A source line naming any of these is a bar
/// site. Kept in step with `INDICATIF_SYMBOLS` in
/// `crates/xtask/src/inventory/rules.rs`.
const INDICATIF_SYMBOLS: &[&str] = &[
  "indicatif",
  "ProgressBar",
  "ProgressStyle",
  "MultiProgress",
  "ProgressDrawTarget",
  "ProgressFinish",
  "HumanBytes",
  "HumanCount",
  "HumanDuration",
];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The workspace root, i.e. the parent of `crates/`.
fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/crates/<name>")
    .to_path_buf()
}

/// Every `crates/*/Cargo.toml` present in the tree.
///
/// Present, not expected: the Nix build assembles per-member source trees in
/// which sibling crates are reduced to stub manifests. Asserting the absence
/// of a dependency stays correct under that - a stub cannot declare one -
/// so the walk takes what it finds.
fn member_manifests() -> Vec<(String, String)> {
  let crates_dir = workspace_root().join("crates");
  let mut out = Vec::new();
  let entries =
    fs::read_dir(&crates_dir).expect("the workspace has a crates/ directory");

  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    let manifest = path.join("Cargo.toml");
    if !manifest.is_file() {
      continue;
    }
    let name = path
      .file_name()
      .expect("a directory has a name")
      .to_string_lossy()
      .into_owned();
    out.push((
      name,
      fs::read_to_string(&manifest)
        .unwrap_or_else(|e| panic!("read {}: {e}", manifest.display())),
    ));
  }

  assert!(
    !out.is_empty(),
    "no member manifests found under {}",
    crates_dir.display()
  );
  out
}

/// The dependency names declared under any `*dependencies*` table.
///
/// Deliberately includes dev- and build-dependencies: a bar pulled in as a
/// dev-dependency is still a bar, and still a way back in.
///
/// Dotted keys are reduced to the crate name. This workspace spells almost
/// every dependency `name.workspace = true`, so a parser that compared the
/// whole key would never match - the scenario would pass because it looked
/// for `indicatif` and only ever saw `indicatif.workspace`.
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_deps = false;

  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_deps = trimmed.contains("dependencies");
      continue;
    }
    if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((key, _)) = trimmed.split_once('=') {
      let key = key.trim().trim_matches('"');
      let name = key.split('.').next().unwrap_or(key).trim_matches('"');
      if !name.is_empty() {
        out.push(name.to_owned());
      }
    }
  }

  out
}

/// The code half of a source line, with any `//` comment removed.
///
/// The gate in `crates/xtask/src/inventory/rules.rs` counts occurrences in a
/// line's *code*, not its comments, and this scenario has to agree with it:
/// the deletions left behind comments that say which bar was removed and
/// why, and a rule that forbids naming the thing you deleted would force
/// those comments to be vague.
///
/// The split is textual, so a `//` inside a string literal truncates the
/// line early. That can only ever hide a match, and only on a line that
/// both contains a `//`-bearing literal and constructs a bar after it.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Every `.rs` file under `dir`, recursively.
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

  out
}

// -- Requirement: the bars are gone -----------------------------------

/// Scenario: no crate in the workspace declares `indicatif`.
///
/// The dependency is the thing that makes a bar reachable. Checking the
/// manifests rather than the imports is what makes the rule enforceable
/// before the bad import is written.
#[test]
fn no_crate_declares_indicatif() {
  // GIVEN every member manifest in the workspace
  let manifests = member_manifests();

  // WHEN their dependency tables are read
  let offenders: Vec<String> = manifests
    .iter()
    .filter(|(_, text)| {
      declared_dependencies(text)
        .iter()
        .any(|dep| dep == "indicatif")
    })
    .map(|(name, _)| name.clone())
    .collect();

  // THEN none of them names indicatif
  assert!(
    offenders.is_empty(),
    "task 14.3 removed the indicatif bars; these crates declare it again: \
     {offenders:?}. The three bars without a measured denominator were \
     deleted on purpose. A bar that does have one belongs behind the `Bar` \
     component of xi-output-components, not at the call site."
  );
}

/// Scenario: the workspace dependency table does not carry `indicatif`
/// either.
///
/// `foo.workspace = true` is one line away from a bar. Leaving the version
/// pinned in the root manifest would keep that line cheap to write.
#[test]
fn the_workspace_dependency_table_does_not_pin_indicatif() {
  // GIVEN the root manifest
  let root = workspace_root().join("Cargo.toml");
  let text = fs::read_to_string(&root)
    .unwrap_or_else(|e| panic!("read {}: {e}", root.display()));

  // WHEN its dependency tables are read
  let declared = declared_dependencies(&text);

  // THEN indicatif is not pinned there
  assert!(
    !declared.iter().any(|dep| dep == "indicatif"),
    "crates/*/Cargo.toml cannot say `indicatif.workspace = true` unless the \
     root manifest pins it; task 14.3 removed the pin and it must stay \
     removed."
  );
}

/// Scenario: no source file names an `indicatif` symbol.
///
/// The manifests are the supply; this is the demand. It also covers the
/// re-export route, which is how the bars actually spread: a
/// `pub type Spinner = ProgressBar` in `xi-core` made four crates bar
/// consumers while only two manifests ever named the dependency.
#[test]
fn no_source_file_names_an_indicatif_symbol() {
  // GIVEN every Rust source of every non-exempt crate
  let crates_dir = workspace_root().join("crates");
  let mut scanned = 0usize;
  let mut offenders: Vec<String> = Vec::new();

  // This file has to name the symbols in order to look for them.
  let this_file = Path::new(file!())
    .file_name()
    .expect("this test file has a name")
    .to_owned();

  for (name, _) in member_manifests() {
    if EXEMPT_CRATES.contains(&name.as_str()) {
      continue;
    }

    // WHEN each line is scanned for an indicatif symbol
    for path in rust_sources(&crates_dir.join(&name)) {
      if path.file_name() == Some(this_file.as_os_str()) {
        continue;
      }
      scanned += 1;
      let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
      for (idx, line) in text.lines().enumerate() {
        let code = code_of(line);
        if INDICATIF_SYMBOLS.iter().any(|sym| code.contains(sym)) {
          offenders.push(format!("{}:{}", path.display(), idx + 1));
        }
      }
    }
  }

  assert!(
    scanned > 0,
    "no sources found under {}",
    crates_dir.display()
  );

  // THEN there are none
  assert!(
    offenders.is_empty(),
    "task 14.3 deleted the bars, including the `Spinner` alias \
     {FORMER_DEFINITION_SITE} used to re-export; these lines reintroduce one: \
     {offenders:?}"
  );
}
