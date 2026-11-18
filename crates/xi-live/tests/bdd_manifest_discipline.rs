//! The dependency choice, recorded as a regression rather than as a
//! paragraph in a review.
//!
//! `xi-live` is part of the **UI definition**, so `xi-output-architecture`
//! permits a terminal, colour, width, prompt or progress crate here -
//! this is one of the three crates the banned set is allowed to live in
//! at all, and of the three it is the one with the strongest case for
//! taking the permission up. It does not, and this file is why.
//!
//! # What was chosen, and against what
//!
//! Two dependencies, and they are `xi-design-component`'s two. `xi-view`,
//! because the pinned block is a rendered view and `Pinned::rendered` reaches
//! it through the `Renderer` trait that crate declares; the architecture
//! gate's `renderer-skips-facade` class fails a renderer that does not
//! name it. `xi-design-semantic`, because the capability cascade decides
//! whether a region may exist at all and `Motion::FRAME_INTERVAL` is the
//! repaint floor - a live region that read `isatty` for itself would be the
//! composition root smuggled one layer down.
//!
//! The candidates, named so the next reader does not re-derive the
//! answer:
//!
//! | candidate | what it would have done | why not |
//! | --------- | ----------------------- | ------- |
//! | `indicatif` | the whole of this crate | it owns the frame, the template, the glyphs and the colours. The design makes a fabricated progress fill unrepresentable and inks a bar from a component token; a crate whose `ProgressStyle` takes a template string gives both back. |
//! | `crossterm` | the seven sequences in `src/csi.rs` | it brings an event loop, raw mode and an alternate screen with it, and the sequences are seven `&str` constants. The dependency would be carried for twelve lines of `write_str`. |
//! | `terminal_size` | the `ioctl` behind the re-check task 6.2 needs | the size is a fact about the host, like the clock, and this crate reads neither. `Region::commit` is handed a `Composer` that answers for the terminal, exactly as it is handed the elapsed time; reading the host here would be the composition root smuggled a layer down. Task 6.1 wrote this row saying the width belonged in the capability cascade instead, and that half is now known to be wrong - a cascade value is detected once and the whole of the resize requirement is a size that changes between two statements of one frame. `src/terminal.rs` carries the argument. The dependency is still refused, which is what this row is for. |
//!
//! `xi-view` reached zero dependencies, `xi-design-semantic` one and
//! `xi-design-component` two. Every edge added here is an edge the workspace
//! architecture gate must then excuse, and an excuse is how a boundary stops
//! being one.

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
/// the argument above is that `xi-live` still does not need any of them.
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

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under any dependency table.
///
/// The same parser `xi-view`'s and `xi-design-component`'s discipline
/// tests use, and for the same reason: `[dependencies.<name>]` names the
/// package in the
/// **header**, so a scan that only read `key = value` lines would
/// harvest `workspace` and never see the package.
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

#[test]
fn the_live_region_names_the_facade() {
  // The `renderer-skips-facade` class: a renderer that does not depend
  // on the trait it implements is not an implementor. This has to be in
  // [dependencies] rather than [dev-dependencies], which is what the
  // gate checks and what `Pinned::rendered` needs.
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  assert!(
    declared.iter().any(|name| name == "xi-view"),
    "xi-live does not name xi-view, found {declared:?}"
  );
}

#[test]
fn the_live_region_names_no_presentation_crate() {
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  for banned in BANNED {
    assert!(
      !declared.iter().any(|name| name == banned),
      "xi-live's manifest names `{banned}`; see this file's header for the \
       argument against each"
    );
  }
}

#[test]
fn the_live_region_names_nothing_but_the_two() {
  // Stronger than the banned list, and the reason the banned list can
  // never be out of date here: a crate added to the banned set later
  // cannot already have slipped in under a name nobody listed.
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  for name in &declared {
    assert!(
      PERMITTED.contains(&name.as_str()),
      "xi-live names `{name}`, which is not one of {PERMITTED:?}"
    );
  }
}

#[test]
fn the_live_region_names_no_consumer() {
  // The `renderer-names-consumer` class. A renderer reaches its input
  // through the facade; an edge to `xi-core` or `xi-nixlog` would make
  // the inversion circular.
  let manifest = manifest();
  let declared = declared_dependencies(&manifest);
  for name in &declared {
    assert!(
      !name.starts_with("xi-") || PERMITTED.contains(&name.as_str()),
      "xi-live names the workspace crate `{name}`"
    );
  }
}

#[test]
fn the_escape_sequences_are_not_exported() {
  // `src/csi.rs` is the one file here that writes an escape byte, and
  // the module is private so a caller cannot assemble half the
  // protocol - hide the cursor without the show that pairs with it, or
  // erase without the redraw. `xi-design-component` made the opposite
  // mistake once: it made a fabricated progress fill unrepresentable
  // through `Fill::of` and exported the bar cells anyway.
  let lib = fs::read_to_string(crate_root().join("src/lib.rs"))
    .expect("this crate has a lib.rs");
  assert!(
    lib.contains("\nmod csi;"),
    "csi is no longer declared as a private module"
  );
  assert!(
    !lib.contains("pub mod csi"),
    "csi has been made a public module"
  );
  assert!(
    !lib.contains("pub use csi"),
    "something from csi is re-exported"
  );
}

#[test]
fn the_escape_bytes_live_in_one_file() {
  // The other half: a sequence written in a second file is a second
  // behaviour as soon as one of them is edited, and it is also a
  // sequence that escaped the privacy above.
  let src = crate_root().join("src");
  let entries = fs::read_dir(&src).expect("src is readable");
  let mut checked = 0;
  for entry in entries.flatten() {
    let path = entry.path();
    if path.extension().is_none_or(|ext| ext != "rs") {
      continue;
    }
    let name = path
      .file_name()
      .and_then(|name| name.to_str())
      .unwrap_or_default()
      .to_owned();
    let text = fs::read_to_string(&path).expect("a source file is readable");
    checked += 1;
    if name == "csi.rs" {
      assert!(text.contains("\\u{1b}"), "csi.rs writes no escape at all");
      continue;
    }
    // `lib.rs` draws the protocol in a documentation diagram, which is
    // prose rather than a sequence; the check is on the code view.
    let code: String = text
      .lines()
      .filter(|line| !line.trim_start().starts_with("//"))
      .collect();
    assert!(
      !code.contains("\\u{1b}") && !code.contains('\u{1b}'),
      "{name} writes an escape byte outside csi.rs"
    );
  }
  assert!(checked > 1, "the scan found no sources");
}
