//! The line census: every line of a capture is counted, and every event
//! that arrived is reachable somewhere.
//!
//! [`ForeignLine::number`](xi_nixlog::ForeignLine) and
//! [`UnreadableLine::number`](xi_nixlog::UnreadableLine) exist so that a
//! gap in the stream is *locatable*: "line 4 213 of a 7 000-line
//! capture" is an instruction an operator can follow, and "the fourth
//! foreign line" is not. A number that drifts is worse than no number,
//! because it points somewhere real and wrong.
//!
//! The same claim applies to the shape census. `shapes()` says what the
//! wire said arrived; the ledgers say what was placed. When a payload
//! decodes but its fields do not have the arity its shape requires, the
//! two disagree, and this file pins the place that disagreement is
//! visible.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{Discriminant, ResultKind, Session};

/// Scenario: a blank line is a line.
///
/// Skipping empty elements is right for exactly one of them - the tail a
/// trailing newline produces - and wrong for every interior blank line,
/// which shifts the number of every line after it and loses the blank
/// line itself. No capture in the corpus has an interior blank line, so
/// no fixture catches this; a builder that prints one does.
#[test]
fn a_blank_line_is_counted_and_the_numbers_after_it_are_not_shifted() {
  // GIVEN a stream with an interior blank line and a trailing newline
  let capture = concat!(
    r#"@nix {"action":"stop","id":1}"#,
    "\n",
    "first foreign\n",
    "\n",
    "second foreign\n"
  );

  // WHEN it is folded
  let session = Session::read(capture);

  // THEN four lines were read, not three: the blank one is a line of
  // the capture and the empty tail is not
  assert_eq!(session.lines(), 4);

  // AND every foreign line reports the line of the capture it is on
  let numbered: Vec<(usize, &str)> = session
    .foreign()
    .iter()
    .map(|line| (line.number, line.text.as_str()))
    .collect();
  assert_eq!(numbered, vec![
    (2, "first foreign"),
    (3, ""),
    (4, "second foreign"),
  ]);
}

/// Scenario: an empty capture is not a line.
#[test]
fn the_tail_a_trailing_newline_produces_is_not_a_line() {
  assert_eq!(Session::read("").lines(), 0);
  assert_eq!(Session::read("\n").lines(), 1);
  assert_eq!(Session::read("only\n").lines(), 1);
  assert_eq!(Session::read("only").lines(), 1);
}

/// Scenario: a payload the census counts is reachable somewhere.
///
/// A `resProgress` whose fields are the wrong arity decodes as
/// `ResultPayload::Untyped`, which keeps the data on the `Event` and
/// puts it in no ledger. Counted in `shapes()` and absent from
/// `progress()`, with no third place to look, it would be a census and a
/// ledger disagreeing with nothing recording why - and a future nix that
/// added a fifth field to `resProgress` would drain the ledger while all
/// 43 goldens kept passing.
#[test]
fn a_payload_of_the_wrong_arity_is_counted_where_it_can_be_seen() {
  // GIVEN a progress result carrying three fields instead of four
  let capture = concat!(
    r#"@nix {"action":"result","fields":[1,2,0],"id":1,"type":105}"#,
    "\n"
  );

  // WHEN it is folded
  let session = Session::read(capture);

  // THEN the wire's own account of it is unchanged: one progress result
  assert_eq!(
    session.count_of(Discriminant::Result(ResultKind::Progress)),
    1
  );

  // AND it reached no ledger, because its fields do not say what a
  // progress report has to say
  assert!(session.progress().is_empty());

  // AND that is visible rather than silent
  assert_eq!(session.untyped_results(), 1);

  // AND a well-formed report is not counted here
  let good = concat!(
    r#"@nix {"action":"result","fields":[1,2,0,0],"id":1,"type":105}"#,
    "\n"
  );
  let session = Session::read(good);
  assert_eq!(session.untyped_results(), 0);
  assert_eq!(session.progress().len(), 1);
}

/// Scenario: no capture in the corpus has an untyped payload.
///
/// Which is what makes the counter a tripwire rather than a statistic:
/// it is zero across all 1 001 progress results today, so the day it is
/// not, something on the wire changed.
#[test]
fn the_corpus_has_no_payload_of_the_wrong_arity() {
  for capture in support::CAPTURES {
    let session = support::session(capture);
    assert_eq!(
      session.untyped_results(),
      0,
      "{capture}: a payload decoded but matched no typed shape"
    );
  }
}
