//! The consumer rule, as a regression rather than a review opinion.
//!
//! `xi-debug` is a consumer in the sense `xtask arch` means it: it knows
//! what happened and returns view models. The facade is the only UI
//! crate it may name, it may name no presentation crate at all, and it
//! may not write to a stream.
//!
//! The workspace-wide version of this is task 15.5's architecture gate.
//! This is the local half, and it fails in one second rather than in a
//! full workspace run.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

/// Every dependency this crate is allowed to declare, in any table.
///
/// An allowlist rather than a ban list, and the difference is not
/// stylistic. A ban list has to name `yansi`, `inquire`, `indicatif` and
/// the rest in order to look for them, and two workspace gates -
/// `xi-core`'s `bdd_no_progress_bars` and `bdd_prompt_surface` - scan
/// every non-exempt crate's sources for exactly those words. Writing
/// them here to forbid them would make this file the violation it is
/// checking for, and the exemption those gates grant the UI definition
/// is not one a consumer should be given: a consumer that named
/// `Confirm::new` would then be invisible to them.
///
/// An allowlist needs none of those words and is strictly stronger
/// anyway: a dependency nobody has thought of yet fails it too. The
/// cost is that adding one is a deliberate edit here, which is the
/// point: `toml_edit` was added when the `[debug]` table landed, and it
/// is a parser rather than a renderer.
const ALLOWED: &[&str] = &[FACADE, GRAMMAR, "toml_edit"];

/// The one owner of the store-path grammar.
///
/// `nix-facts` holds `StorePath` and the five rules a complete store
/// path has to satisfy. `src/resolve.rs` carried a second copy of all
/// five, plus its own `NIX_BASE32`, `HASH_LEN` and `STORE_DIR`, until
/// bead `xi-xf9e` deleted them in favour of this dependency. Two copies
/// of one grammar drift, and the drift is silent: a reference this
/// crate resolves and the fact store refuses to key, or the reverse.
///
/// WHY LISTING IT DOES NOT WEAKEN WHAT THIS FILE HOLDS. The rule is
/// about the UI inversion - what a consumer may reach into - and
/// `nix-facts` is not a route into anything. It performs no IO and it
/// names zero xi crates, which
/// `docs/adr/0001-three-crates-for-nix-state.md` makes a property of
/// the manifests rather than a convention, so it cannot transitively
/// reach a renderer and this edge cannot become a cycle.
///
/// WHAT IT IS NOT A LICENCE FOR: `nix-command`, which spawns. It is
/// absent from [`ALLOWED`] and that absence is the whole of the
/// enforcement, which is the allowlist's point - it refuses a name
/// nobody thought to ban. `xtask arch`'s `nix-command-outside-facts`
/// class is the workspace-wide half, and it permits exactly one home.
const GRAMMAR: &str = "nix-facts";

/// The renderer crates: the UI definition minus the facade. A consumer
/// that named one of these could reach a renderer's internals from its
/// own tests, which is what the inversion exists to prevent. Named
/// separately from [`ALLOWED`] so the failure says *why* rather than
/// only *that*.
const RENDERERS: &[&str] = &[
  "xi-design-component",
  "xi-design-semantic",
  "xi-live",
  "xi-nixlog",
];

/// The facade: the one UI crate a consumer may name.
const FACADE: &str = "xi-view";

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under any dependency table, including
/// the `[dependencies.<name>]` subtable form, which names the dependency
/// in its header rather than in its body.
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_deps = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      if let Some((_, rest)) = header.split_once("dependencies.") {
        let name = rest.split('.').next().unwrap_or(rest).trim();
        out.push(name.to_owned());
        in_deps = false;
        continue;
      }
      in_deps = header.ends_with("dependencies");
      continue;
    }
    if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((key, _)) = trimmed.split_once('=') {
      out.push(key.trim().to_owned());
    }
  }
  out
}

fn source_files() -> Vec<(PathBuf, String)> {
  let mut out = Vec::new();
  let mut stack = vec![crate_root().join("src")];
  while let Some(path) = stack.pop() {
    for entry in fs::read_dir(&path).expect("src is readable").flatten() {
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        out.push((
          path.clone(),
          fs::read_to_string(&path).expect("a source file is readable"),
        ));
      }
    }
  }
  assert!(!out.is_empty(), "the crate has sources");
  out
}

