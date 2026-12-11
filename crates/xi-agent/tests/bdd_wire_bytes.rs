//! BDD: the port to `Sink` did not move a single byte of `xi.agent/v1`.
//!
//! `schema::emit` used to hold a locked `std::io::stdout()` and write
//! through `serde_json::to_writer` plus an explicit `b"\n"`. It now hands
//! a finished string to the `Sink` the composition root passes down.
//! External agents parse this stream, so the replacement is only correct
//! if the bytes are the same bytes: same serialisation, same single
//! trailing newline, nothing on the error stream.
//!
//! This test keeps the old implementation alive as `legacy` and compares
//! against it. It is the one place the discarded writer is still
//! described, which is the point: if someone later reaches for
//! `Sink::writer` or adds a pretty-printer, this fails rather than
//! silently reshaping a machine contract.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::io::Write as _;

use xi_agent::schema::{Diagnostic, Envelope, emit};
use xi_core::sink::{Sink, Stream};

/// The body `emit` had before the sink port, reproduced verbatim against
/// an in-memory buffer instead of the process stream.
fn legacy<T: serde::Serialize>(env: &Envelope<T>) -> Vec<u8> {
  let mut buf: Vec<u8> = Vec::new();
  serde_json::to_writer(&mut buf, env).unwrap();
  buf.write_all(b"\n").unwrap();
  buf
}

/// Scenario: an envelope with diagnostics, nesting, floats and nulls
/// serialises to exactly what the removed writer produced.
#[test]
fn emit_is_byte_identical_to_the_writer_it_replaced() {
  let env = Envelope::partial(
    "context",
    serde_json::json!({
      "workspace": {"root": "/tmp/x", "current-system": "x86_64-linux"},
      "nested": [1, 2.5, null, true, "s"],
    }),
    7,
    vec![Diagnostic::new("a.b", "boom").with_hint("try this")],
  );

  let sink = Sink::capture();
  emit(&sink, &env).unwrap();

  assert_eq!(
    sink.captured(Stream::Out).as_bytes(),
    legacy(&env).as_slice()
  );
}

/// Scenario: one envelope is one line, and nothing leaks to the error
/// stream. NDJSON readers split on newlines, so a second one would merge
/// two records and a missing one would stall the reader.
#[test]
fn emit_writes_one_newline_terminated_line_on_the_out_stream() {
  let env: Envelope<u8> = Envelope::ok("devshell", 1, 0);
  let sink = Sink::capture();
  emit(&sink, &env).unwrap();

  let out = sink.captured(Stream::Out);
  assert_eq!(out.matches('\n').count(), 1);
  assert!(out.ends_with('\n'));
  assert!(sink.captured(Stream::Err).is_empty());
}
