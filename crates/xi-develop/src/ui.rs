//! Unified user-facing CLI output: the crate's five status lines.
//!
//! # What this module decides, and what it stopped deciding
//!
//! A status line is one sentence with a severity on it, which is exactly
//! [`Note`] on a [`Report`]. So the only decision left here is *which
//! severity*, and the five surfaces exist to make that decision once per
//! meaning rather than once per call site:
//!
//! | function | [`Outcome`] |
//! | -------- | ----------- |
//! | [`info`]    | [`Outcome::Info`] |
//! | [`success`] | [`Outcome::Ok`]   |
//! | [`loading`] | [`Outcome::Info`] |
//! | [`warn`]    | [`Outcome::Warn`] |
//! | [`error`]   | [`Outcome::Fail`] |
//!
//! Nothing else is decided here. The glyph, the ink, the severity word and
//! the wrapping all belong to the renderer the composition root hands down,
//! which is why every surface takes a `&dyn Renderer` and this crate names
//! none. The module used to pick a `style::Icon` per line and interpolate
//! it with `xi_core::style::status_line`, which a later phase deletes
//! outright. Two of that module's three old section-14 claims - that
//! output is "deliberately monochrome", and that `Plain` is the renderer
//! this crate renders through - are the ones bead xi-dqc4 exists to
//! retract: plain output on a terminal already measured as able to do more
//! is the defect, not the baseline.
//!
//! # Why [`loading`] has no outcome of its own
//!
//! [`Outcome`] has four values and none of them means "in flight".
//! `style::Icon::Loading` had one, and that was the mistake: the design
//! system's answer to in-flight is [`xi_view::RowState::Running`] inside a
//! board or a frame - a region that gets redrawn when the work finishes -
//! not a mark on an append-only stderr line that can never be revised.
//! These five surfaces are append-only, so [`loading`] folds onto
//! [`Outcome::Info`]: the line states that work started, which is true when
//! it is written and stays true afterwards.
//!
//! # Why all five go to stderr
//!
//! These are statements *about* the run, not its result. `xi develop
//! activate zsh`, `xi develop list --json` and `xi develop prompt` all put
//! something on stdout that a shell or a script consumes; a status line
//! landing there would corrupt it. The split is the one the `eprintln!`
//! call sites already made, and [`Stream`] is a required argument so it
//! cannot be re-made by accident.

use xi_core::sink::{Sink, Stream};
use xi_view::{Note, Outcome, Renderer, Report, View, ViewName};

/// Write an info message to stderr.
pub fn info(sink: &Sink, renderer: &dyn Renderer, msg: impl Into<String>) {
  emit(sink, renderer, Outcome::Info, msg);
}

/// Write a success message to stderr.
pub fn success(sink: &Sink, renderer: &dyn Renderer, msg: impl Into<String>) {
  emit(sink, renderer, Outcome::Ok, msg);
}

/// Write a loading/progress message to stderr.
///
/// [`Outcome::Info`], because an append-only line cannot be revised when
/// the work it announces finishes; see the module docs.
pub fn loading(sink: &Sink, renderer: &dyn Renderer, msg: impl Into<String>) {
  emit(sink, renderer, Outcome::Info, msg);
}

/// Write a warning to stderr.
pub fn warn(sink: &Sink, renderer: &dyn Renderer, msg: impl Into<String>) {
  emit(sink, renderer, Outcome::Warn, msg);
}

/// Write an error to stderr.
pub fn error(sink: &Sink, renderer: &dyn Renderer, msg: impl Into<String>) {
  emit(sink, renderer, Outcome::Fail, msg);
}

/// The view model the five surfaces share: one note, nothing else.
///
/// [`ViewName::StatusReport`] because a status line is a statement about
/// one subject's state, and `PackageDiff::view` in this crate already
/// named that view for the same reason. Two surfaces of one command should
/// not answer to two names.
fn note(outcome: Outcome, msg: impl Into<String>) -> View {
  View::report(
    ViewName::StatusReport,
    Report::new().noting(Note::new(outcome, msg)),
  )
}

/// The one write the five surfaces share.
///
/// Factored out so the stream choice is decided in exactly one place
/// rather than five. It names a stream and nothing else: the bytes are
/// `renderer`'s.
fn emit(
  sink: &Sink,
  renderer: &dyn Renderer,
  outcome: Outcome,
  msg: impl Into<String>,
) {
  for line in renderer.render_to_string(&note(outcome, msg)).lines() {
    sink.line(Stream::Err, line);
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test must be allowed to insist on the shape it set up"
  )]

  use xi_view::{Body, Plain};

  use super::*;

  /// The five surfaces, paired with the severity each one claims.
  type Surface = fn(&Sink, &dyn Renderer, String);
  const SURFACES: &[(Surface, Outcome)] = &[
    (loading, Outcome::Info),
    (success, Outcome::Ok),
    (info, Outcome::Info),
    (warn, Outcome::Warn),
    (error, Outcome::Fail),
  ];

  #[test]
  fn every_surface_writes_to_stderr_and_leaves_stdout_alone() {
    for (write, _) in SURFACES {
      let sink = Sink::capture();
      write(&sink, &Plain::bare(), "a message".to_owned());

      assert!(
        sink.captured(Stream::Err).contains("a message"),
        "a status line is a statement about the run, so it belongs on stderr"
      );
      assert!(
        sink.captured(Stream::Out).is_empty(),
        "stdout carries the answer a shell or script consumes; a status line \
         landing there corrupts it"
      );
    }
  }

  /// Scenario: the severity is the only thing a surface chooses.
  ///
  /// This replaces a test that asserted each surface opened its line with
  /// the glyph of a named `glyph::TABLE` row. The glyph is the renderer's
  /// now - `Plain` draws none at all - so that assertion had stopped being
  /// about this module. What is left to hold honest is the mapping, read
  /// off the model rather than off the bytes.
  #[test]
  fn every_surface_claims_the_outcome_its_row_names() {
    for (_, outcome) in SURFACES {
      let view = note(*outcome, "a message");
      let report = match &view.body {
        Body::Report(report) => report,
        other => panic!("a status line is a report, not {other:?}"),
      };

      assert_eq!(report.notes.len(), 1, "one line, one note");
      assert_eq!(report.notes[0].outcome, *outcome);
      assert!(
        report.blocks.is_empty(),
        "a status line is a note, not a block: a block would make one \
         sentence open a section"
      );
    }
  }

  /// Scenario: this module places no character of its own.
  ///
  /// A glyph constant, an [`Icon`](xi_core::style::Icon) or a column width
  /// here would mean the formatting came back to the call site, and the
  /// output cannot tell the difference: bytes rendered through the
  /// component and bytes typed by hand look identical.
  #[test]
  fn the_model_half_formats_nothing() {
    let source = include_str!("ui.rs");
    let body = source
      .split("#[cfg(test)]")
      .next()
      .expect("the file has a non-test half");

    // Code only. The documentation above has to name the icon this port
    // deleted in order to say what was wrong with it, and that is the one
    // place the banned tokens legitimately appear.
    let code: String = body
      .lines()
      .map(|line| line.split("//").next().unwrap_or_default())
      .collect::<Vec<_>>()
      .join("\n");

    for banned in ["glyph::", "{:<", "{:>", "style::"] {
      assert!(
        !code.contains(banned),
        "{banned} is back in the model half, so the formatting came back to \
         the call site"
      );
    }
  }
}
