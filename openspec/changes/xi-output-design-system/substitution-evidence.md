# Substitution evidence: three cache cases, and what one path could not show

This closes task 13.2 and records the measured substitution channel, which is
what any cache-progress surface is built on. It exists because `ANALYSIS.md`
F10 ended by naming its own limit: both of its cases substitute exactly one
path, so the counts were confirmed while contention and ordering among many
were not observed at all. Task 13.1 added the third case. This is what it
measured.

`lab/` is untracked and excluded from the nix fileset, so the numbers are
embedded here rather than referenced: nothing in this document may depend on
`lab/` existing. The captures that produced them are
`lab/nix-error-dx/logs/s0*/internal.jsonl`, written by
`lab/nix-error-dx/harness/run.sh` and read by
`lab/nix-error-dx/harness/subcheck.py`.

## The three cases

| case                    | substituter | copy-path | file-transfer | kind-100 expectation |
| ----------------------- | ----------- | --------- | ------------- | -------------------- |
| `s01-substitute-local`  | `file://`   | 1         | **0**         | 288 bytes            |
| `s02-substitute-remote` | `https://`  | 1         | 1             | 1 189 320 bytes      |
| `s03-substitute-many`   | `file://`   | **13**    | **0**         | **4 400 bytes**      |

`subcheck.py` reports 3 cases, 0 not a real substitution. That verdict is the
one property worth asserting: a capture is only a substitution if the source
store is the cache. Omit `--from` and nix finds the payload locally, copies it
from there, and emits a copy-path event with the same kind, the same byte
expectation and the same progress results. The source store is the only field
that tells them apart.

`s03`'s payload is a closure of 13 tiny paths, 663 bytes on disk: twelve
distinct leaves plus a root that references each one by writing its store path
into a file, so the leaves are in the runtime closure rather than only the
build closure. `nix copy` walks the runtime closure, which is what makes this
many paths instead of one.

## What `s03` settles that one path structurally could not

**The aggregate's byte expectation is a SUM, not a per-path value.** This is
the finding a single-path case cannot produce. In `s01` the aggregate
expectation and the only path's own total are both 288, so the capture is
consistent with either reading. In `s03` they are three different numbers:

```
12 leaves x 288 bytes  =  3 456
        + root 944     =  4 400   <- the aggregate's kind-100 expectation
```

Each of the 13 paths carries its own expectation (288 per leaf, 944 for the
root) on its own activity id, while 4 400 arrives once on the aggregate. So a
renderer that attaches the aggregate figure to a path, or sums the per-path
figures expecting to recover it from somewhere else, is wrong in a way the
one-path corpus could not reveal.

**The kind-103 aggregate counts paths, and now visibly so.** It reads
`done 0..13 of 13` in `s03`, against `0..1 of 1` in both `s01` and `s02`. At
one path a path counter is indistinguishable from a flag that flips once.

**Every path is its own activity id.** 39 progress results across 14 activity
ids: the aggregate plus one per path. There is no single copy-path activity to
anchor a bar to, which is the structural reason the per-id rule from F10 is not
merely advisable but forced.

**Ordering is constrained, not arbitrary, and not sorted.** The 13 copy-path
activities start in this order:

```
leaf-5  leaf-8  leaf-4  leaf-10  leaf-1  leaf-6  leaf-2
leaf-3  leaf-12 leaf-9  leaf-7   leaf-11 many-paths
```

Two separate facts, and a renderer needs both. The twelve leaves arrive in an
order that is neither alphabetical by store path nor numeric by leaf index, so
no stable sort may be assumed. The root arrives **last**, after every leaf it
references, because nix copies a path's dependencies before the path itself.
So dependents follow their dependencies, while siblings are unordered. A
display that sorts rows for stability is re-ordering a stream whose only real
guarantee is that partial one.

**The local flavour still emits no transfer activity at 13 paths.** 0
file-transfer activities, confirming F10's first finding holds at scale rather
than only for a single path. A progress display exercised solely against a
local cache never renders its transfer lane and looks correct throughout.

## Carried forward from F10, unchanged by the third case

**A local and a remote cache do not emit the same events.** `file://`
populates copy-path (kind 100) and nothing else. `https://` populates copy-path
and file-transfer (kind 101).

**One remote substitution reports three denominators in three units at once.**
From `s02`, on three distinct activity ids:

| activity id | kind | unit                             | reaches   |
| ----------- | ---- | -------------------------------- | --------- |
| `...4871`   | 101  | bytes, compressed on the wire    | 1 189 356 |
| `...4870`   | 100  | bytes, uncompressed in the store | 1 189 320 |
| `...4869`   | 103  | paths                            | 1         |

Keyed per id, `done` never exceeds `expected`. Merged across ids it appears to,
because the compressed total exceeds the uncompressed one. 892 progress results
arrive on those three ids, 744 of them on the transfer alone.

**`resSetExpected` names a kind in its payload but arrives on the aggregate's
id.** True in all three cases: the expectation for kind 100 arrives on the
kind-103 activity. Attaching the total to "the activity whose kind this is"
attaches it to the wrong row.

**The kind-100 expectation is bytes, not a path count.** 288 for a 288-byte
payload, 1 189 320 for a 1.1 MiB one, 4 400 for a 13-path closure. A
byte-denominated cache bar therefore has a real measured total, which is what
distinguishes it from a build bar, which has none.

## What is still not observed

A stalled transfer among many. `s03` establishes contention and ordering, and
every one of its paths completes. A transfer that stalls or fails partway
through a multi-path substitution is a distinct event shape and remains
uncaptured, because provoking it needs a substituter that can be interrupted
mid-stream rather than a local directory. `s02` is the only remote case and it
substitutes one path.

Stated here rather than left implicit, for the same reason F10 stated its own
limit: a renderer built against this corpus has not seen a stall, and the
retirement path for one is therefore unverified.
