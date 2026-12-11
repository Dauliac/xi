//! The five molecules: several atoms in a fixed order, owned by the
//! molecule.
//!
//! > "A molecule owns the order and spelling of its atoms, so a call site
//! > cannot vary them. This is the layering rule made unrepresentable
//! > rather than merely checked."
//!
//! `⏸ 24 deps remain` is not one thing and it is not four things either.
//! It is a glyph, a count, a unit and a label in one order, and writing
//! it as four adjacent things is what let it wear four different inks
//! across one page. So [`Remaining`] holds the count and the unit, and
//! the *shape* - which part comes first, which glyph leads it, which
//! intention the whole thing takes - is [`Remaining::PARTS`], a constant.
//! There is no parameter for it.
//!
//! # A molecule's atoms are documented, not marked
//!
//! [`Part`] exists so a reader and a checker can both see what a molecule
//! is made of. It is not a per-atom styling hook: the molecule carries
//! one token and its parts carry none, "because the molecule owns their
//! presentation and marking each would triple the markup while buying
//! nothing".
//!
//! # Why an elision is a molecule and not a seventh primitive
//!
//! It owns no alignment, no wrapping and no tier fallback. Tested against
//! the level rule it is a molecule, which is why the layout primitives
//! are six and not seven.

use core::time::Duration;

use xi_view::{Elision, ElisionReason, Unit};

use crate::{component::ComponentToken, glyph::GlyphRole};

/// One part of a molecule, in the order the molecule fixes.
///
/// Carries no ink. See the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
  /// A glyph, named by what it means.
  Glyph(GlyphRole),
  /// How many.
  Count,
  /// Of what.
  Unit,
  /// The word that says what the count is doing.
  Label,
  /// An explicit `+` or `-`.
  Sign,
  /// A duration.
  Duration,
  /// The flag word a label carries.
  Flag,
  /// The thing being qualified.
  Name,
  /// The rule between a name and its target.
  Separator,
  /// What the name resolves to.
  Target,
}

/// Several atoms in a fixed order, bound to one component token.
pub trait Molecule {
  /// The token this molecule always resolves.
  const TOKEN: ComponentToken;
  /// The parts, in order. Fixed: there is no call site that can vary
  /// them.
  const PARTS: &'static [Part];

  /// The token this molecule always resolves.
  #[must_use]
  fn token(&self) -> ComponentToken {
    Self::TOKEN
  }

  /// The parts, in order.
  #[must_use]
  fn parts(&self) -> &'static [Part] {
    Self::PARTS
  }
}

/// What was left out, how much, and why.
///
/// Named `ElidedCount` and not `Elision` because `xi_view::Elision` is
/// the *model* this resolves - a crate that depends on both would
/// otherwise have to alias one of them, which is the vocabulary split
/// reappearing as a naming split. The component class is still
/// `mol-elision`.
///
/// Built from the facade's [`Elision`], which already makes a silent cap
/// unrepresentable: the count is a `NonZeroUsize` and the reason is not
/// optional. Nothing here re-litigates that - and nothing here drops it
/// either. The reason is carried across the boundary, because a
/// guarantee is only as strong as the last type in the chain, and this
/// is the type a renderer actually holds. Without it "capped at 5",
/// "all pending" and "`--all` shows them" all render identically.
///
/// [`PARTS`](Molecule::PARTS) has no slot for it, because the reference
/// design's row for `mol-elision` has none: the reason belongs in the
/// sentence the *component* writes around the molecule, not inside the
/// molecule's fixed order. [`reason`](Self::reason) is what that
/// component consults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElidedCount {
  omitted: usize,
  unit:    Unit,
  reason:  ElisionReason,
}

impl ElidedCount {
  /// Resolve the facade's elision, saying what the omitted things were.
  #[must_use]
  pub fn of(model: &Elision, unit: Unit) -> Self {
    Self {
      omitted: model.omitted(),
      unit,
      reason: model.reason().clone(),
    }
  }

  /// How many were dropped.
  #[must_use]
  pub const fn omitted(&self) -> usize {
    self.omitted
  }

  /// Of what.
  #[must_use]
  pub const fn unit(&self) -> Unit {
    self.unit
  }

  /// Why they were dropped, exactly as the facade recorded it.
  ///
  /// Not an `Option`: the facade makes a reason-less omission
  /// unrepresentable and this layer keeps it that way.
  #[must_use]
  pub const fn reason(&self) -> &ElisionReason {
    &self.reason
  }
}

impl Molecule for ElidedCount {
  // `ColumnElision`, not `Elision`: this molecule is the dropped-rows
  // note the design prints with U+22EE, and `xi-core`'s `elision` row
  // is the in-line truncation it prints with U+2026. Two meanings, one
  // row name, and a join that is complete in both directions either
  // way - see `crate::glyph`.
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::ColumnElision),
    Part::Count,
    Part::Unit,
    Part::Label,
  ];
  const TOKEN: ComponentToken = ComponentToken::MolElision;
}

