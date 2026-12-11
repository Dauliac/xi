//! The token layer's boundary, as a regression rather than a review
//! opinion.
//!
//! `xi-view`'s own `bdd_manifest_discipline.rs` is the model for this
//! file, and the rules differ in exactly one place, which is worth
//! stating because it is the whole reason two crates exist. The facade
//! may name no presentation concept at all: it has no field a colour
//! could go in. This crate is *made of* presentation concepts - it is
//! where `Ink` and `Glyph` are allowed to be words - and what it may not
//! do is acquire an opinion from somewhere else, or write a byte.
//!
//! So: zero dependencies but the facade, no escape sequence, no stream,
//! no global, and not one glyph character anywhere in `src`.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{collections::BTreeSet, fs, path::PathBuf};

/// The banned set, verbatim from `xi-output-architecture`, plus
/// `color-eyre` (whose formatting opinions print a path into xi's own
/// crates on seven of seven failing invocations) and `nu-ansi-term`.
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
  "nu-ansi-term",
];

/// The one edge this crate is allowed.
/// The closed set of edges this tier may declare.
///
/// Two, where `xi-design-semantic` had one, and the second is not a relaxation.
/// `xi-design-semantic` held the primitive layer in a private module of its
/// own, so the edge did not need declaring; the tier split moved that layer
/// into a crate, and `xi-design-primitive` is that same layer named out
/// loud. The guarantee got stronger in the move, because
/// `xi-design-component` does *not* declare this edge, which turns
/// "a renderer may not resolve a palette entry" from a visibility rule
/// into an unresolved crate.
const PERMITTED: &[&str] = &["xi-design-primitive", "xi-view"];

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
/// Reads both spellings TOML offers, because a scan that harvested only
/// `key = value` lines from tables whose name contains "dependencies"
/// would read `workspace` out of a `[dependencies.yansi]` subtable and
/// never see `yansi` - a banned dependency added in a spelling the check
/// is blind to.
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

/// Scenario: the crate that defines tokens borrows nobody's opinions.
#[test]
fn the_token_layer_names_no_presentation_crate() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read
  let declared = declared_dependencies(&manifest);

  // THEN it names no terminal, colour, width, prompt or progress crate
  for banned in BANNED {
    assert!(
      !declared.iter().any(|d| d == banned),
      "the token layer's manifest names `{banned}`: {declared:?}"
    );
  }
}

/// Scenario: and the permitted set is closed, so the banned set cannot
/// go stale.
///
/// A banned list only ever catches what somebody thought of. A closed
/// allow-list catches everything else, including the crate nobody has
/// published yet.
///
/// The two permitted edges are not interchangeable and the assertions
/// below keep them apart. `xi-design-primitive` points *down* the ladder,
/// at the tier this one resolves. `xi-view` points *sideways*, at the
/// facade, and is permitted only because the facade carries what happened
/// and has no field an ink could go in.
#[test]
fn the_two_edges_point_down_the_ladder_and_sideways_at_the_facade() {
  let declared = declared_dependencies(&manifest());
  for name in &declared {
    assert!(
      PERMITTED.contains(&name.as_str()),
      "`{name}` is neither the tier below nor the facade; this tier resolves \
       the primitive layer into meaning and depends on nothing else"
    );
  }
  assert!(
    declared.iter().any(|d| d == "xi-design-primitive"),
    "the edge at the tier below is what this crate resolves against: \
     {declared:?}"
  );
  assert!(
    declared.iter().any(|d| d == "xi-view"),
    "the edge at the facade is the one this crate is supposed to have: \
     {declared:?}"
  );
}

