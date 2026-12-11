# Proposal

> **WITHDRAWN 2026-11-30. Do not implement. Do not `openspec archive` this.**
>
> This change is a duplicate of `xi-single-build-backend`, which is already
> implemented on branch `impl/xi-single-build-backend` (193 commits, unmerged).
> Every premise in the `## Why` below was measured on
> `ui-log-output-and-ux-dx-research` only, and every one of them is false on
> that branch: `xi-build-plan` is wired there (`Cargo.toml:24`),
> `crates/flake-mirror` exists, and `DEVOUR_FLAKE_REV` is gone.
>
> Worse, two decisions in `design.md` **contradict** that change. Decision 2
> keeps both build backends; `xi-single-build-backend` deletes the backend
> selection because it is the source of bugs `xi-6jes` and `xi-b7fv`. Decision 1
> treats `flake-mirror` as an extraction of devour-flake; that change removes
> devour-flake because it is a network fetch pinned in Rust that breaks
> `--offline`. Archiving these spec deltas would merge both contradictions into
> `openspec/specs/`.
>
> Beads: epic `xi-ji4o` closed as a duplicate. The real missing work is the
> merge, tracked at `xi-89iw`.

## Why

`xi build` can submit exactly one installable, and the crate that was written to
let it submit several has never been compiled into anything.

Measured, this tree, at `51d7df2`:

- **`xi-build-plan` is an orphan.** It appears **zero** times in the root
  `Cargo.toml`. It is not in `[workspace.dependencies]`, so no crate can declare
  it with `.workspace = true`. It compiles only because `Cargo.toml:7` globs
  `members = [ "crates/*" ]`, and its only dependent is its own
  `tests/bdd_manifest_discipline.rs`.
- **`xi build` is singular.** `crates/xi-flake/src/lib.rs:250` calls
  `installable_to_args(&self.installable)` on one installable and passes the
  result to one `NixCommand`. `xi build .#toto .#tata` is not a thing that can
  be typed.
- **The measured cost of submitting one at a time.**
  `crates/xi-build-plan/src/lib.rs:10-13` records it: ten installables in one
  `nix build` evaluate the flake's shared ancestry ten times, where one
  aggregate derivation evaluates it once. 233ms, 1255ms and 240ms respectively
  on Lix 2.95.2. The aggregate is 5x, and the reason is evaluation, not
  building.
- **`Plan::Aggregate` is unreachable.** `Plan::invocation` returns
  `Invocation::NeedsMirror` for it (`xi-build-plan/src/lib.rs:105-110`), and the
  `flake-mirror` crate that variant hands off to **does not exist**. There is no
  such directory and no such entry in any manifest.

## What the measurement changed

The proposal this change was going to be said "create `flake-mirror`". That was
wrong, and the correction is the most useful thing in this document.

**Every part of the mirror already runs in production.** It is spelled
`devour-flake` and it lives in `xi-flake`:

| what `NeedsMirror` describes  | where it already is                                        |
| ----------------------------- | ---------------------------------------------------------- |
| the mirror derivation, pinned | `xi-flake/src/lib.rs:110`, `DEVOUR_FLAKE_REV`              |
| the aggregate build           | `xi-flake/src/lib.rs:1516`, `build_all_for_flake_ref`      |
| the mirror installable        | `xi-flake/src/lib.rs:1531`                                 |
| aiming the mirror at a flake  | `xi-flake/src/lib.rs:1543`, `--override-input flake <ref>` |
| the `flake/` override rewrite | `xi-flake/src/lib.rs:1606`, `transform_override_inputs`    |
| its tests                     | `xi-flake/src/lib.rs:1811,1825,1845`                       |

So `flake-mirror` is an **extraction**, not an implementation. Writing it fresh
would have produced a second copy of `transform_override_inputs`, a second pin
of `DEVOUR_FLAKE_REV`, and a second place for the two to disagree.

## What the measurement also found

`Plan::Aggregate` models **one** mirror. The code has **two** backends:
`CiBackend::{Auto, DevourFlake, NixFastBuild}`, selected by
`xi-flake/src/lib.rs:1633` `resolve_backend` from the CLI flag, then
`.xi.toml`'s `[ci] backend`, then `detect_nix_fast_build()` at `:1624`.

