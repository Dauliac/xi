//! The commit protocol, scenario by scenario.
//!
//! Test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-live/spec.md`,
//! verbatim where there is one. The three requirements covered here are
//! "The pinned block is redrawn by erase-and-rewrite, not a scroll
//! region", the structural half of "Only complete lines are committed",
//! and "Repaint is floored so a fast build cannot thrash the terminal".
//!
//! # Why the escape sequences are spelled out again here
//!
//! `crate::csi` is private, so this file writes `"\u{1b}[?2026h"` itself
//! rather than importing the constant. That is the point: a test that
//! imported the implementation's spelling would pass against a typo in
//! it, and the sequences are the one thing in this crate whose exact
//! bytes a terminal cares about.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting on an exact byte stream must be allowed to \
            insist on it"
)]

use core::{fmt, time::Duration};

use xi_design_semantic::{
  AppendOnly,
  Capabilities,
  Environment,
  Measure,
  Redraw,
  Tier,
};
use xi_live::{
  Composer,
  Pending,
  Pinned,
  Region,
  Repaint,
  Stall,
  Terminal,
  Unopened,
};
use xi_view::{Renderer, View, ViewName};

// ---------------------------------------------------------------------------
// The sequences, spelled independently of the implementation
// ---------------------------------------------------------------------------

const SYNC_BEGIN: &str = "\u{1b}[?2026h";
const SYNC_END: &str = "\u{1b}[?2026l";
const HIDE_CURSOR: &str = "\u{1b}[?25l";
const SHOW_CURSOR: &str = "\u{1b}[?25h";
const ERASE_LINE: &str = "\u{1b}[2K";
const CURSOR_UP: &str = "\u{1b}[A";

/// Every escape sequence this crate is allowed to emit. Anything else in
/// a committed frame is new vocabulary, which is what
/// `no_sequence_outside_the_protocol_is_emitted` fails on.
const PROTOCOL: &[&str] = &[
  SYNC_BEGIN,
  SYNC_END,
  HIDE_CURSOR,
  SHOW_CURSOR,
  ERASE_LINE,
  CURSOR_UP,
];

// ---------------------------------------------------------------------------
// A block with known rows, and no view model in the way
// ---------------------------------------------------------------------------

/// A renderer that draws a fixed string, so a test can state the block's
/// shape in one line.
///
/// It is a real [`Renderer`]: `Pinned::rendered` takes `&dyn Renderer`
/// and there is no other constructor, which is the invariant under test
/// in `a_block_row_can_never_contain_a_newline`.
struct Fixed(&'static str);

impl Renderer for Fixed {
  fn render(&self, _view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    out.write_str(self.0)
  }
}

fn any_view() -> View {
  View::report(ViewName::StatusReport, xi_view::Report::new())
}

fn block(drawn: &'static str) -> Pinned {
  Pinned::rendered(&Fixed(drawn), &any_view())
}

/// A composer whose terminal never changes and whose block is decided
/// in advance.
///
/// `xi-live` ships no such type and says why in `src/terminal.rs`: an
/// adapter that reports one unchanging size makes the resize re-check
/// unable to fire, which is the safeguard failing silently on a terminal
/// that really did resize. A test is the one caller for which the claim
/// is true, in the same way `Fixed` above is a `Renderer` that really
/// does draw the same thing every time. The resize scenarios in
/// `bdd_safeguards.rs` use a composer that moves.
struct Steady {
  terminal: Terminal,
  block:    Pinned,
}

impl Composer for Steady {
  fn terminal(&self) -> Terminal {
    self.terminal
  }

  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    self.block.clone()
  }
}

/// Roomy enough that nothing in this file retires: every block here is
/// a handful of short rows.
fn wide(block: &Pinned) -> Steady {
  Steady {
    terminal: Terminal::of(Measure::FALLBACK, 24),
    block:    block.clone(),
  }
}

/// A region on a terminal that redraws. `expect` rather than a fallible
/// return: if the cascade stops granting a region to kitty, every test
/// in this file is meaningless and should say so loudly.
///
/// Opened on a block of no rows, so it reserves none. This file is about
/// the protocol and not about the plan; the reservation an open takes out
/// is asserted in `bdd_opening.rs`, and taking one out here would raise
/// the row count of every frame below and assert the wrong requirement.
fn region() -> Region {
  Unopened::new(Capabilities::detect(&Environment::tty("xterm-kitty")))
    .expect("a tty at Tier 2 may redraw")
    .open(&block(""))
}

