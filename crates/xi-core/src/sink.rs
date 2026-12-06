//! The one place a string becomes bytes on a process stream.
//!
//! Task 14.4 of `openspec/changes/xi-output-design-system/tasks.md`:
//! "route the direct stream writes through a single sink. Nothing renders
//! yet; the sink just takes the string and writes it, so the call sites
//! become countable and the next step can replace the payload rather than
//! hunt for the writers."
//!
//! # What this is not
//!
//! A [`Sink`] holds no style, no ink, no glyph, no layout and no renderer.
//! It has no notion of severity and no notion of a format. It takes
//! something that is already a string and puts it on one of the two
//! process streams. Everything about how output *looks* belongs to
//! `xi-view` and the token crates above it; a sink that knew a severity
//! would be a renderer wearing a byte-writer's coat, and the next section
//! would have to take it apart again.
//!
//! # Why the two streams stay apart
//!
//! Every call site this replaced picked one: `println!` or `eprintln!`.
//! Something downstream of `xi` is reading stdout as the answer to a
//! question, which is exactly why the diagnostics go to stderr. Collapsing
//! them into one writer would be a silent behaviour change for every
//! pipeline in existence, so [`Stream`] is a required argument rather than
//! a default with an override.
//!
//! # How this resolves the 15.4 tension
//!
//! Task 15.4 forbids "a global renderer or style in any library crate",
//! because "a global is the composition root smuggled into a library and
//! it makes the boundary untestable". Task 14.4 asks for "a single sink"
//! as the step before 15.3 moves composition to one site. A free function
//! pair would satisfy 14.4 and violate 15.4: there would be nothing to
//! substitute in a test.
//!
//! So the sink is a **value**, not a function and not a global:
//!
//! * [`Sink::stdio`] writes to the process streams. It holds no state, so
//!   constructing one costs nothing and two of them cannot disagree.
//! * [`Sink::capture`] writes into two in-memory buffers that
//!   [`Sink::captured`] reads back.
//! * It is [`Clone`], [`Send`] and [`Sync`], and every writer takes `&self`, so
//!   it threads through a call graph without forcing `&mut` up the chain.
//!
//! **The property achieved:** a test captures output by constructing a
//! [`Sink::capture`] and passing it in. No terminal is involved, no
//! environment variable is read, no process-wide state is mutated, no
//! global is set and no other test running at the same time is affected.
//! The buffer lives in the value the test owns.
//!
//! # Where a sink comes from, since task 15.3
//!
//! **Exactly one** call to [`Sink::stdio`] exists outside this file, in
//! `crates/xi/src/lib.rs`'s `main`, and
//! `crates/xi/tests/bdd_composition_root.rs` fails the build if a second
//! one appears. Everything below that line *receives* a `&Sink`:
//!
//! ```ignore
//! pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
//!   sink.line(Stream::Out, format_args!("the outcome"));
//!   Ok(())
//! }
//! ```
//!
//! Threading it is the only shape. If a function cannot reach the
//! composition root, that is not a reason to construct a sink in it - it
//! means a caller in between is missing the parameter, and adding it
//! there is the fix.
//!
//! ## The pattern this replaced, and why it existed
//!
//! Task 14.4 landed a deliberate intermediate shape: a public entry point
//! kept its signature as a one-line `Sink::stdio()` delegate and gained a
//! `*_to(..., sink: &Sink)` sibling holding the body, so no caller in
//! another crate had to change while 14.4 was in flight and a test could
//! still inject. Thirty-six of those pairs existed. Task 15.3 collapsed
//! each pair back into the single sink-taking function above and threaded
//! the sink from `XiCommand::run`, which receives it from `main`. A
//! surviving `*_to` suffix with no sibling is a leftover, not a
//! convention; drop the suffix.
//!
//! A unit test inside a `src/` file that wants output constructs a
//! [`Sink::capture`]. A test that genuinely needs the process's real
//! streams is an integration test and belongs in `tests/`, which the
//! construction-site scan does not read.
//!
//! Prefer `format_args!` over `format!` at a call site: both work, the
//! former allocates nothing.

use std::{
  fmt,
  io::{self, Write as _},
  sync::{Arc, Mutex, PoisonError},
};

