//! Error text is parsed, not trusted as structured.
//!
//! The wire offers `file`, `line` and `column` as though a diagnostic
//! were structured. Eight of the corpus's 39 failing captures populate
//! them. The rest put everything in `msg`, which is the fully rendered
//! terminal block - escapes and all - inside a JSON string, and in
//! `raw_msg`, which the corpus shows is not raw either.
//!
//! So both fields are text to be parsed, and the parse has a failure
//! path that produces the verbatim block rather than a partial
//! reconstruction.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{Message, Trace, Verbosity};

/// Scenario: structured position is the exception.
///
/// Eight of 39. A consumer that assumed a location would be absent on
/// four out of five diagnostics.
#[test]
fn only_eight_of_thirty_nine_diagnostics_carry_a_position() {
  // GIVEN the 39 failing captures
  let mut diagnostics = 0_usize;
  let mut positioned = 0_usize;
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      diagnostics += 1;
      if diagnostic.position.is_some() {
        positioned += 1;
      }
    }
  }

  // THEN eight of the thirty-nine are positioned
  assert_eq!(diagnostics, 39);
  assert_eq!(positioned, 8, "structured position is the exception");
}

/// Scenario: an empty `file` is an absence, not a location.
///
/// The wire writes the key on all 39 and leaves it empty on 31. An empty
/// string parsed as a path is a path to the current directory, which is
/// a lie a renderer would print.
#[test]
fn an_empty_file_field_is_not_a_position() {
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      if let Some(position) = &diagnostic.position {
        assert!(
          !position.file.is_empty(),
          "{capture}: an empty file became a position"
        );
      }
    }
  }
}

/// Scenario: trace frames exist only inside the rendered block.
///
/// There is no structured frame list on the wire. The frames come out of
/// `msg` by parsing, and the parse recovers the headline, the `at`
/// position and the numbered source excerpt including its caret row.
#[test]
fn trace_frames_are_recovered_from_the_rendered_block() {
  // GIVEN a capture with a multi-frame trace
  let session = support::session("e01-syntax-error");
  let diagnostic = session.diagnostics().next().expect("e01 fails");

  // THEN no structured frame list is present: `raw_msg` is one sentence
  assert_eq!(
    diagnostic.raw_plain().as_deref(),
    Some("syntax error, unexpected '=', expecting ';'")
  );

  // AND the frames are recovered from `msg` by parsing
  let trace = diagnostic.trace();
  let frames = trace.frames().expect("e01's block parses");
  assert_eq!(frames.len(), 2, "one calling frame and the error itself");

  let calling = frames.first().expect("the first frame");
  assert_eq!(calling.headline, "while calling the 'import' builtin");
  assert!(
    calling
      .position
      .as_deref()
      .is_some_and(|p| p.ends_with("flake.nix:34:24"))
  );
  assert_eq!(calling.excerpt.len(), 4);
  assert_eq!(
    calling.excerpt.iter().filter(|line| line.is_caret).count(),
    1,
    "the caret row points at the column"
  );
  assert_eq!(
    calling.excerpt.first().and_then(|line| line.number),
    Some(33)
  );

  let failure = frames.get(1).expect("the second frame");
  assert_eq!(
    failure.headline,
    "syntax error, unexpected '=', expecting ';'"
  );
  assert!(
    failure
      .position
      .as_deref()
      .is_some_and(|p| p.ends_with("e01-syntax-error.nix:7:8"))
  );
}

/// Scenario: every failing capture's block parses into frames.
///
/// 39 blocks, every one of which yields at least one frame carrying some
/// text. The parse is not a best-effort that quietly produces nothing.
#[test]
fn every_failing_captures_block_yields_frames() {
  let mut deepest = (0_usize, String::new());
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      let trace = diagnostic.trace();
      let frames = trace.frames().unwrap_or_else(|| {
        panic!("{capture}: the block fell back to verbatim")
      });
      assert!(!frames.is_empty(), "{capture}: zero frames");
      for frame in frames {
        assert!(
          !frame.headline.is_empty()
            || frame.position.is_some()
            || !frame.excerpt.is_empty(),
          "{capture}: a frame carries nothing"
        );
      }
      if frames.len() > deepest.0 {
        deepest = (frames.len(), (*capture).to_owned());
      }
    }
  }
  assert_eq!(
    deepest,
    (7, "m03-module-recursion".to_owned()),
    "the deepest trace in the corpus"
  );
}

/// Scenario: the parse failure path produces the verbatim block.
///
/// "with the parse failure path producing the verbatim block rather than
/// a partial reconstruction". A reader cannot tell which half of a
/// partial reconstruction is missing, so there is no partial one.
#[test]
fn an_unrecognised_block_is_kept_whole() {
  // GIVEN a block that does not have the shape the parser knows
  let block = "something nix has not printed before\n  and a second line\n";

  // WHEN it is parsed
  let trace = Trace::parse(block);

  // THEN the whole block comes back, unaltered, and no frames are
  // offered
  assert!(trace.is_verbatim());
  assert_eq!(trace, Trace::Verbatim(block.to_owned()));
  assert_eq!(trace.frames(), None);
}

/// Scenario: a block that starts well and then stops being recognisable
/// is still kept whole up to the point it parsed.
///
/// The rule is narrow on purpose: text *before* the first marker makes
/// the whole block verbatim, because there is no frame it could belong
/// to. Text *inside* a frame is appended to that frame's headline, which
/// is where nix puts its continuations.
#[test]
fn text_inside_a_frame_is_appended_rather_than_dropped() {
  // GIVEN a frame whose headline continues onto a second line
  let block = "error: it broke\n  and here is why\n";

  // WHEN it is parsed
  let trace = Trace::parse(block);

  // THEN nothing is lost
  let frames = trace.frames().expect("it parses");
  assert_eq!(frames.len(), 1);
  assert_eq!(
    frames.first().map(|f| f.headline.as_str()),
    Some("it broke and here is why")
  );
}

/// Scenario: a diagnostic is marked by `raw_msg`, not by its level.
///
/// The level of every corpus diagnostic is `error`, but that is a fact
/// about this corpus rather than a rule. The wire marks a diagnostic by
/// carrying `raw_msg`, and so does the model.
#[test]
fn a_diagnostic_is_marked_by_carrying_a_raw_message() {
  // GIVEN a message with no raw form
  let plain = Message {
    level:    Verbosity::Error,
    rendered: "error: something".to_owned(),
    raw:      None,
    position: None,
  };

  // THEN it is not a diagnostic, however loud it is
  assert!(!plain.is_diagnostic());
  assert_eq!(plain.level.outcome(), xi_view::Outcome::Fail);

  // AND every corpus diagnostic does carry one
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      assert!(diagnostic.raw.is_some(), "{capture}");
    }
  }
}

/// Scenario: a nix level becomes a severity, never a colour.
#[test]
fn a_nix_level_resolves_to_a_severity() {
  assert_eq!(Verbosity::from_level(0), Verbosity::Error);
  assert_eq!(Verbosity::from_level(1), Verbosity::Warn);
  assert_eq!(Verbosity::from_level(4), Verbosity::Talkative);
  assert_eq!(Verbosity::from_level(99), Verbosity::Other(99));
  assert_eq!(Verbosity::Error.outcome(), xi_view::Outcome::Fail);
  assert_eq!(Verbosity::Warn.outcome(), xi_view::Outcome::Warn);
  assert_eq!(Verbosity::Talkative.outcome(), xi_view::Outcome::Info);
  assert_eq!(Verbosity::Vomit.level(), 7);
}
