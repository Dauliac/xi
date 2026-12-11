---
name: xi-flow
description: Router for this repo's four-phase delivery pipeline  -  design, plan, implem, review  -  and the one place that says which phase you are in and which phase skill owns it. Trigger when a request names a phase word ("design this", "plan it", "implem the feature", "review the diff"), when a request would cross a phase boundary (a spec that needs beads, beads that need code, code that needs review), when you are about to set a `/goal` or launch a `/workflows` fan-out, or when resuming an effort and the phase is unclear. Do not trigger for single-file edits, known-cause bug fixes, or spikes  -  those skip the pipeline entirely.
---

# xi-flow - four phases, one artifact trail

Each phase ends in a durable artifact the next phase reads. The trail is the
point: a phase that leaves nothing behind cannot be resumed, and this repo's
efforts routinely span sessions.

```
design ──▶ plan ──▶ implem ──▶ review
  │          │         │          │
artifact   bead DAG  commits   findings
openspec   /goal     /workflows /workflows
```

## Which phase am I in

Read the request, then pick the row whose artifact does not exist yet.

| Artifact missing                       | Phase  | Skill            | Colour  |
| -------------------------------------- | ------ | ---------------- | ------- |
| No shared understanding of the problem | design | `xi-flow-design` | blue    |
| An OpenSpec change exists, no bead DAG | plan   | `xi-flow-plan`   | magenta |
| A bead DAG exists, beads are open      | implem | `xi-flow-implem` | yellow  |
| Code landed, nothing has reviewed it   | review | `xi-flow-review` | green   |

Tell the operator the colour on a line of its own:
`Phase: <phase> -> run
/color <colour>`. You cannot run `/color` yourself; only
their keypress does.

## Skipping the pipeline

Run the phases for multi-file refactors, new capabilities, and anything whose
reasoning must outlive the session. Go straight to editing for a single-file
change, a bug whose cause you already know, or a spike you intend to throw away.
State which one you picked in your first reply.

## The two commands this pipeline leans on

**`/goal <condition>`** pins a session to an outcome. The operator types it; you
cannot. It blocks stopping until the condition holds, which is what keeps a long
phase from being abandoned halfway. Offer a `/goal` line whenever a phase will
outlive one turn, and write the condition as a checkable state ("the OpenSpec
change is committed and the beads exist"), not as an activity ("work on the
spec").

**`/workflows`** watches a running `Workflow` fan-out. You launch the fan-out
with the `Workflow` tool; the operator types `/workflows` to watch it. Launch
one only when the operator has asked for orchestration in their own words, or
has already set a `/goal` naming it. One well-scoped fan-out per phase beats one
giant script: you stay in the loop between them.

Launch a saved script by `scriptPath` (`.agents/workflows/<name>.js`) rather
than by `name`: the registry resolves only its built-ins here.

## Phase hand-off contract

A phase is done when its artifact exists and the next phase can start from the
artifact alone, with no memory of this conversation. Check that literally: if
the next phase would need you to explain something, write it into the artifact
instead.

Carry these across every boundary:

- **The change slug.** One slug names the OpenSpec change, the bead label
  (`change:<slug>`), and the branch. Pick it in design and never rename it.
- **The citations.** Every claim about current behaviour carries a
  `file.rs:line`. They survive into the spec, the bead notes, and the commit
  bodies, so a reviewer can check them without re-deriving anything.
- **The withdrawals.** When a phase kills an earlier idea, record what died and
  the test that killed it. A later phase that does not know this will resurrect
  it.

## Composes with

- `phase-color` - the colour suggestion, which this skill's table mirrors.
- `beads` / `beads-decompose` / `beads-flow` - the tracker under `plan` and
  `implem`.
- `commit-rationale` / `pre-commit-lint` - the gate and body rules every phase
  that commits obeys.
- `codegraph` - how every phase looks up a symbol before grepping for it.