#[test]
fn the_parser_finds_the_dependency_this_crate_does_declare() {
  // The positive control. Every assertion below is an absence, and an
  // absence is also what a broken parser reports: one that found no
  // dependency keys at all would pass all three of them.
  let declared = declared_dependencies(&manifest());
  assert!(
    declared.iter().any(|name| name == FACADE),
    "the parser found {declared:?}, which does not include the facade"
  );
}

#[test]
fn the_parser_reads_a_dependency_subtable_as_a_dependency() {
  // The second control, on a shape this manifest does not currently
  // use: `[dependencies.xi-design-component]` names the dependency in the
  // header, so a parser that only read `key = value` lines would harvest
  // `workspace` and never see the package.
  let synthetic = "[dependencies.xi-design-component]\nworkspace = true\n";
  assert!(
    declared_dependencies(synthetic)
      .iter()
      .any(|n| n == "xi-design-component"),
    "a subtable dependency is invisible to the parser"
  );
}

#[test]
fn this_consumer_names_nothing_but_the_facade() {
  let declared = declared_dependencies(&manifest());
  for name in &declared {
    assert!(
      ALLOWED.contains(&name.as_str()),
      "`{name}` is in the manifest, and {ALLOWED:?} is the whole of what a \
       consumer here may name. A colour crate, a terminal crate and a prompt \
       crate all fail this without being listed anywhere."
    );
  }
}

#[test]
fn this_consumer_names_the_facade_and_no_other_ui_crate() {
  let declared = declared_dependencies(&manifest());
  for renderer in RENDERERS {
    assert!(
      !declared.iter().any(|name| name == renderer),
      "`{renderer}` is in the manifest: both sides point at the facade, and a \
       consumer points at nothing else in the UI"
    );
  }
}

/// The code half of a line: a stream write named in a comment is not a
/// stream write.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Whether `code` writes to a stream.
///
/// A named predicate rather than a loop body, so the control below can
/// exercise it on a line that must trip it. An absence is also what a
/// broken check reports, and a scanner with a typo in every needle
/// passes a whole crate silently.
fn writes_to_a_stream(code: &str) -> bool {
  [
    "println!",
    "print!",
    "eprintln!",
    "eprint!",
    "io::stdout",
    "io::stderr",
  ]
  .iter()
  .any(|needle| code.contains(needle))
}

/// Whether `line` carries a terminal escape sequence, in either of the
/// two spellings a Rust literal can take.
fn carries_an_escape_sequence(line: &str) -> bool {
  line.contains("\\u{1b}") || line.contains("\\x1b")
}

#[test]
fn the_scanners_trip_on_a_line_that_should_trip_them() {
  // The positive control for the two scans below. Both of them assert
  // an absence over this crate's own sources, which is exactly what a
  // scanner that matched nothing would also report.
  assert!(writes_to_a_stream("    println!(\"{view}\");"));
  assert!(writes_to_a_stream("    let out = io::stdout();"));
  assert!(!writes_to_a_stream("    let out = String::new();"));
  assert!(!code_of("  // println! is named here, in prose").contains("print"));

  assert!(carries_an_escape_sequence("  let bold = \"\\u{1b}[1m\";"));
  assert!(!carries_an_escape_sequence("  let bold = \"bold\";"));
}

#[test]
fn no_source_line_writes_to_a_stream() {
  // A consumer returns a view model to its caller. The composition root
  // is what turns one into bytes.
  for (path, text) in source_files() {
    for (number, line) in text.lines().enumerate() {
      assert!(
        !writes_to_a_stream(code_of(line)),
        "{}:{} writes to a stream",
        path.display(),
        number + 1
      );
    }
  }
}

#[test]
fn no_source_line_carries_an_escape_sequence() {
  for (path, text) in source_files() {
    for (number, line) in text.lines().enumerate() {
      assert!(
        !carries_an_escape_sequence(line),
        "{}:{} carries an escape sequence",
        path.display(),
        number + 1
      );
    }
  }
}
