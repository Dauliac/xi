//! Unified user-facing CLI output: the crate's five status lines.
//!
//! # What changed in section 14, and why this module decides nothing
//!
//! Three strips landed here at once, and the module is small enough that
//! all three are visible in one screen:
//!
//! * **14.4, one sink.** Every function took `eprintln!`. They now take a
//!   [`Sink`] and write through it, so the write is countable and task 15.3
//!   can replace the payload rather than hunt for the writer. Nothing in
//!   this module constructs a sink: it is always handed one, which is what
//!   makes the crate's output capturable without a terminal.
//! * **14.2, no ink.** The module docs used to annotate each line with the
//!   colour it printed in. There is no colour any more; output is
//!   deliberately monochrome for the duration, because `Plain` is the
//!   renderer specified first and this is the baseline it gets measured
//!   against.
//! * **14.5, one glyph table.** The character on each line comes from
//!   [`xi_core::glyph`] by way of [`Icon`], never from a literal typed
//!   here. The old module docs drew the five glyphs in prose, which made
//!   this file a second place the vocabulary was written down; they now
//!   name the row instead.
//!
//! # The five lines
//!
//! | function | icon | glyph row |
//! | -------- | ---- | --------- |
//! | [`loading`] | [`Icon::Loading`] | `outcome-in-flight` |
//! | [`success`] | [`Icon::Success`] | `outcome-ok` |
//! | [`info`]    | [`Icon::Info`]    | `state-stated` |
//! | [`warn`]    | [`Icon::Warn`]    | `needs-attention` |
//! | [`error`]   | [`Icon::Error`]   | `outcome-failed` |
//!
//! # Why all five go to stderr
//!
//! These are statements *about* the run, not its result. `xi develop
//! activate zsh`, `xi develop list --json` and `xi develop prompt` all put
//! something on stdout that a shell or a script consumes; a status line
//! landing there would corrupt it. The split is the one the `eprintln!`
//! call sites already made, and [`Stream`] is a required argument so it
//! cannot be re-made by accident.
//!
//! # Bare icons, no label
//!
//! Direct CLI output uses bare icons (no `[xi]` label) since the user
//! already knows they are running xi. The `[xi]` label is reserved for
//! daemon notifications that appear asynchronously in the shell prompt,
//! where context is needed to distinguish them from other output; see
//! [`crate::daemon::protocol::Notification::render`].

use xi_core::{
  sink::{Sink, Stream},
  style::{self, Icon},
};

/// Write an info message to stderr.
pub fn info(sink: &Sink, msg: impl Into<String>) {
  line(sink, Icon::Info, msg);
}

/// Write a success message to stderr.
pub fn success(sink: &Sink, msg: impl Into<String>) {
  line(sink, Icon::Success, msg);
}

/// Write a loading/progress message to stderr.
pub fn loading(sink: &Sink, msg: impl Into<String>) {
  line(sink, Icon::Loading, msg);
}

/// Write a warning to stderr.
pub fn warn(sink: &Sink, msg: impl Into<String>) {
  line(sink, Icon::Warn, msg);
}

/// Write an error to stderr.
pub fn error(sink: &Sink, msg: impl Into<String>) {
  line(sink, Icon::Error, msg);
}

/// The one write the five surfaces share.
///
/// Factored out so the stream choice and the `icon + space + message`
/// layout are each decided in exactly one place rather than five.
fn line(sink: &Sink, icon: Icon, msg: impl Into<String>) {
  sink.line(Stream::Err, style::status_line(icon, &msg.into()));
}

#[cfg(test)]
mod tests {
  use xi_core::glyph;

  use super::*;

  /// The five surfaces, paired with the glyph row each one claims.
  const SURFACES: &[(fn(&Sink, String), &str)] = &[
    (loading, "outcome-in-flight"),
    (success, "outcome-ok"),
    (info, "state-stated"),
    (warn, "needs-attention"),
    (error, "outcome-failed"),
  ];

  #[test]
  fn every_surface_writes_to_stderr_and_leaves_stdout_alone() {
    for (write, _) in SURFACES {
      let sink = Sink::capture();
      write(&sink, "a message".to_owned());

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

  #[test]
  #[expect(clippy::panic, reason = "a missing row is a test setup error")]
  fn every_surface_prints_the_glyph_its_row_names() {
    for (write, row) in SURFACES {
      let sink = Sink::capture();
      write(&sink, "a message".to_owned());
      let written = sink.captured(Stream::Err);

      let expected = glyph::row(row)
        .unwrap_or_else(|| panic!("glyph::TABLE has no row named {row}"));
      assert!(
        written.starts_with(expected.text),
        "{row} should open the line; got {written:?}"
      );
    }
  }

  #[test]
  fn no_surface_writes_an_escape() {
    for (write, _) in SURFACES {
      let sink = Sink::capture();
      write(&sink, "a message".to_owned());

      assert!(
        !sink.captured(Stream::Err).contains('\u{1b}'),
        "output went monochrome in task 14.2; an escape here means an ink \
         decision survived"
      );
    }
  }
}
