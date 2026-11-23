---
name: xi-flow-implem
description: Phase three of the xi pipeline  -  drive an existing bead DAG to landed, gated, committed code, choosing between a `Workflow` fan-out, herdr tabs, or a direct serial loop based on how many beads are genuinely independent. Trigger on "implem", "implement the feature", "build it", "work through the beads", "drive the epic", or when `xi-flow` routes here because a bead DAG exists with open beads. Ends with every claimed bead closed, the repo's own gates green, and one commit per bead.
---

# xi-flow-implem - pick the fan-out that matches the DAG

## Pick the mechanism first

Count the beads `bd ready --labels change:<slug>` actually returns, then pick
once and say which you picked.

| Independent beads | Mechanism                | Why                                          |
| ----------------- | ------------------------ | -------------------------------------------- |
| 1                 | direct, in this checkout | A fan-out costs more setup than the work     |
| 2 to 4            | `Workflow` fan-out       | Headless, cheap, and the operator watches it |
| 5+, write-heavy   | herdr tabs via `implem`  | Operator can address any one agent by hand   |

A `Workflow` needs the operator's own words asking for orchestration, or a
`/goal` that already names it. Without that, run the direct loop and offer the
fan-out as a next step.

## The serial loop

```bash
bd ready --labels "change:<slug>"
bd update <id> --claim
# implement
bd note <id> "<why it was done this way, not what was done>"
bd close <id>
```

Beads carrying `blocking:human` stop the loop. Print the title and what it
needs; the operator decides.

A bead whose work fails stays open with the failure in a `bd note`. Do not close
it and do not auto-retry: the next bead may depend on this one actually working,
and a silent skip poisons the DAG.

## The parallel fan-out

Sections that share a crate need isolation, so pass `isolation: "worktree"` per
agent. A fresh worktree has no codegraph index of its own, so each agent runs
`codegraph index` before it reads anything.

Order matters more than width. A section that changes a shared facade type
(`Value`, `InventoryItem`) runs **before** the sections that consume it, in a
`pipeline` stage of its own. Running them concurrently produces four agents
inventing four versions of the same enum variant.

## Gates, every bead, before the commit

This repo's runner is `just`. Run the gates that exist, in order, stop at the
first failure:

```bash
herdr-run --role gates just fix
herdr-run --role gates just check
herdr-run --role gates just test
```

`just fix` includes `deno fmt .` at repo scope. When the tree carries unrelated
in-flight work, run the formatter scoped to your own paths instead, and say so.

Read failures verbatim and fix the root cause. Redirect test output to a file
and check the exit code on its own line rather than piping through `tail`, which
both truncates the summary and masks the exit status.

Verification run while another agent is still writing to the same checkout races
and silently reports nothing failing. Confirm the siblings are idle first.

## Commit per bead

One bead, one commit, written as the bead closes rather than saved up. Two
agents committing at once in one checkout is the race that corrupts output, and
a small window is the whole defence.

Use `commit-rationale` for the body and the repo's conventional prefix. The
`Refs:` line carries `bd:<id>` and `openspec:<slug>`, which is the only thing
tying the diff back to the reasoning once the session is gone.

## Plan drift

When the implementation contradicts the spec, stop. Update the OpenSpec artifact
in the same commit that changes the code, and `bd note` the affected bead
pointing at it. Later beads decompose against that artifact; letting it go stale
means they decompose against a lie.

## Composes with

- `beads-flow` - the ready/claim/close loop and its tier-based dispatch.
- `implem` - the herdr tab-per-bead mechanism for the 5+ case.
- `concurrent-worktrees` - why parallel writers get their own checkout.
- `pre-commit-lint` / `commit-rationale` - the gate order and the body.
- `xi-flow-review` - the phase that runs once the epic converges.
