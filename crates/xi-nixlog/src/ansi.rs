//! Plain text recovered by **interpreting** a terminal stream, never by
//! deleting escape bytes.
//!
//! # Why deleting bytes is wrong
//!
//! `nix` draws its progress block by overdrawing: it writes a transient
//! line, returns the cursor to column zero with a carriage return, erases
//! the line, and writes the next one on top. The bytes of
//! `logs/e01-syntax-error/human.ansi` begin, verbatim:
//!
//! ```text
//! \r ESC[0m ESC[K \r copying "/home/.../flake" to the store ESC[0m ESC[K \r ESC[K ESC[31;1m error:
//! ```
//!
//! A consumer that deletes the escape sequences and lets the carriage
//! return move the cursor still has the transient line in its buffer, so
//! `error:` lands on top of `copying` and six characters of it survive:
//!
//! ```text
//! error:g "/home/juliendauliac/...
//! ```
//!
//! That is the `error:g /home/...` artifact the lab measured. The escape
//! that would have removed the leftover - `ESC[K`, erase-in-line - is the
//! one the naive strip deleted. The defect is not in the stripping, it is
//! in treating a *command* as decoration.
//!
//! # What this module does instead
//!
//! It runs a small line-oriented terminal: a buffer of lines, each a
//! character vector plus a cursor column, and it *executes* the handful of
//! sequences nix actually emits. The behaviour is the behaviour of
//! `lab/nix-error-dx/harness/clean.py`, which is the reference that
//! produced every `human.txt` in the corpus, and
//! `tests/bdd_ansi_interpretation.rs` holds all 44 of those pairs as the
//! oracle.
//!
//! | sequence         | meaning                   | effect here                      |
//! | ---------------- | ------------------------- | -------------------------------- |
//! | `ESC[K`, `ESC[0K`| erase to end of line      | truncate at the cursor           |
//! | `ESC[1K`         | erase to start of line    | blank the cells before it        |
//! | `ESC[2K`         | erase the whole line      | clear the buffer, cursor to zero |
//! | `ESC[<n>G`       | cursor to absolute column | move the cursor, capped          |
//! | `ESC[<n>A/F`     | cursor up / previous line | drop the lines it climbs over    |
//! | `\r`             | carriage return           | cursor to column zero            |
//! | `\b`             | backspace                 | cursor back one                  |
//! | `\t`             | tab                       | spaces to the next multiple of 8 |
//! | SGR, OSC, others | colour, titles, sync      | no effect on the plain text      |
//!
//! Lines a cursor-up climbs over are *transient by construction*: they are
//! the progress block being redrawn, and keeping them would reproduce the
//! same leftovers from the other direction.
//!
//! # Why the absolute column is capped
//!
//! `ESC[<n>G` names a column and nothing in the wire format bounds `n`.
//! The next printable character pads every cell up to it, so fifteen
//! bytes of *builder* output - `ESC[4000000000G` and one letter - would
//! ask for sixteen gigabytes. That is not a hypothetical path: a failed
//! derivation's own log lines are embedded verbatim in the `msg` of the
//! diagnostic nix emits, and `tests/corpus/b01-exit-one` carries exactly
//! such an embedding, so the bytes this module interprets are written by
//! a derivation the operator did not author.
//!
//! A column is therefore clamped to [`MAX_COLUMN`]. No terminal is that
//! wide, no capture in the corpus moves the cursor to a non-zero column
//! at all, and a stream that asks for more is describing a screen that
//! does not exist.

/// The character an escape sequence starts with.
///
/// This names a byte the interpreter *recognises* in a stream somebody
/// else wrote, never one it emits. Every use below is a comparison
/// against input - [`match_csi`], [`match_osc`], [`match_short_escape`],
/// [`carries_escapes`] - and every output of this module ([`render`],
/// [`plain_text`], [`plain_bytes`], [`naive_strip`]) is plain text by
/// construction, because [`TerminalLine::put`] only ever stores ordinary
/// characters.
///
/// So the `formatting-outside-layers` byte the arch gate records against
/// this file is a false positive, and it is recorded here rather than
/// ported: that class already requires the CSI introducer after a
/// `\x1b`, and does not after a `\u{1b}`. A lone ESC with no introducer
/// is a parser's input token, not ink. Asking the facade for it would
/// make a tier-2 crate the authority on byte recognition, which is worse
/// than the finding, so the narrowing belongs in the class rather than
/// in this parser.
const ESC: char = '\u{1b}';
/// The character that terminates an OSC string in its short form.
const BEL: char = '\u{7}';
/// The column a tab stop lands on a multiple of.
const TAB_WIDTH: usize = 8;
/// The furthest column an *absolute* cursor move is honoured to.
///
/// Padding is the only amplifying operation this module has: one escape
/// of a dozen bytes can ask for one cell per unit of a `u64`. Writing
/// characters is not amplifying, so this clamps the jump rather than the
/// line, and a line longer than this is still written in full.
///
/// Four thousand ninety six is past any terminal that exists and three
/// orders of magnitude past the widest line in the corpus (563 cells).
const MAX_COLUMN: usize = 4096;

