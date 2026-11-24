//! The layering rule, as a regression rather than a review opinion.
//!
//! This crate is a **consumer**: it knows what is installed, and has no
//! opinion about how that looks. The architecture gate in `xtask` says
//! the same thing from the outside, by reading every manifest in the
//! workspace; this file says it from the inside, so the rule fails the
//! build in the crate that broke it rather than in the gate.
//!
//! The two are not redundant. The gate reads manifests and can be run
//! with `--bless`; this file also reads sources, and has no bless.
//!
//! # Why a new crate gets this file on the day it lands
//!
//! Because the day it lands is the only day the file is free. `xi-view`'s
//! own copy makes the argument in one sentence - "a crate added to the
//! banned set later cannot already have slipped in" - and the same is
//! true one level down: an argued-for dependency set written against an
//! empty table is a list of three names, and written six months later it
//! is an archaeology exercise against whatever is in the table by then.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

/// The banned set, verbatim from `xi-output-architecture`, plus
/// `nu-ansi-term`, which was measured into it after sitting in a consumer
/// crate while every gate reported green, and `color-eyre`, whose
/// formatting opinions are what printed a path into xi's own crates on
/// seven of seven failing invocations.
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
/// * `xi-view` - the semantic vocabulary. An element whose manifest records no
///   flake reference has to say so, and `Value::Absent` carrying an `Absence`
///   with its `because` is the facade's answer to exactly that. Inventing a
///   second spelling for "the fact is not there" is what `Elision`, `Origin`,
///   `Outcome`, `Part` and `SyncMode` each cost once already.
///
/// * `serde` and `serde_json` - a profile written by `nix profile add` carries
///   a JSON manifest with a `version` field, and which version it is decides
///   where the element names live: versions 1 and 2 put the elements in an
///   array and record no name, version 3 keys a map by them. Reading that with
///   a scan would be guessing at a schema nix publishes, and guessing wrong is
///   a wrong answer to "is this already on my machine" rather than a formatting
///   difference. They arrive in the commit that uses them, which is task 5.2,
///   because a dependency declared one commit before anything calls it is the
///   unargued kind this test is about.
///
/// Nothing else.
///
/// Three absences are worth naming because a reader would otherwise
/// expect them:
///
/// * **No `nix-facts`.** `design.md` section 2 calls this crate a fact
///   consumer, in the future tense, and the tense is still right. Nothing in
///   the read-only reconciliation asks a question `nix` can answer better than
///   a directory read: what a store path provides is the names in its `bin`,
///   and a closure size is section 4's question.
/// * **No `nix-command`.** `open` runs no subprocess. The specification
///   requires the shadow decision to be evaluable "with no profile, store or
///   terminal", and a crate that reached for `nix profile list --json` for
///   everything else would have had one honest answer and no habit of giving
///   them.
/// * **No temporary-directory crate.** The adapters read committed fixtures
///   under `tests/`, which is a `CARGO_MANIFEST_DIR` join and not a `TempDir`.
const ALLOWED: &[&str] = &["xi-view", "serde", "serde_json"];

/// The UI definition. A consumer may name the facade and none of these,
/// in any dependency table.
///
/// `xi-nixlog` is on this list even though bead xi-w0ie made it a model
/// rather than a renderer, because the architecture gate counts it, and a
/// rule that is true in `xtask` and false here is worse than either.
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
/// would read `workspace` out of the second shape and never see `yansi`,
/// so a presentation dependency could be added in a spelling this file is
/// blind to. `a_dependency_subtable_is_read_as_a_dependency` is the proof
/// it is not.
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

/// Scenario: the reconciliation carries no presentation dependency.
#[test]
fn the_reconciliation_carries_no_presentation_dependency() {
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
      "the reconciliation's manifest names `{banned}`:\n{manifest}"
    );
  }
}

/// Scenario: every dependency is one that was argued for.
///
/// Stronger than the banned list, and the reason the banned list can
/// never be out of date here: a crate added later has to be added to
/// [`ALLOWED`] with a sentence saying why, in the same commit.
#[test]
fn the_reconciliation_declares_only_the_dependencies_it_argued_for() {
  // GIVEN the declared set
  let declared = declared_dependencies(&manifest());
  assert!(!declared.is_empty(), "the crate declares something");

  // WHEN each is checked against the argued-for set
  for dependency in declared {
    let base = dependency.split('.').next().unwrap_or(&dependency);

    // THEN it is named there, with a reason beside it
    assert!(
      ALLOWED.contains(&base),
      "`{base}` is not in the argued-for set {ALLOWED:?}; add it with a \
       reason or drop it"
    );
  }
}

/// Scenario: the argued-for set is argued for.
///
/// The half the sibling copies of this file leave to care. A list whose
/// entries have no prose beside them is a list that grows by one line in
/// a review nobody reads, so the entry and its argument are checked to
/// exist together: every name in [`ALLOWED`] appears in this file's own
/// documentation, which is where the sentence lives.
#[test]
fn every_argued_for_dependency_carries_its_argument() {
  // GIVEN this test file
  let source = fs::read_to_string(
    crate_root()
      .join("tests")
      .join("bdd_manifest_discipline.rs"),
  )
  .expect("a test can read its own source");

  // WHEN each allowed name is looked for in the documentation
  for allowed in ALLOWED {
    let in_docs = source
      .lines()
      .filter(|line| line.trim_start().starts_with("///"))
      .any(|line| line.contains(allowed));

    // THEN the name is documented, not merely listed
    assert!(
      in_docs,
      "`{allowed}` is in ALLOWED with no sentence saying why; the list is the \
       summary of the argument, not the argument"
    );
  }
}

/// Scenario: a consumer names the facade and nothing else in the UI.
///
/// Dev-dependencies included. The architecture gate reads that table
/// too, so a test fixture reaching for `xi-nixlog` is an edge like any
/// other and would make this crate a renderer's neighbour.
#[test]
fn the_reconciliation_names_no_crate_of_the_ui_definition() {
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

/// Lines that are code rather than prose. The documentation deliberately
/// *names* what it forbids, so a scan that did not skip comments would
/// flag its own rule.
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

/// Scenario: a consumer cannot write to a stream.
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

/// Scenario: no glyph reaches a string or char literal.
///
/// `xtask inventory` ratchets this count across the workspace, so a
/// non-ASCII literal added here is a regression in a number nobody would
/// connect to this crate. A model has no glyphs by construction: the
/// characters it handles are store paths, element names and binary names.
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

/// Scenario: the scan sees a dependency however the manifest spells it.
///
/// Carried from `xi-view`'s copy because the hole it closes is real and
/// was found by attacking a fix rather than by reading one: a quoted key
/// and a spaced dot both bypassed a guard that had already been repaired
/// three times.
#[test]
fn a_dependency_subtable_is_read_as_a_dependency() {
  // GIVEN the shapes a manifest can declare a dependency in
  let manifest = [
    "[package]",
    "name = \"xi-profile\"",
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
