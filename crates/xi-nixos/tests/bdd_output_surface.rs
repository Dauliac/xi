//! Section 14 of `openspec/changes/xi-output-design-system/tasks.md`, as
//! it lands in `xi-nixos`.
//!
//! Two claims, and they are deliberately different *kinds* of claim:
//!
//! * [`the_generation_table_is_plain_text_on_stdout`] is a behaviour scenario.
//!   It drives the one operator-facing output surface this crate has through a
//!   [`Sink::capture`] and reads the bytes back, which is the property task
//!   14.4 exists to create: before it, nothing in this crate could be observed
//!   without a terminal.
//! * [`the_crate_neither_styles_nor_writes_to_a_stream_directly`] is a source
//!   scan, and it is what makes the strip a regression rather than a one-off
//!   cleanup. The inventory gate (`cargo run -p xtask -- inventory`) counts the
//!   same classes workspace-wide, but it is a ratchet that someone has to
//!   bless; this fails `cargo test -p xi-nixos` the moment the next `println!`
//!   is added here.
//!
//! The scan reads this crate's own `src/`, resolved from
//! `CARGO_MANIFEST_DIR`, so it needs no vendored fixture and cannot drift
//! from the code it is about.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{fs, path::PathBuf};

use xi_core::sink::{Sink, Stream};
use xi_nixos::generations::{self, GenerationInfo};

/// `crates/xi-nixos/src`.
fn src_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `.rs` file under `src_root`, as `(path, contents)`.
fn sources() -> Vec<(PathBuf, String)> {
  fn walk(dir: &PathBuf, out: &mut Vec<(PathBuf, String)>) {
    let entries = fs::read_dir(dir)
      .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in entries {
      let path = entry.expect("a readable directory entry").path();
      if path.is_dir() {
        walk(&path, out);
      } else if path.extension().is_some_and(|ext| ext == "rs") {
        let text = fs::read_to_string(&path)
          .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        out.push((path, text));
      }
    }
  }

  let mut out = Vec::new();
  walk(&src_root(), &mut out);
  assert!(!out.is_empty(), "no sources found under {:?}", src_root());
  out
}

/// `text` with comment lines removed.
///
/// A module that documents "nothing here calls `println!` any more" has to
/// be allowed to write the word down, so the scan below looks at code only.
/// This is the same exemption the inventory gate's own lexer makes, for the
/// same reason.
fn code_only(text: &str) -> String {
  text
    .lines()
    .filter(|line| !line.trim_start().starts_with("//"))
    .collect::<Vec<_>>()
    .join("\n")
}

/// Two generations, the second of them current.
fn two_generations() -> Vec<GenerationInfo> {
  vec![
    GenerationInfo {
      number:                 41,
      date:                   "2026-01-02T03:04:05Z".to_owned(),
      nixos_version:          "25.05.20260101.aaaaaaa".to_owned(),
      kernel_version:         "6.12.1".to_owned(),
      configuration_revision: None,
      specialisations:        None,
      current:                false,
      closure_size:           "1.2 GiB".to_owned(),
    },
    GenerationInfo {
      number:                 42,
      date:                   "2026-02-03T04:05:06Z".to_owned(),
      nixos_version:          "25.05.20260202.bbbbbbb".to_owned(),
      kernel_version:         "6.12.4".to_owned(),
      configuration_revision: None,
      specialisations:        None,
      current:                true,
      closure_size:           "1.3 GiB".to_owned(),
    },
  ]
}

/// Scenario: the generation table is plain text, on stdout, and observable
/// without a terminal.
///
/// GIVEN two generations, one of them current
/// WHEN they are printed into a capturing sink
/// THEN stdout opens with the current generation's `NixOS <version>` line,
/// AND carries the column header and one row per generation,
/// AND carries no ANSI escape anywhere,
/// AND stderr stays empty.
///
/// Before task 14.4 this surface was four `println!` calls and this
/// scenario could not be written at all. The stderr half is asserted, not
/// assumed: the table is the answer to the question `xi os info` asked, so
/// a line of it landing on stderr would break every pipeline reading it.
#[test]
fn the_generation_table_is_plain_text_on_stdout() {
  // GIVEN
  let sink = Sink::capture();

  // WHEN
  generations::print_info(two_generations(), None, &sink)
    .expect("printing a generation table into a capture cannot fail");

  // THEN
  let out = sink.captured(Stream::Out);
  let lines: Vec<&str> = out.lines().collect();

  assert_eq!(
    lines.first().copied(),
    Some("NixOS 25.05.20260202.bbbbbbb"),
    "the current generation's version is the first line: {out:?}"
  );
  assert!(
    lines.iter().any(|line| line.contains("Generation No")),
    "the column header is printed: {out:?}"
  );
  assert!(
    lines.iter().any(|line| line.starts_with("42 (current)")),
    "the current generation is marked and listed first (descending): {out:?}"
  );
  assert!(
    lines.iter().any(|line| line.starts_with("41 ")),
    "the older generation is listed too: {out:?}"
  );
  assert!(
    out.contains("6.12.4") && out.contains("1.3 GiB"),
    "kernel and closure size reach the reader: {out:?}"
  );

  // AND, the task 14.2 half: monochrome, deliberately, for the duration.
  assert!(
    !out.contains('\u{1b}'),
    "output went monochrome in task 14.2; the generation table still carries \
     an ANSI escape: {out:?}"
  );

  // AND nothing diagnostic was invented on the way.
  assert!(
    sink.captured(Stream::Err).is_empty(),
    "the generation table belongs entirely on stdout; stderr carried: {:?}",
    sink.captured(Stream::Err)
  );
}

/// Scenario: no source file in this crate styles, or writes to a stream on
/// its own.
///
/// GIVEN every `.rs` file under `crates/xi-nixos/src`
/// WHEN each is read with its comment lines dropped
/// THEN none mentions `println!`, `eprintln!`, `print!`, `eprint!`,
/// `io::stdout()`, `io::stderr()` or `yansi`.
///
/// The regression half of section 14. `xi-nixos` had four `println!` calls
/// and no `yansi` dependency; both facts are now pinned here, so a new
/// write has to be a deliberate decision to delete this scenario rather
/// than an edit nobody notices until the next `--bless`.
#[test]
fn the_crate_neither_styles_nor_writes_to_a_stream_directly() {
  const FORBIDDEN: &[(&str, &str)] = &[
    ("println!", "task 14.4: write through xi_core::sink instead"),
    (
      "eprintln!",
      "task 14.4: write through xi_core::sink instead",
    ),
    ("print!", "task 14.4: write through xi_core::sink instead"),
    ("eprint!", "task 14.4: write through xi_core::sink instead"),
    ("io::stdout()", "task 14.4: take a Sink::writer instead"),
    ("io::stderr()", "task 14.4: take a Sink::writer instead"),
    ("yansi", "task 14.2: output is monochrome for the duration"),
  ];

  let mut offences: Vec<String> = Vec::new();
  for (path, text) in sources() {
    let code = code_only(&text);
    for (needle, why) in FORBIDDEN {
      if code.contains(needle) {
        offences.push(format!("{}: {needle} ({why})", path.display()));
      }
    }
  }

  assert!(
    offences.is_empty(),
    "section 14 left xi-nixos with no styling call and no direct stream \
     write; these are back:\n  {}",
    offences.join("\n  ")
  );
}
