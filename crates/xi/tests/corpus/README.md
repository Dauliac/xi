# `crates/xi/tests/corpus`

The pre-fix stderr of the twenty-one read-only `xi` invocations
`lab/nix-error-dx/harness/cli_probe.sh` captured, plus the `_summary.txt`
it wrote alongside them.

These bytes are the *baseline* `bdd_output_oneliners.rs` measures the
section-0 fixes against: the leak detector is re-run over them so "zero
leaks" after the fix cannot be reached by deleting a fixture or by
softening the regex.

They live here, inside the crate's own `tests/` tree, rather than being
read out of `lab/`, because `lab/` is a scratch directory: it is outside
the nix build's source fileset and is not part of the repository's
tracked sources. A gate that can only run in one dirty worktree is not a
gate. Treat these files as read-only: re-capture with `cli_probe.sh` and
copy the result in, never hand-edit.
