//! A report separates its sections from each other, never from nothing.
//!
//! Found while porting `xi cache`'s one-liners onto `Note`: a report with
//! notes and no blocks opened with a blank line, because the space above
//! the notes was written whenever there were notes rather than whenever
//! there was something above them. A one-line answer is the shape that
//! exposes it, and nothing asserted on those bytes.

#![allow(
  clippy::expect_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_view::{
  Block,
  KeyVal,
  Note,
  Outcome,
  Remedy,
  Renderer,
  Report,
  Summary,
  Tally,
  Value,
  View,
  ViewName,
};

fn render(report: Report) -> String {
  Line::on(Surface::plain())
    .render_to_string(&View::report(ViewName::StatusReport, report))
}

/// Scenario: a report that is only a note starts with the note.
///
/// The one-line answer. `xi cache clear` says one thing with one severity,
/// and a leading blank line makes a successful command look like it is
/// about to print more.
#[test]
fn a_report_of_one_note_has_no_leading_blank() {
  let bytes = render(
    Report::new().noting(Note::new(Outcome::Ok, "cache push queue cleared")),
  );

  assert!(
    !bytes.starts_with('\n'),
    "a note-only report opened with a blank line: {bytes:?}"
  );
  assert!(bytes.contains("cache push queue cleared"), "{bytes}");
}

/// Scenario: and a report that is only remedies does the same.
///
/// The other arm, which had the same defect for the same reason. Reached
/// by a report that carries advice and no finding - a confirmation prompt
/// refusing, for instance.
#[test]
fn a_report_of_one_remedy_has_no_leading_blank() {
  let bytes = render(
    Report::new().remedying(Remedy::always("xi update", "refresh the inputs")),
  );

  assert!(
    !bytes.starts_with('\n'),
    "a remedy-only report opened with a blank line: {bytes:?}"
  );
  assert!(bytes.contains("xi update"), "{bytes}");
}

/// Scenario: two sections are still separated.
///
/// The control. The fix is "separate from something", not "never
/// separate", and a test that only checked the leading byte would pass for
/// a renderer that had stopped separating anything.
#[test]
fn two_sections_keep_the_space_between_them() {
  let bytes = render(
    Report::new()
      .with(Block::Summary(Summary::new(vec![Tally::new(
        Outcome::Ok,
        1,
        "passing",
      )])))
      .noting(Note::new(Outcome::Info, "and a word about it")),
  );

  assert!(!bytes.starts_with('\n'), "{bytes:?}");
  assert!(
    bytes.contains("\n\n"),
    "the blank line between the block and the note is gone: {bytes:?}"
  );
}

/// Scenario: two blocks are separated, and the first is not.
///
/// The same claim one level in. This was already true - the loop compared
/// an index to zero - and it is asserted here so the rewrite that replaced
/// that index with a flag cannot have broken it silently.
#[test]
fn the_first_block_is_not_separated_from_nothing() {
  let bytes = render(
    Report::new()
      .with(Block::KeyVal(
        KeyVal::new().with("rev", Value::text("7551cafe")),
      ))
      .with(Block::Summary(Summary::new(vec![Tally::new(
        Outcome::Ok,
        1,
        "passing",
      )]))),
  );

  assert!(!bytes.starts_with('\n'), "{bytes:?}");
  assert!(bytes.contains("\n\n"), "{bytes:?}");
}