/// One terminal line: the characters on it and where the cursor is.
#[derive(Debug, Clone, Default)]
struct TerminalLine {
  /// The cells, as characters. Gaps are padded with spaces on write.
  cells:  Vec<char>,
  /// The cursor's zero-based column.
  cursor: usize,
}

impl TerminalLine {
  /// Write one character at the cursor, padding any gap with spaces, and
  /// advance. This is an *overwrite*, which is the whole point: it is how
  /// a redrawn line replaces the one under it.
  fn put(&mut self, ch: char) {
    while self.cells.len() <= self.cursor {
      self.cells.push(' ');
    }
    if let Some(cell) = self.cells.get_mut(self.cursor) {
      *cell = ch;
    }
    self.cursor += 1;
  }

  /// `ESC[0K`.
  fn erase_to_end(&mut self) {
    self.cells.truncate(self.cursor.min(self.cells.len()));
  }

  /// `ESC[1K`. Blanks the cells *before* the cursor, matching the
  /// reference implementation rather than the strictest reading of the
  /// standard; the corpus never distinguishes the two.
  fn erase_to_start(&mut self) {
    let end = self.cursor.min(self.cells.len());
    if let Some(prefix) = self.cells.get_mut(..end) {
      for cell in prefix {
        *cell = ' ';
      }
    }
  }

  /// `ESC[2K`.
  fn erase_all(&mut self) {
    self.cells.clear();
    self.cursor = 0;
  }

  /// The line as text, with trailing padding removed.
  fn text(&self) -> String {
    let joined: String = self.cells.iter().collect();
    joined.trim_end().to_owned()
  }
}

/// The lines so far plus the one being written.
///
/// Split in two so that "the current line" is a value rather than an index
/// into a vector that might be empty: there is no state in which this
/// screen has no current line, so no accessor here can fail.
#[derive(Debug, Default)]
struct Screen {
  /// Lines already terminated by a newline.
  prior:   Vec<TerminalLine>,
  /// The line the cursor is on.
  current: TerminalLine,
}

impl Screen {
  /// Start a new line below the current one.
  fn newline(&mut self) {
    let finished = core::mem::take(&mut self.current);
    self.prior.push(finished);
  }

  /// Climb `count` lines, discarding each one climbed over.
  ///
  /// The lines a cursor-up passes are the progress block about to be
  /// redrawn. Keeping them would leave exactly the leftovers this module
  /// exists to remove.
  fn climb(&mut self, count: usize) {
    for _ in 0..count {
      let Some(previous) = self.prior.pop() else {
        break;
      };
      self.current = previous;
    }
  }

  /// The rendered text: every line, newline separated.
  fn finish(&self) -> String {
    let mut out = String::new();
    for line in &self.prior {
      out.push_str(&line.text());
      out.push('\n');
    }
    out.push_str(&self.current.text());
    out
  }
}

/// A parsed control sequence introducer.
struct Csi {
  /// The parameter bytes, unsplit.
  params:     String,
  /// The final byte, which selects the command.
  final_byte: char,
}

impl Csi {
  /// The numeric parameters, in order. Non-numeric parameters are dropped,
  /// which is what the reference implementation does.
  fn numbers(&self) -> Vec<usize> {
    self
      .params
      .split(';')
      .filter(|part| {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
      })
      .filter_map(|part| part.parse().ok())
      .collect()
  }

  /// The first numeric parameter, defaulting to zero.
  fn first(&self) -> usize {
    self.numbers().first().copied().unwrap_or(0)
  }
}

/// Match `ESC [ <params> <intermediates> <final>` at `at`.
fn match_csi(chars: &[char], at: usize) -> Option<(Csi, usize)> {
  if chars.get(at) != Some(&ESC) || chars.get(at + 1) != Some(&'[') {
    return None;
  }
  let mut cursor = at + 2;
  let params_start = cursor;
  while chars
    .get(cursor)
    .is_some_and(|c| c.is_ascii_digit() || *c == ';' || *c == '?')
  {
    cursor += 1;
  }
  let params: String = chars.get(params_start..cursor)?.iter().collect();
  while chars.get(cursor).is_some_and(|c| (' '..='/').contains(c)) {
    cursor += 1;
  }
  let final_byte = *chars.get(cursor)?;
  if !('@'..='~').contains(&final_byte) {
    return None;
  }
  Some((Csi { params, final_byte }, cursor + 1 - at))
}

/// Match an operating-system-command string at `at`, returning its length.
///
/// An unterminated OSC is *not* matched, so it falls through to the
/// single-character escape rule exactly as the reference regex does.
fn match_osc(chars: &[char], at: usize) -> Option<usize> {
  if chars.get(at) != Some(&ESC) || chars.get(at + 1) != Some(&']') {
    return None;
  }
  let mut cursor = at + 2;
  loop {
    match chars.get(cursor) {
      Some(&BEL) => return Some(cursor + 1 - at),
      Some(&ESC) => {
        return (chars.get(cursor + 1) == Some(&'\\')).then(|| cursor + 2 - at);
      },
      Some(_) => cursor += 1,
      None => return None,
    }
  }
}

