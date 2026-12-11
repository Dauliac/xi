---
name: xi-flow-plan
description: Phase two of the xi pipeline  -  turn a committed OpenSpec change into a live bead DAG with tiers, parallelism metadata, and a `change:<slug>` label. Trigger on "plan this", "decompose", "make the beads", "generate the beads from the spec", or when `xi-flow` routes here because an OpenSpec change exists with no DAG. Ends when `bd ready` surfaces the epic and the generated edges have been checked against the plan's own parallelism claims.
---

# xi-flow-plan - the spec becomes a DAG

## Steps

### 1. Decompose

```bash
beads-plan plan openspec/changes/<slug> --dry-run   # read it first
beads-plan plan openspec/changes/<slug>
```

Prefer this over hand-rolled `bd create` loops for anything OpenSpec-sourced. It
parses tasks.md, proposal.md, design.md and the spec deltas together, then
stamps `tier`, `complexity`, `parallelism` and `change:<slug>`. `beads-flow`
routes on that metadata; a hand-built DAG has none of it.

**Done when it reports the epic id, section count, task count and edge count.**

### 2. Check the edges against the plan

The dry run prints a section-level parallelism analysis that reads like
dependency edges and is not. Verify the real ones instead of trusting either:

```bash
for s in 1 2 3 4 5 6 7 8; do
  printf "%-4s " "$s"
  bd dep list <epic>.$s 2>/dev/null | grep -v parent-child | grep -oE '<epic>[.0-9]*' | tr '\n' ' '
  echo
done
```

Compare against tasks.md's preamble. When a section your plan calls independent
carries a cross-section blocker, that is drift: fix the edge with `bd dep`, and
say which one you fixed. When they already agree, say that plainly rather than
claiming a fix you did not make.

**Done when every cross-section edge matches a sentence in tasks.md.**

### 3. Give the epic its trail

The generated epic has no description. Beads discipline is that descriptions
link out rather than restate:

```bash
bd update <epic> --description "OpenSpec change: openspec/changes/<slug>/proposal.md
Design + seam rationale: openspec/changes/<slug>/design.md
Spec deltas: openspec/changes/<slug>/specs/<cap>/spec.md
Committed as <sha>."
bd note <epic> "<what the design withdrew, and the test that killed it>"
```

That note is how a later session avoids resurrecting a dead idea.

**Done when `bd show <epic>` prints the artifact paths.**

### 4. Offer the goal

The implem phase outlives a turn, so hand the operator a `/goal` whose condition
is a checkable state. Name the epic and the stopping point.

## Beads live in Dolt, not git

Nothing from this phase appears in `git status`. Under the conservative profile
this repo declares, do not run `bd dolt push` or `git push` unless the operator
asks. Report the commands instead.

## Composes with

- `beads-decompose` - the general DAG-shaping discipline this specialises.
- `beads-flow` - the runtime that consumes the tier metadata stamped here.
- `xi-flow-implem` - the next phase, which reads `bd ready`.
