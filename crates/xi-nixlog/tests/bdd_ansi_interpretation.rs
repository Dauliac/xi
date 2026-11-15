//! Task 3.6: ANSI is removed by interpreting the sequences, never by
//! deleting the escape bytes.
//!
//! The oracle is not an opinion. Every capture in `tests/corpus/` ships
//! both `human.ansi` (what nix wrote, escapes intact) and `human.txt`
//! (what `lab/nix-error-dx/harness/clean.py` made of it). 43 pairs, and
//! this file asserts the Rust interpreter reproduces all 43 byte for
//! byte.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{Session, ansi};

/// Scenario: the interpreter reproduces the reference, on every capture.
///
/// This is the whole of task 3.6 as a measurement. `clean.py` produced
/// every `human.txt` in the corpus; if the Rust and the Python disagree
/// anywhere in 43 captures, one of them is wrong and the test says which
/// capture and which line.
#[test]
fn interpreting_a_capture_reproduces_the_reference_rendering() {
  for capture in support::CAPTURES {
    // GIVEN the bytes nix wrote, escapes intact
    let ansi_bytes = support::read_bytes(capture, "human.ansi");

    // WHEN they are interpreted
    let interpreted = ansi::plain_bytes(&ansi_bytes);

    // THEN they equal what the reference implementation produced
    let expected = support::read(capture, "human.txt");
    if interpreted != expected {
      let (line, ours, theirs) = first_difference(&interpreted, &expected);
      panic!(
        "{capture}: the interpreter and `harness/clean.py` disagree at line \
         {line}\n  ours:   {ours:?}\n  clean:  {theirs:?}"
      );
    }
  }
}

/// Scenario: deleting escape bytes produces the artifact the lab measured.
///
/// `e01-syntax-error`'s capture begins, verbatim:
///
/// ```text
/// \r ESC[0m ESC[K \r copying "/home/.../flake" to the store ESC[0m ESC[K \r ESC[K ESC[31;1m error:
/// ```
///
/// Delete the escapes and let the carriage return move the cursor - which
/// is what a careful naive stripper does - and `error:` overwrites the
/// first six characters of `copying`, leaving the `g` and the path glued
/// to it. That is `error:g "/home/...`, the exact artifact
/// `lab/nix-error-dx` recorded. The sequence that would have prevented it,
/// `ESC[K`, is the one the stripper deleted: the defect is treating a
/// *command* as decoration.
#[test]
fn deleting_escape_bytes_glues_the_overdrawn_line_to_the_error() {
  // GIVEN a capture whose error block is drawn over a progress line
  let bytes = support::read_bytes("e01-syntax-error", "human.ansi");
  let capture = String::from_utf8_lossy(&bytes);

  // WHEN the escape bytes are deleted rather than executed
  let stripped = ansi::naive_strip(&capture);

  // THEN the leftover of the transient line is glued to the error
  assert!(
    stripped.contains("error:g \"/home/"),
    "the documented artifact should be reproducible; got:\n{}",
    &stripped[..stripped.len().min(240)]
  );

  // AND interpreting the same bytes puts `error:` at the start of its own
  // line, with the transient line gone
  let interpreted = ansi::plain_text(&capture);
  assert!(
    interpreted.starts_with("error:\n"),
    "interpretation should erase the overdrawn line; got:\n{}",
    &interpreted[..interpreted.len().min(240)]
  );
  assert!(
    !interpreted.contains("copying \"/home/"),
    "the transient progress line should not survive interpretation"
  );
}

/// Scenario: `raw_msg` carries escapes in 23 of the 39 failing captures.
///
/// The field's name says it is raw. The corpus says otherwise, so the
/// model treats it as text to be parsed and never as something already
/// clean.
#[test]
fn raw_msg_carries_escapes_in_most_failing_captures() {
  // GIVEN every capture's diagnostics
  let mut with_raw = 0_usize;
  let mut with_escapes = 0_usize;
  let mut rendered_with_escapes = 0_usize;
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      with_raw += 1;
      if diagnostic.raw_carries_escapes() {
        with_escapes += 1;
      }
      if diagnostic.rendered_carries_escapes() {
        rendered_with_escapes += 1;
      }
    }
  }

  // THEN 39 diagnostics, 23 of which style a field that promises not to
  assert_eq!(with_raw, 39, "the corpus carries 39 diagnostics");
  assert_eq!(
    with_escapes, 23,
    "23 of 39 put terminal escapes inside `raw_msg`"
  );

  // AND `msg` is a rendered terminal block every single time
  assert_eq!(
    rendered_with_escapes, 39,
    "`msg` is the rendered block, so it is styled on all 39"
  );
}

/// Scenario: a diagnostic's plain text carries no escape at all.
///
/// The consumer-facing guarantee. Whatever the wire does, what leaves
/// this model is text.
#[test]
fn a_diagnostics_plain_text_has_no_escape_left_in_it() {
  for capture in support::CAPTURES {
    for diagnostic in support::session(capture).diagnostics() {
      assert!(
        !ansi::carries_escapes(&diagnostic.rendered_plain()),
        "{capture}: the rendered block still carries an escape"
      );
      let raw = diagnostic.raw_plain().unwrap_or_default();
      assert!(
        !ansi::carries_escapes(&raw),
        "{capture}: the raw message still carries an escape"
      );
    }
  }
}