/// Scenario: and the tier below is named, not re-exported.
///
/// This is the half of the hermetic rule a crate graph cannot enforce.
/// `xi-design-component` is kept off the primitive layer by its manifest,
/// which makes naming an entry `E0433`. A `pub use` here would hand the
/// same entry over through a path cargo permits, and the rule would be
/// back to being a paragraph.
///
/// Checked here on the crate root's source, which catches the careless
/// case. The determined case - an alias, an associated type, a trait
/// method's return - is what the `layer-reexport-leak` gate class reads
/// out of rustdoc JSON in task 2.1. Two mechanisms, and this one's limit
/// is written down rather than assumed.
#[test]
fn the_crate_root_does_not_re_export_a_primitive_type() {
  let root = fs::read_to_string(crate_root().join("src/lib.rs"))
    .expect("this crate has a root module");

  for (n, line) in code_lines(&root) {
    if !line.contains("pub use xi_design_primitive") {
      continue;
    }
    // `UNICODE_VERSION` is a `&'static str`. A renderer has to be able
    // to state which Unicode version its widths came from; it must not
    // be able to reach the table they came out of. A value crossing the
    // boundary is not a handle on the tier below, and a type is.
    assert!(
      line.contains("UNICODE_VERSION"),
      "src/lib.rs:{n} re-exports the tier below, which is the one move the \
       crate graph cannot see: {line}"
    );
  }
}

/// Scenario: and it does not name a sibling renderer.
///
/// `xi-design-component` and `xi-live` are built on top of this crate. An edge
/// back up would invert the inversion and then cycle.
#[test]
fn the_token_layer_does_not_name_a_renderer_or_a_consumer() {
  let manifest = manifest();
  for crate_name in ["xi-design-component", "xi-live", "xi-nixlog", "xi-core"] {
    assert!(
      !manifest.contains(crate_name),
      "the token layer names `{crate_name}`"
    );
  }
}

fn source_files() -> Vec<(PathBuf, String)> {
  let dir = crate_root().join("src");
  let mut out = Vec::new();
  let mut stack = vec![dir];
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

/// Lines that are code rather than prose. The crate documentation names
/// the banned crates in order to forbid them, so a scan that did not skip
/// comments would flag its own rule.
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

/// Scenario: a colour smuggled through as bytes is still a colour.
///
/// This crate decides *which* colour. Emitting one is `xi-design-component`'s,
/// and the difference is the boundary: an escape byte here would be a renderer
/// that had moved downward, where no test for it exists.
#[test]
fn no_source_line_carries_an_escape_sequence() {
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

/// Scenario: not one glyph character lives in this crate's sources.
///
/// This is the structural half of "nothing is duplicated, so nothing can
/// drift". `xi_core::glyph::TABLE` owns `meaning -> characters`; this
/// crate owns `meaning -> intention` and joins the two on a row name. A
/// glyph character appearing in `src` would mean a second vocabulary had
/// started, and the first symptom would be the two disagreeing somewhere
/// no reader was looking.
///
/// The check is a byte scan over code lines, which also closes the
/// escaped-literal route task 14.5's checker had to close by hand: a
/// character written `\u{2500}` is still ASCII in the file, so it passes
/// here, and the only place this crate writes one is inside a width test
/// that is asserting about a code point rather than printing it.
#[test]
fn no_source_line_carries_a_glyph() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      if let Some(found) = line.chars().find(|c| !c.is_ascii()) {
        panic!(
          "{}:{n} carries the non-ASCII character U+{:04X}; the glyph \
           vocabulary lives in `xi_core::glyph::TABLE` and this crate joins \
           it by row name: {line}",
          path.display(),
          u32::from(found)
        );
      }
    }
  }
}

#[test]
fn the_library_holds_no_global_renderer_or_style() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      // `&'static str` is a lifetime, not a global.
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

