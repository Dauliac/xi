---
name: xi-flow-review
description: Phase four of the xi pipeline  -  an end-to-end review of everything a change landed, run as a `Workflow` fan-out of independent lenses whose findings are then adversarially verified before any is reported. Trigger on "review the feature", "post e2e review", "e2e review", "review everything we built", or when `xi-flow` routes here because code landed and nothing has reviewed it. Distinct from `/code-review`, which reviews one diff; this reviews a change against its own spec.
---

# xi-flow-review - does the thing match what we said it would be

A diff review asks whether the code is correct. This phase asks a second
question a diff cannot: does the landed work satisfy the spec it was derived
from, and did it trip any of the gates the design named.

## Steps

### 1. Fix the baseline

Review the whole change, not the last commit:

```bash
base=$(git merge-base HEAD main)
git diff --stat $base..HEAD
```

### 2. Fan out the lenses

Launch the saved workflow, which the operator watches with `/workflows`:

```
Workflow({
  scriptPath: ".agents/workflows/xi-e2e-review.js",
  args: { slug, epic, base },
})
```

Pass `scriptPath`, not `name`. The saved-workflow registry resolves only its
built-ins here, so a bare name fails with "Workflow not found"; the path always
works.

Four lenses run concurrently, each blind to the others, because a single
reviewer finds what a single reviewer looks for:

| Lens             | Asks                                                         |
| ---------------- | ------------------------------------------------------------ |
| spec conformance | Does every `#### Scenario:` have something that satisfies it |
| layer discipline | Did a consumer format bytes, choose ink, or pick a width     |
| gate compliance  | Do the manifest, prompt-surface and elision gates still hold |
| correctness      | Inputs and state that produce a wrong answer or a panic      |

### 3. Verify before reporting

Every finding goes to independent skeptics prompted to **refute** it, and
survives only on a majority. A plausible-but-wrong finding costs the operator
more than a missed one, because they spend real time disproving it.

### 4. Report

Relay confirmed findings ranked worst first, and say what the review covered
that found nothing. A review that reports only problems reads as a review that
only looked where problems were.

File each confirmed finding as a bead under `change:<slug>` so it outlives the
session, and link it to the epic.

## When the review finds the spec was wrong

Sometimes the code is right and the scenario is wrong. That is a design-phase
result, not an implementation bug: update the spec delta in the same commit that
records the finding, and note it on the epic. Silent divergence is how the next
decomposition gets built against a lie.

## Composes with

- `code-review` - the single-diff review this phase wraps and widens.
- `hunk` - `hunk diff --watch` in a split so the operator reads along.
- `beads` - where confirmed findings land.
