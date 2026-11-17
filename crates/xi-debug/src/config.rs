//! What a debug session was configured to do.
//!
//! One struct, one key per thing the session is allowed to decide
//! differently, and nothing in it is a colour, a glyph or a width: those
//! belong to a renderer, and this crate cannot name one.
//!
//! The TOML surface, the flag that pairs with each key, and the refusal
//! of a key nobody declared are task 11.5's work. What is here is the
//! typed value the session reads.

use core::num::NonZeroUsize;

use crate::inject::PathMode;

/// A non-zero literal, as a value rather than as an unwrap.
///
/// `NonZeroUsize::new(12).unwrap()` costs a `clippy::unwrap_used`, which
/// this workspace denies, and `expect` costs the same argument one word
/// further on. A literal that is not zero cannot be `None`, so the
/// fallback is unreachable rather than wrong.
const fn non_zero(n: usize) -> NonZeroUsize {
  match NonZeroUsize::new(n) {
    Some(value) => value,
    None => NonZeroUsize::MIN,
  }
}

/// How a debug session behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugConfig {
  /// Where the session's `PATH` comes from.
  ///
  /// A named mode rather than a boolean, because a third one is
  /// plausible and a boolean would have to be replaced rather than
  /// extended. See [`PathMode`].
  pub path_mode:   PathMode,
  /// How many log lines the recap reproduces above the first prompt.
  ///
  /// A [`NonZeroUsize`], so "recap nothing" is not a value: a prompt
  /// with no context above it is the defect the recap exists to remove,
  /// and a key that could be set to zero is a key that could restore it.
  /// Turning the recap off is not a budget of zero; it would be a
  /// different key, and there is deliberately not one.
  pub recap_lines: NonZeroUsize,
}

impl DebugConfig {
  /// The default recap budget.
  ///
  /// Twelve, and the number is argued rather than inherited. Nix's own
  /// `log-lines = 25` is a budget against the *log*; this one is a
  /// budget against the *screen*, because what sits below it is a
  /// prompt. Twelve leaves the session's own state block and the prompt
  /// visible on a twenty-four row terminal, and the full log is one
  /// command away in every case.
  pub const RECAP_LINES: NonZeroUsize = non_zero(12);
}

impl Default for DebugConfig {
  fn default() -> Self {
    Self {
      path_mode:   PathMode::default(),
      recap_lines: Self::RECAP_LINES,
    }
  }
}