/// Scenario: the cascade reads its inputs from a value, never from the
/// process.
///
/// `Capabilities::detect` takes an `Environment`. If it read `std::env`
/// or `isatty` itself, every test of it would need a serialised global
/// and the composition root would have been smuggled downward.
#[test]
fn no_source_line_reads_the_process_or_writes_a_stream() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for forbidden in [
        "println!",
        "eprintln!",
        "print!",
        "eprint!",
        "std::io::stdout",
        "std::io::stderr",
        "std::env::var",
        "env::var",
        "isatty",
      ] {
        assert!(
          !line.contains(forbidden),
          "{}:{n} reaches for process state or a stream: {line}",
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
    "name = \"xi-design-semantic\"",
    "",
    "[dependencies]",
    "xi-view.workspace = true",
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
  assert!(declared.iter().any(|d| d == "xi-view"), "{declared:?}");
  assert!(declared.iter().any(|d| d == "yansi"), "{declared:?}");
  assert!(declared.iter().any(|d| d == "indicatif"), "{declared:?}");
  assert!(
    !declared.iter().any(|d| d == "workspace"),
    "a subtable's fields are not package names: {declared:?}"
  );
}

/// Scenario: the two crate roots do not spell one name twice.
///
/// The split this whole change exists to end is two vocabularies for one
/// thing. It can come back as a *naming* split just as easily: `Block`
/// meant "a drawable region" at `xi_view`'s root and "the blank lines
/// between regions" at this crate's, and `Elision` meant the model on
/// one side and the resolution on the other. `xi-design-component` depends on
/// both, so it would have met the ambiguity on every plain import and been
/// pushed into aliases - which is how a reader ends up unable to tell which
/// crate `Block::SECTION` came from.
///
/// The structural half is below: both roots are glob-imported and the
/// names that used to collide are written unqualified. A name exported
/// by both crates makes its use here E0659, so this stops compiling the
/// day the collision returns.
mod the_two_vocabularies_import_together {
  use xi_design_semantic::*;
  use xi_view::*;

  #[test]
  fn neither_root_shadows_the_other() {
    // GIVEN both crate roots, globbed, with no alias anywhere

    // THEN the space token resolves, and it is this crate's
    assert_eq!(VerticalSpace::SECTION.get(), 1);

    // AND `Block` resolves, unambiguously, to the facade's layout
    // primitive
    let _: Option<Block> = None;

    // AND `Elision` resolves, unambiguously, to the facade's model,
    // while the molecule that resolves it is a different word
    let model =
      Elision::of(19, ElisionReason::Capped { limit: 5 }).expect("19 omitted");
    let resolved = ElidedCount::of(&model, Unit::Derivations);
    assert_eq!(resolved.omitted(), 19);

    // AND the semantics this crate builds atoms from are the facade's
    // only: it re-exports none of them, so there is nothing to shadow.
    let _: Origin = Origin::Local;
    let _: PathKind = PathKind::Store;
  }
}

/// Scenario: and the same fact, read off both manifests' roots.
///
/// The glob above catches a collision on the names it mentions. This
/// catches one on any name at all, by parsing the two `pub use` blocks -
/// opportunistically, in the same shape and for the same reason as
/// `bdd_glyph_intentions.rs`'s snapshot check: `nix/crane.nix` may build
/// this member without the facade's sources beside it, and a skip is not
/// a pass. The structural half above is what holds there.
#[test]
fn no_name_is_exported_at_both_crate_roots_when_both_are_visible() {
  // GIVEN the facade's root, if this build can see it at all
  let facade = crate_root().join("../xi-view/src/lib.rs");
  let Ok(theirs) = fs::read_to_string(&facade) else {
    return;
  };
  let ours = fs::read_to_string(crate_root().join("src/lib.rs"))
    .expect("this crate has a root");

  // WHEN the two sets of re-exported type names are read
  let mine = reexported_types(&ours);
  let yours = reexported_types(&theirs);
  assert!(
    !mine.is_empty() && !yours.is_empty(),
    "both roots re-export"
  );

  // THEN they are disjoint
  let shared: Vec<&String> = mine.intersection(&yours).collect();
  assert!(
    shared.is_empty(),
    "{shared:?} is exported at both crate roots; a consumer that depends on \
     both is forced into an alias, and a reader cannot tell which crate a \
     name came from"
  );
}

/// The type names a `lib.rs` re-exports at its root.
///
/// Upper-case initial only: a module path component in a `pub use` is
/// lower case, and a module that happened to share a name is not the
/// ambiguity this is about.
fn reexported_types(text: &str) -> BTreeSet<String> {
  let mut names = BTreeSet::new();
  let mut rest = text;
  while let Some(at) = rest.find("\npub use ") {
    let tail = &rest[at + 1..];
    let Some(end) = tail.find(';') else {
      break;
    };
    for word in tail[..end]
      .split(|c: char| !c.is_alphanumeric() && c != '_')
      .filter(|word| !word.is_empty())
    {
      if word.starts_with(|c: char| c.is_ascii_uppercase()) {
        names.insert(word.to_owned());
      }
    }
    rest = &tail[end..];
  }
  names
}
