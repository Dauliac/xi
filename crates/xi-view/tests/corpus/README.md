# `crates/xi-view/tests/corpus`

The nine real `xi` captures `bdd_corpus_fixtures.rs` models, taken from
`lab/nix-error-dx/harness/cli_probe.sh`'s twenty-one read-only
invocations with their ANSI intact.

Plus one `nix` capture, `nix-e07-throw.txt`, which
`bdd_failure_model.rs` measures the failure model against. It is
`e07-throw`'s `human.txt` from `harness/run.sh`'s 43 flake cases, the
same file `crates/xi-nixlog/tests/corpus/e07-throw/` holds; it is copied
rather than read across the crate boundary because a test that reaches
into a sibling crate's fixtures is a test with a dependency its manifest
does not declare. It is here to carry the defect, not the fix: the cause
is on its last line, under seven lines of trace, which is what "the
cause is printed first" is measured against.

Each fixture hand-builds the view model that *should* have produced the
capture and asserts that every semantic fact the capture carried (the
labels, the values, the counts, the causes) survives into the rendering.

They live here, inside the crate's own `tests/` tree, rather than being
read out of `lab/`, because `lab/` is a scratch directory: it is outside
the nix build's source fileset and is not part of the repository's
tracked sources, so a test reading from it could only pass in one dirty
worktree. Treat these files as read-only.
