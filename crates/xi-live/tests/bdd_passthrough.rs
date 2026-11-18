//! Byte-exact passthrough of producer output, over a corpus rather than
//! over a hand-written line.
//!
//! Test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-live/spec.md`,
//! verbatim where there is one. The requirement covered here is the third
//! scenario of "The pinned block is redrawn by erase-and-rewrite":
//!
//! > **GIVEN** a build whose output contains terminal control codes
//! > **WHEN** its lines are written to the stream
//! > **THEN** they are passed through byte-exact, because xi never
//! > reinterprets another program's control codes
//!
//! # Why this needs a corpus and not a string literal
//!
//! `bdd_commit_protocol.rs` already asserts the two cases a literal can
//! state: a carriage return does not terminate a line, and a line is
//! assembled across as many writes as it takes. Both are true of
//! `"50%\r100%"`, and both would stay true of an implementation that
//! stripped every escape sequence on the way past, because a literal
//! written by the person writing the test contains exactly the control
//! codes that person thought of.
//!
//! So the input here is six real captures of nix's own output with its
//! ANSI intact, plus one synthetic file holding what nix never emits.
//! `tests/corpus/README.md` says where each came from and what the
//! seventh contains. The division matters: across all six real captures
//! every escape sequence is a CSI ending in `m` or `K`, so a corpus of
//! only those would let "byte-exact" pass while OSC, vertical motion,
//! private modes and the C0 controls went untested.
//!
//! # What "byte-exact" is asserted to mean
//!
//! Four separate claims, because an implementation can fail any one of
//! them while passing the other three:
//!
//! 1. **Unexamined.** No byte of a line is rewritten, normalised, cased,
//!    escaped, stripped or substituted.
//! 2. **Unbroken.** Nothing of xi's is inserted *inside* a line, or between two
//!    lines of one frame. The frame writes the queue as one contiguous run,
//!    which is what makes an SGR opened on one line and closed on the next
//!    behave the way the producer meant.
//! 3. **In order, exactly once.** A frame refused by the repaint floor or
//!    abandoned by the resize re-check must not lose a line, duplicate one, or
//!    reorder two.
//! 4. **On both paths.** A retired region appends; the lines it appends are the
//!    same bytes a live frame would have drawn.
//!
//! # The two limits, asserted rather than described
//!
//! Passthrough is a guarantee with consequences, and the consequences are
//! pinned here so they are a recorded property rather than a surprise:
//! `the_byte_claim_is_about_a_decoded_line` for the `str` boundary, and
//! `a_line_that_moves_the_cursor_up_is_passed_through_and_miscounted` for
//! the one producer construct this crate passes through and cannot count.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting on an exact byte stream must be allowed to \
            insist on it"
)]

use core::{cell::Cell, fmt, time::Duration};
use std::{fs, path::PathBuf};

use xi_design_semantic::{Capabilities, Environment, Measure, Motion};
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
// The corpus
// ---------------------------------------------------------------------------

/// Every capture, smallest first. `tests/corpus/README.md` says what each
/// one is for.
const CAPTURES: &[&str] = &[
  "s01-substitute-local.ansi",
  "c01-success.ansi",
  "b08-check-phase.ansi",
  "b03-compile-error.ansi",
  "x02-flake-check.ansi",
  "p03-insecure.ansi",
  "hostile-synthetic.ansi",
];

/// The six that are captures of a real producer, as against the seventh,
/// which is written.
const REAL: &[&str] = &[
  "s01-substitute-local.ansi",
  "c01-success.ansi",
  "b08-check-phase.ansi",
  "b03-compile-error.ansi",
  "x02-flake-check.ansi",
  "p03-insecure.ansi",
];

/// The written one, named once so the tests that need a control code nix
/// does not emit do not each spell the filename.
const SYNTHETIC: &str = "hostile-synthetic.ansi";

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

fn corpus(name: &str) -> String {
  let path = corpus_dir().join(name);
  fs::read_to_string(&path).unwrap_or_else(|why| {
    panic!("corpus capture {} is unreadable: {why}", path.display())
  })
}

// ---------------------------------------------------------------------------
// Scaffolding
// ---------------------------------------------------------------------------

