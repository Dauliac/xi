//! Layer two: the intentions, which are what a component names.
//!
//! An [`Intention`] is a meaning with exactly one resolution per
//! [`Scheme`]. It is an opaque struct and not a `pub enum`, which is the
//! whole of task 4.1 in one decision: a call site cannot write
//! `Intention::Warning`, because there is no such path, so the only way
//! to obtain an intention is to name a component token and ask it for
//! one.
//!
//! > "A displayable may not name an intention directly ... emitting the
//! > intention at the call site is a failing check, not a style
//! > preference."
//!
//! Here it is not a check at all. It does not compile.
//!
//! # Five hues, and `help` and `info` are not among them
//!
//! `xi-output-tokens` fixes the hue count at four: danger, warning,
//! success, accent. `help` and `info` were measured at ΔE 0.4 under
//! deuteranopia simulation, which is not a separation, so both are ink
//! *levels* rather than hues. [`Intention::is_hue`] is the line, and
//! severity never rides on it alone: the glyph and the severity word
//! carry it at Tier 0 where there is no hue at all.

use xi_design_primitive::{
  AMBER_D,
  AMBER_L,
  ASH_100,
  ASH_300,
  ASH_500,
  ASH_700,
  CYAN_D,
  CYAN_L,
  GREEN_D,
  GREEN_L,
  GREY_400,
  GREY_500,
  GREY_700,
  GREY_900,
  Primitive,
  RED_D,
  RED_L,
  VIOLET_D,
  VIOLET_L,
};

use crate::{ink::Ink, scheme::Scheme};

/// The eight meanings, kept private so [`Intention`] has no public
/// variant to write at a call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Semantic {
  Danger,
  Warning,
  Success,
  Accent,
  InFlight,
  Ink1,
  Ink2,
  Ink3,
  Ink4,
}

/// A meaning that resolves exactly one palette entry per scheme.
///
/// Opaque by construction. Obtain one from
/// [`ComponentToken::intention`](crate::ComponentToken::intention) or
/// from a [`GlyphRole`](crate::GlyphRole); resolve it with
/// [`Intention::ink`].
///
/// Opaque *and* unnameable: the probes below name the spellings that
/// really exist, so they fail because the item is private rather than
/// because it is missing. A guard that tests a typo passes whatever the
/// visibility is.
///
/// ```compile_fail
/// // The meanings are `pub(crate)` constants: a call site cannot name
/// // one. (E0624: associated constant `WARNING` is private.)
/// let _ = xi_tokens::Intention::WARNING;
/// ```
///
/// ```compile_fail
/// // And the enumeration is private too, so a call site cannot reach a
/// // meaning by index either. (E0624.)
/// let _ = xi_tokens::Intention::ALL[1];
/// ```
///
/// ```compile_fail
/// // Nor by name through the checker's inventory: it hands out rows of
/// // text, never an `Intention`. (E0308.)
/// let row = xi_tokens::Intention::inventory()[1];
/// let _: xi_tokens::Intention = row;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Intention(Semantic);

impl Intention {
  pub(crate) const DANGER: Self = Self(Semantic::Danger);
  pub(crate) const WARNING: Self = Self(Semantic::Warning);
  pub(crate) const SUCCESS: Self = Self(Semantic::Success);
  pub(crate) const ACCENT: Self = Self(Semantic::Accent);
  pub(crate) const IN_FLIGHT: Self = Self(Semantic::InFlight);
  pub(crate) const INK_1: Self = Self(Semantic::Ink1);
  pub(crate) const INK_2: Self = Self(Semantic::Ink2);
  pub(crate) const INK_3: Self = Self(Semantic::Ink3);
  pub(crate) const INK_4: Self = Self(Semantic::Ink4);