/// Scenario: the sequences nix actually uses, one at a time.
///
/// Unit coverage for the table in `ansi`'s module documentation, so a
/// regression names the sequence rather than naming a 500-line capture.
#[test]
fn each_interpreted_sequence_does_what_the_table_says() {
  // erase to end of line: `3G` is column three, which is index two
  assert_eq!(ansi::render("abcdef\u{1b}[3G\u{1b}[K").trim_end(), "ab");
  // erase the whole line
  assert_eq!(ansi::render("abcdef\u{1b}[2K").trim_end(), "");
  // erase to start of line
  assert_eq!(
    ansi::render("abcdef\u{1b}[4G\u{1b}[1K").trim_end(),
    "   def"
  );
  // carriage return overwrites in place
  assert_eq!(ansi::render("longer\rab").trim_end(), "abnger");
  // carriage return plus erase replaces the line, which is nix's idiom
  assert_eq!(ansi::render("longer\r\u{1b}[Kab").trim_end(), "ab");
  // SGR has no effect on the text
  assert_eq!(
    ansi::render("\u{1b}[31;1merror:\u{1b}[0m").trim_end(),
    "error:"
  );
  // an OSC string is consumed whole, terminator included
  assert_eq!(ansi::render("\u{1b}]0;a title\u{7}text").trim_end(), "text");
  // Cursor-up pops the line it climbs OFF, and lands on the one above
  // with that line's column intact - so bare text written next appends
  // rather than replacing. This is `clean.py`'s measured behaviour, and
  // the corpus oracle agrees; an expectation of "one\nthree" here would
  // contradict the 43 captures that already pass.
  assert_eq!(
    ansi::render("one\ntwo\n\u{1b}[1Athree").trim_end(),
    "one\ntwothree"
  );
  // Which is why nix never emits a bare cursor-up: it follows it with
  // the erase idiom, and THAT is what drops the transient line.
  assert_eq!(
    ansi::render("one\ntwo\n\u{1b}[1A\r\u{1b}[Kthree").trim_end(),
    "one\nthree"
  );
  // a tab lands on the next multiple of eight
  assert_eq!(ansi::render("ab\tc").trim_end(), "ab      c");
  // backspace moves back one cell
  assert_eq!(ansi::render("abc\u{8}d").trim_end(), "abd");
}

/// Scenario: a foreign line keeps its styling until it is asked for text.
///
/// `nix flake show` writes its tree to stdout, interleaved with the JSON
/// on stderr. Those lines are not events, and the model keeps them as
/// bytes so nothing decides for a renderer what they should look like.
#[test]
fn a_foreign_line_is_kept_and_can_be_read_as_text() {
  // GIVEN the one capture whose command prints a tree
  let session: Session = support::session("x01-flake-show");

  // THEN its stdout survived as foreign lines
  assert!(
    !session.foreign().is_empty(),
    "`nix flake show` writes its answer to stdout; it must not be dropped"
  );

  // AND at least one of them was styled, and reads cleanly as text
  let styled = session
    .foreign()
    .iter()
    .find(|line| ansi::carries_escapes(&line.text))
    .expect("the tree is drawn with colour");
  assert!(!ansi::carries_escapes(&styled.plain()));
}

/// Scenario: an absolute cursor move cannot be used to allocate.
///
/// `ESC[<n>G` carries a number the wire format does not bound, and the
/// next printable character pads every cell up to it. Uncapped, the
/// fifteen bytes below ask for four billion cells - sixteen gigabytes of
/// `Vec<char>` - from a stream the operator did not write: nix embeds a
/// failed derivation's own log lines verbatim in the `msg` of the
/// diagnostic it emits, which is what `b01-exit-one` carries.
///
/// So the column is clamped. The sequence is still *honoured* - the
/// character lands to the right of the text, which is what a terminal
/// would do on any screen that wide - it is simply not honoured past a
/// screen that could exist.
#[test]
fn an_absolute_cursor_move_cannot_ask_for_unbounded_memory() {
  // GIVEN a hostile absolute column, in three sizes
  for column in ["1000000", "4000000000", "18446744073709551615"] {
    // WHEN it is interpreted
    let rendered = ansi::render(&format!("x\u{1b}[{column}G!"));

    // THEN the result is bounded by a screen that could exist...
    assert!(
      rendered.chars().count() <= 8192,
      "a {column}-column jump produced {} characters",
      rendered.chars().count()
    );
    // ...and the sequence was still honoured: the text is there, the
    // character is to the right of it, and nothing was dropped.
    assert!(rendered.starts_with('x'));
    assert!(rendered.ends_with('!'));
  }

  // AND the same holds through the public path a live surface uses: a
  // builder's own log line, embedded verbatim in a diagnostic by nix,
  // read back as plain text.
  let line = concat!(
    r#"@nix {"action":"msg","level":0,"#,
    r#""msg":"error: builder failed; last log line: > \u001b[20000000G!","#,
    r#""raw_msg":"error: builder failed""#,
    r#"}"#
  );
  let session = Session::read(line);
  let message = session
    .diagnostics()
    .next()
    .expect("the line is a diagnostic");
  assert!(
    message.rendered_plain().chars().count() <= 8192,
    "a diagnostic carrying a builder's escape rendered {} characters",
    message.rendered_plain().chars().count()
  );
}

/// The first line at which two renderings differ, one-based.
fn first_difference(ours: &str, theirs: &str) -> (usize, String, String) {
  let mine: Vec<&str> = ours.lines().collect();
  let yours: Vec<&str> = theirs.lines().collect();
  for index in 0..mine.len().max(yours.len()) {
    let a = mine.get(index).copied().unwrap_or("<missing>");
    let b = yours.get(index).copied().unwrap_or("<missing>");
    if a != b {
      return (index + 1, a.to_owned(), b.to_owned());
    }
  }
  (0, String::new(), String::new())
}