/// A row that cannot occur in any capture, so a search for producer bytes
/// can never match the block by accident.
const SENTINEL: &str = "xi-live-pinned-block-sentinel";

const SYNC_BEGIN: &str = "\u{1b}[?2026h";
const SYNC_END: &str = "\u{1b}[?2026l";
const HIDE_CURSOR: &str = "\u{1b}[?25l";
const SHOW_CURSOR: &str = "\u{1b}[?25h";

/// A renderer that draws a fixed string, as in `bdd_commit_protocol.rs`.
struct Fixed(String);

impl Renderer for Fixed {
  fn render(&self, _view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    out.write_str(&self.0)
  }
}

fn block(drawn: &str) -> Pinned {
  Pinned::rendered(
    &Fixed(drawn.to_owned()),
    &View::report(ViewName::StatusReport, xi_view::Report::new()),
  )
}

/// A composer whose terminal never changes. The crate ships no such type
/// on purpose; see `src/terminal.rs`.
struct Steady(Pinned);

impl Steady {
  fn new() -> Self {
    Self(block(SENTINEL))
  }
}

impl Composer for Steady {
  fn terminal(&self) -> Terminal {
    Terminal::of(Measure::FALLBACK, 24)
  }

  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    self.0.clone()
  }
}

/// A composer whose terminal is a different width every time it is asked,
/// so the re-check never agrees with itself and the frame is abandoned.
struct NeverSettles(Cell<u16>);

impl NeverSettles {
  const fn new() -> Self {
    Self(Cell::new(40))
  }
}

impl Composer for NeverSettles {
  fn terminal(&self) -> Terminal {
    let width = self.0.get();
    self.0.set(width + 1);
    Terminal::of(Measure::columns(width), 24)
  }

  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    block(SENTINEL)
  }
}

/// Opened on a block of no rows, so it reserves none. This file is about
/// what happens to the producer's bytes, not about the plan; see
/// `bdd_opening.rs` for the reservation an open takes out.
fn fresh() -> Region {
  Unopened::new(Capabilities::detect(&Environment::tty("xterm-kitty")))
    .expect("a tty at Tier 2 may redraw")
    .open(&block(""))
}

fn commit(
  region: &mut Region,
  at: Duration,
  pending: &mut Pending,
  composer: &dyn Composer,
) -> (Repaint, String) {
  let mut out = String::new();
  let painted = region
    .commit(&mut out, at, pending, composer)
    .expect("a String accepts writes");
  (painted, out)
}

/// The capture's complete lines, terminators included, as `Pending` would
/// split them.
///
/// Spelled independently of the implementation, for the reason
/// `bdd_commit_protocol.rs` spells the escape sequences independently: a
/// helper that asked `Pending` what the lines were would agree with
/// `Pending` about a capture it had mangled.
fn complete_lines(capture: &str) -> Vec<&str> {
  capture
    .split_inclusive('\n')
    .filter(|part| part.ends_with('\n'))
    .collect()
}

/// What the capture has left over after its last terminator.
fn trailing_tail(capture: &str) -> &str {
  capture.rsplit_once('\n').map_or(capture, |(_, tail)| tail)
}

/// `capture`, in chunks of `chars` characters.
///
/// Characters and not bytes, because [`Pending::feed`] takes a `&str` and
/// a byte split would not compile - which is itself the limit
/// `the_byte_claim_is_about_a_decoded_line` records. A chunk of one still
/// cuts every escape sequence into its introducer, its parameters and its
/// final byte, which is the split that matters here.
fn chunked(capture: &str, chars: usize) -> Vec<&str> {
  assert!(chars > 0, "a chunk of no characters never terminates");
  let mut out = Vec::new();
  let mut start = 0;
  let mut taken = 0;
  for (index, _) in capture.char_indices() {
    if taken == chars {
      out.push(&capture[start..index]);
      start = index;
      taken = 0;
    }
    taken += 1;
  }
  if start < capture.len() {
    out.push(&capture[start..]);
  }
  out
}

