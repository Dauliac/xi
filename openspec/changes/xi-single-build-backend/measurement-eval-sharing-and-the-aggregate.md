# Measurement: DAG sharing, evaluation sharing, and what the aggregate flake actually buys

Run 2026-11-22 on Lix 2.95.2, `max-jobs = 2` by default, 14 cores, sandbox on.

**This file falsifies a load-bearing claim in `design.md`.** That document
asserted that one `nix build` carrying N installables "evaluates that ancestry
once". It does not. It evaluates it N times, exactly like N separate commands.

## Summary

| Approach                           | Evals of the shared ancestry | Build parallelism                                        | Per-derivation reporting           |
| ---------------------------------- | ---------------------------- | -------------------------------------------------------- | ---------------------------------- |
| N concurrent `nix build` processes | N                            | yes, but each with its own `max-jobs`, plus lock waiting | yes, split across N streams        |
| 1 `nix build`, N installables      | **N**                        | yes, one goal graph                                      | yes, one stream                    |
| 1 aggregate derivation             | **1**                        | yes, peak equals `max-jobs`                              | yes, every leaf plus the aggregate |

The aggregate wins on evaluation and loses nothing. That reverses this change's
plan for it.

## 1. Parallel `nix build` processes do NOT corrupt the DAG

The worry was that independent invocations would duplicate or race shared
dependencies. Measured: they do not.

Probe: three leaves, each depending on one slow `common` derivation, with the
dependency created by string-context interpolation so it lands in `inputDrvs`.

**One command, three installables:**

```
actBuild start events: 4
   common-g1.drv      <- built once, alone
   leaf-g1-b.drv
   leaf-g1-a.drv
   leaf-g1-c.drv

PEAK CONCURRENT actBuild = 3
   start open=1  common-g1   <- the dependency, by itself
   stop  open=0
   start open=1  leaf-b
   start open=2  leaf-a
   start open=3  leaf-c      <- the three leaves, together
```

Textbook: the shared prerequisite is built once and alone, then the independent
leaves run concurrently.

**Three concurrent processes, one per leaf:**

```
proc a: 1 actBuild (common started here: 0)  actBuildWaiting: 1
proc b: 1 actBuild (common started here: 0)  actBuildWaiting: 1
proc c: 2 actBuild (common started here: 1)  actBuildWaiting: 0

TOTAL times common-g2 was started as a build: 1
```

All three exited 0. The daemon's per-path build lock deduplicated the shared
derivation: process c built it, processes a and b each opened one
`actBuildWaiting` (type 111) and waited, then built only their own leaf.

**So there is no correctness problem.** What there is, is waste:

| Cost                            | Evidence                                                                                            |
| ------------------------------- | --------------------------------------------------------------------------------------------------- |
| Duplicated evaluation           | 3 processes, 3 evaluations (section 2)                                                              |
| Idle waiting instead of working | 2 of 3 processes sat in `actBuildWaiting`                                                           |
| Oversubscription                | each process honours `max-jobs` independently, so N processes can run N times the intended jobs     |
| Wall clock                      | 13s for three processes against 10s for the single invocation, on a case with one shared dependency |

The wall-clock gap widens with the depth of the shared closure, because every
process pays for the whole closure's evaluation and more of them end up waiting
on the same locks.

## 2. One command with N installables evaluates the ancestry N times

This is the correction. devour-flake's README states it and it is right:

> "Nix evaluates separately for _each_ of the argument (as if not using the eval
> cache)"

Probe: a flake whose shared `let` binding is wrapped in `builtins.trace`, so the
number of evaluations is countable. Every leaf forces it.

```
1 installable                 : 1 trace
10 installables, ONE command  : 10 traces
1 aggregate covering those 10 : 1 trace
```

And with the binding made expensive (a fold over a 2,000,000 element list),
warm, `--dry-run --no-eval-cache`:

```
1 installable    :  233 ms
10 installables  : 1255 ms     <- 5.4x, linear in N
1 aggregate      :  240 ms     <- flat
```

The mechanism is that a flake's `outputs` is a function. Resolving each
installable calls it again, which creates fresh thunks, so nothing memoised
inside the previous call is reused. Whatever the shared ancestry costs, and in a
real flake that is `import nixpkgs { ... }`, it is paid once per installable.

### Two methodology notes, because both bit during this run

- The first attempt at the timing produced "10 installables = 37 ms", faster
  than one. The command had **failed**: this shell is zsh, which does not
  word-split unquoted parameters, so all ten installables were passed as a
  single argument and Lix rejected the whole string as "not a valid URL". The
  trace count of 0 in the same run had the same cause. Use an array.
- Timings must be taken warm. The very first invocation also pays the one-time
  `path:` copy into the store and the lock write.

