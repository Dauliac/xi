# `crates/xi-view/tests/corpus`

The nine real `xi` captures `bdd_corpus_fixtures.rs` models, taken from
`lab/nix-error-dx/harness/cli_probe.sh`'s twenty-one read-only
invocations with their ANSI intact.

Each fixture hand-builds the view model that *should* have produced the
capture and asserts that every semantic fact the capture carried (the
labels, the values, the counts, the causes) survives into the rendering.

They live here, inside the crate's own `tests/` tree, rather than being
read out of `lab/`, because `lab/` is a scratch directory: it is outside
the nix build's source fileset and is not part of the repository's
tracked sources, so a test reading from it could only pass in one dirty
worktree. Treat these files as read-only.