  /// Every intention, in the order the reference document declares them.
  ///
  /// Crate-private, and that is the whole correction to a rule that was
  /// nearly prose again: enumeration plus a public `name()` *is*
  /// naming, one `.find()` away. A checker outside the crate gets
  /// [`Intention::inventory`] instead, which answers the same questions
  /// with text and hands back no meaning to attach to anything.
  pub(crate) const ALL: &'static [Self] = &[
    Self::DANGER,
    Self::WARNING,
    Self::SUCCESS,
    Self::ACCENT,
    Self::IN_FLIGHT,
    Self::INK_1,
    Self::INK_2,
    Self::INK_3,
    Self::INK_4,
  ];

  /// The intention's name, spelled as the reference document spells it.
  ///
  /// Crate-private with [`ALL`](Self::ALL), for the reason given there:
  /// a public name is a public selector.
  pub(crate) const fn name(self) -> &'static str {
    match self.0 {
      Semantic::Danger => "danger",
      Semantic::Warning => "warning",
      Semantic::Success => "success",
      Semantic::Accent => "accent",
      Semantic::InFlight => "in-flight",
      Semantic::Ink1 => "ink-1",
      Semantic::Ink2 => "ink-2",
      Semantic::Ink3 => "ink-3",
      Semantic::Ink4 => "ink-4",
    }
  }

  /// The layer as data, for a checker that has to ask questions *about*
  /// the intentions without being able to pick one.
  ///
  /// Every row is text and flags. Nothing here is an [`Intention`] and
  /// nothing here is an [`Ink`], so "find the warning row" answers
  /// "`p-amber-d`" and stops there: there is no value to hand to a
  /// renderer and no way back up into the layer. That is the difference
  /// between enumerating a vocabulary and speaking it.
  #[must_use]
  pub fn inventory() -> Vec<IntentionRow> {
    Self::ALL
      .iter()
      .map(|intention| {
        IntentionRow {
          name:      intention.name(),
          is_hue:    intention.is_hue(),
          recession: intention.recession(),
          light:     intention.ink(Scheme::Light).palette_name(),
          dark:      intention.ink(Scheme::Dark).palette_name(),
        }
      })
      .collect()
  }

  /// Whether this is one of the four semantic hues.
  ///
  /// `false` for the four ink levels. A surface that needs to know
  /// "is this carrying severity?" asks this and not the colour.
  #[must_use]
  pub const fn is_hue(self) -> bool {
    matches!(
      self.0,
      Semantic::Danger
        | Semantic::Warning
        | Semantic::Success
        | Semantic::Accent
        | Semantic::InFlight
    )
  }

  /// How recessed this intention is, from 1 (loudest) to 4 (quietest),
  /// or `None` for a hue.
  ///
  /// This is what lets a surface say "more recessed than the path above
  /// it" without naming a colour. The store-path rule is exactly that
  /// sentence, and it is the rule that stopped a store path wearing
  /// three inks across 28 occurrences, one of them brighter than the
  /// openable path beside it.
  #[must_use]
  pub const fn recession(self) -> Option<u8> {
    match self.0 {
      Semantic::Ink1 => Some(1),
      Semantic::Ink2 => Some(2),
      Semantic::Ink3 => Some(3),
      Semantic::Ink4 => Some(4),
      _ => None,
    }
  }

  /// Resolve to ink. This is the only direction that exists.
  ///
  /// [`is_hue`](Self::is_hue) travels with the entry, because a renderer
  /// handed an [`Ink`] has to know whether the entry's 16-colour index is
  /// a ground-correct representation of it and the answer is exactly this
  /// classification. Carried rather than recomputed: a second answer to
  /// "is this a hue" is a second answer, whichever is right.
  #[must_use]
  pub const fn ink(self, scheme: Scheme) -> Ink {
    Ink::of(self.primitive(scheme), self.is_hue())
  }

  /// The palette entry, which no caller outside this crate can hold.
  const fn primitive(self, scheme: Scheme) -> Primitive {
    match (self.0, scheme) {
      // `danger` against `in-flight` is the severity pair, and the two
      // schemes reached opposite answers for the same reason. On white a
      // darker ink has more contrast, so bead xi-4xit could buy the
      // separation `p-red-l` needed and improve contrast while doing it:
      // 0.3 -> 24.1 under tritanopia, 5.62:1 -> 11.63:1 on white. On
      // black the same move spends contrast, and bead xi-8k6m found no
      // candidate that clears 10 while keeping `p-red-d` above 7:1. The
      // dark pair therefore stays at 5.5 and is carried by the glyph and
      // the severity word. The frontier and the rejected options are at
      // `AMBER_D`.
      (Semantic::Danger, Scheme::Dark) => RED_D,
      (Semantic::Danger, Scheme::Light) => RED_L,
      // Violet, not amber. Amber belongs to `in-flight` below, and this
      // hue was admitted by measurement: see
      // openspec/changes/xi-ui-design-system-layers/measurement-fifth-hue.md
      (Semantic::Warning, Scheme::Dark) => VIOLET_D,
      (Semantic::Warning, Scheme::Light) => VIOLET_L,
      (Semantic::Success, Scheme::Dark) => GREEN_D,
      (Semantic::Success, Scheme::Light) => GREEN_L,
      // `accent` against `success` is the pair bead xi-t1kr measured at
      // 0.7 under tritanopia, which is not a separation. The fix was a
      // repaint one tier down and NOT a remapping here, because the
      // meaning was never wrong: `accent` is "which thing", `success` is
      // "it went well", and an operator needs both in one frame. It was
      // the value that was wrong. `p-cyan-d` now measures 11.2 against
      // `p-green-d` under the same simulation.
      //
      // Bead xi-4xit took its own measurement of the light pair rather
      // than copying the dark value across, and repainted `p-cyan-l` too:
      // 7.1 -> 10.9 at 24-bit and 9.3 -> 10.9 at `ansi_256`. That
      // measurement also turned up a collision no bead had named, because
      // it exists only at the tier `sgr.rs` emits: `accent` against
      // `warning` was 5.7 under deuteranopia, and is now 12.7. Both
      // numbers are at `CYAN_L`, with the candidates that were rejected.
      (Semantic::Accent, Scheme::Dark) => CYAN_D,
      (Semantic::Accent, Scheme::Light) => CYAN_L,
      // The hue an operator reads as "this is the thing working right
      // now", which is what every build tool they use spends amber on.
      (Semantic::InFlight, Scheme::Dark) => AMBER_D,
      (Semantic::InFlight, Scheme::Light) => AMBER_L,
      (Semantic::Ink1, Scheme::Dark) => ASH_100,
      (Semantic::Ink1, Scheme::Light) => GREY_900,
      (Semantic::Ink2, Scheme::Dark) => ASH_300,
      (Semantic::Ink2, Scheme::Light) => GREY_700,
      (Semantic::Ink3, Scheme::Dark) => ASH_500,
      (Semantic::Ink3, Scheme::Light) => GREY_500,
      (Semantic::Ink4, Scheme::Dark) => ASH_700,
      (Semantic::Ink4, Scheme::Light) => GREY_400,
    }
  }
}