/// Match a two-character escape such as `ESC M`, returning its length.
fn match_short_escape(chars: &[char], at: usize) -> Option<usize> {
  if chars.get(at) != Some(&ESC) {
    return None;
  }
  let next = *chars.get(at + 1)?;
  (('@'..='Z').contains(&next) || ('\\'..='_').contains(&next)).then_some(2)
}

/// Apply one control sequence to the screen.
fn apply(screen: &mut Screen, csi: &Csi) {
  match csi.final_byte {
    'K' => {
      match csi.first() {
        0 => screen.current.erase_to_end(),
        1 => screen.current.erase_to_start(),
        _ => screen.current.erase_all(),
      }
    },
    'G' => {
      // `(first or 1) - 1`, the reference implementation's off-by-one,
      // and then clamped: see `MAX_COLUMN`.
      let column = csi.first().saturating_sub(1).min(MAX_COLUMN);
      screen.current.cursor = column;
    },
    'A' | 'F' => {
      screen.climb(csi.first().max(1));
      if csi.final_byte == 'F' {
        screen.current.cursor = 0;
      }
    },
    // SGR colour, cursor hide and show, synchronised-update markers and
    // everything else have no effect on the plain text.
    _ => {},
  }
}

/// Render a terminal stream the way a terminal would, then read the
/// characters back out.
///
/// Trailing blank lines are kept; [`plain_text`] is the spelling that
/// normalises them.
#[must_use]
pub fn render(input: &str) -> String {
  let chars: Vec<char> = input.chars().collect();
  let mut screen = Screen::default();
  let mut at = 0_usize;

  while at < chars.len() {
    if let Some((csi, length)) = match_csi(&chars, at) {
      apply(&mut screen, &csi);
      at += length;
      continue;
    }
    if let Some(length) = match_osc(&chars, at) {
      at += length;
      continue;
    }
    if let Some(length) = match_short_escape(&chars, at) {
      at += length;
      continue;
    }
    let Some(&ch) = chars.get(at) else {
      break;
    };
    match ch {
      '\n' => screen.newline(),
      '\r' => screen.current.cursor = 0,
      '\t' => {
        let stop = TAB_WIDTH - (screen.current.cursor % TAB_WIDTH);
        for _ in 0..stop {
          screen.current.put(' ');
        }
      },
      '\u{8}' => {
        screen.current.cursor = screen.current.cursor.saturating_sub(1);
      },
      other => screen.current.put(other),
    }
    at += 1;
  }

  screen.finish()
}

/// The plain text of a terminal stream: [`render`], with the trailing
/// blank lines a progress block leaves behind collapsed to exactly one
/// newline.
///
/// This is byte-for-byte what `harness/clean.py` writes, which is what
/// every `human.txt` in `tests/corpus/` contains.
#[must_use]
pub fn plain_text(input: &str) -> String {
  let mut out = render(input).trim_end_matches('\n').to_owned();
  out.push('\n');
  out
}

/// The plain text of raw capture bytes, decoding as UTF-8 and replacing
/// anything that is not.
#[must_use]
pub fn plain_bytes(input: &[u8]) -> String {
  plain_text(&String::from_utf8_lossy(input))
}

/// Whether a string carries a terminal escape at all.
///
/// Used to state a fact about the corpus rather than to decide anything:
/// 23 of the 39 failing captures put escapes in `raw_msg`, the field whose
/// name promises they are not there.
#[must_use]
pub fn carries_escapes(input: &str) -> bool {
  input.contains(ESC)
}

/// What a consumer gets by deleting escape bytes instead of executing
/// them, kept here so the defect is a *measurable* value rather than a
/// story in a comment.
///
/// The carriage return is honoured, because a stripper that dropped it too
/// would be a different and even worse bug; what is missing is only the
/// erase-in-line command. That one omission is what produces
/// `error:g "/home/...`.
#[must_use]
pub fn naive_strip(input: &str) -> String {
  let chars: Vec<char> = input.chars().collect();
  let mut screen = Screen::default();
  let mut at = 0_usize;
  while at < chars.len() {
    if let Some((_, length)) = match_csi(&chars, at) {
      at += length;
      continue;
    }
    if let Some(length) = match_osc(&chars, at) {
      at += length;
      continue;
    }
    if let Some(length) = match_short_escape(&chars, at) {
      at += length;
      continue;
    }
    let Some(&ch) = chars.get(at) else {
      break;
    };
    match ch {
      '\n' => screen.newline(),
      '\r' => screen.current.cursor = 0,
      other => screen.current.put(other),
    }
    at += 1;
  }
  screen.finish()
}
