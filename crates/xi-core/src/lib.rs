//! The crate every other `xi` crate depends on.
//!
//! # Output: start here
//!
//! Section 14 of `openspec/changes/xi-output-design-system/tasks.md`
//! removes every presentation decision taken outside the UI definition.
//! Two modules in this crate are what the rest of the workspace ports
//! onto, and their own documentation is the brief:
//!
//! * [`sink`] is the one place a string becomes bytes on a process stream (task
//!   14.4). It holds no style, no ink, no glyph, no layout and no renderer: it
//!   is a byte writer, and it is a **value** rather than a global, so a test
//!   captures output with no terminal and without mutating anything
//!   process-wide. The porting pattern the consuming crates follow is written
//!   out in its module docs.
//! * [`glyph`] is the one table the glyph vocabulary is resolved from (task
//!   14.5). Name the constant, never the character. `tests/bdd_glyph_table.rs`
//!   is the checker that keeps the table complete in both directions.
//!
//! There were three. The third, `style`, is gone: it was what was left of
//! the ink after task 14.2 reduced it to identity functions, and it was
//! kept only so the consuming crates would compile while their owners
//! deleted the call sites. They finished. Its last two items, `Icon` and
//! the two free functions that composed it into a line, were deleted once
//! `Icon`, `style::Icon`, `status_line`, `labeled_status` and
//! `render_with_label` grepped over `crates/`, `design-system/` and
//! `xtask/` found **no live call site anywhere** - every remaining hit is
//! a doc comment recording the port, or a banned-token string inside a
//! test that fails the build if one of those names reappears. A guard
//! naming something that no longer exists is the guard working.
//!
//! What it used to claim is worth keeping as a warning, because both
//! halves turned out to be wrong: that output is "deliberately monochrome
//! for the duration", and that `Plain` is the baseline every surface gets
//! measured against. Plain output on a terminal already measured as able
//! to do more is the defect, not the baseline; bead xi-dqc4 is the one
//! that retracts it.
//!
//! Nothing here is the final home of any of it. `xi-view` is the facade,
//! and `xi-design-semantic` takes the glyph-to-ink pairing; see section 15 for
//! where composition moves to.

pub mod args;
pub mod cache;
pub mod cache_match;
pub mod cache_posthook;
pub mod cache_queue;
pub mod cache_registry;
pub mod checks;
pub mod cli_help;
pub mod command;
pub mod complete;
pub mod config_view;
pub mod dirs;
pub mod failure;
/// The flake-output taxonomy, now its own publishable crate.
///
/// Re-exported under its old path rather than migrating ten crates'
/// imports in the same change. The extraction and the import churn are
/// separable, and `tasks.md` 5.1 asks for this one to land alone
/// "before anything depends on it" precisely because it reaches ten
/// crates. A re-export makes the blast radius of the extraction itself
/// zero, so a bisect that lands here is testing the move and nothing
/// else. See `openspec/changes/xi-single-build-backend`.
pub use nix_flake_output as flake_output;

/// Read a flake-output category as the kind a reader is shown.
///
/// Lives in `xi-core` because it is the only crate that may see both
/// sides. Two invariants pin it here, and both are asserted by tests
/// rather than merely documented:
///
/// - `nix-flake-output` is publishable and must name no `xi-*` consumer, so the
///   mapping cannot sit on `FlakeOutputKind` where it used to. That is what the
///   extraction was for.
/// - `xi-view` is a zero-dependency facade, asserted by
///   `the_facade_declares_no_dependency_at_all`, so it cannot name
///   `nix-flake-output` either. Putting the mapping there was tried and that
///   gate refused it.
///
/// `xi-core` already depends on both, so the function moves rather than
/// the dependency edges.
///
/// `None` is the honest answer twice. A plain derivation needs no word,
/// the name being the whole answer, and `Unknown` is the absence of a
/// kind rather than a kind of its own. Not `From`: the mapping is
/// partial, and a total conversion would have to invent a word for the
/// two cases that have none.
#[must_use]
pub const fn output_kind_of(
  kind: nix_flake_output::FlakeOutputKind,
) -> Option<xi_view::OutputKind> {
  use nix_flake_output::FlakeOutputKind as Category;
  use xi_view::OutputKind as Shown;
  match kind {
    Category::App => Some(Shown::App),
    Category::NixosConfiguration | Category::Configuration => {
      Some(Shown::Configuration)
    },
    Category::Overlay => Some(Shown::Overlay),
    Category::Module => Some(Shown::Module),
    Category::Lib => Some(Shown::Lib),
    Category::Template => Some(Shown::Template),
    Category::Function => Some(Shown::Function),
    Category::Test => Some(Shown::Check),
    Category::Derivation | Category::Unknown => None,
  }
}
pub mod glyph;
pub mod installable;
pub mod nix_trust;
pub mod nix_value;
pub mod nixlog;
pub mod override_input;
pub mod peer;
pub mod prompt;
pub mod retry;
pub mod sink;
pub mod sources;
pub mod steps;
pub mod suggest;
pub mod update;
pub mod usage_view;
pub mod util;

#[cfg(test)] pub(crate) mod test_utils;

pub const XI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const XI_REV: Option<&str> = option_env!("XI_REV");