/// Which of the two process streams a write lands on.
///
/// Required rather than defaulted: the call sites this type replaced had
/// already made the choice, and a default would quietly re-make it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stream {
  /// Process stdout. The answer the invocation was asked for, and what a
  /// pipe downstream of `xi` reads.
  Out,
  /// Process stderr. Everything *about* the run rather than its result:
  /// progress, warnings, suggestions, confirmations.
  Err,
}

impl Stream {
  /// Lower-case name, for a failure message that has to say which stream
  /// it means.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Out => "stdout",
      Self::Err => "stderr",
    }
  }
}

/// The two buffers a capturing sink fills.
#[derive(Debug, Default)]
struct Captured {
  out: String,
  err: String,
}

impl Captured {
  const fn slot(&mut self, stream: Stream) -> &mut String {
    match stream {
      Stream::Out => &mut self.out,
      Stream::Err => &mut self.err,
    }
  }

  fn read(&self, stream: Stream) -> &str {
    match stream {
      Stream::Out => &self.out,
      Stream::Err => &self.err,
    }
  }
}

/// Where a sink's bytes go.
#[derive(Debug, Clone)]
enum Target {
  /// The process's own streams.
  Stdio,
  /// Two strings a test reads back. Behind an `Arc` so the sink can be
  /// cloned and handed around by value while the test keeps its handle
  /// on the same buffers.
  Capture(Arc<Mutex<Captured>>),
}

/// A byte writer for the two process streams, and nothing else.
///
/// See the module documentation for what it deliberately does not hold
/// and for the pattern the consuming crates follow.
#[derive(Debug, Clone)]
pub struct Sink {
  target: Target,
}

impl Default for Sink {
  /// [`Sink::stdio`]: the production target, so a `#[derive(Default)]`
  /// elsewhere cannot accidentally swallow output.
  fn default() -> Self {
    Self::stdio()
  }
}

impl Sink {
  /// Write to the process's own stdout and stderr.
  ///
  /// Holds no state, so this is free to call and two of them can never
  /// disagree about anything.
  #[must_use]
  pub const fn stdio() -> Self {
    Self {
      target: Target::Stdio,
    }
  }

  /// Write into two in-memory buffers instead, readable with
  /// [`Sink::captured`].
  ///
  /// Nothing process-wide is touched: this is the test seam, and two
  /// tests holding one each do not interfere.
  #[must_use]
  pub fn capture() -> Self {
    Self {
      target: Target::Capture(Arc::new(Mutex::new(Captured::default()))),
    }
  }

  /// Whether a human could be watching this sink's output.
  ///
  /// A capture sink buffers everything, so a question asked alongside it
  /// would be invisible: the context (the warning, the prompt text routed
  /// here) lands in a buffer while the terminal shows a bare question.
  /// Callers about to prompt must treat a non-attended sink as "no one to
  /// ask", whatever the process's own terminal says.
  #[must_use]
  pub const fn attended(&self) -> bool {
    matches!(self.target, Target::Stdio)
  }

  /// Write `text` followed by a newline.
  ///
  /// The replacement for `println!`/`eprintln!`.
  pub fn line(&self, stream: Stream, text: impl fmt::Display) {
    self.emit(stream, format_args!("{text}\n"));
  }

  /// Write `text` with no trailing newline.
  ///
  /// The replacement for `print!`/`eprint!`, for the call sites that
  /// assemble one line out of several writes.
  pub fn fragment(&self, stream: Stream, text: impl fmt::Display) {
    self.emit(stream, format_args!("{text}"));
  }

  /// Write a bare newline: a deliberate blank separator line.
  ///
  /// The replacement for `println!()`. Spelled out rather than written as
  /// `line(stream, "")` so a separator reads as a separator instead of as
  /// an empty message someone forgot to fill in.
  pub fn blank(&self, stream: Stream) {
    self.emit(stream, format_args!("\n"));
  }

