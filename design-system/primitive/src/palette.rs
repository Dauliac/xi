//! Tier one: the palette, and the only place a colour value is written.
//!
//! A [`Primitive`] is a raw colour with a name and no meaning. It is `pub`
//! here, where it was `pub(crate)` in `xi-design-semantic`, and the guarantee
//! is unchanged because the boundary moved outward with it: the tier that
//! resolves a primitive is now a *crate* that names this one, and the tier
//! that renders is a crate that does not. `xi-design-component`'s manifest
//! does not list `xi-design-primitive`, so naming [`AMBER_D`] from a
//! renderer is `E0433`, an unresolved crate, rather than a visibility
//! error. That is a stronger stop than `pub(crate)` ever was: a
//! visibility error is a property of one crate's source, and an
//! unresolved crate is a property of the build graph.
//!
//! The companion half of the guarantee is not here and cannot be. It is
//! that `xi-design-semantic` must not re-export these types, and a
//! re-export is the one move a crate graph cannot see, so the
//! `layer-reexport-leak` gate class checks it from outside. `Ink` carries
//! its own channel triple for exactly that reason rather than handing back
//! an [`Rgb`].
//!
//! The reference document had this rule in prose for three passes and
//! broke it in 166 places.
//!
//! # What is deliberately missing
//!
//! **Grounds.** The reference document carries `--ground`, `--surface`,
//! `--rule` and `--console`, because an HTML page owns its background. A
//! terminal does not: the background belongs to the operator, and a token
//! crate that picked one would be fighting a theme it cannot see. So the
//! palette here is the ink half of the document's palette, and the
//! omission is a decision rather than an oversight.
//!
//! **A scheme.** The `Scheme` enum used to live in this file and has moved
//! up into `xi-design-semantic`. A scheme is not a raw value: it is the
//! input to a resolution, which makes it semantic. This tier holds the two
//! entries a scheme chooses between and does not know that it is being
//! chosen from.

/// A colour channel triple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
  /// Red.
  pub r: u8,
  /// Green.
  pub g: u8,
  /// Blue.
  pub b: u8,
}

impl Rgb {
  /// Build a triple.
  const fn new(r: u8, g: u8, b: u8) -> Self {
    Self { r, g, b }
  }
}

/// One palette entry: a name, a colour, and the two approximations a
/// terminal that cannot take 24-bit colour needs.
///
/// Reachable only from the tier directly above. See the module
/// documentation for why that is now a manifest fact rather than a
/// visibility one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Primitive {
  /// The entry's name, spelled as the reference document spells it.
  pub name:     &'static str,
  /// The 24-bit value.
  pub rgb:      Rgb,
  /// Nearest entry in the 256-colour cube.
  pub ansi_256: u8,
  /// Nearest entry in the 16-colour set.
  ///
  /// Lossy, and the loss is stated rather than hidden: `ink-3` and
  /// `ink-4` both land on bright black, so two recession levels collapse
  /// into one. That is survivable precisely because severity never rides
  /// on hue alone - the glyph and the severity word carry it - which is
  /// the same argument that lets Tier 0 carry the whole message.
  pub ansi_16:  u8,
}

impl Primitive {
  const fn new(
    name: &'static str,
    rgb: Rgb,
    ansi_256: u8,
    ansi_16: u8,
  ) -> Self {
    Self {
      name,
      rgb,
      ansi_256,
      ansi_16,
    }
  }
}

// -- the four hues -----------------------------------------------------

// Bead xi-4xit, and the light half of the pair bead xi-8k6m could not fix
// in the dark scheme. This was `#C62828` / 124, and against `AMBER_L` it
// measured **0.3** CIEDE2000 under tritanopia and **6.3** under
// deuteranopia: on a light terminal a reader without S cones saw one
// colour where the layer had decided "this failed" and "this is running".
// That is a *severity* pair, which is worse than the identity pair
// xi-t1kr fixed.
//
// Why the light scheme could be fixed where the dark one cannot: the
// trade runs the other way round. Separating this pair costs lightness,
// and on a white ground a darker ink has MORE luminance contrast, not
// less. So the move that is unaffordable at `RED_D` (every candidate
// there falls under 4.7:1, see the note at `AMBER_D`) is free here:
// 5.62:1 on white becomes **11.63:1**, which makes `danger` the loudest
// hue in the light scheme rather than the third quietest. It had been
// quieter than `warning`.
//
// Measured, floor-preserving (a pair that cleared 10 still clears it, a
// pair already under did not get worse), at every tier:
//
//   tier       | danger/in-flight trit | deut  | contrast on white
//   24-bit     | 0.3  -> 24.1          | 6.3  -> 24.7 | 5.62 -> 11.63
//   `ansi_256` | 10.5 -> 34.4          | 19.4 -> 36.1 |
//   `ansi_16`  | unchanged: 1 is 1     |              |
//
// The `ansi_16` entry does not move, and that is the tier coherence
// argument rather than an omission: xterm's colour 1 *is* `#800000`, so
// the 24-bit value was the outlier and this one agrees with the
// approximation it has always carried.
pub const RED_L: Primitive =
  Primitive::new("p-red-l", Rgb::new(0x78, 0x00, 0x10), 52, 1);
