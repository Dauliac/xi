//! The layering rule, as a regression rather than a review opinion.
//!
//! This crate is a **model**. It parses a stream and holds what the
//! stream said. It has no opinion about ink, width, glyphs or terminals,
//! and the only way to keep that true past the first busy afternoon is
//! to read its own manifest and sources and fail the build.
//!
//! # The one exception, stated
//!
//! `src/ansi.rs` is the ANSI *interpreter*, so it necessarily names the
//! escape character. That is reading, not writing. The scan below allows
//! the escape literal in that one file and forbids it everywhere else,
//! and separately forbids any SGR sequence - a colour being *emitted* -
//! anywhere at all, including in `ansi.rs`.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

/// The banned set, verbatim from `xi-output-architecture`, plus
/// `color-eyre`, whose formatting opinions are the thing printing a path
/// into xi's own crates on seven of seven failing invocations.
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
/// * `serde` and `serde_json` - the stream is JSON. Both are already pinned in
///   the workspace, so this adds nothing to the graph.
/// * `xi-view` - the semantic vocabulary. `Origin` and `Unit` are defined there
///   with the same justification this crate needs them for; a second copy would
///   mean two vocabularies for one fact and a conversion at every renderer.
const ALLOWED: &[&str] = &["serde", "serde_json", "xi-view"];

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

/// Scenario: the model names no presentation crate.
#[test]
fn the_model_carries_no_presentation_dependency() {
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
      "the model's manifest names `{banned}`:\n{manifest}"
    );
  }
}

/// Scenario: every dependency is one that was argued for.
///
/// Stronger than the banned list, and the reason the banned list can
/// never be out of date here: a crate added later has to be added to
/// [`ALLOWED`] with a sentence saying why, in the same commit.
#[test]
fn the_model_declares_only_the_dependencies_it_argued_for() {
  let declared = declared_dependencies(&manifest());
  for dependency in &declared {
    let base = dependency.split('.').next().unwrap_or(dependency);
    assert!(
      ALLOWED.contains(&base),
      "`{base}` is not in the argued-for set {ALLOWED:?}; add it with a \
       reason or drop it"
    );
  }
}

/// Scenario: the model does not name a renderer crate.
///
/// `xi-design-component`, `xi-design-semantic` and `xi-live` implement the
/// trait `xi-view` defines. An edge from here to any of them would make this
/// crate a renderer in a model's clothing.
#[test]
fn the_model_does_not_name_a_renderer_crate() {
  let manifest = manifest();
  for renderer in ["xi-design-component", "xi-design-semantic", "xi-live"] {
    assert!(
      !manifest.contains(renderer),
      "the model names the renderer `{renderer}`"
    );
  }
}

