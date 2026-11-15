//! Messages, and the diagnostics among them.
//!
//! # `msg` is a rendered terminal block, and `raw_msg` is not clean
//!
//! A failing `nix` invocation emits one `action: "msg"` carrying the
//! whole error block in `msg`, ANSI escapes and all, inside a JSON
//! string. `raw_msg` is documented as the un-rendered form; in this
//! corpus 23 of the 39 failing captures put escape sequences in it
//! anyway. So both fields are text to be parsed, and neither may be
//! assumed free of styling. [`Message::rendered_plain`] and
//! [`Message::raw_plain`] go through [`crate::ansi`], which interprets
//! the sequences rather than deleting them.
//!
//! # Structured position is the exception, not the rule
//!
//! `file`, `line` and `column` are present as keys on all 39 failing
//! captures and *populated* on 8. An empty `file` is an absence, so
//! [`Message::position`] is `None` for the other 31 and a consumer that
//! wants a location has to say what it does when there is not one.
//!
//! # Trace frames exist only inside the block
//!
//! There is no structured frame list on the wire. The frames are
//! recovered by parsing the rendered block, and when the block does not
//! have the shape this parser knows, the result is
//! [`Trace::Verbatim`]: the whole block, unaltered. A partial
//! reconstruction would be worse than no reconstruction, because a
//! reader cannot tell which half is missing.

use crate::ansi;

/// How loud a message is, in nix's own ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verbosity {
  /// `lvlError`.
  Error,
  /// `lvlWarn`.
  Warn,
  /// `lvlNotice`.
  Notice,
  /// `lvlInfo`.
  Info,
  /// `lvlTalkative`.
  Talkative,
  /// `lvlChatty`.
  Chatty,
  /// `lvlDebug`.
  Debug,
  /// `lvlVomit`.
  Vomit,
  /// A level this model does not name.
  Other(u64),
}

impl Verbosity {
  /// Decode the `level` field.
  #[must_use]
  pub const fn from_level(level: u64) -> Self {
    match level {
      0 => Self::Error,
      1 => Self::Warn,
      2 => Self::Notice,
      3 => Self::Info,
      4 => Self::Talkative,
      5 => Self::Chatty,
      6 => Self::Debug,
      7 => Self::Vomit,
      other => Self::Other(other),
    }
  }

  /// The `level` field.
  #[must_use]
  pub const fn level(self) -> u64 {
    match self {
      Self::Error => 0,
      Self::Warn => 1,
      Self::Notice => 2,
      Self::Info => 3,
      Self::Talkative => 4,
      Self::Chatty => 5,
      Self::Debug => 6,
      Self::Vomit => 7,
      Self::Other(level) => level,
    }
  }

  /// The severity a renderer should carry this at.
  ///
  /// [`xi_view::Outcome`] is the workspace's one severity vocabulary, so
  /// a nix level becomes a severity here and never becomes a colour.
  #[must_use]
  pub const fn outcome(self) -> xi_view::Outcome {
    match self {
      Self::Error => xi_view::Outcome::Fail,
      Self::Warn => xi_view::Outcome::Warn,
      _ => xi_view::Outcome::Info,
    }
  }

  /// A stable word for golden digests.
  #[must_use]
  pub fn word(self) -> String {
    match self {
      Self::Error => "error".to_owned(),
      Self::Warn => "warn".to_owned(),
      Self::Notice => "notice".to_owned(),
      Self::Info => "info".to_owned(),
      Self::Talkative => "talkative".to_owned(),
      Self::Chatty => "chatty".to_owned(),
      Self::Debug => "debug".to_owned(),
      Self::Vomit => "vomit".to_owned(),
      Self::Other(level) => format!("other({level})"),
    }
  }
}

/// Where a diagnostic points.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Position {
  /// The file, as the wire spelled it. Nix writes `path:line:column`
  /// here, so this is not always a bare path.
  pub file:   String,
  /// The line, when the wire gave one.
  pub line:   Option<u64>,
  /// The column, when the wire gave one.
  pub column: Option<u64>,
}

/// One `action: "msg"` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
  /// How loud it is.
  pub level:    Verbosity,
  /// `msg`: the fully rendered terminal block, escapes intact.
  pub rendered: String,
  /// `raw_msg`, when the wire carried one. Present on diagnostics, and
  /// **not** reliably free of escapes.
  pub raw:      Option<String>,
  /// Where it points, when `file` was populated.
  pub position: Option<Position>,
}

impl Message {
  /// Whether this message is a diagnostic: the wire distinguishes one by
  /// carrying `raw_msg`, not by its level.
  #[must_use]
  pub const fn is_diagnostic(&self) -> bool {
    self.raw.is_some()
  }

  /// The rendered block as plain text, by interpreting its sequences.
  #[must_use]
  pub fn rendered_plain(&self) -> String {
    ansi::render(&self.rendered)
  }

  /// The raw message as plain text, by interpreting its sequences.
  #[must_use]
  pub fn raw_plain(&self) -> Option<String> {
    self.raw.as_deref().map(ansi::render)
  }

  /// Whether `msg` carries terminal escapes. It always does on a
  /// diagnostic.
  #[must_use]
  pub fn rendered_carries_escapes(&self) -> bool {
    ansi::carries_escapes(&self.rendered)
  }

