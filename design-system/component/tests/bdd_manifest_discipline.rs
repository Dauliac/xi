//! The dependency choice, recorded as a regression rather than as a
//! paragraph in a review.
//!
//! `xi-design-component` is part of the **UI definition**, so
//! `xi-output-architecture` permits a terminal, colour, width, prompt or
//! progress crate here - this is one of the three crates the banned set is
//! allowed to live in at all. That makes the discipline a judgement rather than
//! a rule, and a judgement nothing checks is a preference. So the judgement is
//! written down here with its reasons, and the build fails when it
//! changes.
//!
//! # What was chosen, and against what
//!
//! Two dependencies. `xi-view`, because this crate implements the
//! `Renderer` trait that crate declares and the architecture gate's
//! `renderer-skips-facade` class fails a renderer that does not name
//! it. `xi-design-semantic`, because it is the one place meaning becomes ink,
//! glyph, space and measure, and a renderer that resolved its own
//! colours or counted its own display columns would be the measured
//! drift (a duration in seven inks, a store path in three) reappearing
//! one layer down.
//!
//! Nothing else, and the three that were seriously considered are named
//! so the next reader does not have to re-derive the answer:
//!
//! | candidate | what it would have done | why not |
//! | --------- | ----------------------- | ------- |
//! | `unicode-width` | display columns | `xi-design-semantic::width` already decides this, from a generated table. A second answer in the graph is a second answer, whichever is right. |
//! | `textwrap` | `prose::wrap` | it brings `unicode-width` with it, and the wrapping rule here is four lines because the limit subtracts the gutter rather than being configurable. |
//! | `anstyle` | the SGR bytes in `sgr.rs` | twelve lines of `write!`, against a crate whose `Style::new().bold()` builder is itself a presentation decision taken at a call site - which is what this change is removing everywhere else. |
//!
//! `xi-view` reached zero dependencies and `xi-design-semantic` one. Every edge
//! added here is an edge the workspace architecture gate must then
//! excuse, and an excuse is how a boundary stops being one.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting a manifest fact must be allowed to insist on it"
)]

use std::{fs, path::PathBuf};

/// The banned set, verbatim from `xi-output-architecture`, plus
/// `color-eyre`.
///
/// Carried even though this crate is one of the three homes the set is
/// *allowed* in: the permission is for the UI definition as a whole and
/// the argument above is that `xi-design-component` still does not need any of
/// them. A list that only existed where it was forbidden could never record
/// that.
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

/// Exactly what this crate may name, in any table.
const PERMITTED: &[&str] = &["xi-view", "xi-design-semantic"];

/// The tier below the one below. Naming it from here is the whole thing
/// the three-crate split exists to prevent, and its absence from
/// [`PERMITTED`] is not the assertion: `the_renderer_cannot_reach_the_
/// primitive_tier` is, because a name missing from an allow-list is a
/// weaker claim than a name whose presence is a failure.
const THE_TIER_BELOW_THE_TIER_BELOW: &str = "xi-design-primitive";

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under any dependency table.
///
/// The same parser `xi-view`'s discipline test uses, and for the same
/// reason: `[dependencies.<name>]` names the package in the **header**,
/// so a scan that only read `key = value` lines would harvest
/// `workspace` and never see the package - a false negative reachable
/// by respelling one line.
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
      let key = key.trim().trim_matches('"').trim_end_matches(".workspace");
      if !key.is_empty() {
        out.push(key.to_owned());
      }
    }
  }
  out
}

/// Scenario: the renderer names the facade, which is what makes it an
/// implementor.
#[test]
fn the_renderer_names_the_facade() {
  let declared = declared_dependencies(&manifest());
  assert!(
    declared.iter().any(|d| d == "xi-view"),
    "a renderer that does not depend on the trait it implements is not an \
     implementor: {declared:?}"
  );
}

/// Scenario: the renderer names the token layer, and resolves nothing
/// itself.
#[test]
fn the_renderer_names_the_token_layer() {
  let declared = declared_dependencies(&manifest());
  assert!(
    declared.iter().any(|d| d == "xi-design-semantic"),
    "ink, glyph, space and measure are decided in one place: {declared:?}"
  );
}

/// Scenario: and it cannot reach the tier below that one.
///
/// This is the hermetic rule, and it is the reason the design system is
/// three crates rather than three modules. `xi-design-semantic` held the
/// palette in a private module, so "a renderer may not resolve a palette entry"
/// was a visibility rule inside one crate. Now the palette is a crate this
/// manifest does not name, which makes
/// `xi_design_primitive::AMBER_D` an `E0433` - an unresolved crate, not a
/// private item. There is no attribute that allows it and no
/// configuration that downgrades it, because it is a property of the build
/// graph rather than of this crate's source.
///
/// The half this cannot see is a re-export from the tier between: if
/// `xi-design-semantic` wrote `pub use xi_design_primitive::Rgb`, the
/// entry would arrive here through a path cargo permits and this test
/// would still pass. That half is asserted on the other side, by
/// `xi-design-semantic`'s `the_crate_root_does_not_re_export_a_primitive_
/// type`, and read properly out of rustdoc JSON by the
/// `layer-reexport-leak` gate class in task 2.1.
#[test]
fn the_renderer_cannot_reach_the_primitive_tier() {
  let declared = declared_dependencies(&manifest());
  assert!(
    !declared.iter().any(|d| d == THE_TIER_BELOW_THE_TIER_BELOW),
    "`{THE_TIER_BELOW_THE_TIER_BELOW}` is two tiers down; naming it here \
     would turn the hermetic rule back into a paragraph. A renderer names a \
     meaning and is handed an `Ink`: {declared:?}"
  );
}