A `Plan` that carried the backend would be learning how a mirror is
materialised, which is the exact coupling `xi-build-plan`'s manifest comment
exists to forbid. So the backend goes to `flake-mirror` and `Plan::Aggregate`
stays backend-free. See `design.md` Decision 2.

## What Changes

- **`xi-build-plan` gets wired.** Added to `[workspace.dependencies]` and
  declared by `xi-flake`, which already holds the verb arguments every `Plan` is
  built from.
- **`xi build` accepts several installables.** `N` attribute paths become one
  `Plan::Installables` and therefore one `nix build`, one evaluation of the
  shared ancestry, and one log stream. `N = 1` is byte-identical to today apart
  from the flags below.
- **`flake-mirror` is extracted** from `xi-flake`, as a publishable crate that
  may not name an `xi-*` crate, so `Invocation::NeedsMirror` has something to
  hand off to. It owns the mirror reference, the `flake/` override rewrite and
  the backend choice.
- **`xi check` is routed through `Plan` without changing meaning.** Its two
  existing shapes already correspond exactly: with an attribute it builds
  `.#checks.<system>.<attr>` (`lib.rs:464`), which is `Plan::Installables`;
  without one it runs `nix flake check` (`lib.rs:484`), which is
  `Plan::FlakeCheck`.
- **`--keep-going` becomes a property of the submission.** It is already in
  `BUILD_FLAGS` (`xi-build-plan/src/lib.rs:39`), and its own comment says why it
  is not optional: a single invocation only gives the same reporting granularity
  as one-process-per-derivation if the other derivations keep building after the
  first failure.

## Non-Goals

Written down because the next phase will otherwise build them.

- **No scheduling DAG in xi.** nix already orders derivations, honours
  `--max-jobs` and dedups shared ancestry. The `xi-build-plan` measurement
  argues the same point from the other side: the aggregate wins because nix is
  handed _more_ at once, not less. What xi has to sequence per invocation is
  `eval -> build -> exec` with one fan-out, which is a pipeline and not a graph.
- **No change to what `xi check` means.** `Plan::FlakeCheck` exists as a third
  variant precisely because `nix flake check` takes no installables and does
  strictly more than realise `checks.*` (`xi-build-plan/src/lib.rs:14-16`).
  Folding it into the installable list is the one thing this change must not do.
- **No new build backend, and `nix-fast-build` is not removed.** The extraction
  carries both existing backends across unchanged.
- **No `xi run` / `xi shell` decomposition.** Splitting those into
  build-then-exec is a separate change with its own signal-handling problem.
- **No eval wrapper, no state machine, no spinner component.** Each is its own
  change. This one is the submission decision and nothing else.
- **No metrics work.** `xi-timings` already exists and is already consumed by
  `xi-nixlog/src/graph_view.rs`. Feeding it more is downstream of this.

## Impact

- `Cargo.toml` - `xi-build-plan` and `flake-mirror` in
  `[workspace.dependencies]`.
- `crates/xi-build-plan/` - no API change expected. If one is needed it is a
  finding, not a task.
- `crates/flake-mirror/` - new, extracted.
- `crates/xi-flake/src/lib.rs` - the `build` verb (`:250`), the `check` verb
  (`:440-492`), and the devour-flake helpers (`:1490-1630`) that move out.
- `crates/xi-flake/src/ci.rs` - `:830`, the other aggregate caller.
- `crates/xi-flake/src/test.rs:387`, `crates/xi-flake/src/locate.rs:459` - other
  `execute_build` callers, which should be unaffected and must be checked.

## Related changes

- `openspec/changes/xi-output-scheme-axis` is in flight in this same worktree
  and touches `design-system/component/src/surface.rs` and `sgr.rs`. There is no
  file overlap with this change, but it is uncommitted, so this one should be
  implemented from a clean worktree.

## Spec delta note

Stated as ADDED. No existing capability under `openspec/specs/` describes how xi
decides what to submit to nix, so there is nothing to supersede.