/// Commit one frame and return the bytes.
fn commit(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  pinned: &Pinned,
) -> (Repaint, String) {
  let mut out = String::new();
  let painted = region
    .commit(&mut out, at, pending, &wide(pinned))
    .expect("a String accepts writes");
  (painted, out)
}

/// Commit a frame that is expected to be written, for the steps of a
/// test that are setting the scene rather than being tested. Asserting
/// rather than discarding: a scene that failed to be set makes every
/// assertion after it vacuous.
fn seed(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  pinned: &Pinned,
) {
  let (painted, _) = commit(region, at, pending, pinned);
  assert_eq!(painted, Repaint::Written, "the scene was not set");
}

/// Where `needle` starts in `haystack`, failing the test when it is
/// absent. Ordering assertions are the whole of "one transaction per
/// frame", and `contains` cannot express an order.
fn at(haystack: &str, needle: &str) -> usize {
  haystack
    .find(needle)
    .unwrap_or_else(|| panic!("{needle:?} is absent from {haystack:?}"))
}

// ---------------------------------------------------------------------------
// Requirement: the pinned block is redrawn by erase-and-rewrite
// ---------------------------------------------------------------------------

#[test]
fn one_transaction_per_frame() {
  // GIVEN a frame to commit, onto a block that already occupies three
  // rows, so the erase has something to do.
  let mut region = region();
  let mut pending = Pending::new();
  let three = block("a\nb\nc");
  let (first, _) = commit(&mut region, Duration::ZERO, &mut pending, &three);
  assert_eq!(first, Repaint::Written);
  assert_eq!(region.height(), 3);

  pending.feed("built foo\nbuilt bar\n");

  // WHEN it is written
  let (painted, out) = commit(
    &mut region,
    Duration::from_millis(500),
    &mut pending,
    &three,
  );
  assert_eq!(painted, Repaint::Written);

  // THEN the cursor is hidden, the block erased, the log lines written,
  // the block redrawn and the cursor shown, all between the
  // synchronised-update begin and end markers.
  let begin = at(&out, SYNC_BEGIN);
  let hide = at(&out, HIDE_CURSOR);
  let erase = at(&out, ERASE_LINE);
  let logged = at(&out, "built foo\n");
  let redrawn = at(&out, "a\nb\nc");
  let show = at(&out, SHOW_CURSOR);
  let end = at(&out, SYNC_END);

  assert!(
    begin < hide
      && hide < erase
      && erase < logged
      && logged < redrawn
      && redrawn < show
      && show < end,
    "the steps are out of order: {out:?}"
  );

  // One transaction, not two: exactly one begin and one end, and the
  // begin is the first thing written and the end the last.
  assert_eq!(out.matches(SYNC_BEGIN).count(), 1, "{out:?}");
  assert_eq!(out.matches(SYNC_END).count(), 1, "{out:?}");
  assert_eq!(begin, 0, "{out:?}");
  assert_eq!(end + SYNC_END.len(), out.len(), "{out:?}");

  // The erase clears every row the previous frame drew and no more: a
  // fourth would eat a row of the operator's scrollback.
  assert_eq!(out.matches(ERASE_LINE).count(), 3, "{out:?}");
  assert_eq!(out.matches(CURSOR_UP).count(), 2, "{out:?}");

  // The log lines scroll past: they are written before the block, so
  // the terminal's own history receives them.
  assert!(at(&out, "built bar\n") < redrawn, "{out:?}");
}

#[test]
fn the_first_frame_erases_nothing() {
  // There is no block on the screen yet, and erasing a row would
  // destroy whatever the operator's shell last printed.
  let mut region = region();
  assert_eq!(region.height(), 0);
  let (painted, out) = commit(
    &mut region,
    Duration::ZERO,
    &mut Pending::new(),
    &block("a"),
  );
  assert_eq!(painted, Repaint::Written);
  assert!(!out.contains(ERASE_LINE), "{out:?}");
  assert!(!out.contains(CURSOR_UP), "{out:?}");
  assert_eq!(
    out,
    format!("{SYNC_BEGIN}{HIDE_CURSOR}a{SHOW_CURSOR}{SYNC_END}")
  );
}

