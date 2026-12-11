//! A scheme is produced in one place and selected nowhere.
//!
//! The requirement, verbatim from
//! `openspec/changes/xi-output-scheme-axis/specs/.../spec.md`:
//!
//! > **GIVEN** the workspace's production sources
//! > **WHEN** scheme selection is audited
//! > **THEN** no non-test call site names a scheme
//!
//! # Why this guard exists at all
//!
//! Because the state it forbids is the state the workspace was in, for
//! two whole design-system changes, and nothing noticed. `Scheme` had
//! two variants, `Intention::ink` resolved all nine meanings under both
//! of them, `xi-design-primitive` carried both halves of all five hues
//! with contrast reasoning per entry - and `Surface::new` said
//! `scheme: Scheme::Dark` with every production construction in the
//! workspace calling it without an override. A complete, measured,
//! tested half of the design system was reachable only from tests. A
//! guard asking "who names a scheme" would have printed that single line
//! and the answer would have been obvious.
//!
//! # What "produced" means, and why there are two permitted files
//!
//! A scheme is now a *consequence* of the ground axis rather than a
//! choice: [`Ground::resolution`] pairs it with a depth, and
//! `Ground::declared` is the inverse for a caller who said which way
//! round the ground is. Those live in `capability.rs`, which is the one
//! producer the file is named for. `intention.rs` is permitted for a
//! different reason: it does not *select* a scheme, it is the table
//! indexed BY one, and every arm in it names both variants. Enumerating
//! a vocabulary is not speaking it.
//!
//! Anything else naming a variant is a renderer or a consumer deciding
//! which way round a reader's terminal is, which is the whole defect.
//!
//! # The two mistakes this guard is deliberately not making
//!
//! It does not key "non-test" on `/tests/` in the path. A guard written
//! that way is the kind this repository has already had to fix three
//! times: it misses `#[cfg(test)]` inside `src`, and it misses a test
//! target a manifest declares anywhere else. The set of production files
//! is derived from the targets each manifest declares or auto-discovers,
//! and [`a_test_target_declared_inside_src_is_still_a_test_target`]
//! drives that derivation over a synthetic manifest where the two
//! answers differ.
//!
//! It does not match `Scheme::` as a substring either, because
//! `crates/xi-remote` has a `NixStoreScheme` with its own variants and a
//! guard that counted those would be red on the day it landed, which is
//! the one state from which a gate never recovers.
//!
//! # What it cannot see
//!
//! Stated here rather than discovered later, as every class in
//! `xtask arch` states its own:
//!
//! * a module pulled into the tree by `#[path = "../elsewhere.rs"]`, which is
//!   reachable from a production root and lives outside the directory this
//!   walks;
//! * a variant reached through an alias (`use Scheme as S; S::Dark`) or through
//!   a re-export under another name;
//! * a scheme chosen at run time from a value, which is not a call site naming
//!   one and is the legitimate seam.
//!
//! The first two are the determined case; this closes the careless one,
//! which is the one that actually happened.
//!
//! [`Ground::resolution`]: xi_design_semantic::Ground::resolution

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

/// The variants a production source may not name.
///
/// The variants and not the type: `Surface::on(scheme: Scheme)` takes
/// the type in its signature and is the sanctioned override, so a guard
/// keyed on the type name would forbid the seam the requirement keeps.
const VARIANTS: &[&str] = &["Scheme::Dark", "Scheme::Light"];

/// The production files permitted to name a variant, workspace-relative,
/// each with the reason it is not a selection.
///
/// A closed list rather than a banned one, for the reason
/// `bdd_manifest_discipline.rs` gives about dependencies: a banned list
/// only catches what somebody thought of.
const PRODUCERS: &[(&str, &str)] = &[
  (
    "design-system/semantic/src/capability.rs",
    "Ground::declared and Ground::resolution, which are the one place a \
     ground becomes a scheme and the only reason the type still has callers",
  ),
  (
    "design-system/semantic/src/intention.rs",
    "the resolution table, which is indexed by a scheme rather than choosing \
     one: every arm names both variants",
  ),
];

/// The workspace root, i.e. the parent of `design-system/`.
fn workspace_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/design-system/<name>")
    .to_path_buf()
}