  /// A [`std::io::Write`] onto `stream`, for the callees that stream
  /// bytes rather than hand over a finished string.
  ///
  /// `log::tail` is the case this exists for: it copies a log as it
  /// arrives and has to be able to report a write error, which the `line`
  /// family deliberately swallows. Without this it would be the one
  /// operator-facing write in the crate still holding a raw
  /// `io::stdout()`.
  ///
  /// Unlike [`Sink::line`], errors are **reported**, not dropped: a caller
  /// that is mid-stream needs to know the far end went away.
  #[must_use]
  pub const fn writer(&self, stream: Stream) -> Writer<'_> {
    Writer { sink: self, stream }
  }

  /// Everything written to `stream` so far.
  ///
  /// Empty for a [`Sink::stdio`] sink, which keeps no copy of what it
  /// wrote: there is nothing to read back from a process stream.
  #[must_use]
  pub fn captured(&self, stream: Stream) -> String {
    match &self.target {
      Target::Stdio => String::new(),
      Target::Capture(buffers) => {
        let guard = buffers.lock().unwrap_or_else(PoisonError::into_inner);
        guard.read(stream).to_owned()
      },
    }
  }

  /// The one place bytes leave this process.
  ///
  /// Write failures are dropped on purpose. The common one is a closed
  /// pipe (`xi … | head`), which the operator cannot act on and which
  /// `println!` turns into a panic from inside whatever was printing.
  /// A sink that aborts a run because the reader went away is worse than
  /// one that stops being read.
  fn emit(&self, stream: Stream, args: fmt::Arguments<'_>) {
    match &self.target {
      Target::Stdio => {
        // `io::stdout()` is the same line-buffered handle the `print`
        // macros use, so interleaving and flush timing are unchanged
        // from the call sites this replaced.
        let _ = match stream {
          Stream::Out => io::stdout().write_fmt(args),
          Stream::Err => io::stderr().write_fmt(args),
        };
      },
      Target::Capture(buffers) => {
        let mut guard = buffers.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = fmt::Write::write_fmt(guard.slot(stream), args);
      },
    }
  }
}

/// A [`std::io::Write`] onto one stream of one [`Sink`], from
/// [`Sink::writer`].
#[derive(Debug)]
pub struct Writer<'a> {
  sink:   &'a Sink,
  stream: Stream,
}

impl io::Write for Writer<'_> {
  fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
    match &self.sink.target {
      Target::Stdio => {
        match self.stream {
          Stream::Out => io::stdout().write(buf),
          Stream::Err => io::stderr().write(buf),
        }
      },
      Target::Capture(buffers) => {
        // Decoded per call, so a multi-byte character split across two
        // `write` calls becomes a replacement character. This is the
        // test seam, not the production path, and a capture that held
        // bytes would make every assertion in every test compare
        // `Vec<u8>` for the sake of a case no test produces.
        let decoded = String::from_utf8_lossy(buf);
        {
          let mut guard =
            buffers.lock().unwrap_or_else(PoisonError::into_inner);
          guard.slot(self.stream).push_str(&decoded);
        }
        Ok(buf.len())
      },
    }
  }

  fn flush(&mut self) -> io::Result<()> {
    match &self.sink.target {
      Target::Stdio => {
        match self.stream {
          Stream::Out => io::stdout().flush(),
          Stream::Err => io::stderr().flush(),
        }
      },
      // Nothing is buffered on the way to a `String`.
      Target::Capture(_) => Ok(()),
    }
  }
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn capture_keeps_the_two_streams_apart() {
    let sink = Sink::capture();
    sink.line(Stream::Out, "answer");
    sink.line(Stream::Err, "diagnostic");

    assert_eq!(sink.captured(Stream::Out), "answer\n");
    assert_eq!(sink.captured(Stream::Err), "diagnostic\n");
  }

  #[test]
  fn fragments_join_without_a_newline() {
    let sink = Sink::capture();
    sink.fragment(Stream::Out, "a");
    sink.fragment(Stream::Out, "b");
    sink.blank(Stream::Out);

    assert_eq!(sink.captured(Stream::Out), "ab\n");
  }

  #[test]
  fn a_clone_writes_into_the_same_buffer() {
    let sink = Sink::capture();
    let handed_on = sink.clone();
    handed_on.line(Stream::Out, "from the clone");

    assert_eq!(sink.captured(Stream::Out), "from the clone\n");
  }

  #[test]
  fn a_writer_lands_on_the_stream_it_was_asked_for() {
    use std::io::Write as _;

    let sink = Sink::capture();
    let mut out = sink.writer(Stream::Out);
    out.write_all(b"streamed").expect("a capture never refuses");
    out.flush().expect("nothing to flush");

    assert_eq!(sink.captured(Stream::Out), "streamed");
    assert!(sink.captured(Stream::Err).is_empty());
  }

  #[test]
  fn a_stdio_sink_has_nothing_to_read_back() {
    let sink = Sink::stdio();
    assert!(sink.captured(Stream::Out).is_empty());
    assert!(sink.captured(Stream::Err).is_empty());
  }
}