pub const RED_D: Primitive =
  Primitive::new("p-red-d", Rgb::new(0xFF, 0x6B, 0x6B), 203, 9);
pub const AMBER_L: Primitive =
  Primitive::new("p-amber-l", Rgb::new(0xB2, 0x6A, 0x00), 136, 3);
// Bead xi-8k6m, measured and deliberately NOT repainted. `AMBER_D`
// against `RED_D` is 5.5 CIEDE2000 under tritanopia at 24-bit and 5.8 at
// `ansi_256`: an operator without S cones cannot tell a failing build
// from a running one by hue. It is the worst pair in the dark scheme and
// it is a severity pair.
//
// It stays because every way out costs more than it buys, and the search
// was exhaustive rather than impressionistic. Tritanopia discards the
// blue-yellow axis, which is the only axis red and amber differ on, so
// the separation has to be bought with lightness, as it was for
// `CYAN_D`. Here there is nowhere to spend it:
//
// * **Darken `RED_D`.** Over the whole red sector, ZERO candidates clear 10
//   against this entry at both wire tiers while keeping 7:1 on black. The best
//   that clears 10 at all sits at 4.65:1, down from 7.57:1, and `danger` is the
//   last ink in the palette that should get quieter.
// * **Lighten `AMBER_D`.** This works, and the frontier is the finding: every
//   candidate that clears 10 has a hue angle of 97.5 or more, which is a yellow
//   and not an amber, at a normal-vision distance of at least 18.7 from this
//   entry. The cheapest of them puts `in-flight` at 16.85:1 on black against
//   this entry's 11.77:1, which would make the running build the second-loudest
//   thing on the screen, louder than the error beside it. It also spends the
//   one decision an operator actually asked for: amber is what is live.
// * **Remap.** `warning` already moved off amber for the fifth hue; moving
//   `in-flight` too would leave the palette with no amber at all.
//
// What makes it survivable, and this is a mitigation rather than a fix:
// the glyph channel DOES carry the distinction. `outcome-failed` and
// `outcome-in-flight` are different characters, the tier floor puts the
// outcome's word beside the mark, and `ansi_16` separates them at 16.1
// because xterm 9 and 11 are a red and a yellow. The pair is
// indistinguishable in the colour channel of the two richest tiers, and
// in no other channel.
//
// Pinned by `bdd_hue_separation.rs` so that a later repaint of either
// entry has to retake the measurement.
pub const AMBER_D: Primitive =
  Primitive::new("p-amber-d", Rgb::new(0xFF, 0xB3, 0x40), 215, 11);
pub const GREEN_L: Primitive =
  Primitive::new("p-green-l", Rgb::new(0x1F, 0x8A, 0x56), 29, 2);
pub const GREEN_D: Primitive =
  Primitive::new("p-green-d", Rgb::new(0x3D, 0xDC, 0x97), 79, 10);