## 3. The aggregate keeps parallelism and keeps per-derivation reporting

The obvious fear about the aggregate is that it trades visibility and
concurrency for evaluation speed. Measured: it trades neither.

**Reporting.** Building the aggregate over 10 leaves produced **11** `actBuild`
events: every leaf individually, plus the aggregate itself. The leaves are
ordinary nodes in the goal graph, so the event stream names each one exactly as
it does for an explicit installable.

**Parallelism.** A separate probe with four leaves that each spin for real time,
reachable only through the aggregate, `--max-jobs 4`:

```
total actBuild: 5
PEAK CONCURRENT actBuild = 4
   start open=1  ap-q
   start open=2  ap-s
   start open=3  ap-p
   start open=4  ap-r      <- all four together
   stop  open=3
   stop  open=2
   stop  open=1
   stop  open=0
   start open=1  ap-aggregate   <- then the aggregate itself
```

Peak concurrency equals `max-jobs`. The aggregate is simply the last node in the
graph.

(An earlier run of the 10-leaf aggregate showed peak concurrency 1, which was an
artifact of those leaves being instant `echo` commands that finished before the
next started, not a scheduling property. Hence this second probe with leaves
that take time.)

## 4. What this means for the plan

### `design.md` is wrong where it says one invocation evaluates once

The "A worse scheduler / N evaluations instead of one" table claimed that a
worker pool pays N evaluations while one invocation with N installables pays
one. The first half is right. The second half is false: both pay N. The argument
against a worker pool survives on its other grounds, which are real and measured
in section 1 (lock waiting, independent `max-jobs`, oversubscription), but the
evaluation line must be struck.

### `tasks.md` task 2.8 must be deleted

It reads "Delete the vendored wrapper from task 1.1. Enumerating installables
makes an aggregator unnecessary." The measurement says the opposite: the
aggregator is the only one of the three approaches that makes evaluation O(1) in
the number of outputs. It is permanent, not scaffolding.

### The corrected plan shape

| Surface                               | Plan            | Why                                                                                                     |
| ------------------------------------- | --------------- | ------------------------------------------------------------------------------------------------------- |
| `xi build .#a .#b .#c`                | `Installables`  | N is small and user-chosen; N evaluations is acceptable and the user asked for exactly these            |
| `xi build --all`, `xi ci` build stage | **`Aggregate`** | N is the whole flake; one evaluation instead of N, with parallelism and per-derivation reporting intact |
| `xi check`                            | `FlakeCheck`    | `nix flake check` takes no installables                                                                 |

Three plan variants, not two.

### The new design tension this creates

The aggregate has to know which output categories to depend on, and it does that
**inside Nix**, because that is what makes it one evaluation. But
`openspec/project.md` names `crates/xi-core/src/flake_output.rs` as the single
source of truth for output categories, and that is Rust.

devour-flake's own list covers `packages`, `apps`, `checks`, `devShells`,
`nixosConfigurations`, `darwinConfigurations` and
`legacyPackages.<system>.homeConfigurations`. xi's taxonomy has 19 categories.
So a vendored aggregator either duplicates the taxonomy in Nix or is narrower
than xi's own model.

Three options, undecided here:

1. Generate the Nix aggregator from the Rust taxonomy, keeping one source.
2. Have the Nix side enumerate generically over the flake's own attributes so no
   list is needed on either side.
3. Accept the duplication and add a test asserting the two lists agree.

Option 2 is the most attractive and the least obviously possible; it needs its
own measurement.

## Sources

- devour-flake, the technique's primary description, including the "consumer
  flake" framing and the per-argument evaluation claim:
  <https://github.com/srid/devour-flake>
- Upstream request for a native equivalent, `nix build --all`, still open:
  <https://github.com/NixOS/nix/issues/7165>
- `nix-fast-build`, which takes the other route, parallel evaluation via
  `nix-eval-jobs` plus overlapping builds:
  <https://github.com/Mic92/nix-fast-build>
- `nix-systems/flake-outputs`, a smaller helper for enumerating buildable
  outputs: <https://github.com/nix-systems/flake-outputs>

"Virtual mirror flake" is not a term of art anywhere I could find; searching it
surfaces devour-flake and its relatives. The technique is real, the name appears
to be local.

## Reproducing

Probe flakes lived in `report-dag-probe/`, `report-eval-probe/`,
`report-eval-cost/` and `report-agg-par/`, all excluded by `report*` in
`.gitignore`, and were deleted after the run. Each was a no-input flake using
the sandbox's own shell as the builder, with shell arithmetic loops as timers,
so none of them fetches anything. Concurrency was read from the ordering of
`actBuild` start and stop events in `--log-format internal-json` rather than
from elapsed time; evaluation counts were read from `builtins.trace` firings.