#[test]
fn a_terminal_without_synchronised_output_still_works() {
  // GIVEN a terminal that ignores the synchronised-update markers. The
  // cascade names Tier 2 terminals from a list rather than a probe, so
  // this is not a hypothetical: a terminal on the list that dropped the
  // private mode is exactly what an unknown implementation does with an
  // unknown `CSI ? ... h`.
  let mut region = region();
  let mut pending = Pending::new();
  let two = block("row one\nrow two");
  seed(&mut region, Duration::ZERO, &mut pending, &two);
  pending.feed("a line\n");

  // WHEN a frame is committed
  let (_, out) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &two);

  // THEN the content is still correct, with flicker as the only
  // degradation - which is a statement about the markers carrying no
  // content. Dropping them, as an ignoring terminal does, leaves the
  // whole protocol intact and in order.
  let ignored = out.replace(SYNC_BEGIN, "").replace(SYNC_END, "");
  assert_eq!(
    ignored,
    format!(
      "{HIDE_CURSOR}\r{ERASE_LINE}{CURSOR_UP}{ERASE_LINE}a line\nrow one\nrow \
       two{SHOW_CURSOR}"
    ),
    "{out:?}"
  );

  // And the markers really were the only difference: nothing was
  // written between the begin marker and the step after it, nor before
  // the end marker, that would be stranded by their absence.
  assert_eq!(out.len(), ignored.len() + SYNC_BEGIN.len() + SYNC_END.len());
}

#[test]
fn a_scroll_region_is_never_set() {
  // "A DECSTBM scroll region MUST NOT be used." The crate has no bytes
  // to do it with, and this is the check that the absence is observable
  // rather than only unwritten.
  let mut region = region();
  let mut pending = Pending::new();
  pending.feed("one\ntwo\n");
  let two = block("x\ny");
  let (_, first) = commit(&mut region, Duration::ZERO, &mut pending, &two);
  pending.feed("three\n");
  let (_, second) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &two);

  for out in [&first, &second] {
    // DECSTBM is `CSI <top> ; <bottom> r`, and `CSI r` resets it. The
    // check is on the sequence's final byte rather than on the letter
    // appearing anywhere, because block rows and log lines are full of
    // the letter `r` and a test that fired on those would be asserting
    // nothing about the protocol.
    for finaliser in finalisers(out) {
      assert_ne!(finaliser, 'r', "a DECSTBM scroll region in {out:?}");
    }
  }
}

/// The final byte of every CSI sequence in `out`.
///
/// A CSI sequence is `ESC [`, then parameter and intermediate bytes in
/// `0x20..=0x3F`, then one final byte in `0x40..=0x7E` which is what the
/// sequence actually *is*.
fn finalisers(out: &str) -> Vec<char> {
  let mut found = Vec::new();
  let bytes = out.as_bytes();
  let mut index = 0;
  while index + 1 < bytes.len() {
    if bytes[index] != 0x1B || bytes[index + 1] != b'[' {
      index += 1;
      continue;
    }
    let mut cursor = index + 2;
    while cursor < bytes.len() && (0x20..=0x3F).contains(&bytes[cursor]) {
      cursor += 1;
    }
    if cursor < bytes.len() {
      found.push(char::from(bytes[cursor]));
    }
    index = cursor + 1;
  }
  found
}

#[test]
fn no_sequence_outside_the_protocol_is_emitted() {
  // Every escape byte in a committed frame begins one of the six
  // sequences the protocol names. A seventh is new terminal vocabulary
  // arriving without the argument for it, which is how a duration ended
  // up in seven inks.
  //
  // The limit of the claim, stated rather than left to be discovered:
  // the block here is drawn by `Fixed`, which emits no escape of its
  // own, so every escape in the stream came from this crate. A real
  // renderer at Tier 1 or above puts SGR in its rows, and those bytes
  // are `xi-design-component`'s - passed through here exactly as a producer's
  // are.
  let mut region = region();
  let mut pending = Pending::new();
  pending.feed("a\n");
  let two = block("x\ny");
  seed(&mut region, Duration::ZERO, &mut pending, &two);
  pending.feed("b\n");
  let (_, out) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &two);

  for (index, _) in out.match_indices('\u{1b}') {
    let rest = &out[index..];
    assert!(
      PROTOCOL.iter().any(|seq| rest.starts_with(seq)),
      "an escape sequence outside the protocol at byte {index} of {out:?}"
    );
  }
}