fn source_files() -> Vec<(PathBuf, String)> {
  let dir = crate_root().join("src");
  let mut out = Vec::new();
  let mut stack = vec![dir];
  while let Some(path) = stack.pop() {
    let entries = fs::read_dir(&path).expect("src is readable");
    for entry in entries.flatten() {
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

/// Lines that are code rather than prose. The documentation deliberately
/// *names* the banned crates in order to forbid them, so a scan that did
/// not skip comments would flag its own rule.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
  text.lines().enumerate().filter_map(|(n, line)| {
    let trimmed = line.trim_start();
    (!trimmed.starts_with("//") && !trimmed.is_empty()).then_some((n + 1, line))
  })
}

/// Scenario: no source line names a presentation crate.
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

/// Scenario: the escape character is read in one file and written in
/// none.
///
/// `ansi.rs` interprets escape sequences, so it names the escape
/// character; that is the whole of its job. Nowhere - including there -
/// may a source line *emit* a styling sequence.
#[test]
fn the_escape_character_is_read_in_one_file_and_written_nowhere() {
  for (path, text) in source_files() {
    let is_the_interpreter =
      path.file_name().is_some_and(|name| name == "ansi.rs");

    for (n, line) in code_lines(&text) {
      if !is_the_interpreter {
        assert!(
          !line.contains('\u{1b}')
            && !line.contains("\\x1b")
            && !line.contains("\\u{1b}")
            && !line.contains("\\033"),
          "{}:{n} names an escape outside the interpreter: {line}",
          path.display()
        );
      }
      // An SGR sequence is a colour being emitted. Forbidden everywhere,
      // the interpreter included: it reads them, it never writes one.
      for sgr in ["[0m", "[1m", "[31", "[32", "[33", "[34", "[35", "[36"] {
        assert!(
          !line.contains(&format!("\\u{{1b}}{sgr}"))
            && !line.contains(&format!("\\x1b{sgr}")),
          "{}:{n} emits a styling sequence: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: no public type offers a field a colour could go in.
#[test]
fn no_public_type_offers_a_field_a_colour_could_go_in() {
  let forbidden = [
    "Color",
    "Colour",
    "Style",
    "Styled",
    "Rgb",
    "Hue",
    "Ink",
    "Glyph",
    "Bold",
    "Dim",
    "Italic",
    "Underline",
    "Theme",
    "Palette",
  ];
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for word in forbidden {
        assert!(
          !line.contains(word),
          "{}:{n} names the presentation concept `{word}`: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: the library holds no global renderer or state.
///
/// A global is the composition root smuggled into a library, and a model
/// that reads one is untestable while looking tidy.
#[test]
fn the_library_holds_no_global_state() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      let without_lifetimes = line.replace("'static", "");
      for global in [
        "lazy_static",
        "once_cell",
        "OnceLock",
        "thread_local",
        "static mut",
      ] {
        assert!(
          !without_lifetimes.contains(global),
          "{}:{n} holds a global: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: no source line writes to a stream.
///
/// A model that printed would be a renderer with extra steps, and would
/// make every consumer's test depend on a stream.
#[test]
fn no_source_line_writes_to_a_stream() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for writer in [
        "println!",
        "eprintln!",
        "print!",
        "eprint!",
        "std::io::stdout",
        "std::io::stderr",
      ] {
        assert!(
          !line.contains(writer),
          "{}:{n} writes to a stream directly: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: the model never measures a terminal.
///
/// Width is a renderer's problem. A model that knew the terminal's width
/// would start truncating, and then a consumer's output would depend on
/// the size of the window it was captured in.
#[test]
fn the_model_never_measures_a_terminal() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for measurement in [
        "terminal_size",
        "is_terminal",
        "IsTerminal",
        "COLUMNS",
        "winsize",
        "ioctl",
      ] {
        assert!(
          !line.contains(measurement),
          "{}:{n} measures a terminal: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: the scan sees a dependency however the manifest spells it.
#[test]
fn a_dependency_subtable_is_read_as_a_dependency() {
  // GIVEN the shapes a manifest can declare a dependency in
  let manifest = [
    "[package]",
    "name = \"xi-nixlog\"",
    "",
    "[dependencies]",
    "serde.workspace = true",
    "",
    "[dependencies.yansi]",
    "workspace = true",
    "",
    "[target.'cfg(unix)'.dev-dependencies.indicatif]",
    "version = \"0.18\"",
  ]
  .join("\n");

  // WHEN it is read
  let declared = declared_dependencies(&manifest);

  // THEN each package name is found, in whichever shape it was written
  assert!(
    declared
      .iter()
      .any(|d| d == "serde" || d.starts_with("serde.")),
    "the dotted-key spelling still works: {declared:?}"
  );
  assert!(
    declared.iter().any(|d| d == "yansi"),
    "a `[dependencies.<name>]` subtable declares <name>: {declared:?}"
  );
  assert!(
    declared.iter().any(|d| d == "indicatif"),
    "a target-specific dev subtable declares it too: {declared:?}"
  );
  assert!(
    !declared.iter().any(|d| d == "workspace"),
    "a subtable's fields are not package names: {declared:?}"
  );
}
