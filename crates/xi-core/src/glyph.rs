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
//! Six crates name `xi_core::glyph` in 66 places. Re-exporting keeps
//! every one of them compiling while the table has exactly one
//! declaration, which is the defect that mattered: there is no second
//! copy to drift against, and `tests/corpus/xi-core-glyph-table.tsv` and
//! the test that compared the two are both gone.
//!
//! What remains is two *paths* to one table, which is a naming smell
//! rather than a correctness one. Task 3.4 retires it by porting the call
//! sites onto view-model fields, at which point this file goes too.

pub use xi_design_primitive::glyph::*;