#[test]
fn the_markers_are_present_exactly_at_tier_two() {
  // This assertion used to read "a region implies tier >= Synchronised",
  // because `Region::commit` emitted the synchronised-update markers
  // without consulting the tier, and that was sound only while the
  // cascade granted `Redraw::Allowed` above Tier 2 and nowhere else. It
  // was pinned here rather than cited precisely so that relaxing the
  // implication in the other crate could not go unnoticed. Bead xi-9o4y
  // is that relaxation, so the premise is restated rather than deleted:
  // over the same environment space, the markers are in a committed
  // frame **if and only if** the tier advertises them.
  //
  // Both directions now have a witness, which the old form did not:
  // `xterm-256color` on a tty is a region at Tier 1 (markers absent),
  // and `XI_LIVE=0` on a kitty is Tier 2 with no region at all.
  let terminals = [
    "xterm-kitty",
    "wezterm",
    "ghostty",
    "alacritty",
    "foot",
    "contour",
    "rio",
    "xterm-256color",
    "screen",
    "dumb",
    "",
  ];
  let mut bracketed = 0;
  let mut bare = 0;
  for term in terminals {
    for tty in [true, false] {
      for no_color in [true, false] {
        for clicolor_force in [true, false] {
          for live in [None, Some(false), Some(true)] {
            let env = Environment {
              stderr_is_tty: tty,
              term: Some(term.to_owned()),
              term_program: None,
              no_color,
              clicolor_force,
              live,
              // Not in this product, and that is the claim. The ground
              // is bead xi-1kf8's fourth axis and it decides which ink
              // a byte carries, never whether a cursor may move. Its own
              // independence is asserted over the whole environment
              // space in `xi-design-semantic`'s
              // `tests/bdd_capability_cascade.rs`; adding it here would
              // multiply this product by six to re-prove it.
              xi_theme: None,
              colorfgbg: None,
            };
            let caps = Capabilities::detect(&env);
            let Some(waiting) = Unopened::new(caps) else {
              assert!(
                !caps.redraw().is_allowed(),
                "redraw was allowed and no region came back: {env:?}"
              );
              continue;
            };
            assert!(
              caps.redraw().is_allowed(),
              "a region exists exactly when redraw is allowed: {env:?}"
            );

            // The frame itself is the evidence. Asserting on
            // `may_synchronise` alone would pin the cascade's answer and
            // not this crate's use of it, which is the whole thing that
            // came apart.
            let mut region = waiting.open(&block(""));
            let mut pending = Pending::new();
            pending.feed("a line\n");
            let (painted, out) =
              commit(&mut region, Duration::ZERO, &mut pending, &block("x\ny"));
            assert_eq!(painted, Repaint::Written, "no frame to inspect");

            let advertised = caps.tier() >= Tier::Synchronised;
            assert_eq!(
              out.contains(SYNC_BEGIN),
              advertised,
              "the opening marker disagrees with the tier: {env:?}"
            );
            assert_eq!(
              out.contains(SYNC_END),
              advertised,
              "the closing marker disagrees with the tier: {env:?}"
            );
            if advertised {
              bracketed += 1;
            } else {
              bare += 1;
            }
          }
        }
      }
    }
  }
  assert!(
    bracketed > 0,
    "no environment produced a bracketed frame, so the `if` half was never \
     tested"
  );
  assert!(
    bare > 0,
    "no environment produced an unbracketed frame, so the `only if` half was \
     never tested - which is the state this change left behind, not a passing \
     test"
  );
}