/// Every member directory the workspace manifest declares, as it is
/// found on disk.
///
/// Found and not expected: the Nix build assembles per-member source
/// trees in which sibling crates are reduced to stub manifests with no
/// `src` at all. A walk that insisted on every member would be red there
/// for a reason that has nothing to do with schemes, so it takes what is
/// present - and the producer assertions below are what stop that from
/// turning the whole guard vacuous.
fn member_directories() -> Vec<PathBuf> {
  let root = workspace_root();
  let manifest = fs::read_to_string(root.join("Cargo.toml"))
    .expect("the workspace has a manifest");

  let mut out = Vec::new();
  for entry in members_of(&manifest) {
    for candidate in expand(&root, &entry) {
      if candidate.join("Cargo.toml").is_file() {
        out.push(candidate);
      }
    }
  }
  assert!(
    !out.is_empty(),
    "no workspace member was found under {}",
    root.display()
  );
  out
}

/// The `members` entries of a workspace manifest.
///
/// A small reader rather than a TOML dependency, matching the manifest
/// scans already in this directory: this crate's `dev-dependencies`
/// table is empty on purpose and the discipline test asserts that the
/// only edges it has point down the ladder and sideways at the facade.
fn members_of(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_workspace = false;
  let mut in_members = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_workspace = trimmed.trim_matches(['[', ']']).trim() == "workspace";
      in_members = false;
      continue;
    }
    if !in_workspace || trimmed.starts_with('#') {
      continue;
    }
    let body = if let Some((key, rest)) = trimmed.split_once('=') {
      if key.trim().trim_matches('"') != "members" {
        continue;
      }
      in_members = !rest.contains(']');
      rest
    } else if in_members {
      if trimmed.contains(']') {
        in_members = false;
      }
      trimmed
    } else {
      continue;
    };
    for piece in body.split(',') {
      let name = piece.trim().trim_matches(['[', ']', ' ']).trim_matches('"');
      if !name.is_empty() {
        out.push(name.to_owned());
      }
    }
  }
  assert!(!out.is_empty(), "the workspace declares no members");
  out
}

/// One `members` entry as the directories it names.
///
/// `crates/*` is the only glob shape this workspace uses and the only
/// one cargo accepts in `members`, so it is the only one read.
fn expand(root: &Path, entry: &str) -> Vec<PathBuf> {
  let Some(prefix) = entry.strip_suffix("/*") else {
    return vec![root.join(entry)];
  };
  let Ok(read) = fs::read_dir(root.join(prefix)) else {
    return Vec::new();
  };
  read
    .flatten()
    .map(|e| e.path())
    .filter(|p| p.is_dir())
    .collect()
}

/// The target paths a manifest declares, split into the production
/// targets and the test-ish ones.
///
/// This is the half that makes "non-test" a fact about the target model
/// rather than about a path. Cargo's auto-discovery supplies the
/// defaults - `src/lib.rs`, `src/main.rs`, `src/bin/` - and an explicit
/// `path` under `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` or
/// `[[example]]` overrides or adds to them. A crate that put a test
/// target inside `src` is therefore excluded by its own declaration.
#[derive(Debug, Default, PartialEq, Eq)]
struct Targets {
  production: Vec<String>,
  excluded:   Vec<String>,
}

fn targets_of(manifest: &str) -> Targets {
  let mut out = Targets::default();
  let mut table = String::new();
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      table = trimmed.trim_matches(['[', ']']).trim().to_owned();
      continue;
    }
    let Some((key, value)) = trimmed.split_once('=') else {
      continue;
    };
    if key.trim().trim_matches('"') != "path" {
      continue;
    }
    let path = value.trim().trim_matches('"').to_owned();
    match table.as_str() {
      "lib" | "bin" => out.production.push(path),
      "test" | "bench" | "example" => out.excluded.push(path),
      _ => {},
    }
  }
  // The auto-discovered production roots. Added unconditionally because
  // a manifest that turns discovery off still cannot make `src/lib.rs`
  // into test code, and a root that does not exist is simply not found
  // on disk.
  for default in ["src/lib.rs", "src/main.rs", "src/bin"] {
    out.production.push(default.to_owned());
  }
  out
}

