//! Which resolution of the palette applies.
//!
//! # Why this is semantic and not primitive
//!
//! [`Scheme`] lived in `xi-design-semantic`' `palette.rs`, one tier below where
//! it belongs, and the tier split is what made the misplacement visible.
//!
//! A primitive is a value with no meaning. A scheme is not a value at all:
//! it is the *input to a resolution*, the argument that decides which of
//! two entries an intention lands on. `xi-design-primitive` holds the two
//! entries a scheme chooses between and has no type that knows it is being
//! chosen from, which is the property that keeps that tier free of
//! meaning. Putting `Scheme` there would have made the bottom tier aware
//! of its own selection, and a tier that knows why it is being read is no
//! longer raw.
//!
//! It also has to be nameable by a renderer, because a renderer is what
//! knows the operator's ground. That makes it the one kind of type that
//! must sit in the middle tier: reachable from above, deciding something
//! below.

/// Which resolution of the palette applies.
///
/// The document resolves its intentions twice: once for a light page and
/// once for the dark consoles. A terminal has the same two cases, so the
/// scheme is an input to resolution rather than a second set of
/// intentions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scheme {
  /// Dark ground. The consoles' own resolution, and xi's default.
  Dark,
  /// Light ground.
  ///
  /// `xi-output-tokens` records that this one **cannot pass**: red,
  /// amber and green are not mutually separable under deuteranopia on a
  /// light ground at any saturation, "and the mitigation is structural
  /// rather than chromatic". That mitigation is the glyph and the
  /// severity word, which every surface carries anyway.
  Light,
}
