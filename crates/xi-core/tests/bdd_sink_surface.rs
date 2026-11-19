//! Task 14.4, as a regression rather than a note in a changelog.
//!
//! The direct stream writes in this crate go through one sink
//! ([`xi_core::sink::Sink`]) and nothing else. The sink is a byte writer:
//! it takes a string and puts it on one of the two process streams, and
//! it holds no style, no ink, no glyph, no layout and no renderer.
//!
//! # The property these scenarios exist to pin
//!
//! **A test can capture the output without a terminal and without
//! mutating process-wide state.** That is the property that resolves
//! 14.4's "a single sink" against 15.4's "forbid a global renderer or
//! style in any library crate": the sink is a *value* a caller is handed,
//! so there is a seam, and the seam is not a global anyone has to reset.
//!
//! Every scenario below runs with stdout and stderr untouched. None sets
//! an environment variable, none installs a hook, none takes a lock, and
//! two of them running concurrently cannot see each other's bytes.
//!
//! # The second property
//!
//! **The two streams stay distinct.** Every call site this replaced had
//! already chosen `println!` or `eprintln!`; something downstream of `xi`
//! reads stdout as the answer to a question, which is why the
//! diagnostics are on stderr. Collapsing them would be a silent
//! behaviour change for every pipeline in existence, so each scenario
//! asserts on both streams, including the one that must stay empty.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  fs,
  io::Write as _,
  path::{Path, PathBuf},
  thread,
};

use xi_core::{
  cli_help,
  sink::{Sink, Stream},
};

/// The four macros that write straight to a process stream, spelled the
/// way `crates/xtask/src/inventory/rules.rs` counts them.
const STREAM_MACROS: &[&str] = &["println!", "eprintln!", "print!", "eprint!"];

/// The one file allowed to mention them: the sink's own documentation,
/// which has to say what it replaced.
const SINK_MODULE: &str = "sink.rs";

// ---------------------------------------------------------------------------
// Requirement: a consumer's output is capturable without a terminal
// ---------------------------------------------------------------------------

/// Scenario: a capture sink keeps the two streams apart.
#[test]
fn the_two_streams_stay_distinct() {
  // GIVEN a capturing sink, with no terminal anywhere in sight
  let sink = Sink::capture();

  // WHEN one line goes to each stream
  sink.line(Stream::Out, "the answer");
  sink.line(Stream::Err, "how it went");

  // THEN each stream holds exactly its own line
  assert_eq!(sink.captured(Stream::Out), "the answer\n");
  assert_eq!(sink.captured(Stream::Err), "how it went\n");
}

/// Scenario: a real consumer's output is asserted on with no terminal.
///
/// Task 15.6 asks for this shape as the proof that the boundary is more
/// than a diagram: "a unit test renders it with `Plain` and asserts on
/// the bytes with no terminal, no environment variable and no global
/// involved." The renderer does not exist yet, so this is the same
/// assertion one layer down: the bytes a consumer writes are reachable.
#[test]
fn a_consumer_writes_into_a_sink_a_test_owns() {
  // GIVEN a sink a test owns, handed to a real printing surface
  let sink = Sink::capture();

  // WHEN that surface writes
  cli_help::print_styled("Commands:\n  alpha\n", &sink);

  // THEN the test reads the bytes back, with no terminal involved
  assert_eq!(sink.captured(Stream::Out), "Commands:\n  alpha\n");

  // AND nothing leaked onto the other stream
  assert!(
    sink.captured(Stream::Err).is_empty(),
    "help text belongs on stdout; stderr got {:?}",
    sink.captured(Stream::Err)
  );
}

/// Scenario: the output carries no styling.
///
/// 14.2's half of the same diff. The sink cannot add an escape because it
/// holds no style, and the surface cannot either because its styling
/// definition is now [`cli_help::styles`], which is plain.
///
/// The fixture used to be `cli_help::grouped_help`, which task 8.3
/// deleted along with the rest of the splice-headings-into-clap's-bytes
/// renderer. clap's own long help is what that function wrapped, so it
/// is the fixture now: the claim under test is about the sink and the
/// styling definition, and neither moved.
#[test]
fn nothing_the_sink_writes_carries_an_escape() {
  // GIVEN a help surface rendered through the sink
  let sink = Sink::capture();
  let mut cmd = clap_command();
  cli_help::print_styled(&cmd.render_long_help().to_string(), &sink);

  // THEN the captured bytes are monochrome
  let out = sink.captured(Stream::Out);
  assert!(
    !out.contains('\u{1b}'),
    "output went monochrome in 14.2, but an escape survived: {out:?}"
  );
  assert!(
    out.contains("alpha"),
    "the help text reached the sink: {out:?}"
  );
}

/// Scenario: two sinks do not see each other.
///
/// The claim that makes "without mutating process-wide state" worth
/// something. A test-only swap of a global would make these two
/// scenarios order-dependent; two values cannot be.
#[test]
fn two_capture_sinks_are_independent() {
  // GIVEN two sinks
  let first = Sink::capture();
  let second = Sink::capture();

  // WHEN each is written to on a thread of its own, at the same time
  let (a, b) = (first.clone(), second.clone());
  let left = thread::spawn(move || a.line(Stream::Out, "left"));
  let right = thread::spawn(move || b.line(Stream::Out, "right"));
  left.join().expect("the left writer finished");
  right.join().expect("the right writer finished");

  // THEN neither holds the other's bytes
  assert_eq!(first.captured(Stream::Out), "left\n");
  assert_eq!(second.captured(Stream::Out), "right\n");
}