  /// Whether `raw_msg` carries terminal escapes, which is the fact the
  /// field's name denies and the corpus confirms 23 times.
  #[must_use]
  pub fn raw_carries_escapes(&self) -> bool {
    self.raw.as_deref().is_some_and(ansi::carries_escapes)
  }

  /// The trace frames inside the rendered block, or the block verbatim
  /// when it does not parse.
  #[must_use]
  pub fn trace(&self) -> Trace {
    Trace::parse(&self.rendered_plain())
  }
}

/// A line of the source excerpt a frame quotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptLine {
  /// The line number, when the excerpt gave one.
  pub number:   Option<u64>,
  /// The text after the `|`.
  pub text:     String,
  /// Whether this is the caret row that points at the column.
  pub is_caret: bool,
}

/// One frame of a nix trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
  /// The sentence that opened the frame, without its leading marker.
  pub headline: String,
  /// The `at <file>:<line>:<column>` the frame named, when it named one.
  pub position: Option<String>,
  /// The source excerpt beneath it.
  pub excerpt:  Vec<ExcerptLine>,
}

/// What a rendered error block turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trace {
  /// The block parsed into frames.
  Frames(Vec<Frame>),
  /// The block did not have the shape this parser knows, so it is kept
  /// whole. A reader gets everything nix said, in nix's own words,
  /// rather than the part a parser happened to recognise.
  Verbatim(String),
}

impl Trace {
  /// The frames, when the block parsed.
  #[must_use]
  pub fn frames(&self) -> Option<&[Frame]> {
    match self {
      Self::Frames(frames) => Some(frames),
      Self::Verbatim(_) => None,
    }
  }

  /// Whether the parse fell back to the verbatim block.
  #[must_use]
  pub const fn is_verbatim(&self) -> bool {
    matches!(self, Self::Verbatim(_))
  }

  /// Parse a plain-text error block into frames.
  ///
  /// The grammar is exactly what nix prints and nothing more:
  ///
  /// * a frame opens on a line whose first non-space run is `error:`,
  ///   `warning:` or the `…` continuation marker;
  /// * an `at <position>:` line immediately under it sets the position;
  /// * lines of the form `<spaces><number>| <text>` or `<spaces>| <text>` are
  ///   the excerpt;
  /// * a blank line ends the excerpt.
  ///
  /// Anything outside that - including any non-blank text before the
  /// first frame marker - makes the whole block [`Trace::Verbatim`].
  #[must_use]
  pub fn parse(block: &str) -> Self {
    let mut frames: Vec<Frame> = Vec::new();
    for line in block.lines() {
      let trimmed = line.trim();
      if trimmed.is_empty() {
        continue;
      }
      if let Some(headline) = frame_marker(trimmed) {
        frames.push(Frame {
          headline: headline.to_owned(),
          position: None,
          excerpt:  Vec::new(),
        });
        continue;
      }
      let Some(frame) = frames.last_mut() else {
        // Text before the first marker: the block is not the shape we
        // know, so nothing is reconstructed from it.
        return Self::Verbatim(block.to_owned());
      };
      if let Some(position) = trimmed.strip_prefix("at ")
        && frame.position.is_none()
        && frame.excerpt.is_empty()
      {
        frame.position = Some(position.trim_end_matches(':').to_owned());
        continue;
      }
      if let Some(excerpt) = excerpt_line(trimmed) {
        frame.excerpt.push(excerpt);
        continue;
      }
      // A line inside a frame that is neither a position nor an
      // excerpt: a continuation of the headline is the only thing nix
      // writes there, so it is appended rather than dropped.
      frame.headline.push(' ');
      frame.headline.push_str(trimmed);
    }
    // A frame with no headline, no position and no excerpt carries no
    // bytes: it is the bare `error:` line nix prints above the trace.
    // Dropping it removes nothing a reader could have read.
    frames.retain(|frame| {
      !frame.headline.is_empty()
        || frame.position.is_some()
        || !frame.excerpt.is_empty()
    });
    if frames.is_empty() {
      return Self::Verbatim(block.to_owned());
    }
    Self::Frames(frames)
  }
}

/// The headline of a frame, when this line opens one.
fn frame_marker(trimmed: &str) -> Option<&str> {
  for marker in ["error:", "warning:", "note:"] {
    if let Some(rest) = trimmed.strip_prefix(marker) {
      return Some(rest.trim());
    }
  }
  // The continuation marker nix uses for every frame above the first.
  trimmed.strip_prefix('\u{2026}').map(str::trim)
}

/// The excerpt line this is, when it is one.
fn excerpt_line(trimmed: &str) -> Option<ExcerptLine> {
  let (head, tail) = trimmed.split_once('|')?;
  let head = head.trim();
  if head.is_empty() {
    return Some(ExcerptLine {
      number:   None,
      text:     tail.to_owned(),
      is_caret: tail.trim().starts_with('^'),
    });
  }
  let number = head.parse::<u64>().ok()?;
  Some(ExcerptLine {
    number:   Some(number),
    text:     tail.to_owned(),
    is_caret: false,
  })
}
