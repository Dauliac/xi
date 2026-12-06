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
//!
//! # Why this module declares its own [`Rgb`]
//!
//! `xi-design-primitive` has an `Rgb` already, and this is not an
//! oversight or a copy left behind by the tier split. It is the split's
//! load-bearing detail.
//!
//! The hermetic rule is that `xi-design-component` may name
//! `xi-design-semantic` and nothing below it. A crate graph enforces most
//! of that on its own, since `component`'s manifest does not list
//! `primitive` and naming it is `E0433`. The one move a crate graph cannot
//! see is a **re-export**: if `Ink::rgb` returned
//! `xi_design_primitive::Rgb`, then a renderer would reach a primitive
//! type through a path cargo permits, and the rule would be back to being
//! prose.
//!
//! So the channel triple a renderer receives is this tier's own, built
//! from the entry rather than borrowed from it. Ten duplicated lines buy a
//! boundary that holds without an allowlist, which is the trade the
//! `layer-reexport-leak` gate class (task 2.1) is written to keep.

use xi_design_primitive::Primitive;

/// A colour channel triple, as the tier above receives it.
///
/// Distinct from `xi_design_primitive::Rgb` on purpose: see the module
/// documentation. This one is an *answer*, reachable only off an [`Ink`]
/// that was already resolved; that one is an entry's field, one tier down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
  /// Red.
  pub r: u8,
  /// Green.
  pub g: u8,
  /// Blue.
  pub b: u8,
}

/// A colour that has been resolved all the way down from a component
/// token.
///
/// Carries the three forms a terminal might need and the palette entry's
/// name, which is what lets an audit say *which* primitive a value
/// resolved to without being able to name one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
  primitive: Primitive,
  is_hue:    bool,
}

impl Ink {
  /// Resolve a primitive. Crate-private: see the module documentation.
  pub(crate) const fn of(primitive: Primitive, is_hue: bool) -> Self {
    Self { primitive, is_hue }
  }

  /// The 24-bit value.
  #[must_use]
  pub const fn rgb(self) -> Rgb {
    let channels = self.primitive.rgb;
    Rgb {
      r: channels.r,
      g: channels.g,
      b: channels.b,
    }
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
  ///
  /// **Correct only where [`is_hue`](Self::is_hue) is true.** See that
  /// method; a renderer that emits this index for a recession level
  /// writes black on black or white on white, and which of the two
  /// depends on a ground nobody knew.
  #[must_use]
  pub const fn ansi_16(self) -> u8 {
    self.primitive.ansi_16
  }

  /// Whether this ink carries severity rather than recession.
  ///
  /// [`Intention::is_hue`](crate::Intention::is_hue)'s answer, carried
  /// down rather than recomputed, so the two cannot disagree. It is on
  /// [`Ink`] for exactly one caller and one question: whether
  /// [`ansi_16`](Self::ansi_16) is a *ground-correct* representation of
  /// this ink, which is what a renderer has to know when the ground is
  /// unknown.
  ///
  /// # Why the answer is not "yes, it is an index, indices are fine"
  ///
  /// An ANSI index is ground-correct for a hue because the reader's own
  /// theme defines what `red` is, and it is a question their
  /// configuration has already answered against their own background.
  /// Recession is not like that. It means *nearer the ground*, and
  /// indices 0 and 15 **are** the two grounds.
  ///
  /// Measured in `xi-design-primitive`'s palette: the light resolution
  /// lands `ink-1` and `ink-2` both on index 0, which is black, and the
  /// dark resolution lands them on 15 and 7, which are bright white and
  /// white. `ink-1` is body text. Emitting either set under an unknown
  /// ground makes body text invisible against one of the two grounds -
  /// the light set on a dark terminal, the dark set on the light CI log
  /// viewer the ground axis exists for - so the choice between the two
  /// resolutions is not the question. The question is whether an index
  /// is the right answer for a recession level at all, and it is not.
  ///
  /// So `xi-design-component`'s `sgr::inked` writes no colour sequence
  /// for a recession level under a capped depth, leaving the reader's own
  /// default foreground, which is the one ink whose relationship to the
  /// ground they have already configured. The four levels collapse to
  /// one; that is the Tier 0 compromise applied one tier up, and the same
  /// argument the palette already makes for `ink-3` and `ink-4`
  /// collapsing onto bright black.
  #[must_use]
  pub const fn is_hue(self) -> bool {
    self.is_hue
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