/// Scenario: a streaming callee writes through the same sink.
///
/// `sources log tail` copies a log as it arrives into a
/// [`std::io::Write`], which is the one operator-facing write that cannot
/// be handed a finished string. [`Sink::writer`] is how it stays inside
/// the one sink instead of holding a raw `io::stdout()`.
#[test]
fn a_streaming_callee_stays_inside_the_sink() {
  // GIVEN a sink and a callee that only knows how to write bytes
  let sink = Sink::capture();

  // WHEN it streams onto the stream it was given
  let mut out = sink.writer(Stream::Out);
  out
    .write_all(b"line one\n")
    .expect("a capture never refuses");
  out
    .write_all(b"line two\n")
    .expect("a capture never refuses");
  out.flush().expect("nothing to flush");

  // THEN the bytes are readable back, and only on that stream
  assert_eq!(sink.captured(Stream::Out), "line one\nline two\n");
  assert!(sink.captured(Stream::Err).is_empty());
}

/// Scenario: a stdio sink reports nothing back.
///
/// Stated so the seam cannot be mistaken for a tee. The production sink
/// keeps no copy of what it wrote, because there is nothing to read back
/// from a process stream, and a test asserting on a stdio sink would pass
/// vacuously.
#[test]
fn a_stdio_sink_is_not_a_tee() {
  let sink = Sink::stdio();
  assert!(sink.captured(Stream::Out).is_empty());
  assert!(sink.captured(Stream::Err).is_empty());
}

// ---------------------------------------------------------------------------
// Requirement: the sink is the only writer
// ---------------------------------------------------------------------------

/// Scenario: no source file in this crate still calls a print macro.
///
/// The gate in `xtask` ratchets a count and can be blessed; this pins it
/// at zero for one crate and says why. The two are deliberately
/// redundant.
#[test]
fn this_crate_holds_no_direct_stream_write() {
  let mut offenders = Vec::new();

  for path in rust_sources(&crate_root().join("src")) {
    let name = path
      .file_name()
      .map(|n| n.to_string_lossy().into_owned())
      .unwrap_or_default();
    if name == SINK_MODULE {
      // The sink's own docs name what they replaced. A rule that
      // forbade saying so would force them to be vague.
      continue;
    }
    let text = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    for (number, line) in text.lines().enumerate() {
      let code = code_of(line);
      for macro_name in STREAM_MACROS {
        if mentions(code, macro_name) {
          offenders.push(format!(
            "{}:{} {macro_name}",
            path.display(),
            number + 1
          ));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.4 routes every stream write through xi_core::sink; {} site(s) \
     still write directly:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: the sink is not a renderer in disguise.
///
/// Task 15.4 forbids a global renderer or style in a library crate. The
/// sink is the thing most likely to grow into one, because it is the
/// place every surface already calls. So its own module is read back and
/// asserted free of the vocabulary: no severity, no ink, no glyph, no
/// width.
#[test]
fn the_sink_holds_no_presentation_vocabulary() {
  const BANNED: &[&str] = &[
    "yansi", "anstyle", "anstream", "Color", "Style", "Severity", "Renderer",
    "Glyph", "Icon", "glyph", "indent", "Width",
  ];

  let path = crate_root().join("src").join(SINK_MODULE);
  let text = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

  for line in text.lines() {
    let code = code_of(line);
    for banned in BANNED {
      assert!(
        !code.contains(banned),
        "the sink is a byte writer: {banned:?} has no business in it, and a \
         sink that knew it would be the composition root smuggled into a \
         library (task 15.4). Offending line: {code:?}"
      );
    }
  }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn clap_command() -> clap::Command {
  clap::Command::new("fakeapp")
    .styles(cli_help::styles())
    .subcommand(clap::Command::new("alpha").about("First command"))
}

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The code half of a source line, with any `//` comment removed.
///
/// Textual, like the equivalent in `bdd_no_progress_bars.rs`: a `//`
/// inside a string literal truncates the line early, which can only ever
/// hide a match, and only on a line that both carries a `//`-bearing
/// literal and calls a print macro after it.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Does `code` invoke `macro_name`, rather than merely containing its
/// letters as part of a longer identifier?
fn mentions(code: &str, macro_name: &str) -> bool {
  let bytes = code.as_bytes();
  let mut from = 0;
  while let Some(rel) = code[from..].find(macro_name) {
    let at = from + rel;
    let prev = at.checked_sub(1).map(|k| bytes[k]);
    if !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
      return true;
    }
    from = at + macro_name.len();
  }
  false
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return out;
  }
  let entries = fs::read_dir(dir)
    .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    if path.is_dir() {
      out.extend(rust_sources(&path));
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      out.push(path);
    }
  }
  out.sort();
  out
}
