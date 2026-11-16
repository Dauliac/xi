# `crates/xi-repl/tests/corpus`

Three vendored, read-only snapshots of `xi-tokens`' three layers:

- **`xi-tokens-palette.tsv`** - the sixteen entries of
  `crates/xi-tokens/src/palette.rs`, with their 24-bit value and the two
  approximations a terminal that cannot take 24-bit colour needs.
- **`xi-tokens-intentions.tsv`** - `xi_tokens::Intention::inventory()`: the
  eight meanings, whether each is a hue, how recessed it is, and the palette
  entry it resolves under each scheme.
- **`xi-tokens-rows.tsv`** - the two tables a crate *outside* `xi-tokens` can
  reach an intention through: `ComponentToken::class()` and
  `GlyphRole::row()`, each with the intention it resolves.

`bdd_palette_resolution.rs` joins `crate::theme`'s `Role` table against
them and asks three questions: every row a role names exists, every row
resolves the intention `Role::intention` claims, and the default theme's
ink is the exact palette entry `xi-tokens` resolves for that intention
under the dark scheme.

## Why they are copies rather than reads

`xi-repl` is a **consumer** in `crates/xtask/src/arch/graph.rs`'s
classification, and task 15.2's edge rule says a consumer may name
`xi-view` and nothing else in the UI definition - in any dependency
table, `[dev-dependencies]` included. So this crate cannot `use
xi_tokens::...`, not even in a test, and the join that would otherwise be
a compile-time fact has to be checked against a snapshot instead.

This is the same answer `xi-tokens` itself gives one layer down: it
cannot name `xi-core` (that edge would be a cycle), so it vendors
`xi_core::glyph::TABLE` into
`crates/xi-tokens/tests/corpus/xi-core-glyph-table.tsv` and checks the
join. The limit is the same in both places and is stated rather than
discovered: a snapshot does not notice the day the source changes. What
it does notice is this crate's own table drifting away from what was
snapshotted, which is the drift that happens weekly rather than yearly.

They live here, inside the crate, rather than under `lab/`: `lab/` is
untracked and outside the nix build's source fileset, so a test reading a
fixture from it passes locally and aborts in `nix flake check`.
`the_corpus_lives_inside_the_crate` is the guard.

## Regenerating

Edit at the source, not here:

- `crates/xi-tokens/src/palette.rs`
- `crates/xi-tokens/src/intention.rs`
- `crates/xi-tokens/src/component.rs` and `crates/xi-tokens/src/glyph.rs`

then copy the rows across. The day `xi-repl` is allowed to name
`xi-tokens` directly, all three files and the test that reads them are
deleted in one commit and the join becomes a `match` arm again.
