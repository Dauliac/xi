//! The renderer's half of the glyph vocabulary: a meaning to the
//! characters that carry it.
//!
//! # What this file used to be, and why it is four lines now
//!
//! A nineteen-arm match declaring every character a second time, under a
//! heading that read "Why this table is here and not somewhere better".
//! The answer it gave was honest and is worth keeping, because it is the
//! defect the three-crate split was built to remove:
//!
//! > The vocabulary is split across three crates, and the split is forced
//! > rather than chosen. `xi-core` owns `meaning -> characters, width`,
//! > the token layer owns `meaning -> intention`, and this file owns
//! > `meaning -> characters` again. The first and the third are the same
//! > column ... It is not reconcilable today: `xi-core` is a **consumer**,
//! > and the architecture gate's `renderer-names-consumer` class fails the
//! > build on an edge from here to there.
//!
//! There was no crate low enough to hold a character, so the duplication
//! was held by a vendored TSV snapshot and a test rather than by
//! structure.
//!
//! `xi-design-primitive` is now that crate. It has an empty
//! `[dependencies]`, so an edge into it can never invert the facade's
//! inversion, and the architecture gate says so as `Role::ValueTier`. The
//! table moved there, the five rows this file used to invent characters
//! for moved with it, and both snapshots and the test that compared them
//! are deleted.
//!
//! # How a character reaches a renderer without a tier being skipped
//!
//! Not by naming the table: this crate may name `xi-design-semantic` and
//! nothing below it, and that rule is held by cargo rather than by
//! convention. A renderer asks a *role* for its text, and
//! `GlyphRole::text` resolves it one tier down.
//!
//! What crosses the boundary is a `&'static str`, never the table's row
//! type. A character is an answer: it offers no route back to what
//! produced it, exactly as `UNICODE_VERSION` does. A `Glyph` handed out
//! here would be a primitive type in a public API, which is the one move
//! a crate graph cannot see and which `layer-reexport-leak` exists to
//! catch.
//!
//! # Every character is one cell
//!
//! Checked, not assumed, and now checked where the table is:
//! `xi-design-semantic`'s `tests/bdd_glyph_intentions.rs` puts every row
//! through the width classifier, which refuses `Wide` and `Fullwidth`. A
//! two-cell glyph in an aligned surface is wrong by one column per row,
//! and it is wrong invisibly.

use xi_design_semantic::GlyphRole;

/// The characters that carry `role`.
///
/// # What this used to be
///
/// A nineteen-arm match declaring every character a second time. The
/// module documentation above explains why it had to exist: `xi-core`
/// owned the `meaning -> characters` column, a renderer may not name a
/// consumer, and `xi-tokens` carried no character on purpose, so there
/// was nothing to import and the only way to draw was to re-declare.
/// Fourteen arms duplicated the upstream table and five invented
/// characters it had no rows for.
///
/// Both halves are gone. The table moved down into
/// `xi-design-primitive`, which names nothing and can therefore be named
/// by anyone, and the five roles got rows there in the same edit. This
/// function is now a forwarder, kept because a renderer asking a *role*
/// for its text reads better at the call sites than reaching through two
/// crates, and because deleting it would churn every drawing site for no
/// structural gain.
///
/// `tests/corpus/xi-core-glyph-table.tsv` and the test that compared the
/// two tables are deleted: there is no second table to compare against.
#[must_use]
pub const fn text(role: GlyphRole) -> &'static str {
  role.text()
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
