---
name: xi-flow-design
description: Phase one of the xi pipeline  -  turn a vague request into a published Artifact and a committed OpenSpec change with spec deltas. Trigger on "design this", "propose", "how should we build", "research this feature", "write the spec", or when `xi-flow` routes here because no shared understanding exists yet. Ends at `openspec validate` green and a commit; it never writes implementation code and never runs `/opsx:apply`.
---

# xi-flow-design - measure first, then propose

The failure this phase exists to prevent is a confident design built on an
assumed codebase. Every design in this repo that got reworked was reworked
because a premise went unmeasured, so measurement comes before proposal, and
every claim carries a citation.

## Steps

### 1. Measure the current behaviour

Reach for `codegraph explore "<symbols or question>"` before grep. Then probe
the live system where the design touches it: run the actual CLI, read the actual
JSON, check the actual config key. A design about `nix profile` that never ran
`nix profile list --json` is a guess.

Write down, for each claim, the `path.rs:line` that backs it. **Done when every
premise in your head has a citation or has been disproved.** Expect some to be
disproved; that is the phase working.

### 2. Publish the Artifact

Load `artifact-design` first, then write the page and publish with the
`Artifact` tool. The Artifact is where the operator argues with you, so it leads
with the mechanism and the trade-offs, not a summary.

Redeploy the same file path as the design changes. The URL is stable, and the
version label is where the evolution is legible.

**Done when the operator has seen it and the open questions are resolved or
explicitly deferred.**

### 3. Write the OpenSpec change

```bash
openspec new change <slug>
```

Fill four files. Do not run `/opsx:apply` - beads owns execution, and this phase
stops at `propose`.

- **proposal.md** - `## Why` carrying the measured gaps with citations,
  `## What Changes`, and `## Non-Goals`. The non-goals are load-bearing: write
  down the thing you refuse to build and why, or the next phase will build it.
- **design.md** - the seam, the alternatives considered, and what each
  alternative lost on. Name the gates the implementation must not trip.
- **specs/<capability>/spec.md** - `## ADDED Requirements`, each with
  `### Requirement:` and `#### Scenario:` blocks in GIVEN / WHEN / THEN form. A
  requirement with no scenario is a wish.
- **tasks.md** - numbered sections, `- [ ] N.M` checkboxes, with a preamble
  stating which sections are independent. `beads-plan` reads this directly.

**Done when `openspec validate <slug>` prints valid.**

### 4. Commit

Docs-only, so the Rust gates do not apply. The markdown formatter does:

```bash
deno fmt --check openspec/changes/<slug>/   # read the diff before applying
deno fmt openspec/changes/<slug>/
```

Read the fmt diff before applying it. A uniform dedent inside a fenced ASCII
diagram is safe; a ragged one has broken your alignment.

Stage only the change directory. This tree usually carries unrelated in-flight
work, and a formatter run at repo scope would sweep it in.

Write the body with `commit-rationale` and the `docs(openspec):` prefix this
repo uses. The `Evidence:` section carries the probes you actually ran. Claim
nothing you did not run.

## Record what you killed

When the design withdraws an earlier idea, write the withdrawal into `design.md`
with the test that killed it. Two real examples from this repo: a three-way
destination resolver died because the tool has one write path, and two proposed
components died the deletion test against components that already existed. Both
would have been rebuilt by a later phase that did not know.

## Hand off

Offer the operator the `/goal` line for the next phase, and name the slug.
