//! The renderer's half of the glyph vocabulary: a meaning to the
//! characters that carry it.
//!
//! # Why this table is here and not somewhere better
//!
//! The vocabulary is split across three crates, and the split is forced
//! rather than chosen:
//!
//! | crate       | column it owns                 |
//! | ----------- | ------------------------------ |
//! | `xi-core`   | `meaning -> characters, width` |
//! | `xi-design-semantic` | `meaning -> intention`         |
//! | `xi-design-component`     | `meaning -> characters` (here) |
//!
//! The first and the third are the same column, which looks like exactly
//! the drift this change exists to end. It is not reconcilable today:
//! `xi-core` is a **consumer**, and the architecture gate's
//! `renderer-names-consumer` class fails the build on an edge from here
//! to there. `xi-design-semantic` carries no glyph character at all, on purpose
//! ("What this file deliberately does not contain: a glyph character.
//! Not one."), so there is nothing to import. A renderer that cannot
//! name a character cannot print one.
//!
//! So the drift is **checked** rather than prevented, by the same
//! mechanism `xi-design-semantic` already uses for the intention column:
//! `tests/corpus/xi-core-glyph-table.tsv` is a vendored snapshot of
//! `xi_core::glyph::TABLE`, and `tests/bdd_glyph_characters.rs` asserts
//! that every role `xi-core` governs prints here exactly what it prints
//! there. The structural fix is to move the table down into
//! `xi-design-semantic` once `xi-core`'s call sites are ported (task 15.6), at
//! which point this file becomes a re-export; that is recorded as an open
//! question rather than done here, because moving it now would leave `xi-core`
//! unable to name its own constants.
//!
//! # The five rows `xi-core` does not have
//!
//! [`AWAITING_A_ROW`](xi_design_semantic::AWAITING_A_ROW) names them:
//! `work-waiting`, `delta-faster`, `transfer-pull`, `transfer-push` and
//! `elision-column`. `xi-design-semantic` binds each an intention and declares
//! that `xi-core` has no row for it. A renderer still has to print
//! something, so the characters are chosen here, from the reference
//! design's own spellings, and the test that keeps that honest is the
//! one that **fails** when `xi-core` grows a row carrying a different
//! character.
//!
//! # Every character is one cell
//!
//! Checked, not assumed: `tests/bdd_glyph_characters.rs` puts every row
//! through [`AlignedSurface`](xi_design_semantic::AlignedSurface), which
//! refuses `Wide` and `Fullwidth`. A two-cell glyph in an aligned surface is
//! wrong by one column per row, and it is wrong invisibly.

use xi_design_semantic::GlyphRole;

/// The characters that carry `role`.
///
/// Exhaustive and wildcard-free: a role added to `xi-design-semantic` cannot
/// reach a terminal until someone decides what it looks like, in the
/// same edit that decides what it means.
#[must_use]
pub const fn text(role: GlyphRole) -> &'static str {
  match role {
    // -- governed by `xi_core::glyph::TABLE` --------------------------
    GlyphRole::OutcomeOk => "\u{2713}",
    GlyphRole::OutcomeFailed => "\u{2717}",
    GlyphRole::OutcomeInFlight => "\u{27F3}",
    GlyphRole::NeedsAttention => "\u{25B2}",
    GlyphRole::StateStated => "\u{25CF}",
    GlyphRole::Transition => "\u{2192}",
    GlyphRole::Elision => "\u{2026}",
    GlyphRole::Rule => "\u{2500}",
    GlyphRole::TreeLastChild => "\u{2514}",
    GlyphRole::Aside => "\u{2014}",
    GlyphRole::FieldSeparator => "\u{00B7}",
    GlyphRole::DeltaAdded => "+",
    GlyphRole::DeltaRemoved => "-",
    GlyphRole::DeltaChanged => "~",
    // -- declared here, awaiting a row upstream -----------------------
    //
    // Each is the reference design's own spelling, carried over rather
    // than invented: `xi_design_semantic::ComponentToken::example` prints
    // `24 deps remain` against the pause glyph and `-18s` against the
    // down-pointing triangle, and the column elision is the U+22EE the
    // design uses where U+2026 would claim a line was truncated.
    GlyphRole::WorkWaiting => "\u{23F8}",
    GlyphRole::DeltaFaster => "\u{25BC}",
    GlyphRole::TransferPull => "\u{2193}",
    GlyphRole::TransferPush => "\u{2191}",
    GlyphRole::ColumnElision => "\u{22EE}",
  }
}

/// The cell a bar fills.
///
/// Not a [`GlyphRole`], and the distinction is the level rule rather
/// than an omission: a glyph row carries a *meaning* a reader looks up,
/// and a bar's two cells carry none - they are a texture the [`Bar`]
/// primitive owns, the way it owns its own width. Giving them rows would
/// put two entries in a vocabulary no surface ever looks up.
///
/// Both are East Asian Width `Ambiguous`, which is the property that
/// matters: they are the same width as each other under either
/// [`AmbiguousPolicy`](xi_design_semantic::AmbiguousPolicy), so a bar does not
/// change length as it fills.
///
/// # Why these are crate-private
///
/// A texture the `Bar` primitive owns is a texture nobody else draws.
/// Exported, they were the second path to a drawn bar: a consumer could
/// take a [`DurationPredicted`](xi_design_semantic::DurationPredicted), divide
/// by it, and write these cells through a [`Pen`](crate::Pen) without ever
/// reaching [`Fill::of`](crate::Fill::of) and its
/// [`DeterminateBar`](xi_view::DeterminateBar). The type error at
/// `Fill::of` is only worth something if it is on the only path, so this
/// crate now exports no way to spell a bar cell.
///
/// [`Bar`]: xi_view::Bar
pub(crate) const BAR_FILLED: &str = "\u{2588}";

/// The cell a bar has not filled. See [`BAR_FILLED`].
pub(crate) const BAR_EMPTY: &str = "\u{2592}";

#[cfg(test)]
mod tests {
  use xi_design_semantic::{AlignedSurface, AmbiguousPolicy, columns};

  use super::{BAR_EMPTY, BAR_FILLED};

  /// Scenario: a bar cell fits an aligned surface.
  ///
  /// Lives here rather than in `tests/` because the cells are
  /// crate-private, which is the point of the previous paragraph. The
  /// role half of the same scenario is
  /// `tests/bdd_glyph_characters.rs::every_glyph_fits_an_aligned_surface`.
  #[test]
  fn a_bar_cell_fits_an_aligned_surface() {
    let surface = AlignedSurface::under(AmbiguousPolicy::OneCell);
    for cell in [BAR_FILLED, BAR_EMPTY] {
      assert_eq!(
        surface.admit(cell).ok(),
        Some(1),
        "{cell:?} is not one cell an aligned surface admits"
      );
    }
  }

  /// Scenario: a bar does not change length as it fills.
  ///
  /// Both cells are the same width class, so the bar is the same number
  /// of columns under either ambiguity policy. A filled cell two columns
  /// wide against an empty cell one column wide would make the bar grow
  /// as it progressed, which is a second, uninvited animation.
  #[test]
  fn a_bars_two_cells_are_the_same_width() {
    for policy in [AmbiguousPolicy::OneCell, AmbiguousPolicy::TwoCells] {
      assert_eq!(
        columns(BAR_FILLED, policy),
        columns(BAR_EMPTY, policy),
        "a bar changes length as it fills under {policy:?}"
      );
    }
  }
}