// Bead xi-4xit. The same defect xi-t1kr fixed in the dark scheme, on the
// scheme nobody measured when the fifth hue was admitted. This was
// `#0B6EA8` / 25, and `success` against `accent` measured **7.1** under
// tritanopia at 24-bit and **9.3** at `ansi_256`.
//
// It also carried a second collision that the dark scheme does not have
// and that no bead had named, because it only exists at the tier
// `sgr.rs` emits: xterm 25 against `VIOLET_L`'s xterm 92 measured **5.7**
// under *deuteranopia*. `accent` and `warning` were one colour for the
// commonest form of colour blindness on every non-repl surface. Finding
// it is the whole argument for measuring both tiers rather than the
// 24-bit one.
//
// Chosen the way `CYAN_D` was. Of every value that clears 10 against
// every other entry at BOTH wire tiers under all four vision models and
// preserves the floors, this is the one that stays in the blue family it
// already was (hue 262 against the incumbent's 264), keeps `accent`
// inside the hue band's own contrast range on white rather than becoming
// as loud as an ink level, and leaves `ansi_16` on 6 so that tier is
// byte-identical to what shipped.
//
// The search is narrow and worth recording as such: over the whole
// 256-colour cube, restricted to a blue with at least 4.5:1 on white and
// no floor regression, **exactly one** entry clears 10 against
// `GREEN_L` under tritanopia, and it is 24. The incumbent 25 sits at
// 9.3. Deeper navies (17, 18) score far better, 19.5 and 14.2, and were
// rejected because at 18.0:1 and 15.6:1 on white `accent` would be
// louder than `ink-1`; a muted slate (60) scores 15.8 and was rejected
// because its `ansi_16` approximation is 5, which is `VIOLET_L`'s, so a
// 16-colour terminal would paint `accent` and `warning` the same byte.
//
//   tier       | success/accent trit | accent/warning deut
//   24-bit     | 7.1 -> 10.9         | 10.6 -> 11.3
//   `ansi_256` | 9.3 -> 10.9         | 5.7  -> 12.7
//   `ansi_16`  | unchanged           | unchanged
//
// 10.9 and not more: that is what the cube affords, and it is recorded
// as the achieved number rather than rounded up, so a later drop to 10.4
// fails `bdd_hue_separation.rs` instead of eroding quietly.
//
// Reproduce with `just measure-hues`, which reads this file.
pub const CYAN_L: Primitive =
  Primitive::new("p-cyan-l", Rgb::new(0x00, 0x62, 0x94), 24, 6);

// Bead xi-t1kr, and a repaint rather than a nudge. This was `#5AD8FF`, a
// pale sky blue, and under a tritanopia simulation it sat 0.7 CIEDE2000
// from `GREEN_D`: an operator without S cones could not tell `accent`
// from `success`. The bytes a renderer actually writes were worse than
// the 0.7 suggests. `xi-design-component`'s `sgr.rs` emits
// `38;5;{ansi_256}` and nothing else, so what shipped was xterm 81
// against xterm 79, and those measure 0.0 apart: the same colour.
//
// Tritanopia discards the blue-yellow axis, which is the only axis green
// and cyan differ on, so the separation has to be bought with lightness
// instead. It is: 0.7 -> 11.2 at 24-bit, 0.0 -> 12.3 at `ansi_256`,
// 0.0 -> 28.8 at `ansi_16`.
//
// Chosen under four constraints at once rather than picked for looking
// right. Of every candidate that clears 10 at BOTH the 24-bit and the
// `ansi_256` tier - the second is the one on the wire, and three
// brighter teals clear the first while failing the second - this is the
// one with the largest minimum separation against every other entry
// (11.2, which is the fixed pair itself, so nothing is tighter than the
// thing being fixed), and it does not erode the violet-against-cyan
// pair that measurement-fifth-hue.md calls the binding constraint. That
// pair improves, 11.8 -> 13.2 under deuteranopia.
//
// The price is luminance contrast and it is not hidden: 12.70:1 on black
// becomes 7.90:1. That clears WCAG AA for body text on every dark ground
// this palette is used against, and it stays above `RED_D`'s 7.57:1, so
// `accent` is quieter than it was without becoming the quietest hue.
// Buying chromatic discriminability with contrast is a real trade; no
// candidate in the cyan family holds both, because every entry above
// 8.1:1 that separates is a lavender, which collides with `VIOLET_D`.
//
// What this does NOT fix: dark tritanopia `danger` against `in-flight`
// stays at 5.5, and the light scheme is worse still. Those are named as
// scenarios in design-system/semantic/tests/bdd_hue_separation.rs so
// that this entry cannot be read as "the dark palette clears 10".
//
// Reproduce, with the tool measurement-fifth-hue.md names:
//   measure_hue_separation.py red=FF6B6B amber=FFB340 green=3DDC97 \
//     cyan=00B0B8 violet=B388FF
pub const CYAN_D: Primitive =
  Primitive::new("p-cyan-d", Rgb::new(0x00, 0xB0, 0xB8), 37, 6);

