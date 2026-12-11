//! Tier one names nobody, as a regression rather than a review opinion.
//!
//! # Why this file did not exist until now
//!
//! Two places in this workspace already claimed it did, and both were
//! read as evidence by whoever wrote them:
//!
//! * this crate's own `Cargo.toml`, under `[dependencies]`: "Adding ANY
//!   dependency here, including `xi-view`, breaks that argument.
//!   `tests/bdd_manifest_discipline.rs` fails the build on one."
//! * `crates/xtask/src/arch/graph.rs`, arguing why an edge into this crate is
//!   always safe: "That is the whole argument, and it is checked rather than
//!   asserted: `design-system/primitive`'s own manifest test fails the build on
//!   any dependency at all, `xi-view` included."
//!
//! `design-system/primitive/` held `Cargo.toml` and `src/` and nothing
//! else, so the zero-dependency property - the foundation the whole tier
//! argument rests on - was asserted twice and checked never. An
//! adversarial verifier found the first citation while checking an
//! unrelated gate narrowing, then went looking and found the second.
//!
//! The claims are now true. That is the better repair: weakening two
//! docs to say "asserted" would have left the property unguarded, and
//! the property is cheap to guard.
//!
//! # What it guards, and why that is the whole list
//!
//! One rule: no dependency, in any table, in any spelling. There is
//! deliberately nothing about banned crates, escape sequences or glyph
//! characters here, which the sibling files in
//! `design-system/semantic/tests/` and `design-system/component/tests/`
//! all carry. Those crates need such rules because they are allowed
//! SOME edges and so need a list of the wrong ones. This crate is
//! allowed none, which subsumes every list: a crate that names nothing
//! cannot name `yansi`.
//!
//! `xi-view` is included in the ban and that is the point most likely to
//! read as an oversight. `xi-design-semantic` DOES name the facade,
//! because its atoms wrap `xi-view`'s value types. This crate holds no
//! atom and wraps nothing, so an edge at the facade would buy it nothing
//! and cost the argument everything: "an edge pointing at it can never
//! invert the inversion" is only true while the edge count is zero.
//!
//! # The reading, not the parsing
//!
//! The dependency scan is the one `design-system/semantic`'s file uses,
//! copied rather than shared because a test that needed a dependency to
//! read a manifest would be a test that could stop being runnable - and
//! `[dev-dependencies]` here is empty for exactly that reason, which
//! this file then has to assert about itself.
//!
//! It reads both spellings TOML offers. A scan that harvested only
//! `key = value` lines from tables whose name contains "dependencies"
//! would read `workspace` out of a `[dependencies.yansi]` subtable and
//! never see `yansi`.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under any `*dependencies*` table.
///
/// Reads both spellings TOML offers, for the reason this module's docs
/// give: a `[dependencies.yansi]` subtable declares `yansi` in its
/// HEADER, and a scan of `key = value` lines alone would harvest
/// `workspace` from its body and never see the name.
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_deps = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      if let Some((_, rest)) = header.split_once("dependencies.") {
        let name = rest
          .split('.')
          .next()
          .unwrap_or(rest)
          .trim()
          .trim_matches('"');
        if !name.is_empty() {
          out.push(name.to_owned());
        }
        in_deps = false;
      } else {
        in_deps = header.contains("dependencies");
      }
      continue;
    }
    if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((key, _)) = trimmed.split_once('=') {
      let key = key.trim().trim_matches('"').split('.').next().unwrap_or("");
      if !key.is_empty() {
        out.push(key.to_owned());
      }
    }
  }
  out
}

/// Scenario: tier one has no edges at all.
///
/// GIVEN that this crate exists so the glyph table and the palette can
/// have exactly ONE declaration that both a renderer and a consumer
/// resolve against, without either naming the other
/// WHEN its manifest's dependency tables are read, in every spelling
/// TOML allows
/// THEN they are empty - including of `xi-view`
///
/// The property is load-bearing twice over. `crates/xtask/src/arch/
/// graph.rs` permits every role to name this crate, on the ground that a
/// crate with no edges cannot participate in a cycle; and the tier
/// argument in the manifest rests on "a crate that names nothing cannot
/// smuggle anything". One dependency added here invalidates both, and
/// neither would notice.
#[test]
fn tier_one_declares_no_dependency_in_any_table() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read
  let declared = declared_dependencies(&manifest);

  // THEN there are none
  assert!(
    declared.is_empty(),
    "tier one declared {} dependency/dependencies: {}\n\nThis crate exists to \
     have NO edges. `crates/xtask/src/arch/graph.rs` permits every role to \
     name it because a crate with an empty `[dependencies]` cannot \
     participate in a cycle, so an edge pointing at it can never invert the \
     inversion - and that permission is only sound while this count is zero. \
     `xi-view` is not an exception: `xi-design-semantic` names the facade \
     because its atoms wrap `xi-view`'s value types, and this crate holds no \
     atom and wraps nothing.\n\nIf a value here genuinely needs a type from \
     elsewhere, the value belongs in the tier that may name it, not the edge \
     here.",
    declared.len(),
    declared.join(", ")
  );
}

/// Scenario: the guard cannot be switched off by moving the table.
///
/// GIVEN that the scan keys on a table header CONTAINING
/// "dependencies", so `[dependencies]`, `[dev-dependencies]`,
/// `[build-dependencies]` and `[target.'cfg(unix)'.dependencies]` all
/// count
/// WHEN each spelling is fed to the reader as a fixture
/// THEN every one is seen
///
/// Written because the scenario above passes trivially today, and a
/// guard whose only evidence is that it agrees with an empty file has
/// not been shown to read anything at all. These fixtures are the proof
/// that it would fail if the manifest changed - without needing the
/// manifest to be wrong to find out.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  for (table, spelling) in [
    ("[dependencies]\nxi-view = \"1\"\n", "a plain dependency"),
    ("[dev-dependencies]\nxi-view = \"1\"\n", "a dev dependency"),
    ("[build-dependencies]\ncc = \"1\"\n", "a build dependency"),
    (
      "[target.'cfg(unix)'.dependencies]\nlibc = \"1\"\n",
      "a target-specific dependency",
    ),
    (
      "[dependencies.yansi]\nworkspace = true\n",
      "a subtable, whose name is in the HEADER and not in a key",
    ),
  ] {
    let seen = declared_dependencies(table);
    assert!(
      !seen.is_empty(),
      "the reader is blind to {spelling}, so this file's main scenario could \
       pass over a manifest that declares one:\n{table}"
    );
    assert!(
      !seen.contains(&"workspace".to_owned()),
      "the reader harvested `workspace` out of a subtable body instead of the \
       dependency's name from its header, which is the exact blindness it was \
       written to avoid:\n{table}"
    );
  }
}