#[test]
fn an_unbracketed_frame_is_otherwise_byte_identical() {
  // The second half of "a plain tty gets a frame without markers": the
  // frame's content is otherwise identical to the bracketed one. Two
  // regions, same block, same log, same instant; the only difference
  // between the streams is the two markers.
  //
  // Asserted by deleting the markers from the bracketed stream rather
  // than by comparing lengths, so a marker written in the wrong place
  // fails here too.
  let tiered = |term: &str| {
    Unopened::new(Capabilities::detect(&Environment::tty(term)))
      .expect("a tty may redraw")
      .open(&block(""))
  };
  let mut listed = tiered("xterm-kitty");
  let mut plain = tiered("xterm-256color");

  let three = block("a\nb\nc");
  let queued = || {
    let mut pending = Pending::new();
    pending.feed("built foo\n");
    pending
  };
  let (_, with) = commit(&mut listed, Duration::ZERO, &mut queued(), &three);
  let (_, without) = commit(&mut plain, Duration::ZERO, &mut queued(), &three);

  assert!(with.contains(SYNC_BEGIN), "{with:?}");
  assert!(!without.contains(SYNC_BEGIN), "{without:?}");
  assert_eq!(
    with.replace(SYNC_BEGIN, "").replace(SYNC_END, ""),
    without,
    "the two frames differ by more than the markers"
  );
}

#[test]
fn forcing_the_region_on_cannot_override_a_pipe() {
  // The one case where honouring `XI_LIVE=1` would corrupt something
  // rather than merely look wrong: a pipe has no cursor, so `CSI A` and
  // `CSI 2K` would go into the log as bytes and the log is what somebody
  // reads afterwards. Every other refusal in the cascade is cosmetic and
  // recoverable; this one is not, so it is not overridable.
  //
  // Pinned in this crate as well as in the cascade's own tests because
  // this is where the consequence lands: `Unopened::new` is the gate
  // that would hand back a region to write those bytes with.
  let forced = Environment {
    live: Some(true),
    ..Environment::piped()
  };
  let caps = Capabilities::detect(&forced);
  assert_eq!(
    caps.redraw(),
    Redraw::AppendOnly(AppendOnly::NotATerminal),
    "XI_LIVE=1 reached past isatty"
  );
  assert!(
    Unopened::new(caps).is_none(),
    "a region was granted to a pipe"
  );

  // And the same variable on a tty does open one, so the assertion above
  // is about the pipe and not about the override being ignored.
  let on_a_tty = Environment {
    live: Some(true),
    ..Environment::tty("dumb")
  };
  assert!(
    Unopened::new(Capabilities::detect(&on_a_tty)).is_some(),
    "XI_LIVE=1 did nothing at all"
  );
}

#[test]
fn a_pipe_gets_no_region_at_all() {
  // The CI case. Append-only is a different renderer, not a region with
  // its cursor movement switched off.
  let caps = Capabilities::detect(&Environment::piped());
  assert!(matches!(caps.redraw(), Redraw::AppendOnly(_)));
  assert!(Unopened::new(caps).is_none());
  assert!(Unopened::new(Capabilities::plain()).is_none());
}

/// Task 6.4: a piped build is unchanged, which is the claim "this change
/// must be invisible to CI" written as something that can fail.
///
/// An exhaustive refusal and not a captured byte stream, because there
/// is no pre-change binary left to capture one from: HEAD's
/// `crates/xi/src/interface.rs:886` already calls
/// `live::capability_report`, which only this change defines, so the
/// commit before it does not build. What a capture would have shown is
/// what this asserts instead - no input grants a pipe a region, so not
/// one byte this crate writes can reach a log, and the append path that
/// does write to one is untouched by this change.
///
/// The same product `the_markers_are_present_exactly_at_tier_two` walks,
/// minus the tty. `XI_LIVE=1` is in it deliberately: an operator who
/// exports it in a CI job must not thereby put `CSI A` in the log, and
/// that is the one override the cascade refuses.
#[test]
fn nothing_this_crate_writes_can_reach_a_pipe() {
  let mut refused = 0;
  for term in [
    None,
    Some("xterm-kitty"),
    Some("xterm-256color"),
    Some("dumb"),
    Some(""),
  ] {
    for no_color in [true, false] {
      for clicolor_force in [true, false] {
        for live in [None, Some(false), Some(true)] {
          let env = Environment {
            stderr_is_tty: false,
            term: term.map(str::to_owned),
            term_program: None,
            no_color,
            clicolor_force,
            live,
            // See the note on the product above.
            xi_theme: None,
            colorfgbg: None,
          };
          let caps = Capabilities::detect(&env);
          assert_eq!(
            caps.redraw(),
            Redraw::AppendOnly(AppendOnly::NotATerminal),
            "a pipe was refused for some reason other than being a pipe: \
             {env:?}"
          );
          assert!(
            Unopened::new(caps).is_none(),
            "a pipe was granted a region: {env:?}"
          );
          // And the markers go with it, so a caller that assembled a
          // region by hand could still not bracket a log.
          assert!(!caps.may_synchronise(), "{env:?}");
          refused += 1;
        }
      }
    }
  }
  assert_eq!(refused, 5 * 2 * 2 * 3, "the product shrank");
}