/// Every production `.rs` file of one crate.
///
/// The module tree of a target root is conventionally the directory that
/// root sits in, so the walk is rooted there and then has the declared
/// test, bench and example paths removed from it. That is what keeps a
/// `[[test]] path = "src/..."` out without the word `tests` appearing in
/// the rule.
fn production_sources(crate_dir: &Path) -> Vec<PathBuf> {
  let manifest = fs::read_to_string(crate_dir.join("Cargo.toml"))
    .unwrap_or_else(|e| panic!("read {}: {e}", crate_dir.display()));
  let targets = targets_of(&manifest);

  let excluded: Vec<PathBuf> =
    targets.excluded.iter().map(|p| crate_dir.join(p)).collect();

  let mut roots: Vec<PathBuf> = Vec::new();
  for target in &targets.production {
    let path = crate_dir.join(target);
    let root = if path.is_dir() {
      path
    } else if path.is_file() {
      path.parent().expect("a file has a parent").to_path_buf()
    } else {
      continue;
    };
    if !roots.contains(&root) {
      roots.push(root);
    }
  }

  let mut out = Vec::new();
  let mut stack = roots;
  while let Some(dir) = stack.pop() {
    let Ok(entries) = fs::read_dir(&dir) else {
      continue;
    };
    for entry in entries.flatten() {
      let path = entry.path();
      if excluded.iter().any(|e| path.starts_with(e)) {
        continue;
      }
      if path.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path);
      }
    }
  }
  out
}

/// `text` with line comments blanked and `#[cfg(test)]` items dropped.
///
/// Comments first, so that a `#[cfg(test)]` written inside a doc comment
/// cannot suppress anything - the bypass `crates/xi-core`'s glyph guard
/// recorded after measuring it. The item ends at the `}` closing its
/// first brace group, or at the first `;` when it has none, which is the
/// `#[cfg(test)] mod tests;` spelling.
fn production_code(text: &str) -> Vec<(usize, String)> {
  let code: Vec<String> = text
    .lines()
    .map(|line| {
      let trimmed = line.trim_start();
      if trimmed.starts_with("//") {
        String::new()
      } else {
        line.to_owned()
      }
    })
    .collect();

  let mut keep = vec![true; code.len()];
  let mut n = 0;
  while n < code.len() {
    if !code[n].contains("cfg(test)") {
      n += 1;
      continue;
    }
    let mut depth = 0_i32;
    let mut seen = false;
    let mut m = n;
    while m < code.len() {
      keep[m] = false;
      for ch in code[m].chars() {
        match ch {
          '{' => {
            depth += 1;
            seen = true;
          },
          '}' => depth -= 1,
          ';' if !seen => depth = -1,
          _ => {},
        }
      }
      if seen && depth <= 0 || depth < 0 {
        break;
      }
      m += 1;
    }
    n = m + 1;
  }

  code
    .into_iter()
    .enumerate()
    .filter(|(idx, _)| keep[*idx])
    .map(|(idx, line)| (idx + 1, line))
    .collect()
}

/// Whether `line` names one of the variants as its own path rather than
/// as the tail of a longer one.
///
/// `NixStoreScheme::Ssh` ends in `Scheme::Ssh` and is a different type
/// in a different crate. The character before the match decides, which
/// is the same test a lexer would apply and the reason this is a
/// function with a name.
fn names_a_variant(line: &str) -> Option<&'static str> {
  VARIANTS.iter().copied().find(|variant| {
    line.match_indices(variant).any(|(at, _)| {
      at == 0
        || !line[..at]
          .chars()
          .next_back()
          .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
  })
}

/// Scenario: no non-test call site names a scheme.
#[test]
fn no_production_source_outside_the_producer_names_a_scheme() {
  let root = workspace_root();
  let permitted: Vec<PathBuf> =
    PRODUCERS.iter().map(|(p, _)| root.join(p)).collect();

  let mut scanned = 0_usize;
  let mut offenders: Vec<String> = Vec::new();

  // GIVEN the workspace's production sources
  for crate_dir in member_directories() {
    for path in production_sources(&crate_dir) {
      if permitted.contains(&path) {
        continue;
      }
      scanned += 1;
      let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

      // WHEN scheme selection is audited
      for (n, line) in production_code(&text) {
        if let Some(variant) = names_a_variant(&line) {
          offenders.push(format!(
            "{}:{n} names {variant}: {}",
            path.display(),
            line.trim()
          ));
        }
      }
    }
  }

  assert!(
    scanned > 10,
    "the walk found {scanned} production sources, which is too few to have \
     audited anything - the member or target derivation is broken rather than \
     the workspace being clean"
  );
  // THEN no non-test call site names a scheme
  assert!(
    offenders.is_empty(),
    "a production source selects a scheme. The ground axis decides which way \
     round a reader's terminal is, and a call site that names a scheme has \
     taken that decision where no environment variable can reach it:\n{}",
    offenders.join("\n")
  );
}

/// Scenario: and the permitted list cannot go stale.
///
/// Both halves, because each fails differently. A producer that stopped
/// naming a scheme means the resolution moved and the entry is now a
/// hole in the guard; a producer that is not on disk means the list is
/// describing a tree that no longer exists.
#[test]
fn each_permitted_file_is_a_producer_and_still_produces() {
  let root = workspace_root();
  for (relative, reason) in PRODUCERS {
    let path = root.join(relative);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| {
      panic!("{relative} is on the permitted list and not on disk: {e}")
    });
    assert!(
      production_code(&text)
        .iter()
        .any(|(_, line)| names_a_variant(line).is_some()),
      "{relative} is permitted to name a scheme because it is {reason}, and \
       it no longer names one - so either the resolution moved and this entry \
       is now a hole in the guard, or the entry is obsolete"
    );
  }
}