/// Work not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Remaining {
  count: u64,
  unit:  Unit,
}

impl Remaining {
  /// Name the work that has not started.
  #[must_use]
  pub const fn of(count: u64, unit: Unit) -> Self {
    Self { count, unit }
  }

  /// How many.
  #[must_use]
  pub const fn count(self) -> u64 {
    self.count
  }

  /// Of what.
  #[must_use]
  pub const fn unit(self) -> Unit {
    self.unit
  }
}

impl Molecule for Remaining {
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::WorkWaiting),
    Part::Count,
    Part::Unit,
    Part::Label,
  ];
  const TOKEN: ComponentToken = ComponentToken::MolRemain;
}

/// Which way content is moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
  /// Arriving from elsewhere.
  Pull,
  /// Leaving for elsewhere.
  Push,
}

impl Direction {
  /// The glyph role that says which way.
  ///
  /// > "A completed transfer stops being an arrow: the direction arrow is
  /// > replaced by the success glyph, rather than an arrow being re-inked
  /// > to success."
  ///
  /// That is why this is a *role* and not an ink. A finished transfer
  /// swaps the part, it does not recolour it.
  #[must_use]
  pub const fn glyph(self) -> GlyphRole {
    match self {
      Self::Pull => GlyphRole::TransferPull,
      Self::Push => GlyphRole::TransferPush,
    }
  }
}

/// Work moving right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InFlight {
  count:     u64,
  direction: Direction,
}

impl InFlight {
  /// Name work in flight.
  #[must_use]
  pub const fn of(count: u64, direction: Direction) -> Self {
    Self { count, direction }
  }

  /// How many.
  #[must_use]
  pub const fn count(self) -> u64 {
    self.count
  }

  /// Which way.
  #[must_use]
  pub const fn direction(self) -> Direction {
    self.direction
  }

  /// The parts, with the direction resolved.
  ///
  /// The one molecule whose leading glyph depends on its own data, which
  /// is why it has this as well as [`Molecule::PARTS`]: the *shape* is
  /// still fixed, only which of two roles fills the first slot varies,
  /// and it varies with the value rather than with the call site.
  #[must_use]
  pub const fn resolved_parts(self) -> [Part; 3] {
    [
      Part::Glyph(self.direction.glyph()),
      Part::Count,
      Part::Label,
    ]
  }
}

impl Molecule for InFlight {
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::OutcomeInFlight),
    Part::Count,
    Part::Label,
  ];
  const TOKEN: ComponentToken = ComponentToken::MolInflight;
}

/// Slower than its usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeltaOver(Duration);

impl DeltaOver {
  /// How much slower.
  #[must_use]
  pub const fn by(self) -> Duration {
    self.0
  }
}

impl Molecule for DeltaOver {
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::NeedsAttention),
    Part::Sign,
    Part::Duration,
  ];
  const TOKEN: ComponentToken = ComponentToken::MolDeltaOver;
}

/// Faster than its usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeltaUnder(Duration);

impl DeltaUnder {
  /// How much faster.
  #[must_use]
  pub const fn by(self) -> Duration {
    self.0
  }
}

impl Molecule for DeltaUnder {
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::DeltaFaster),
    Part::Sign,
    Part::Duration,
  ];
  const TOKEN: ComponentToken = ComponentToken::MolDeltaUnder;
}

/// A timing compared against its usual.
///
/// The two directions resolve **different** intentions, and that is the
/// deliberate counterpart to the duration rule: there the distinction was
/// already carried by the spelling, so a second channel was redundant;
/// here the difference between "slower than usual" and "faster than
/// usual" *is* meaning, and warning against success is how a reader
/// learns it at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delta {
  /// Slower.
  Over(DeltaOver),
  /// Faster.
  Under(DeltaUnder),
}

impl Delta {
  /// Compare `actual` against `usual`, or `None` when they are equal.
  ///
  /// `None` rather than a zero delta, because a delta of nothing is not
  /// news and printing `▲ +0s` claims it is.
  #[must_use]
  pub fn of(actual: Duration, usual: Duration) -> Option<Self> {
    let slower = actual.checked_sub(usual).filter(|d| !d.is_zero());
    if let Some(by) = slower {
      return Some(Self::Over(DeltaOver(by)));
    }
    usual
      .checked_sub(actual)
      .filter(|d| !d.is_zero())
      .map(|by| Self::Under(DeltaUnder(by)))
  }

  /// The token, which differs between the two.
  #[must_use]
  pub const fn token(self) -> ComponentToken {
    match self {
      Self::Over(_) => DeltaOver::TOKEN,
      Self::Under(_) => DeltaUnder::TOKEN,
    }
  }

