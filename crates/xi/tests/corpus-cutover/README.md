# The cutover capture

Task 10.3 of `openspec/changes/xi-output-design-system`. The same twenty-one
read-only `xi` invocations the other two corpora hold, captured by
`lab/nix-error-dx/harness/cli_probe.sh` against `target/debug/xi` **after**
section 2 ported the state surfaces and section 10 cut the `nom` pipe out of
`proxy.rs`.

This is the third and last member of a set. Read left to right:

|                                          | `../corpus/`                      | `../corpus-plain/`            | here                        |
| ---------------------------------------- | --------------------------------- | ----------------------------- | --------------------------- |
| captured                                 | before anything                   | after 14 + 15, before 2       | after 2 and 10              |
| invocations leaking `crates/<name>/src/` | 7                                 | 0                             | **0**                       |
| capture files carrying ANSI escape bytes | 11                                | 0                             | **0**                       |
| `xi help`                                | exit 2, "unrecognized subcommand" | exit 0                        | **exit 0**                  |
| `xi vm list` with no VMs                 | exit 1, nix's attribute error     | exit 1, same error            | **exit 0, empty inventory** |
| `xi deploy -n` on a refusal              | stdout not vendored               | exit 0, `refuse (NotAdopted)` | **exit 1, a sentence**      |
| `xi doctor`'s remedy                     | stdout not vendored               | `xi update` 7 times           | **once**                    |

The six success criteria task 10.3 names are SC-ODS-015 through SC-ODS-019 and
SC-ODS-022. `../bdd_probe_cutover.rs` asserts every one of them against these
bytes, each as a diff against whichever earlier corpus recorded the defect, so
none of them is an opinion.

## The two extra captures

`cli_probe.sh` runs `xi help` but not `xi --help`, and `xi deploy
--help` but
not `xi help deploy`. SC-ODS-019 is a statement about both halves of each pair,
so the missing halves were captured alongside the probe and kept here as
`help-flag.{out,err}` and `help-word-deploy.{out,err}`. `_summary.txt` is left
exactly as `cli_probe.sh` wrote it, twenty-one rows, so it stays comparable with
its two siblings.

## Why this is vendored and not read from `lab/`

`lab/` is untracked and excluded from `nix/crane.nix`'s fileset, which builds
from the git tree. A test that reads a fixture from `lab/` passes on a
developer's machine and aborts inside `nix flake check`, in the very build meant
to run it. That has already happened three times in this change, so every
fixture a test depends on lives inside the crate that tests it, behind a
`the_corpus_lives_inside_the_crate` guard.

## What this is NOT

These captures record what xi printed at this commit on this host. They are not
an assertion of what a surface _should_ print. A later task that changes a
capture here is expected to; what it must not do is change one silently, or
re-introduce a leak, an escape byte or a variant name.

## Still answering absence with a failure

Two invocations still exit non-zero while reporting that a thing does not exist,
which is what SC-ODS-016 forbids:

- `xi vm status --all` (bd:xi-skg2) says "this flake declares no VMs, so there
  is nothing to act on" and exits 1. Section 2 routed `vm list` through
  `list_view` and left `vm status` on `declared_or_bail`, the path the action
  verbs share. A question was grouped with the actions.
- `xi develop list` (bd:xi-b676) says "No cached devshell" and exits 1. Host
  state rather than flake content decides this one, which is why the same
  invocation exits 0 with 45 rows in `../corpus-plain/`.

`bdd_probe_cutover.rs` pins both by name. The list is exact: fixing either one
fails the assertion, which is the intended way to notice.
