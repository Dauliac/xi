# `tests/keep-going`

Two real `--log-format internal-json` recordings of a **multi-derivation** build
under `--keep-going`, in which some leaves fail and others succeed.

They exist because requirement `[BB-005]` of
`openspec/changes/xi-single-build-backend` has a scenario no capture in this
repository could satisfy, and the gap was measured rather than assumed:

> **GIVEN** a committed recording of a real structured event stream that
> contains a build failure, **WHEN** the reporting logic reads it, **THEN** the
> failure is attributed to the correct derivation.

## Why these are not in `tests/corpus/`

Every one of the 43 corpus captures is a **single-target** invocation and none
passes `--keep-going`. Ten of them open exactly one `actBuild` and the other
thirty-three open none, so nothing in the corpus shows a failed build and a
succeeded build side by side. `c01-success`, the capture named for succeeding,
opens zero `actBuild` at all: its output was already in the store.
`bdd_graph_view.rs` records the same discovery in its own words.

They could not be synthesised from what is there, either. Splicing two captures
collides their activity ids, and `ActivityGraph::open` silently drops a
duplicate id, so two builds sharing one would fold into a single row and a test
over them would pass while asserting nothing.

So a new recording was required. It is kept **out** of `tests/corpus/` on
purpose, for two reasons:

- `bdd_corpus_golden.rs` requires every corpus directory to appear in
  `support::CAPTURES` and to carry a `human.ansi` / `human.txt` pair, and that
  pair is the byte-for-byte oracle for `bdd_ansi_interpretation.rs`. The pair
  has to come from a pty through `lab/nix-error-dx/harness/clean.py`, and `lab/`
  is untracked and absent here.
- The corpus is a coherent set taken by one harness in one sweep. Adding a
  capture taken another way would make "all 43" mean two different things.

These two files carry the stream only, which is all `[BB-005]` needs.

## How they were made

Nix **2.34.7** (not Lix). Probe flakes with no inputs, built from `~/.cache` so
they sit outside any git work tree. Each leaf is a bare `derivation` with
`/bin/sh` as its builder, so nothing is pulled from a channel.

```
xi nix --unwrap build <leaf> <leaf> ... \
  --keep-going --no-link --log-format internal-json
```

| file                          | leaves | failing                                             | exit |
| ----------------------------- | ------ | --------------------------------------------------- | ---- |
| `one-failure.jsonl`           | 3      | `cap-bravo` (exit 3)                                | 1    |
| `two-failures.jsonl`          | 4      | `multi-two` (exit 7), `multi-four` (exit 9)         | 1    |
| `through-the-aggregate.jsonl` | 3      | `agg-bad-two` (exit 21), reached THROUGH the mirror | 1    |

`sh: sleep: not found` appears in several builder logs. That is real and is
kept: the probe's `/bin/sh` has no `sleep` on this machine, the builders carried
on regardless, and a capture edited until it looks tidy is no longer a
measurement.

## The one shape here that the corpus has never held

With **two** failures, nix emits a summary diagnostic naming every failure at
once, in a wording no corpus capture contains:

```
error: build of '/nix/store/...-multi-two.drv^out',
                '/nix/store/...-multi-four.drv^out' failed
```

With **one** failure that summary is absent; `one-failure.jsonl` has exactly one
error diagnostic. Both files are kept precisely because of that asymmetry: an
implementation that counts failures from the summary reports zero when one thing
failed, and one that counts per-builder diagnostics must not double-count when
the summary is also present.

Treat these as read-only measurements, like the corpus beside them.

## The third capture, and the bug it found

`one-failure` and `two-failures` submit installables **directly**. That is not
the shape `xi build --all` or `xi ci` use: since the mirror landed, both go
through an aggregate derivation. So both captures were green and both were of a
shape production does not take.

`through-the-aggregate.jsonl` closes that gap, recorded by aiming the
materialised mirror at a probe flake, which is exactly what the build path does:

```
xi nix --unwrap build "path:<mirror>#default" \
  --override-input flake "path:<probe>" \
  --no-link --keep-going --log-format internal-json
```

It failed on first run, in the worst direction: the failing leaf was reported as
having **succeeded**. Measured cause, and it is a one-field difference:

| submission           | `builder for '<drv>' failed` carries `raw_msg` |
| -------------------- | ---------------------------------------------- |
| installables, direct | yes                                            |
| through an aggregate | **no**                                         |

`Session::diagnostics()` filters on `raw_msg` being present, so through the
aggregate the only error text reaching attribution was nix's own summary,
`N dependencies of derivation '<mirror>.drv' failed to build`, which names xi's
scaffolding and not the operator's output. `failing_derivations` now reads every
error-level message.

One side finding, recorded because it was filed as a bug and refuted: the mirror
does **not** inflate the failure count. Nix opens an `actBuild` only for
derivations it starts, and the mirror depends on the failed leaf, so it never
starts and never gets a row. On a fully successful run it does build, and is
then one extra ok row for something that is not one of the operator's outputs.