// ---------------------------------------------------------------------------
// Requirement: only complete lines are committed
// ---------------------------------------------------------------------------

#[test]
fn only_complete_lines_are_committed() {
  // GIVEN a producer that has emitted a line with no terminator, after
  // one that had one.
  let mut region = region();
  let mut pending = Pending::new();
  pending.feed("finished\nunfinis");

  assert_eq!(pending.queued().len(), 1);
  assert!(pending.is_partial());
  assert_eq!(pending.partial(), "unfinis");

  // WHEN a frame is committed
  let (_, out) = commit(&mut region, Duration::ZERO, &mut pending, &block("x"));

  // THEN the unterminated line is not in it. Writing a frame into a
  // half-written line corrupts both.
  assert!(out.contains("finished\n"), "{out:?}");
  assert!(!out.contains("unfinis"), "{out:?}");

  // And it is still there to be finished, rather than dropped: task
  // 6.2's grace timer needs to be able to name what is stuck.
  assert_eq!(pending.partial(), "unfinis");
  pending.feed("hed\n");
  assert!(!pending.is_partial());
  assert_eq!(pending.queued()[0].as_str(), "unfinished\n");
}

#[test]
fn a_line_is_assembled_across_as_many_writes_as_it_takes() {
  // A producer's write boundaries are not line boundaries, which is the
  // whole reason this type exists rather than a `split('\n')` at the
  // call site.
  let mut pending = Pending::new();
  for chunk in ["a", "bc", "d\ne", "f\n"] {
    pending.feed(chunk);
  }
  let lines: Vec<&str> = pending
    .queued()
    .iter()
    .map(xi_live::LogLine::as_str)
    .collect();
  assert_eq!(lines, ["abcd\n", "ef\n"]);
  assert!(!pending.is_partial());
}

#[test]
fn a_carriage_return_is_part_of_the_line_and_not_a_terminator() {
  // CRLF output survives as CRLF, and a bare CR - which a progress bar
  // of the producer's own uses to overwrite its line - does not close a
  // line. xi never reinterprets another program's control codes.
  let mut pending = Pending::new();
  pending.feed("windows\r\n");
  pending.feed("50%\r100%");
  assert_eq!(pending.queued()[0].as_str(), "windows\r\n");
  assert_eq!(pending.queued().len(), 1);
  assert_eq!(pending.partial(), "50%\r100%");
}

#[test]
fn a_frame_with_nothing_to_say_still_redraws_the_block() {
  // No log lines, same block. The frame is still a whole transaction,
  // because the block's contents change without the log moving - a
  // spinner, an elapsed time - and a commit that skipped the redraw
  // would freeze it.
  let mut region = region();
  let mut pending = Pending::new();
  seed(&mut region, Duration::ZERO, &mut pending, &block("tick"));
  let (painted, out) = commit(
    &mut region,
    Duration::from_secs(1),
    &mut pending,
    &block("tock"),
  );
  assert_eq!(painted, Repaint::Written);
  assert_eq!(
    out,
    format!(
      "{SYNC_BEGIN}{HIDE_CURSOR}\r{ERASE_LINE}tock{SHOW_CURSOR}{SYNC_END}"
    )
  );
}

#[test]
fn a_block_row_can_never_contain_a_newline() {
  // `Pinned::rendered` is the only constructor and it splits on `\n`
  // itself, so the rows it yields are rows. A renderer's trailing
  // newline terminates its last row rather than adding an empty one; an
  // empty row the renderer actually drew is kept.
  assert_eq!(block("a\nb").rows(), ["a", "b"]);
  assert_eq!(block("a\nb\n").rows(), ["a", "b"]);
  assert_eq!(block("a\n\nb").rows(), ["a", "", "b"]);
  assert_eq!(block("a\nb\n").height(), 2);
  assert!(block("").is_empty());
  for drawn in ["a\nb", "a\nb\n", "a\n\nb", "one row"] {
    for row in block(drawn).rows() {
      assert!(!row.contains('\n'), "{row:?} in {drawn:?}");
    }
  }
}