/// Assert that `run` occurs in `stream` exactly once and that it starts
/// at or after `from`, returning where it ends.
///
/// Whole runs rather than a line at a time, deliberately. A per-line scan
/// has to ask how many times each line occurs, and a capture can hold one
/// line that is a suffix of another - `"  \n"` inside `"x  \n"` - so the
/// count is ambiguous and the assertion would be measuring the corpus
/// rather than the code. A run is the frame's whole queue, which is
/// unambiguous and is also the stronger claim: it fixes the order and the
/// adjacency of every line in it at once.
fn one_run_after(stream: &str, from: usize, run: &str, what: &str) -> usize {
  assert_eq!(
    stream.matches(run).count(),
    1,
    "{what}: the run is not in the stream exactly once"
  );
  let found = stream[from..]
    .find(run)
    .unwrap_or_else(|| panic!("{what}: the run is out of order"));
  from + found + run.len()
}

// ---------------------------------------------------------------------------
// The corpus is part of this crate
// ---------------------------------------------------------------------------

#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the captures are read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` and not under a
  // sibling crate. A test reading either passes in one dirty worktree
  // and aborts inside `nix flake check`, which builds from the git tree
  // with `lab/` outside its fileset.
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every capture is present and non-empty, because an absent one
  // would make its test vacuous rather than failing.
  for name in CAPTURES {
    assert!(!corpus(name).is_empty(), "corpus capture {name} is empty");
  }

  // AND every capture actually carries a control code. This is the guard
  // the file-exists check cannot be: a corpus of plain text would let
  // "control codes pass through unchanged" pass without ever carrying
  // one, which is the same false green as a `compile_fail` that fails on
  // a typo.
  for name in CAPTURES {
    let body = corpus(name);
    assert!(
      body.contains('\u{1b}'),
      "corpus capture {name} has no escape byte, so it tests nothing"
    );
  }
}

#[test]
fn the_synthetic_capture_covers_what_the_real_ones_do_not() {
  // The six real captures are nix, and nix sets colour and erases to end
  // of line. Every CSI in all six ends in `m` or `K`. If that ever stops
  // being true the seventh file may be redundant - and if the seventh
  // ever stops carrying the rest, the corpus has quietly narrowed to
  // what one producer happens to do.
  for name in REAL {
    for finaliser in finalisers(&corpus(name)) {
      assert!(
        matches!(finaliser, 'm' | 'K'),
        "{name} now carries a CSI ending in {finaliser:?}; the claim that the \
         real captures are colour and erase-line only has moved"
      );
    }
  }

  // The synthetic one carries vertical motion, absolute positioning,
  // erase-display, private modes and an intermediate byte, none of which
  // appears above.
  let hostile = corpus(SYNTHETIC);
  for sequence in [
    "\u{1b}[2A",     // cursor up, the miscounted case
    "\u{1b}[B",      // cursor down
    "\u{1b}[12;40H", // absolute position
    "\u{1b}[2J",     // erase display
    "\u{1b}[?25l",   // the producer hiding the cursor xi is hiding
    "\u{1b}[?1049h", // the alternate screen
    "\u{1b}[1 q",    // a CSI with an intermediate byte
    "\u{1b}]0;",     // OSC, BEL-terminated
    "\u{1b}]8;;",    // OSC, ST-terminated
    "\u{1b}7",       // save cursor, not a CSI at all
    "\u{1b}M",       // reverse index
    "\u{1b}#8",      // the DEC alignment pattern
    "\u{7}",         // BEL
    "\u{8}",         // BS
    "\u{b}",         // VT
    "\u{c}",         // FF
    "\u{0}",         // NUL
    "\u{7f}",        // DEL
    "\u{9b}",        // the decoded C1 CSI introducer
  ] {
    assert!(
      hostile.contains(sequence),
      "the synthetic capture no longer carries {sequence:?}, so the control \
       code it stood for is now untested"
    );
  }
}

#[test]
fn no_capture_ends_a_line_with_a_sequence_left_open() {
  // The second cost of passing through, and the evidence for the
  // position `src/lib.rs` takes on it.
  //
  // A producer line that ends with SGR still set bleeds its ink into the
  // block drawn after it, and this crate does not reset it: emitting
  // `CSI 0 m` of its own would be taking a position on what the
  // producer's bytes meant. That is defensible only because it does not
  // happen - so it is measured here rather than assumed in a comment,
  // and this fails if a capture is ever swapped for one that does.
  for name in CAPTURES {
    let capture = corpus(name);
    for (index, line) in capture.split('\n').enumerate() {
      assert!(
        !ends_with_ink_set(line),
        "{name} line {index} ends with SGR open, so the premise under 'What \
         passing through costs' in src/lib.rs no longer holds"
      );
    }
  }
}