// The fifth hue, admitted by measurement rather than chosen. `warning`
// resolves it, because `in-flight` took amber: an operator reading a
// running build reads amber as the thing working right now.
//
// Violet because deuteranopia and protanopia preserve the blue-yellow
// axis, and amber, green, red and cyan already occupy four of the five
// regions along it. Measured, these two clear CIEDE2000 10 against all
// four incumbents under deuteranopia, protanopia AND tritanopia; the
// binding pair in both schemes is violet against cyan, at 11.8 dark and
// 10.6 light. Five candidates per scheme were rejected first, one of
// them (#FF79C6) only under tritanopia, at 0.9 against red.
//
// The numbers, the rejects and the method:
// openspec/changes/xi-ui-design-system-layers/measurement-fifth-hue.md
pub const VIOLET_L: Primitive =
  Primitive::new("p-violet-l", Rgb::new(0x6D, 0x28, 0xD9), 92, 5);
pub const VIOLET_D: Primitive =
  Primitive::new("p-violet-d", Rgb::new(0xB3, 0x88, 0xFF), 141, 13);

// -- the four recession levels, light ----------------------------------

pub const GREY_900: Primitive =
  Primitive::new("p-grey-900", Rgb::new(0x0F, 0x1A, 0x18), 233, 0);
pub const GREY_700: Primitive =
  Primitive::new("p-grey-700", Rgb::new(0x2C, 0x3A, 0x36), 236, 0);
pub const GREY_500: Primitive =
  Primitive::new("p-grey-500", Rgb::new(0x5F, 0x6D, 0x6A), 59, 8);
pub const GREY_400: Primitive =
  Primitive::new("p-grey-400", Rgb::new(0x8A, 0x9A, 0x96), 245, 8);

// -- the four recession levels, dark (the consoles' own) ---------------

pub const ASH_100: Primitive =
  Primitive::new("p-ash-100", Rgb::new(0xEE, 0xF4, 0xF2), 255, 15);
pub const ASH_300: Primitive =
  Primitive::new("p-ash-300", Rgb::new(0xB9, 0xC6, 0xC2), 252, 7);
pub const ASH_500: Primitive =
  Primitive::new("p-ash-500", Rgb::new(0x7E, 0x8D, 0x89), 245, 8);
pub const ASH_700: Primitive =
  Primitive::new("p-ash-700", Rgb::new(0x55, 0x63, 0x5F), 240, 8);

/// Every entry, which is what makes "no primitive is reachable from
/// outside" checkable from inside.
///
/// Test-only, and that is the point rather than an oversight: nothing in
/// the resolution path needs to enumerate the palette, so a constant
/// that existed outside `cfg(test)` would be a handle on the layer the
/// crate is built to keep unreachable.
#[cfg(test)]
pub const PALETTE: &[Primitive] = &[
  RED_L, RED_D, AMBER_L, AMBER_D, GREEN_L, GREEN_D, CYAN_L, CYAN_D, VIOLET_L,
  VIOLET_D, GREY_900, GREY_700, GREY_500, GREY_400, ASH_100, ASH_300, ASH_500,
  ASH_700,
];

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_entry_is_named_once() {
    for (index, entry) in PALETTE.iter().enumerate() {
      assert!(
        entry.name.starts_with("p-"),
        "{} is not spelled as a palette entry",
        entry.name
      );
      for other in &PALETTE[index + 1..] {
        assert_ne!(entry.name, other.name, "duplicate palette entry");
      }
    }
  }

  #[test]
  fn the_two_recession_ladders_descend() {
    // A ladder whose rungs are not ordered is not a ladder. Light ink
    // starts dark and gets lighter; dark ink starts light and gets
    // darker. Both move monotonically, because "ink-4 is more recessed
    // than ink-3" has to be true of the values and not only of the names.
    let light = [GREY_900, GREY_700, GREY_500, GREY_400];
    let dark = [ASH_100, ASH_300, ASH_500, ASH_700];
    let luma = |p: Primitive| {
      u32::from(p.rgb.r) + u32::from(p.rgb.g) + u32::from(p.rgb.b)
    };
    for pair in light.windows(2) {
      assert!(
        luma(pair[0]) < luma(pair[1]),
        "light ink must recede upward"
      );
    }
    for pair in dark.windows(2) {
      assert!(
        luma(pair[0]) > luma(pair[1]),
        "dark ink must recede downward"
      );
    }
  }
}
