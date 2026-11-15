//! A resolved colour, and the only thing a renderer is ever handed.
//!
//! [`Ink`] is the output of the intention layer, not an input to it.
//! There is no public constructor: the single way to obtain one is
//! [`Intention::ink`](crate::Intention::ink), which is the chain
//! `component -> intention -> primitive` arriving at its end. A renderer
//! that wanted to invent an ink has nothing to invent it with.
//!
//! What is *not* here is as deliberate: no escape sequence, no `Display`
//! that emits one, and no `Style`. An escape byte in this crate would be
//! a renderer smuggled into the token layer, and
//! `tests/bdd_manifest_discipline.rs` fails the build on one.

use crate::palette::{Primitive, Rgb};

/// A colour that has been resolved all the way down from a component
/// token.
///
/// Carries the three forms a terminal might need and the palette entry's
/// name, which is what lets an audit say *which* primitive a value
/// resolved to without being able to name one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
  primitive: Primitive,
}

impl Ink {
  /// Resolve a primitive. Crate-private: see the module documentation.
  pub(crate) const fn of(primitive: Primitive) -> Self {
    Self { primitive }
  }

  /// The 24-bit value.
  #[must_use]
  pub const fn rgb(self) -> Rgb {
    self.primitive.rgb
  }

  /// The nearest entry in the 256-colour cube.
  #[must_use]
  pub const fn ansi_256(self) -> u8 {
    self.primitive.ansi_256
  }

  /// The nearest entry in the 16-colour set.
  ///
  /// Lossy, and knowingly: two recession levels collapse onto bright
  /// black. Tier 0 already has to carry the whole message with no colour
  /// at all, so a tier that carries most of it is not a regression.
  #[must_use]
  pub const fn ansi_16(self) -> u8 {
    self.primitive.ansi_16
  }

  /// The name of the palette entry this resolved to.
  ///
  /// A name is not a resolution: nothing can be built from it. It exists
  /// so a checker can state which primitive a component ended at, which
  /// is the Rust form of `audit_tokens.py` reading the computed style.
  #[must_use]
  pub const fn palette_name(self) -> &'static str {
    self.primitive.name
  }
}