#[test]
fn the_erase_matches_the_rows_the_last_frame_drew() {
  // The protocol's one piece of arithmetic. Off by one here walks the
  // block up or down the screen a row per frame, and every individual
  // frame looks correct while it happens.
  let mut region = region();
  let mut pending = Pending::new();
  // The third block is two rows after a four-row one, with no log
  // output to consume the two it freed, so the reservation stays at
  // four. That is height anchoring, and `bdd_safeguards.rs` owns the
  // argument; here it only has to be the number the erase then uses.
  for (second, (drawn, rows)) in [("a", 1_u16), ("a\nb\nc\nd", 4), ("a\nb", 4)]
    .iter()
    .enumerate()
  {
    let before = region.height();
    // A second apart, and advancing: the floor refuses a clock that
    // does not move forward, which is the subject of its own test and
    // would silently empty this one.
    let (_, out) = commit(
      &mut region,
      Duration::from_secs(second as u64),
      &mut pending,
      &block(drawn),
    );
    assert_eq!(
      out.matches(ERASE_LINE).count(),
      usize::from(before),
      "erasing {before} rows: {out:?}"
    );
    assert_eq!(
      out.matches(CURSOR_UP).count(),
      usize::from(before.saturating_sub(1)),
      "{out:?}"
    );
    assert_eq!(region.height(), *rows);
  }
}

// ---------------------------------------------------------------------------
// Requirement: repaint is floored
// ---------------------------------------------------------------------------

#[test]
fn a_fast_producer_does_not_drive_the_frame_rate() {
  // GIVEN a build emitting thousands of lines per second
  let mut region = region();
  let mut pending = Pending::new();
  let one = block("x");

  // WHEN frames are committed - one attempt per millisecond for a
  // second, which is a thousand attempts.
  let mut written = 0;
  let mut reached = 0;
  for millis in 0..1000_u64 {
    pending.feed(&format!("line {millis}\n"));
    let (painted, out) = commit(
      &mut region,
      Duration::from_millis(millis),
      &mut pending,
      &one,
    );
    if painted.wrote() {
      written += 1;
    }
    reached += out.matches("line ").count();
  }

  // THEN no more than one frame per `frame.interval`, which is 100ms:
  // ten in the second, plus the first, which is never made to wait.
  assert_eq!(written, 10, "frames written in one second");

  // Nothing was lost to the floor: every line the producer wrote either
  // reached the stream or is still queued for the next frame. A floor
  // that dropped output would also have passed the count above.
  assert_eq!(
    reached + pending.queued().len(),
    1000,
    "lines accounted for"
  );
  assert!(!pending.is_partial());
}

#[test]
fn a_floored_frame_writes_nothing_and_keeps_the_queue() {
  let mut region = region();
  let mut pending = Pending::new();
  let one = block("x");
  seed(&mut region, Duration::ZERO, &mut pending, &one);

  pending.feed("precious\n");
  let (painted, out) =
    commit(&mut region, Duration::from_millis(99), &mut pending, &one);
  assert_eq!(painted, Repaint::Floored);
  assert!(!painted.wrote());
  assert!(out.is_empty(), "{out:?}");
  assert_eq!(pending.queued().len(), 1);

  // The floor delays a frame; it never drops one.
  let (painted, out) =
    commit(&mut region, Duration::from_millis(100), &mut pending, &one);
  assert_eq!(painted, Repaint::Written);
  assert!(out.contains("precious\n"), "{out:?}");
}

#[test]
fn a_clock_that_goes_backwards_skips_the_frame_rather_than_tearing() {
  let mut region = region();
  let mut pending = Pending::new();
  let one = block("x");
  seed(&mut region, Duration::from_secs(10), &mut pending, &one);
  let (painted, out) =
    commit(&mut region, Duration::from_secs(1), &mut pending, &one);
  assert_eq!(painted, Repaint::Floored);
  assert!(out.is_empty());
}
