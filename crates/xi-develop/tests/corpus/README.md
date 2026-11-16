# `crates/xi-develop/tests/corpus`

Fixtures `xi-develop`'s tests read, vendored **into this crate** rather
than referenced from `lab/`.

`lab/` is untracked and excluded from `nix/crane.nix`'s fileset, which
builds from the git tree. A test that reads a fixture out of it passes on
a developer's machine and aborts inside `nix flake check`, where the
directory does not exist. So anything a test depends on lives here and is
`git add`ed, and `bdd_status_view.rs`'s `the_corpus_lives_inside_the_crate`
asserts the path it reads starts at `CARGO_MANIFEST_DIR` and climbs out of
it nowhere.

| file | what it is |
| ---- | ---------- |
| `develop-status.ansi` | A capture of `xi develop status`, ANSI intact, copied verbatim from `crates/xi-view/tests/corpus/develop-status.out`, which vendored it from `lab/nix-error-dx/logs/_cli/develop-status.out`. It is the evidence for `xi-output-state`'s "Labels share one column" scenario: five of its six labels align and `last eval:` is one column out. |

## What this capture is not

It is **not** a capture of the `status()` function task 15.6 deleted.
That function printed `session:  ✓ active (sync)` only when
`IN_NIX_SHELL == impure` and had no `not active` spelling at all, so the
capture's `session:  ▲ not active` row is one the deleted code could not
emit; the file predates it. The defect the scenario names is
reproducible from the deleted code regardless - `"  last eval: "` is one
column wider than `"  flake id: "`, both hand-typed - which is why the
scenario and the port stand on it, and why
`bdd_status_view.rs::the_captured_record_aligns_five_of_six_labels` is
named for the capture rather than for the code it replaced.