/// Scenario: the manifest names nothing else at all.
#[test]
fn the_renderer_names_nothing_else() {
  let declared = declared_dependencies(&manifest());
  for name in &declared {
    assert!(
      PERMITTED.contains(&name.as_str()),
      "`{name}` is a third edge the architecture gate would have to excuse; \
       see this file's documentation for the three candidates that were \
       weighed and refused"
    );
  }
  assert_eq!(
    declared.len(),
    PERMITTED.len(),
    "the permitted set is exactly {PERMITTED:?}, found {declared:?}"
  );
}

/// Scenario: the banned set is still absent, even where it is allowed.
#[test]
fn no_banned_crate_is_named_even_though_one_could_be() {
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  for banned in BANNED {
    assert!(
      !declared
        .iter()
        .any(|d| d == banned || d.starts_with(&format!("{banned}."))),
      "`{banned}` is permitted in the UI definition and is still not needed \
       here; adding it is a decision, so it has to change this test"
    );
  }
}

/// Scenario: a renderer never names a consumer.
///
/// The architecture gate's `renderer-names-consumer` class, asserted
/// locally so it fails in this crate's own test run rather than only in
/// the workspace gate. `xi-core` is the one that would be reached for
/// first: it owns the glyph table this crate needs, and taking the edge
/// would invert the inversion and then cycle.
#[test]
fn the_renderer_names_no_consumer() {
  let manifest = manifest();
  for consumer in [
    "xi-core",
    "xi-deploy",
    "xi-develop",
    "xi-flake",
    "xi-home",
    "xi-nixos",
    "xi-remote",
    "xi-repl",
    "xi-vm",
  ] {
    assert!(
      !manifest.contains(consumer),
      "the renderer names the consumer `{consumer}`"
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

/// Lines that are code rather than prose.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
  text.lines().enumerate().filter_map(|(n, line)| {
    let trimmed = line.trim_start();
    (!trimmed.starts_with("//") && !trimmed.is_empty()).then_some((n + 1, line))
  })
}

/// Scenario: every escape byte in the crate is in one file.
///
/// This is the half of the discipline a manifest cannot see. `xi-view`
/// and `xi-design-semantic` assert they carry **no** escape byte; this crate is
/// the one that writes them, so the assertion that is actually
/// available is confinement: one module, named in the crate
/// documentation, which is what makes "the tier fallback lives in one
/// place" checkable rather than claimed.
#[test]
fn every_escape_byte_lives_in_one_module() {
  for (path, text) in source_files() {
    let is_sgr = path.file_name().is_some_and(|name| name == "sgr.rs");
    if is_sgr {
      continue;
    }
    assert!(
      !text.contains('\u{1b}'),
      "{} carries an escape byte; they belong in src/sgr.rs",
      path.display()
    );
    for (n, line) in code_lines(&text) {
      for spelling in ["\\x1b", "\\u{1b}", "\\033", "\\e["] {
        assert!(
          !line.contains(spelling),
          "{}:{n} writes an escape sequence outside src/sgr.rs: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: the renderer holds no global.
///
/// "A global renderer is the composition root smuggled into a library,
/// and it makes the boundary untestable while looking tidy." A renderer
/// is exactly the crate that would be tempted: one lazily-initialised
/// `Surface` would save threading it, and would make every test in the
/// workspace share one terminal.
#[test]
fn the_renderer_holds_no_global_surface_or_style() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      let without_lifetimes = line.replace("'static", "");
      for global in ["lazy_static", "once_cell", "OnceLock", "thread_local"] {
        assert!(
          !without_lifetimes.contains(global),
          "{}:{n} holds a global: {line}",
          path.display()
        );
      }
      if without_lifetimes.contains("static ") {
        assert!(
          without_lifetimes.contains("const ")
            || without_lifetimes.trim_start().starts_with("///"),
          "{}:{n} declares a static item: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: the renderer writes to no stream of its own.
///
/// A renderer is handed a `core::fmt::Write` by the composition root.
/// One that reached for `stdout` would be deciding where output goes,
/// which is the one decision the root exists to take.
#[test]
fn the_renderer_opens_no_stream() {
  for (path, text) in source_files() {
    for (n, line) in code_lines(&text) {
      for writer in [
        "println!",
        "eprintln!",
        "print!",
        "eprint!",
        "std::io::stdout",
        "std::io::stderr",
        "io::stdout",
        "io::stderr",
      ] {
        assert!(
          !line.contains(writer),
          "{}:{n} opens a stream: {line}",
          path.display()
        );
      }
    }
  }
}