  /// The magnitude.
  #[must_use]
  pub const fn by(self) -> Duration {
    match self {
      Self::Over(d) => d.by(),
      Self::Under(d) => d.by(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_delta_s_two_directions_are_two_intentions() {
    // The precise counterpart to the duration rule: here the difference
    // between the two IS meaning, so it earns a second channel.
    assert_ne!(
      DeltaOver::TOKEN.intention(),
      DeltaUnder::TOKEN.intention(),
      "slower and faster are different news"
    );
  }

  #[test]
  fn a_delta_of_nothing_is_not_news() {
    let same = Duration::from_secs(30);
    assert_eq!(Delta::of(same, same), None);
  }

  #[test]
  fn a_molecule_leads_with_a_glyph_so_it_survives_tier_zero() {
    for parts in [
      ElidedCount::PARTS,
      Remaining::PARTS,
      InFlight::PARTS,
      DeltaOver::PARTS,
      DeltaUnder::PARTS,
    ] {
      assert!(
        matches!(parts.first(), Some(Part::Glyph(_))),
        "a molecule whose only distinguishing channel is colour vanishes at \
         Tier 0"
      );
    }
  }
}

/// A flag with its delimiters. `❮default❯`.
///
/// # Why the delimiters are here and not at the call site
///
/// Because they were at the call site, in two of them, and that is the
/// defect. `xi_core::nix_value::render_entry` wrote `" [default]"` and
/// `" [dirty]"` into a `String` with `write!`, in a domain crate, and
/// handed the result back for a caller to place. All three of the
/// architecture gate's original classes were green over it: it is not a
/// manifest edge, not a presentation dependency and not a stream write.
///
/// [`PARTS`](Molecule::PARTS) is a constant, so the order, the
/// delimiters and the spacing cannot be varied by whoever draws one.
///
/// # The delimiters are glyph roles, not constants here
///
/// A chevron and not a bracket, which the operator asked for and which
/// this layer has an independent reason to want: a bracket is the
/// commonest character in a terminal, so a bracketed label competes with
/// TOML table headers, Nix list syntax, IPv6 hosts and clap's own usage
/// strings. The `formatting-outside-layers` gate had to be narrowed
/// twice to stop counting all of them.
///
/// The characters themselves live in `xi-design-primitive`'s table, as
/// `label-open` and `label-close`. They were declared here first, as
/// `char` constants, and this crate's own test refused them: a glyph
/// character in this tier's source would be a second vocabulary
/// starting. Resolving them as [`GlyphRole`]s instead makes them
/// checkable by the same completeness test as every other character.
///
/// # Two inks, one molecule
///
/// The delimiters recede and the word does not. This molecule's token
/// resolves the FIRST of those; the second comes from the flag atom
/// inside, which is why one molecule carries a recessed `default` and a
/// warning `dirty` without branching on which it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlagLabel {
  dirty: bool,
}

impl FlagLabel {
  /// The label a default output carries.
  #[must_use]
  pub const fn default_output() -> Self {
    Self { dirty: false }
  }

  /// The label a dirty tree carries.
  #[must_use]
  pub const fn dirty_tree() -> Self {
    Self { dirty: true }
  }

  /// The flag word between the delimiters.
  #[must_use]
  pub const fn word(self) -> &'static str {
    if self.dirty { "dirty" } else { "default" }
  }

  /// The token the WORD resolves, which is not this molecule's own.
  ///
  /// `at-flag-dirty` is a warning and `at-flag-default` is
  /// informational. The distinction lives here rather than in a
  /// renderer's match arm, which is the point of the row existing.
  #[must_use]
  pub const fn word_token(self) -> ComponentToken {
    if self.dirty {
      ComponentToken::AtFlagDirty
    } else {
      ComponentToken::AtFlagDefault
    }
  }
}

impl Molecule for FlagLabel {
  const PARTS: &'static [Part] = &[
    Part::Glyph(GlyphRole::LabelOpen),
    Part::Flag,
    Part::Glyph(GlyphRole::LabelClose),
  ];
  const TOKEN: ComponentToken = ComponentToken::MolFlagLabel;
}

/// A name and the target it resolves to. `default :: nix-shell`.
///
/// The ` :: ` was typed as text at every site that needed it, which is
/// six in `xi show` alone: `default :: nix-shell`,
/// `treefmt :: treefmt-check`, `nixWrapper :: nixpkgs-overlay`,
/// `sources :: nixos-module` and the `vm-test-run-` rows. Six copies of
/// a separator are six chances for one of them to be spelled `->` on a
/// Tuesday.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Qualifier;

impl Qualifier {
  /// The rule between a name and its target, with its spacing.
  ///
  /// The spacing is part of the constant on purpose. A separator whose
  /// padding is decided by the caller is a separator that aligns
  /// differently in two columns.
  pub const RULE: &'static str = " :: ";
}

impl Molecule for Qualifier {
  const PARTS: &'static [Part] = &[Part::Name, Part::Separator, Part::Target];
  const TOKEN: ComponentToken = ComponentToken::MolQualifier;
}