/// Whether the last SGR sequence in `line` sets ink rather than clearing
/// it.
///
/// `CSI m`, `CSI 0 m` and `CSI 00 m` are the three spellings of a reset;
/// anything else leaves something set. Only SGR is tracked, because ink
/// is the only terminal state a line can leave behind that the block
/// drawn underneath would inherit.
fn ends_with_ink_set(line: &str) -> bool {
  let mut set = false;
  let bytes = line.as_bytes();
  let mut index = 0;
  while index + 1 < bytes.len() {
    if bytes[index] != 0x1B || bytes[index + 1] != b'[' {
      index += 1;
      continue;
    }
    let from = index + 2;
    let mut cursor = from;
    while cursor < bytes.len() && (0x20..=0x3F).contains(&bytes[cursor]) {
      cursor += 1;
    }
    if cursor < bytes.len() && bytes[cursor] == b'm' {
      let params = &line[from..cursor];
      set = !matches!(params, "" | "0" | "00");
    }
    index = cursor + 1;
  }
  set
}

/// The final byte of every CSI sequence in `text`.
///
/// The same scanner `bdd_commit_protocol.rs` uses, for the same reason it
/// is written out there: a CSI is `ESC [`, parameter and intermediate
/// bytes in `0x20..=0x3F`, then one final byte in `0x40..=0x7E`.
fn finalisers(text: &str) -> Vec<char> {
  let mut found = Vec::new();
  let bytes = text.as_bytes();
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

// ---------------------------------------------------------------------------
// Requirement: the pinned block is redrawn by erase-and-rewrite
// Scenario: producer bytes pass through unchanged
// ---------------------------------------------------------------------------

#[test]
fn producer_bytes_pass_through_unchanged() {
  for name in CAPTURES {
    // GIVEN a build whose output contains terminal control codes
    let capture = corpus(name);
    let lines = complete_lines(&capture);
    let mut region = fresh();
    let mut pending = Pending::new();
    pending.feed(&capture);

    // WHEN its lines are written to the stream
    let (painted, out) =
      commit(&mut region, Duration::ZERO, &mut pending, &Steady::new());
    assert_eq!(painted, Repaint::Written, "{name}");

    // THEN they are passed through byte-exact. The strongest statement
    // of that is one assertion, not a scan: the frame writes the whole
    // queue as a single contiguous run, so the concatenation of every
    // complete line must appear in the stream verbatim. A stream that
    // rewrote a byte, dropped a line, reordered two or slipped anything
    // of xi's between them fails this and nothing weaker catches all
    // four.
    let joined: String = lines.concat();
    if joined.is_empty() {
      // `c01` and `s01` are whole nix runs that never terminate a line:
      // the progress bar rewrites one row with CR. There is nothing to
      // pass through, which `a_capture_that_never_terminates_a_line`
      // states as its own case.
      assert!(lines.is_empty(), "{name}");
    } else {
      assert_eq!(
        out.matches(joined.as_str()).count(),
        1,
        "{name}: the queue is not one contiguous verbatim run in the stream"
      );
    }

    // AND the tail stayed behind: an unterminated line must not be
    // written into a frame.
    let tail = trailing_tail(&capture);
    assert!(
      !tail.is_empty(),
      "{name}: this corpus ends mid-line by design"
    );
    assert_eq!(pending.partial(), tail, "{name}");

    // A count and not an absence, which is the one thing in this file
    // that had to be learned from the corpus rather than reasoned out.
    // `x02`'s tail is `CR ESC[0m ESC[K CR ESC[K`, nix's idiom for
    // rewriting the progress row, and nix emits it again in the middle
    // of a line it *did* terminate. So the tail's bytes are legitimately
    // in the stream already, and `!out.contains(tail)` fails against a
    // correct implementation. What passthrough actually forbids is one
    // occurrence more than the committed queue holds.
    assert_eq!(
      out.matches(tail).count(),
      joined.matches(tail).count(),
      "{name}: the half-written tail reached the frame"
    );

    // AND the block is still the block: passthrough is about the
    // producer's rows, and xi's own row is drawn after them.
    assert!(
      out.ends_with(&format!("{SENTINEL}{SHOW_CURSOR}{SYNC_END}")),
      "{name}"
    );
  }
}

#[test]
fn the_queue_is_written_with_nothing_of_xi_s_between_two_lines() {
  // The sharpest consequence of "unbroken", and the one a per-line
  // `contains` would miss entirely. A producer that opens SGR on one
  // line and closes it on the next is relying on the two lines being
  // adjacent; an erase, a cursor move or a padding newline slipped
  // between them changes what the operator sees even though every line
  // arrived verbatim.
  let capture = corpus("b03-compile-error.ansi");
  let lines = complete_lines(&capture);
  assert!(lines.len() > 2, "this capture is supposed to be multi-line");

  let mut region = fresh();
  let mut pending = Pending::new();
  pending.feed(&capture);
  let (_, out) =
    commit(&mut region, Duration::ZERO, &mut pending, &Steady::new());

  // Between the first line's first byte and the last line's last byte
  // there is nothing but the lines themselves.
  let joined: String = lines.concat();
  let start = out
    .find(joined.as_str())
    .expect("the queue reached the stream");
  assert_eq!(&out[start..start + joined.len()], joined.as_str());

  // And the prelude really did run, so this is not passing by the frame
  // having written nothing else at all.
  assert!(out.starts_with(&format!("{SYNC_BEGIN}{HIDE_CURSOR}")));
}

#[test]
fn every_chunking_reassembles_the_same_bytes() {
  // A producer's write boundaries are not line boundaries and are not
  // sequence boundaries either: a pipe can cut `ESC[31;1m` into `ESC`,
  // `[31`, `;1m`. `Pending` must reassemble whatever it was handed into
  // exactly what was written, and the identity that says so is total:
  // every complete line, concatenated, plus the tail, equals the input.
  for name in CAPTURES {
    let capture = corpus(name);
    for chars in [1, 2, 3, 7, 64, 997, usize::MAX] {
      let mut pending = Pending::new();
      for chunk in chunked(&capture, chars) {
        pending.feed(chunk);
      }
      let mut rebuilt: String = pending
        .queued()
        .iter()
        .map(xi_live::LogLine::as_str)
        .collect();
      rebuilt.push_str(pending.partial());
      assert_eq!(
        rebuilt, capture,
        "{name} did not survive being fed in chunks of {chars} characters"
      );
    }
  }
}

#[test]
fn a_refused_frame_loses_no_producer_byte() {
  // GIVEN a run in which the floor refuses one frame and the resize
  // re-check abandons another. Both promise the queue is untouched, and
  // a promise about a queue is a promise about these bytes.
  let capture = corpus("x02-flake-check.ansi");
  let lines = complete_lines(&capture);
  assert!(lines.len() > 8, "this capture is supposed to be long");

  // Fed in four instalments, each ending on a line boundary so that no
  // tail is left to start the grace timer: this test is about the floor
  // and the re-check, and a retirement partway through would be a
  // different test passing under this name.
  let step = lines.len() / 4;
  let instalments: Vec<String> = (0..4)
    .map(|index| {
      let from = index * step;
      let to = if index == 3 { lines.len() } else { from + step };
      lines[from..to].concat()
    })
    .collect();

  let mut region = fresh();
  let mut pending = Pending::new();
  let steady = Steady::new();
  let unsettled = NeverSettles::new();
  let mut stream = String::new();

  // WHEN the frames are: written, floored, abandoned, written.
  pending.feed(&instalments[0]);
  let (first, out) = commit(&mut region, Duration::ZERO, &mut pending, &steady);
  assert_eq!(first, Repaint::Written);
  stream.push_str(&out);

  pending.feed(&instalments[1]);
  let (second, out) =
    commit(&mut region, Duration::from_millis(1), &mut pending, &steady);
  assert_eq!(second, Repaint::Floored, "the floor was supposed to refuse");
  assert!(out.is_empty(), "a floored frame writes nothing");
  stream.push_str(&out);

  pending.feed(&instalments[2]);
  let settled_at = Motion::FRAME_INTERVAL.get();
  let (third, out) = commit(&mut region, settled_at, &mut pending, &unsettled);
  assert_eq!(
    third,
    Repaint::Unsettled,
    "the re-check was supposed to give up"
  );
  assert!(out.is_empty(), "an abandoned frame writes nothing");
  stream.push_str(&out);

  pending.feed(&instalments[3]);
  let (fourth, out) = commit(&mut region, settled_at, &mut pending, &steady);
  assert_eq!(fourth, Repaint::Written);
  stream.push_str(&out);

  // THEN two frames carried what four instalments wrote, in order and
  // with nothing lost, duplicated or reordered. The refused frames
  // postponed bytes; neither consumed one.
  let after_first =
    one_run_after(&stream, 0, &instalments[0], "the first frame");
  let postponed: String = instalments[1..].concat();
  one_run_after(
    &stream,
    after_first,
    &postponed,
    "the frame after the refusals",
  );

  // And the whole capture is accounted for: the two runs together are
  // every complete line the producer wrote.
  assert_eq!(
    format!("{}{postponed}", instalments[0]),
    lines.concat(),
    "the instalments do not add up to the capture"
  );
  assert!(pending.queued().is_empty(), "the queue was not drained");
}

#[test]
fn a_retired_region_passes_the_same_bytes_through() {
  // The append path writes log lines with no block, no cursor movement
  // and no escape byte of its own. `bdd_safeguards.rs` asserts the "no
  // escape byte" half with plain lines, which cannot distinguish "this
  // crate emitted none" from "this crate stripped the producer's". With
  // a capture that is mostly escape sequences, the two come apart: the
  // output must be the producer's lines and *exactly* them.
  let capture = corpus(SYNTHETIC);
  let lines = complete_lines(&capture);

  let mut region = fresh();
  let mut pending = Pending::new();
  let steady = Steady::new();

  // Retire it the way the spec does, by outliving `partial.grace`.
  pending.feed("a line\nand half a l");
  let (opened, _) = commit(&mut region, Duration::ZERO, &mut pending, &steady);
  assert_eq!(opened, Repaint::Written);
  let past_grace = Motion::PARTIAL_GRACE.get() * 2;
  let (retiring, _) = commit(&mut region, past_grace, &mut pending, &steady);
  assert_eq!(retiring, Repaint::Appended);
  assert!(region.is_retired());

  // WHEN the producer's own output is written through the retired region
  let mut after = Pending::new();
  after.feed(&capture);
  let (painted, out) = commit(&mut region, past_grace * 2, &mut after, &steady);

  // THEN the stream is the lines and nothing else. Equality, not
  // containment: there is no room left for a byte of xi's.
  assert_eq!(painted, Repaint::Appended);
  assert_eq!(out, lines.concat(), "the append path is not byte-exact");
  assert_eq!(after.partial(), trailing_tail(&capture));
}

#[test]
fn a_capture_that_never_terminates_a_line_commits_nothing() {
  // Two of the six real captures are whole successful nix runs with no
  // `\n` in them at all: the progress bar rewrites one row with CR, and
  // the run ends with the row erased. Worth pinning because it is the
  // first thing a reader disbelieves, and because it is the real-world
  // instance of the case `Pending` exists for.
  for name in ["s01-substitute-local.ansi", "c01-success.ansi"] {
    let capture = corpus(name);
    assert!(
      !capture.contains('\n'),
      "{name} was supposed to have no newline"
    );

    let mut region = fresh();
    let mut pending = Pending::new();
    pending.feed(&capture);
    assert!(pending.queued().is_empty(), "{name}");
    assert_eq!(pending.partial(), capture, "{name}");

    // The frame still draws the block - there is always something to
    // say about the build - and carries no byte of the producer's.
    let (painted, out) =
      commit(&mut region, Duration::ZERO, &mut pending, &Steady::new());
    assert_eq!(painted, Repaint::Written, "{name}");
    assert!(out.contains(SENTINEL), "{name}");
    for shard in capture.split('\r').filter(|part| part.len() > 2) {
      assert!(!out.contains(shard), "{name}: {shard:?} reached the frame");
    }
  }
}

// ---------------------------------------------------------------------------
// The two limits of the claim
// ---------------------------------------------------------------------------

#[test]
fn the_byte_claim_is_about_a_decoded_line() {
  // This crate is `str`-shaped end to end, because every renderer below
  // the facade writes into a `core::fmt::Write`. So producer output has
  // already been decoded before it reaches `Pending::feed`, and the
  // claim is "every byte of a decoded line survives unexamined", not
  // "every byte the producer wrote".
  //
  // The C1 CSI introducer makes the difference visible rather than
  // described. On the wire it is the single byte 0x9B. Here it is
  // U+009B, which is two bytes of UTF-8 - so the stream this crate
  // writes is already not byte-for-byte the stream the producer wrote,
  // and saying so is the honest form of the guarantee.
  let capture = corpus(SYNTHETIC);
  let introducer = '\u{9b}';
  assert!(capture.contains(introducer));
  assert_eq!(
    introducer.len_utf8(),
    2,
    "the decoded C1 CSI is two bytes here"
  );
  assert_eq!(
    "\u{9b}".as_bytes(),
    &[0xC2, 0x9B],
    "which is the pair the producer's single 0x9B became upstream"
  );

  // What this crate then guarantees is that those two bytes are the two
  // bytes it writes: whatever the decode did, nothing here does more.
  let line = complete_lines(&capture)
    .into_iter()
    .find(|line| line.contains(introducer))
    .expect("the synthetic capture carries a C1 introducer on its own line");

  let mut region = fresh();
  let mut pending = Pending::new();
  pending.feed(line);
  pending.feed("\u{1b}[K");
  let (_, out) =
    commit(&mut region, Duration::ZERO, &mut pending, &Steady::new());
  assert_eq!(out.matches(line).count(), 1, "the decoded line was altered");
}

#[test]
fn a_line_that_moves_the_cursor_up_is_passed_through_and_miscounted() {
  // The consequence of never reinterpreting, stated as a test so that it
  // is a known property rather than a bug report.
  //
  // `Region::occupancy` counts a queued line as one screen row. A line
  // that wraps occupies more, which is safe: the frame overshoots the
  // bottom and the terminal clamps an overshoot by scrolling, so the
  // cursor still comes to rest on the bottom row. A line carrying
  // `ESC[2A` occupies *fewer*, and that is the unsafe direction - the
  // block finishes above the bottom and stays there.
  //
  // xi does not detect it. Detecting it means scanning the producer's
  // bytes to classify them, which is the thing the requirement forbids
  // in as many words, and no requirement authorises a fifth retirement
  // reason. So the two halves asserted here are: the bytes go through
  // untouched, and the region's arithmetic is identical to what it would
  // have been for an ordinary line. Both are true, and the second is the
  // cost of the first.
  let moving = "\u{1b}[2Abuilding [2/7] cursor moved up two rows\u{1b}[0m\n";
  assert!(
    corpus(SYNTHETIC).contains(moving),
    "this line is the corpus's"
  );
  let ordinary = "building [2/7] an ordinary line of just about that size\n";

  let framing = |line: &str| {
    let mut region = fresh();
    let mut pending = Pending::new();
    let steady = Steady::new();
    pending.feed(line);
    let (first, out) =
      commit(&mut region, Duration::ZERO, &mut pending, &steady);
    assert_eq!(first, Repaint::Written);
    assert_eq!(
      out.matches(line).count(),
      1,
      "the line was altered: {line:?}"
    );

    // The next frame's erase is the region's own statement of how many
    // rows it believes it drew. Reading it off the stream rather than
    // off `height()` is deliberate: it is what the terminal is told.
    let reserved = region.height();
    let (second, next) = commit(
      &mut region,
      Motion::FRAME_INTERVAL.get(),
      &mut pending,
      &steady,
    );
    assert_eq!(second, Repaint::Written);
    (reserved, next)
  };

  let (moved_rows, moved_erase) = framing(moving);
  let (plain_rows, plain_erase) = framing(ordinary);

  assert_eq!(
    moved_rows, plain_rows,
    "the region accounted for the cursor motion, which would mean it had read \
     the producer's bytes"
  );
  assert_eq!(
    moved_erase, plain_erase,
    "the frame after a cursor-up line is not byte-identical to the frame \
     after an ordinary one, so something here is interpreting"
  );
}