/// One row of the intention layer, as text.
///
/// What a checker needs and a renderer cannot use: the name the
/// reference document spells, whether the meaning is a hue, how
/// recessed it is, and the palette entry it resolves under each scheme -
/// as a *name*, not as an [`Ink`]. No constructor anywhere turns a row
/// back into an [`Intention`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IntentionRow {
  name:      &'static str,
  is_hue:    bool,
  recession: Option<u8>,
  light:     &'static str,
  dark:      &'static str,
}

impl IntentionRow {
  /// The name the reference document spells.
  #[must_use]
  pub const fn name(self) -> &'static str {
    self.name
  }

  /// Whether this row is one of the four semantic hues.
  #[must_use]
  pub const fn is_hue(self) -> bool {
    self.is_hue
  }

  /// How recessed, from 1 to 4, or `None` for a hue.
  #[must_use]
  pub const fn recession(self) -> Option<u8> {
    self.recession
  }

  /// The palette entry this row resolves under one scheme, by name.
  #[must_use]
  pub const fn palette_name(self, scheme: Scheme) -> &'static str {
    match scheme {
      Scheme::Light => self.light,
      Scheme::Dark => self.dark,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Five since task 4.3, and the count is still a claim rather than an
  /// accident.
  ///
  /// `xi-output-tokens` fixed it at four, and the fourth was not the
  /// point: the point was that `help` and `info` measured at ΔE 0.4
  /// under deuteranopia, which is not a separation, so neither earned a
  /// hue. A fifth is admissible on exactly those terms, and this one was
  /// measured before it was added rather than argued for afterwards.
  ///
  /// `in-flight` takes amber. `warning` moved to the measured violet. The
  /// twenty-four distances and the five rejected candidates are in
  /// `openspec/changes/xi-ui-design-system-layers/measurement-fifth-hue.md`.
  #[test]
  fn there_are_exactly_five_hues() {
    let hues = Intention::ALL.iter().filter(|i| i.is_hue()).count();
    assert_eq!(hues, 5, "the intention layer defines exactly five hues");
    let levels = Intention::ALL
      .iter()
      .filter(|i| i.recession().is_some())
      .count();
    assert_eq!(levels, 4, "and four ink levels, which are not hues");
  }

  /// Scenario: amber is what is live, and warning is not amber.
  ///
  /// The operator's whole request, asserted on the palette entries
  /// rather than on prose: "the yellow is for things that are working".
  #[test]
  fn in_flight_is_amber_and_warning_is_not() {
    for scheme in [Scheme::Dark, Scheme::Light] {
      let live = Intention::IN_FLIGHT.ink(scheme).palette_name();
      let warn = Intention::WARNING.ink(scheme).palette_name();
      assert!(
        live.contains("amber"),
        "in-flight must read as amber under {scheme:?}, got {live}"
      );
      assert!(
        !warn.contains("amber"),
        "warning must have left amber under {scheme:?}, got {warn}"
      );
    }
  }

  #[test]
  fn no_two_intentions_resolve_the_same_entry() {
    for scheme in [Scheme::Dark, Scheme::Light] {
      for (index, left) in Intention::ALL.iter().enumerate() {
        for right in &Intention::ALL[index + 1..] {
          assert_ne!(
            left.ink(scheme).palette_name(),
            right.ink(scheme).palette_name(),
            "{} and {} land on one palette entry under {scheme:?}, so the two \
             meanings are indistinguishable",
            left.name(),
            right.name()
          );
        }
      }
    }
  }

  #[test]
  fn resolution_runs_one_way_only() {
    // The positive half of the compile_fail doctests: an intention
    // resolves an ink, and an ink carries no way back. `palette_name`
    // returns a name, which nothing accepts as an argument.
    let ink = Intention::ACCENT.ink(Scheme::Dark);
    assert_eq!(ink.palette_name(), "p-cyan-d");
  }
}
