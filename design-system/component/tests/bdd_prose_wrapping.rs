//! Prose wrapping, in display columns, with the limit subtracting the
//! gutter.
//!
//! This is the task that `xi home status`'s 138-column warning line
//! asks for. That line is a *finding about the subject* wrapped into a
//! key's value column, and it is two defects stacked: the note should
//! not have been a value, and the value should have been wrapped. The
//! facade fixed the first by making `Note` a field rather than a
//! `Block` variant. This file is the second.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Fitted, Line};
// `wrap` is the tier below's: wrapping is a measure decision and that
// is where the display columns are counted. This file stays here
// because it also exercises how `Line` DRAWS wrapped prose, which is
// a component question.
use xi_design_semantic::{AmbiguousPolicy, Indent, Measure, columns, wrap};
use xi_view::{Note, Outcome, Renderer, Report, View, ViewName};

/// The real line, from `logs/_cli/home-status.out`.
const LONG: &str = "home-manager-juliendauliac.service embeds this scope's \
                    activation; a standalone `xi deploy --scope user` here \
                    runs independently of it";

/// Scenario: wrapping is counted in display columns, never in bytes or
/// `char`s.
#[test]
fn wrapping_counts_display_columns() {
  // A combining mark occupies no column. Counting `char`s would wrap a
  // column early on every accented word; counting bytes would wrap two
  // columns early.
  let text = "e\u{301}tat e\u{301}tat e\u{301}tat";
  assert_eq!(columns(text, AmbiguousPolicy::OneCell), 14);
  assert_eq!(text.len(), 20, "and twenty bytes, which is a third answer");

  let lines = wrap(
    text,
    Measure::columns(14),
    Indent::NONE,
    AmbiguousPolicy::OneCell,
  );
  assert_eq!(lines.len(), 1, "{lines:?}");
}

/// Scenario: the limit subtracts the gutter rather than adding it.
///
/// > "the wrap limit MUST subtract the indent rather than add it"
///
/// Adding it puts a deeply nested note off the far side of the terminal
/// while a shallow one is fine, which is a bug that only appears on the
/// lines that already had the most going on.
#[test]
fn the_limit_subtracts_the_gutter() {
  for indent in [Indent::NONE, Indent::ENTRY, Indent::EVIDENCE] {
    let limit = usize::from(Measure::PROSE.wrap_limit(indent));
    let lines = wrap(LONG, Measure::PROSE, indent, AmbiguousPolicy::OneCell);
    assert!(lines.len() > 1, "the line is long enough to wrap");
    for line in &lines {
      let width = columns(line, AmbiguousPolicy::OneCell);
      assert!(width <= limit, "{width} > {limit}: {line:?}");
      // AND the right edge lands on the same column at every depth
      assert!(
        width + usize::from(indent.get()) <= usize::from(Measure::PROSE.get()),
        "{line:?} overhangs the measure at indent {}",
        indent.get()
      );
    }
  }
}

/// Scenario: a note is wrapped rather than run out to 138 columns.
#[test]
fn a_long_note_is_wrapped_and_its_continuations_line_up() {
  let bytes = Line::plain().render_to_string(&View::report(
    ViewName::StatusReport,
    Report::new().noting(Note::new(Outcome::Warn, LONG)),
  ));
  let lines: Vec<&str> = bytes.lines().filter(|l| !l.is_empty()).collect();
  assert!(lines.len() > 1, "the note wrapped: {bytes}");
  for line in &lines {
    assert!(
      columns(line, AmbiguousPolicy::OneCell)
        <= usize::from(Measure::PROSE.get()),
      "{line:?} is wider than the prose measure"
    );
  }
  // The continuation lines sit under the first line's text, not under
  // its glyph: the gutter is measured from the severity word, so a
  // longer word still lines up. Measured in display columns on both
  // sides, because the glyph is three bytes and one column and a byte
  // index would compare the two answers against each other.
  let byte_index = lines[0].find("home-manager").expect("the first word");
  let gutter = columns(&lines[0][..byte_index], AmbiguousPolicy::OneCell);
  for line in &lines[1..] {
    let leading = columns(
      &line[..line.len() - line.trim_start().len()],
      AmbiguousPolicy::OneCell,
    );
    assert_eq!(leading, gutter, "{line:?} does not line up");
  }
}

/// Scenario: a word wider than the whole limit is broken, not dropped
/// and not overhung.
///
/// A store path is routinely longer than a nested limit, and silently
/// overhanging is how the 138-column line got there in the first place.
#[test]
fn a_word_wider_than_the_limit_is_broken_at_a_column() {
  let path =
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/modules/base.nix";
  let lines = wrap(
    path,
    Measure::columns(20),
    Indent::NONE,
    AmbiguousPolicy::OneCell,
  );
  assert!(lines.len() > 1, "{lines:?}");
  for line in &lines {
    assert!(columns(line, AmbiguousPolicy::OneCell) <= 20, "{line:?}");
  }
  // Nothing is lost: breaking is not truncating.
  assert_eq!(lines.join(""), path);
}

/// Scenario: a wrap limit of zero still makes progress.
///
/// `Measure::columns(2).wrap_limit(Indent::EVIDENCE)` saturates to
/// zero, and a limit of zero would make every word an infinite loop.
#[test]
fn a_zero_limit_does_not_hang() {
  let lines = wrap(
    "abc",
    Measure::columns(2),
    Indent::EVIDENCE,
    AmbiguousPolicy::OneCell,
  );
  assert_eq!(lines, vec!["a", "b", "c"]);
}

/// Scenario: empty prose occupies no rows.
#[test]
fn empty_prose_wraps_to_nothing() {
  assert!(
    wrap("", Measure::PROSE, Indent::NONE, AmbiguousPolicy::OneCell).is_empty()
  );
  assert!(
    wrap(
      "   \n  ",
      Measure::PROSE,
      Indent::NONE,
      AmbiguousPolicy::OneCell
    )
    .is_empty()
  );
}

/// Scenario: in-line truncation states what it dropped.
///
/// The in-line half of "every truncating component owns an elision".
/// The marked result is still `limit` columns wide, because a marker
/// that pushed the line one column over would be a truncation causing
/// the overflow it was fixing.
#[test]
fn a_fit_that_dropped_something_says_so() {
  let whole = Fitted::to("short", 20, AmbiguousPolicy::OneCell);
  assert_eq!(whole.kept(), "short");
  assert_eq!(whole.dropped(), None);
  assert!(!whole.is_truncated());

  let cut = Fitted::to("0123456789abcdef", 10, AmbiguousPolicy::OneCell);
  assert!(cut.is_truncated());
  assert_eq!(cut.dropped().map(core::num::NonZeroUsize::get), Some(7));
  assert_eq!(cut.kept(), "012345678");
  assert_eq!(
    columns(cut.kept(), AmbiguousPolicy::OneCell) + 1,
    10,
    "one column is reserved for the marker, so the result is exactly `limit`"
  );
}

/// Scenario: a fit at an impossible limit still states the omission.
#[test]
fn a_fit_with_no_room_at_all_is_still_honest() {
  let cut = Fitted::to("abcdef", 1, AmbiguousPolicy::OneCell);
  assert_eq!(cut.kept(), "");
  assert_eq!(cut.dropped().map(core::num::NonZeroUsize::get), Some(6));
}
