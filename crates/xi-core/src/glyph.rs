//! The glyph vocabulary, re-exported from the tier that owns it.
//!
//! # What used to be here
//!
//! The table itself. `xi-core` declared the character for every meaning,
//! and that placement is what forced the vocabulary to be split across
//! three crates with two copies of the same column.
//! `xi-ui/src/glyphs.rs` recorded the deadlock in its own module
//! documentation:
//!
//! > `xi-core` is a **consumer**, and the architecture gate's
//! > `renderer-names-consumer` class fails the build on an edge from here
//! > to there. `xi-tokens` carries no glyph character at all, on purpose,
//! > so there is nothing to import.
//!
//! There was no crate low enough to hold a character, so the drift was
//! held by a vendored TSV snapshot and a test rather than by structure.
//!
//! # Why the move is legal now
//!
//! `xi-design-primitive` has an empty `[dependencies]`. A crate that
//! names nothing cannot participate in a cycle, so an edge pointing at it
//! can never invert the inversion the facade exists to create. The
//! architecture gate says this as
//! [`Role::ValueTier`](../../xtask/src/arch/graph.rs), which replaced a
//! string exemption that had been carved out for the same crate one
//! section earlier: the carve-out was the gate telling us a role was
//! missing.
//!
//! So this crate names the value tier, and that edge is the only one the
//! move needed. The alternative was porting 66 call sites across six
//! consumer crates in one step, which would have bundled a vocabulary fix
//! with a rendering rewrite.
//!
//! # Why this file still exists
//!
//! Seven crates name `xi_core::glyph`. Re-exporting keeps every one of
//! them compiling while the table has exactly one declaration, which is
//! the defect that mattered: there is no second copy to drift against,
//! and `tests/corpus/xi-core-glyph-table.tsv` and the test that compared
//! the two are both gone.
//!
//! What remains is two *paths* to one table, which is a naming smell
//! rather than a correctness one.
//!
//! # What task 3.4 actually retired, and what still blocks the rest
//!
//! Task 3.4 was scoped as "port the two `xi-core` call sites, then delete
//! this file". The first half is done - `cache_queue.rs` logs structured
//! `tracing` fields instead of interpolating a glyph - but the delete is
//! not reachable from `xi-core` alone, because the brief's call-site
//! count was taken over `crates/xi-core/src/` and not the workspace.
//! Measured at this commit, the module is still named by:
//!
//! - `sources/conflict.rs`, for the `DiffSection` leg headings. Blocked on a
//!   facade type: a `DiffReport` is *sections* of verbatim `git diff` text,
//!   each headed by an endpoint pair, and `xi_view::Diff` is one flat
//!   `Listing<DiffRow>` with no section layer. The three labels are also a
//!   serialized schema field asserted verbatim by
//!   `tests/bdd_sources_conflict.rs`, and `DiffReport::render` - itself a
//!   consumer formatting bytes - is called from `sources/args.rs`.
//! - `tests/bdd_glyph_table.rs`, which is the ratchet that reads `TABLE`,
//!   `Glyph`, `Width`, `row` and `constant_ident` in order to police every
//!   other crate. It is a test target of this crate, so the delete cannot even
//!   be checked without porting it first.
//! - `xi-develop` (`dirs`, `env_file`, `exec`, `lib`, `prompt`,
//!   `daemon/server`), `xi-deploy` (`backend/builtin`, `backend/deploy_rs`),
//!   `xi-flake` (`test`, `doctor`), `xi-search` (`render/prs`), and the two
//!   consumer ratchets `xi-deploy/tests/bdd_output_discipline.rs` and
//!   `xi-search/tests/bdd_output_surface.rs`.
//! - `xi/src/proxy.rs` and `xi/src/cache/mod.rs`. These two are the cheap ones:
//!   `crates/xi` is the composition root and may name the value tier directly,
//!   so they need an import rewrite rather than a view model.
//!
//! So this file goes when the `xi-develop` / `xi-deploy` / `xi-flake` /
//! `xi-search` renderers stop naming characters, not before. Deleting it
//! earlier only moves the `layer-reexport-leak` finding onto whichever
//! crate is made to name `xi-design-primitive` in its place.

pub use xi_design_primitive::glyph::*;
