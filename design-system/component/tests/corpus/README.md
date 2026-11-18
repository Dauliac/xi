# `crates/xi-design-component/tests/corpus`

Seven vendored, read-only fixtures.

- **Six `xi` captures** - `develop-status.out`, `doctor.out`, `test-list.out`,
  `vm-list.err`, `deploy-plan.out`, `home-status.out` - taken with their ANSI
  intact from `lab/nix-error-dx/harness/cli_probe.sh`'s twenty-one read-only
  invocations, by way of `crates/xi-view/tests/corpus/`.

  `bdd_corpus_surfaces.rs` reads each one only to **pin what the defect was**,
  then builds the view model that should have produced it and asserts the defect
  is gone from the rendering. It deliberately never asserts that a rendering
  _matches_ a capture: these are outputs from before this change, so matching
  one would be pinning the bug.

- **`xi-core-glyph-table.tsv`** - the row names, characters and recorded width
  classes of `xi_core::glyph::TABLE`, task 14.5's fourteen-row vocabulary.
  `bdd_glyph_characters.rs` joins it against this crate's own `glyphs::text` on
  the row name and asks `audit_glyph_table.py`'s two questions: nothing is bound
  that has no row, and no row is left unbound. Copied unchanged from
  `crates/xi-design-semantic/tests/corpus/`; regenerate at the source, do not
  edit here.

## Why they are copies rather than reads

Two reasons, and they are the same failure mode twice.

`lab/` is a scratch directory. It is untracked and outside the nix build's
source fileset, so a test reading a fixture from it passes on one laptop and
aborts inside `nix flake check` - the very build that exists to run it. That has
happened in this change more than once.

Reading a _sibling crate's_ `tests/` directory fails the same way for a
different reason. `nix/crane.nix` builds each member from a fileset containing
that member and its dependency closure; every other crate is replaced by a stub
holding only a `Cargo.toml` and an empty `lib.rs`. `xi-design-component` does
not depend on `xi-core` and must not - `xi-core` is a consumer, and an edge from
a renderer to a consumer fails the architecture gate - so inside that build
`../xi-core/` is a stub and a test reading it would be checking nothing while
reporting success.

`bdd_glyph_characters.rs` closes as much of that hole as can be closed from
here: when `../xi-core/src/glyph.rs` happens to be visible, which it is on a
laptop and in `cargo test --workspace` and is not inside `nix flake check`, it
re-reads the real table and asserts the snapshot still says the same thing. That
scenario _returns early_ rather than passing when the file is a stub, so the
snapshot remains the authority there.

Treat every file here as generated.
