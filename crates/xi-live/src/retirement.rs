//! Why a region stopped being one, and why it never starts again.
//!
//! > "When the terminal is narrower than the block's minimum, the region
//! > MUST retire for the remainder of the run rather than wrap into
//! > nonsense."
//!
//! Four reasons and one outcome. The outcome is append-only: complete
//! log lines keep reaching the stream, the block is gone, and no escape
//! byte is written again for the rest of the run.
//!
//! # Why this is not an error type
//!
//! It implements [`Display`](core::fmt::Display) and deliberately not
//! [`Error`](core::error::Error). A retirement is not a failure of the
//! run: the build carries on, the log carries on, and the exit code is
//! untouched. That is the same distinction the live specification draws
//! for a stall - "the exit code is success, because the build may simply
//! have been slow" - and an `Error` here would invite a `?` at a call
//! site that would turn a cosmetic degradation into a non-zero exit.
//!
//! The contrast worth naming is [`Refusal`](xi_design_semantic::Refusal), which
//! *is* an `Error`: refusing a string that cannot be aligned is a
//! question with a right answer the caller must handle. Retiring is a
//! decision already taken.
//!
//! # Why the reason is kept rather than discarded
//!
//! The region exposes it through
//! [`Region::retirement`](crate::Region::retirement). A region that has
//! silently become append-only and a region that was never allowed to
//! exist look identical from the outside, and the two want different
//! things said about them: the first is worth one line of explanation to
//! an operator wondering where the block went, the second is the CI case
//! and wants nothing said at all.

use core::{fmt, time::Duration};

/// Why a region retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Retirement {
  /// A row of the block needs more display columns than the terminal
  /// has.
  TooNarrow {
    /// Display columns the widest row needs.
    needed:    usize,
    /// Display columns the terminal has.
    available: u16,
  },
  /// The block would occupy every row of the terminal, leaving none for
  /// the log to scroll through.
  TooShort {
    /// Rows the block occupies.
    needed:    u16,
    /// Rows the terminal has.
    available: u16,
  },
  /// The terminal doubles ambiguous-width characters, so every
  /// box-drawing character in the block doubles at once.
  AmbiguityDoubles,
  /// A line stayed unterminated for longer than `partial.grace`.
  PartialLine {
    /// The grace that elapsed.
    grace: Duration,
  },
}

impl fmt::Display for Retirement {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::TooNarrow { needed, available } => {
        write!(
          f,
          "the block needs {needed} columns and the terminal has {available}, \
           so the live region retired rather than wrap every row"
        )
      },
      Self::TooShort { needed, available } => {
        write!(
          f,
          "the block needs {needed} of the terminal's {available} rows, \
           leaving none for the log, so the live region retired"
        )
      },
      Self::AmbiguityDoubles => {
        f.write_str(
          "the terminal doubles ambiguous characters, so the live region \
           retired rather than misaligning every row at once",
        )
      },
      Self::PartialLine { grace } => {
        write!(
          f,
          "a line stayed unterminated for {}ms, so the live region cleared \
           and reverted to append-only rather than draw a frame into half a \
           line",
          grace.as_millis()
        )
      },
    }
  }
}
