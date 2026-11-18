//! The layering rule, as a regression rather than a review opinion.
//!
//! This crate is a **consumer**: it knows what a build took, and has no
//! opinion about how that looks. The architecture gate in `xtask` says
//! the same thing from the outside, by reading every manifest in the
//! workspace; this file says it from the inside, so the rule fails the
//! build in the crate that broke it rather than in the gate.
//!
//! The two are not redundant. The gate reads manifests and can be run
//! with `--bless`; this file also reads sources, and has no bless.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

/// The banned set, verbatim from `xi-output-architecture`, plus
/// `nu-ansi-term`, which was measured into it after sitting in a
/// consumer crate while every gate reported green, and `color-eyre`,
/// whose formatting opinions are what printed a path into xi's own
/// crates on seven of seven failing invocations.
const BANNED: &[&str] = &[
  "yansi",
  "owo-colors",
  "colored",
  "console",
  "crossterm",
  "ratatui",
  "indicatif",
  "comfy-table",
  "tabled",
  "textwrap",
  "unicode-width",
  "terminal_size",
  "dialoguer",
  "inquire",
  "nu-ansi-term",
  "color-eyre",
];

/// Everything this crate is allowed to depend on, and why.
///
/// * `xi-view` - the semantic vocabulary. A builder is an `Origin` there, and
///   `xi-nixlog` already produces one from a build start's machine field. A
///   second spelling here would be two vocabularies for one fact, which is what
///   `Elision`, `Origin`, `Outcome`, `Ink`, `Part` and `SyncMode` each cost
///   once already.
///
/// Nothing else. Task 7.2 added the sample shape and the concurrency
/// gate and needed no dependency at all, task 7.3 added the two floors
/// and needed none either, and task 7.4 added the retained samples and
/// the median over them and needed none either: all four are a
/// duration, a number and a decision. The floors in particular are
/// integer arithmetic on nanoseconds, and a median is a sort of five
/// `Duration`s, so not even a numeric crate appears.
///
/// Task 7.5 is where `serde` was expected, because it is the one that
/// reads and writes a file. It did not arrive, and the reason is the
/// requirement rather than thrift. The contract is that a malformed
/// file degrades to silence and never to a wrong number, so what
/// "malformed" means is load-bearing and has to be this crate's answer:
/// the trailing newline that catches a truncation, the whole-file
/// refusal that forbids salvaging the good lines out of a bad one, the
/// byte cap that keeps a huge file from being read at all. A
/// deserialiser would own all three decisions and spell none of them
/// the same way. What is left is a `split_once` and a `parse` over a
/// format with one spelling per value, and
/// `tests/bdd_history_tolerance.rs` is thirteen committed files saying
/// what it does with each kind of damage.
///
/// No temporary-directory crate either: that suite writes under
/// `CARGO_TARGET_TMPDIR`, which cargo sets for integration tests.
const ALLOWED: &[&str] = &["xi-view"];

/// The UI definition. A consumer may name the facade and none of these,
/// in any dependency table.
///
/// `xi-nixlog` is on this list, which is why this crate takes an
/// `Origin` handed down by the composition root rather than parsing a
/// build start itself.
const UI_DEFINITION: &[&str] = &[
  "xi-design-component",
  "xi-design-semantic",
  "xi-live",
  "xi-nixlog",
];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under `[dependencies]`,
/// `[dev-dependencies]` and `[build-dependencies]`.
///
/// TOML offers two shapes for one edge: `yansi.workspace = true` under
/// `[dependencies]`, and a `[dependencies.yansi]` subtable whose body
/// carries the fields. A scan that harvested only `key = value` lines
/// would read `workspace` out of the second shape and never see
/// `yansi`, so a presentation dependency could be added in a spelling
/// this file is blind to.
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
      let key = key.trim().trim_matches('"');
      if !key.is_empty() {
        out.push(key.to_owned());
      }
    }
  }
  out
}

/// The history carries no presentation dependency.
#[test]
fn the_history_carries_no_presentation_dependency() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN it is read
  let declared = declared_dependencies(&manifest);

  // THEN it names no terminal, colour, width, prompt or progress crate
  for banned in BANNED {
    assert!(
      !declared
        .iter()
        .any(|d| d == banned || d.starts_with(&format!("{banned}."))),
      "the history's manifest names `{banned}`:\n{manifest}"
    );
  }
}

/// Every dependency is one that was argued for.
///
/// Stronger than the banned list, and the reason the banned list can
/// never be out of date here: a crate added later has to be added to
/// [`ALLOWED`] with a sentence saying why, in the same commit.
#[test]
fn the_history_declares_only_the_dependencies_it_argued_for() {
  for dependency in declared_dependencies(&manifest()) {
    let base = dependency.split('.').next().unwrap_or(&dependency);
    assert!(
      ALLOWED.contains(&base),
      "`{base}` is not in the argued-for set {ALLOWED:?}; add it with a \
       reason or drop it"
    );
  }
}

/// A consumer names the facade and nothing else in the UI.
///
/// Dev-dependencies included. The architecture gate reads that table
/// too, so a test fixture reaching for `xi-nixlog` is an edge like any
/// other and would make this crate a renderer's neighbour.
#[test]
fn the_history_names_no_crate_of_the_ui_definition() {
  let declared = declared_dependencies(&manifest());
  for ui in UI_DEFINITION {
    assert!(
      !declared.iter().any(|d| d == ui),
      "a consumer names `{ui}`; it may name `xi-view` and nothing else in the \
       UI"
    );
  }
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
        let text =
          fs::read_to_string(&path).expect("a source file is readable");
        out.push((path, text));
      }
    }
  }
  assert!(!out.is_empty(), "the crate has sources");
  out
}

/// Lines that are code rather than prose. The documentation
/// deliberately *names* what it forbids, so a scan that did not skip
/// comments would flag its own rule.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
  text.lines().enumerate().filter_map(|(n, line)| {
    let trimmed = line.trim_start();
    (!trimmed.starts_with("//") && !trimmed.is_empty()).then_some((n + 1, line))
  })
}

/// No source line names a presentation crate.
#[test]
fn no_source_line_names_a_presentation_crate() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for banned in BANNED {
        let snake = banned.replace('-', "_");
        assert!(
          !line.contains(&snake),
          "{}:{n} names `{banned}`: {line}",
          path.display()
        );
      }
    }
  }
}

/// A consumer cannot write to a stream.
///
/// It returns a value to its caller instead. This is the class the
/// architecture gate checks by source scan rather than by manifest,
/// checked here at the crate it would be broken in.
#[test]
fn no_source_line_writes_to_a_stream() {
  const WRITES: &[&str] = &[
    "println!",
    "print!",
    "eprintln!",
    "eprint!",
    "io::stdout",
    "io::stderr",
    "stdout()",
    "stderr()",
  ];

  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for write in WRITES {
        assert!(
          !line.contains(write),
          "{}:{n} writes to a stream with `{write}`: {line}",
          path.display()
        );
      }
    }
  }
}

/// No glyph reaches a string or char literal.
///
/// `xtask inventory` ratchets this count across the workspace, so a
/// non-ASCII literal added here is a regression in a number nobody
/// would connect to this crate. A model has no glyphs by construction:
/// the characters it handles are store paths, system doubles and
/// machine names.
#[test]
fn no_literal_carries_a_glyph() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      assert!(
        line.is_ascii(),
        "{}:{n} carries a non-ASCII character: {line}",
        path.display()
      );
    }
  }
}
