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
  pub path_mode:           PathMode,
  /// The shortest store-hash prefix the session will resolve.
  ///
  /// A [`NonZeroUsize`], because a minimum of zero accepts the empty
  /// prefix, and the empty prefix matches every derivation there is.
  pub min_reference_chars: NonZeroUsize,
  /// How many log lines the recap reproduces above the first prompt.
  ///
  /// A [`NonZeroUsize`], so "recap nothing" is not a value: a prompt
  /// with no context above it is the defect the recap exists to remove,
  /// and a key that could be set to zero is a key that could restore it.
  /// Turning the recap off is not a budget of zero; it would be a
  /// different key, and there is deliberately not one.
  pub recap_lines:         NonZeroUsize,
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

  /// The default minimum store-hash prefix: eight characters.
  ///
  /// Argued rather than copied from git. A nix store hash is 32
  /// characters of base32, so eight of them are 40 bits. The catalogue
  /// a session resolves against is one build's derivations, a few
  /// thousand at the outside, and the chance that any two of three
  /// thousand share an eight-character prefix is about two in a
  /// million. The resolver still refuses when two do, so this number
  /// is not what prevents a collision; it is what stops the session
  /// teaching an operator that four characters were enough, in a
  /// session where they happened to be.
  ///
  /// Thirty-two would make a prefix useless, and a complete store path
  /// already serves the operator who wants to be exact.
  pub const MIN_REFERENCE_CHARS: NonZeroUsize = non_zero(8);
}

impl Default for DebugConfig {
  fn default() -> Self {
    Self {
      path_mode:           PathMode::default(),
      min_reference_chars: Self::MIN_REFERENCE_CHARS,
      recap_lines:         Self::RECAP_LINES,
    }
  }
}
