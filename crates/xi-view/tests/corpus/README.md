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

Plus one more `nix` capture, `nix-e08-abort.txt`, which
`bdd_authored_message.rs` measures the authored-message requirement
against. It is `e08-abort`'s `human.txt`, and it is here because it is
`nix-e07-throw.txt`'s twin: the same nine lines, the same trace, the
same source excerpt, and the opposite answer to whose fault it is. It
carries two defects. Nix reworded the author, wrapping their sentence
in `evaluation aborted with the following error message: '...'`; and
nothing in either capture distinguishes the two cases for a reader, so
an operator cannot tell a flake declining their input from a flake
discovering it was already wrong.

Plus one `nix` build log, `nix-b07-build-log.txt`, which
`bdd_log_selection.rs` measures the semantic log selection against. It
is `b07-long-log`'s 2 002 builder output lines, extracted in order from
the `result` / `type: 101` payloads of
`crates/xi-nixlog/tests/corpus/b07-long-log/internal.jsonl` - one line
per event, which is the fact the "no round trip to `nix log`" scenario
turns on. It carries the defect: the only real error is at line 1 961,
seventeen lines outside the last 25 that `nix` prints, so `nix`'s own
block shows twenty-five lines of `[1999/2000] CC` and not the one line
that says what went wrong. It is copied rather than read across the
crate boundary for the reason `nix-e07-throw.txt` is.

Each fixture hand-builds the view model that *should* have produced the
capture and asserts that every semantic fact the capture carried (the
labels, the values, the counts, the causes) survives into the rendering.

They live here, inside the crate's own `tests/` tree, rather than being
read out of `lab/`, because `lab/` is a scratch directory: it is outside
the nix build's source fileset and is not part of the repository's
tracked sources, so a test reading from it could only pass in one dirty
worktree. Treat these files as read-only.
