# `crates/xi-design-semantic/tests/corpus`

Two vendored snapshots, both read-only.

- **`atom-spans.tsv`** - every subcomponent span the reference design prints:
  261 occurrences across the eleven atom and five molecule classes, as
  `class<TAB>text`. Extracted from
  `lab/nix-error-dx/design/xi-design-system.html`, which is what
  `audit_taxonomy.py` runs against. `bdd_corpus_atoms.rs` asks the same question
  of it that task 4.8 asks of output: no occurrence wears an ink chosen at its
  call site, and every class resolves exactly one intention.

- **`xi-core-glyph-table.tsv`** - the row names, characters and recorded width
  classes of `xi_core::glyph::TABLE`, task 14.5's fourteen-row vocabulary.
  `bdd_glyph_intentions.rs` joins it against `xi_design_semantic::GlyphRole` on
  the row name and asks `audit_glyph_table.py`'s two questions: nothing is bound
  that has no row, and no row is left unbound.

## Why they are vendored instead of being read where they live

Two different reasons, and both are the same failure mode.

`lab/` is a scratch directory. It is untracked and it is outside the nix build's
source fileset, so a test reading a fixture from it passes on one laptop and
aborts inside `nix flake check` - in the very build that exists to run it. That
has already happened twice in this change.

`crates/xi-core/src/glyph.rs` is tracked, and reading it would still be wrong.
`nix/crane.nix` builds each member from a fileset containing that member and its
_dependency closure_; every other crate is replaced by a stub holding only its
`Cargo.toml` and an empty `lib.rs`. `xi-design-semantic` does not depend on
`xi-core` - it must not, because `xi-core` carries `color-eyre` and `inquire`,
both in this crate's banned set, and because `xi-core` will depend on
`xi-design-semantic` as soon as the ports land. So inside that build
`../xi-core/src/glyph.rs` is a stub, and a test reading it would be checking
nothing while reporting success.

`bdd_glyph_intentions.rs` closes the one hole a snapshot leaves as far as it can
from here: when `../xi-core/src/glyph.rs` happens to be visible - which it is on
a laptop and in `cargo test --workspace`, and is not inside `nix flake check` -
it re-reads the table and asserts the snapshot still says the same thing. That
scenario _skips_ rather than passing when the file is a stub, so the snapshot
remains the authority there. The structural fix is task 15.5's workspace-wide
architecture gate, which reads the git tree and can see both crates at once.

Treat both files as generated. The commands that produced them are in the header
comment of each.
