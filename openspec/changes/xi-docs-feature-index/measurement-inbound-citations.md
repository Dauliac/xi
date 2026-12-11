# Measurement: every citation of a `docs/` path from outside `docs/`

Run 2026-11-20 over `git ls-files`, so untracked scratch is excluded and
everything listed is something a reader or a build can reach.

The proposal estimated 4 sites for `docs/guides/vm.md` and 8 for the ADR, from a
grep restricted to `*.rs`, `*.nix`, `*.toml`, `*.md`, `*.yaml`. Both were low,
and the reason is the point of this measurement: **the citations that matter
most sit in file types a source grep does not look at.**

## The full table

| Target                                        | Sites  | Moves in this change? |
| --------------------------------------------- | ------ | --------------------- |
| `docs/guides/vm.md`                           | **12** | yes                   |
| `docs/adr/0001-three-crates-for-nix-state.md` | 9      | no                    |
| `docs/guides/ci-publishing.md`                | 7      | **does not exist**    |
| `docs/reference/cli.md`                       | 4      | no                    |
| `docs/explanation/xi-spec.md`                 | 4      | no                    |
| `docs/guides/module-setup.md`                 | 3      | yes                   |
| `docs/guides/nix-proxy.md`                    | 3      | yes                   |
| `docs/reference/module-options.md`            | 3      | no                    |
| `docs/guides/nixos.md`                        | 2      | yes                   |
| `docs/reference/configuration.md`             | 2      | no                    |
| `docs/reference/agent-envelope.md`            | 1      | no                    |

Four targets move. Every one of the seven that does not is in `reference/`,
`explanation/` or `adr/`, which is the design's confinement rule holding under
measurement rather than by assertion. Task 0.3 is therefore satisfied: no
citation targets a page this change relocates outside `guides/`.

## Finding 1: six of the twelve `vm.md` sites are frozen captures, and must NOT be edited

`docs/guides/vm.md` by kind:

| Kind                                          | Sites                                                                                                                                            |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| Prose (doc comment)                           | `crates/xi-vm/src/lib.rs:5`, `crates/xi-vm/src/args.rs:12`                                                                                       |
| **Operator-facing** (printed in a diagnostic) | `crates/xi-vm/src/vm.rs:127`, `crates/xi-vm/src/list_view.rs:134`                                                                                |
| **Captured output**                           | `crates/xi/tests/corpus-cutover/vm-list.out:4`, `crates/xi/tests/corpus-cutover/vm-status.err:1`, and four copies under `lab/nix-error-dx/logs/` |
| Plan reference                                | `openspec/changes/xi-vm-lifecycle/tasks.md:163`                                                                                                  |

The captured set is the interesting one, and the first reading of it was wrong.
`crates/xi/tests/bdd_probe_cutover.rs` asserts over `corpus-cutover/`, which
looks exactly like a golden-file test whose fixtures must be regenerated
whenever a printed string changes.

It is not. Its module documentation says so outright: "Nothing here spawns a
binary, evaluates a flake or needs a terminal. Every capture is a committed file
inside this crate's own `tests/` tree". Confirmed by searching the file for
`Command::new`, `assert_cmd`, `cargo_bin` and `process::`, all of which return
nothing. The test reads recorded bytes and asserts properties **of the
recording**, for instance that no line leaks a path into xi's own crate sources.

So the correct handling is the opposite of regeneration:

- The four `crates/xi-vm/` literals are updated.
- The six captures are **left alone**. They record what `target/debug/xi`
  printed after sections 2 and 10 of `xi-output-design-system`, captured by
  `lab/nix-error-dx/harness/cli_probe.sh`. Editing them to say
  `guides/develop/vm.md` would assert that the binary printed something it never
  printed, which destroys the only thing a capture is for.

A capture is evidence about the past. The temptation to "fix" one so that a grep
for the old path comes back clean is precisely the instinct that falsifies it.
That is why task 3.3's grep is scoped to `crates/`, `modules/` and `nix/`, and
deliberately not to the corpus directories or `lab/`.

## Finding 2: a page cited seven times does not exist

`docs/guides/ci-publishing.md` is referenced seven times, all from
`openspec/changes/ci-nix-publish/` (`proposal.md:65,85` and
`tasks.md:57,89,114,118,129`), where task 9.1 reads "Add
`docs/guides/ci-publishing.md`".

So it is a forward reference to a planned page, not a broken link to a deleted
one. Two consequences:

1. The completeness check from task 1.3 compares files on disk against the paths
   the navigation links. It must not grow into a general "every mentioned path
   exists" check, or it fails on this legitimate forward reference, in a file
   that is not part of the published book at all. The check's domain is the
   documentation tree and its navigation, nothing else.
2. `by-feature.md` gains a row for CI publishing whose state is that the page is
   planned by `ci-nix-publish`, naming the change. That is strictly better than
   today's silence, and it is the second row in the matrix whose value comes
   entirely from recording an absence.

Related, and filed rather than fixed: `ci-nix-publish` intends a flat
`guides/ci-publishing.md`. Under the new layout that page belongs in a feature
directory, so that change's task 9.1 is written against a layout that will no
longer exist. The page does not exist yet and the choice of directory belongs to
whoever writes it, so this is recorded with the other stale plan references
instead of being decided here.

## Finding 3: the ADR is cited from a manifest, and two of nine are assertions

`docs/adr/0001-three-crates-for-nix-state.md`, nine sites across six files:

| Site                                                      | Kind                  |
| --------------------------------------------------------- | --------------------- |
| `crates/nix-facts/tests/bdd_manifest_discipline.rs:354`   | **assertion message** |
| `crates/nix-facts/tests/bdd_manifest_discipline.rs:457`   | **assertion message** |
| `crates/nix-facts/tests/bdd_manifest_discipline.rs:3`     | prose                 |
| `crates/nix-facts/Cargo.toml:19`                          | **manifest comment**  |
| `crates/nix-facts/src/lib.rs:36`                          | prose                 |
| `crates/nix-facts/tests/bdd_installation.rs:13`           | prose                 |
| `crates/nix-facts/tests/bdd_memo_tier.rs:24`              | prose                 |
| `crates/nix-facts/tests/bdd_seam.rs:21`                   | prose                 |
| `openspec/changes/xi-nix-fact-repository/proposal.md:102` | plan reference        |

The ADR does not move, so none of these is touched. The enumeration is kept
because it is the evidence for why it does not move: a documentation path
sitting inside two assertion messages and a dependency-table comment is
load-bearing in a way prose is not.

And the ADR has the opposite problem from `vm.md`. `vm.md` is reachable in the
book and missing from the index; the ADR is cited from nine places and absent
from the book entirely, because `nix/docs.nix:38` enumerates four section names
and `adr` is not among them. Wiring it into the navigation (task 1.1) without
moving it gives those nine sites a reachable destination for the first time,
which is the whole of the fix.
