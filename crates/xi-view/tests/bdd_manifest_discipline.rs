//! The facade rule, as a regression rather than a review opinion.
//!
//! "A layering rule that lives in a style guide is a preference." These
//! tests read this crate's own manifest and sources and fail the build if
//! a presentation dependency, or a presentation *concept*, gets in.
//!
//! The workspace-wide version of this is task 15.5's architecture gate.
//! This is the local half, and it is cheap enough that there is no excuse
//! for not having it.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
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
  "color-eyre",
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
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_deps = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      // `[dependencies.<name>]` names the dependency in the HEADER; its
      // body holds fields (`workspace`, `version`), not package names. A
      // parser that only looked at `key = value` lines under a table
      // whose name contains "dependencies" would harvest `workspace`
      // from that subtable and never see `<name>` - a false negative
      // reachable by respelling one line.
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

#[test]
fn the_facade_carries_no_presentation_dependency_of_its_own() {
  // GIVEN xi-view's manifest
  let manifest = manifest();

  // WHEN it is read
  let declared = declared_dependencies(&manifest);

  // THEN it names no terminal, colour, width, prompt or progress crate,
  // because a facade that depends on a renderer is not a facade, it is a
  // re-export.
  for banned in BANNED {
    assert!(
      !declared
        .iter()
        .any(|d| d == banned || d.starts_with(&format!("{banned}."))),
      "the facade's manifest names `{banned}`:\n{manifest}"
    );
  }
}

#[test]
fn the_facade_declares_no_dependency_at_all() {
  // Stronger than the banned list, and the reason the banned list can
  // never be out of date here: the facade depends on nothing, so a crate
  // added to the banned set later cannot already have slipped in.
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  assert!(
    declared.is_empty(),
    "xi-view is meant to have zero dependencies, found {declared:?}"
  );
}

#[test]
fn the_facade_does_not_name_a_renderer_crate() {
  // `xi-design-component`, `xi-design-semantic` and `xi-live` implement the
  // trait this crate defines. An edge in the other direction would invert the
  // inversion.
  //
  // `xi-nixlog` is on the list for a second reason and is kept on it. Since
  // bead xi-w0ie it is a model rather than a renderer, so a consumer may
  // name it - but the facade still may not, because the facade depends on
  // nothing at all. It is the crate that supplies `xi-nixlog` its
  // vocabulary, and an edge back would be a cycle before it was anything
  // else.
  let manifest = manifest();
  for below in [
    "xi-design-component",
    "xi-design-semantic",
    "xi-live",
    "xi-nixlog",
  ] {
    assert!(
      !manifest.contains(below),
      "the facade names `{below}`, which sits below it"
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

/// Lines that are code rather than prose. The crate documentation
/// deliberately *names* the banned crates in order to forbid them, so a
/// scan that did not skip comments would flag its own rule.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
  text.lines().enumerate().filter_map(|(n, line)| {
    let trimmed = line.trim_start();
    (!trimmed.starts_with("//") && !trimmed.is_empty()).then_some((n + 1, line))
  })
}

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

#[test]
fn no_source_line_carries_an_escape_sequence() {
  // A colour a model could smuggle through as bytes would defeat the
  // whole arrangement. This is the source-scan class the architecture
  // gate says it checks by scan rather than by manifest; stating the
  // limit of the check is part of the requirement.
  for (path, text) in source_files() {
    assert!(
      !text.contains('\u{1b}'),
      "{} carries an escape byte",
      path.display()
    );
    for (n, line) in code_lines(&text) {
      assert!(
        !line.contains("\\x1b")
          && !line.contains("\\u{1b}")
          && !line.contains("\\033"),
        "{}:{n} writes an escape sequence: {line}",
        path.display()
      );
    }
  }
}

#[test]
fn no_public_type_offers_a_field_a_colour_could_go_in() {
  // "A consumer cannot name a colour, because the type it returns has no
  // field a colour could be put in." The model layer therefore defines no
  // type and no field spelled for appearance.
  let forbidden = [
    "Color",
    "Colour",
    "Style",
    "Styled",
    "Ansi",
    "Rgb",
    "Hue",
    "Ink",
    "Glyph",
    "Bold",
    "Dim",
    "Italic",
    "Underline",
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

#[test]
fn the_library_holds_no_global_renderer_or_style() {
  // A global renderer is the composition root smuggled into a library,
  // and it makes the boundary untestable while looking tidy.
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      // `&'static str` is a lifetime, not a global; strip it before
      // looking for a `static` *item*.
      let without_lifetimes = line.replace("'static", "");
      for global in [
        "static ",
        "lazy_static",
        "once_cell",
        "OnceLock",
        "thread_local",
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

#[test]
fn no_source_line_writes_to_a_stream() {
  // A consumer cannot write to a stream, and neither can the facade: the
  // only way out is a `core::fmt::Write` the caller supplied.
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for writer in [
        "println!",
        "eprintln!",
        "print!",
        "eprint!",
        "std::io::stdout",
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

/// Scenario: the scan sees a dependency however the manifest spells it.
///
/// TOML offers two shapes for one edge: `yansi.workspace = true` under
/// `[dependencies]`, and a `[dependencies.yansi]` subtable whose body
/// carries the fields. A scan that harvested only `key = value` lines
/// from tables whose name contains "dependencies" read `workspace` out
/// of the second shape and never saw `yansi`, so a presentation
/// dependency could be added here in a spelling this file is blind to.
#[test]
fn a_dependency_subtable_is_read_as_a_dependency() {
  // GIVEN the shapes a manifest can declare a dependency in
  let manifest = [
    "[package]",
    "name = \"xi-view\"",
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