/// Scenario: a test target declared inside `src` is still a test target.
///
/// The derivation task 6.2 asks for, driven over a manifest where the
/// path answer and the target answer DISAGREE. A guard keyed on
/// `/tests/` would call `src/pretend_test.rs` production and
/// `tests/real.rs` test, which is backwards in both directions here.
#[test]
fn a_test_target_declared_inside_src_is_still_a_test_target() {
  let manifest = [
    "[package]",
    "name = \"synthetic\"",
    "",
    "[lib]",
    "path = \"source/root.rs\"",
    "",
    "[[test]]",
    "name = \"pretend\"",
    "path = \"src/pretend_test.rs\"",
    "",
    "[[bench]]",
    "path = \"src/bench.rs\"",
  ]
  .join("\n");

  let targets = targets_of(&manifest);
  assert!(
    targets.production.contains(&"source/root.rs".to_owned()),
    "a lib declared away from src was not read as production: {targets:?}"
  );
  assert!(
    targets.excluded.contains(&"src/pretend_test.rs".to_owned()),
    "a test target inside src was not read as a test: {targets:?}"
  );
  assert!(
    targets.excluded.contains(&"src/bench.rs".to_owned()),
    "a bench target inside src was not read as excluded: {targets:?}"
  );
  // And the defaults are still there, because a manifest that names one
  // target does not stop cargo discovering the others.
  assert!(targets.production.contains(&"src/lib.rs".to_owned()));
}

/// Scenario: the scan reads a member however the manifest spells it.
#[test]
fn a_members_list_is_read_in_either_layout() {
  let inline = "[workspace]\nmembers = [ \"crates/*\", \"design-system/*\" ]";
  assert_eq!(members_of(inline), vec![
    "crates/*".to_owned(),
    "design-system/*".to_owned()
  ]);

  let multiline = "[workspace]\nmembers = [\n  \"crates/*\",\n  \
                   \"design-system/*\",\n]\nresolver = \
                   \"3\"\n\n[workspace.package]\nmembers = [ \"not-this\" ]";
  assert_eq!(members_of(multiline), vec![
    "crates/*".to_owned(),
    "design-system/*".to_owned()
  ]);
}

/// Scenario: a longer type ending in the same variant is a different
/// type.
#[test]
fn a_store_scheme_is_not_this_scheme() {
  assert!(names_a_variant("let s = Scheme::Dark;").is_some());
  assert!(names_a_variant("  Scheme::Light => self.light,").is_some());
  assert!(names_a_variant("NixStoreScheme::Dark").is_none());
  assert!(names_a_variant("let x = MyScheme::Light;").is_none());
}

/// Scenario: a variant inside a `#[cfg(test)]` item is test code, and a
/// variant inside a comment is prose.
///
/// Both halves asserted on the same input, because the order matters:
/// comments are blanked first so that a `cfg(test)` mentioned in a doc
/// comment cannot switch the rule off for the code under it.
#[test]
fn test_items_and_comments_are_not_production_code() {
  let source = [
    "//! A doc comment mentioning #[cfg(test)] and Scheme::Dark.",
    "pub fn production() -> u8 {",
    "  1",
    "}",
    "// A line comment naming Scheme::Light.",
    "#[cfg(test)]",
    "mod tests {",
    "  fn t() {",
    "    let _ = Scheme::Dark;",
    "  }",
    "}",
    "pub const AFTER: u8 = 2;",
  ]
  .join("\n");

  let kept = production_code(&source);
  assert!(
    kept.iter().all(|(_, line)| names_a_variant(line).is_none()),
    "a variant survived the comment and cfg(test) filter: {kept:?}"
  );
  assert!(
    kept.iter().any(|(_, line)| line.contains("AFTER")),
    "the filter ate the code after the test module: {kept:?}"
  );
  assert!(
    kept.iter().any(|(_, line)| line.contains("production")),
    "the filter ate the code before the test module: {kept:?}"
  );
}
