# Measurement: does an identity in a requirement heading survive archive?

Run 2026-11-20 against `openspec 1.15.0`, the version on this machine. This was
the proposal's single stated risk: if `openspec archive` rewrites headings,
every identity moves when a change merges and every reference dangles at once.

## Method

A throwaway OpenSpec root outside this repository, so nothing in
`openspec/specs/` was touched. One change, `id-probe`, with one capability
carrying one requirement whose heading was
`### Requirement: [PC-001] The identity survives the merge`, its tasks all
checked. Then `openspec validate id-probe`, then
`openspec archive id-probe --yes`, then read the merged file.

## Result: the identity survives verbatim

`openspec/specs/probe-cap/spec.md` after archive:

```markdown
# probe-cap Specification

## Purpose

TBD - created by archiving change id-probe. Update Purpose after archive.

## Requirements

### Requirement: [PC-001] The identity survives the merge
```

The bracket prefix is copied byte for byte. `openspec validate` also accepts it,
and echoes the full heading including the prefix in its warning text, so the
convention is compatible with the validator rather than merely tolerated by it.

## Two things this measurement found that the design had wrong

Both would have produced a verifier that silently reported the wrong numbers.

### 1. The heading that delimits requirements is not the same in both trees

A delta says `## ADDED Requirements`. The merged file says plain
`## Requirements`. A parser written against the delta spelling alone finds
**zero** requirements in every living specification, which is exactly the state
that must be distinguishable from "all satisfied".

The parser therefore accepts `## Requirements` and the four delta spellings, and
treats a capability file in which it finds none as a reported finding rather
than as an empty set.

### 2. Archive keeps a second copy of the delta

`openspec/changes/archive/2026-11-20-id-probe/specs/probe-cap/spec.md` is
retained alongside the merged file. So after any archive, each merged
requirement exists twice on disk: once in `openspec/specs/`, once in the
archive's copy of the delta.

A verifier globbing `openspec/changes/*/specs/**/spec.md` would count both and
report every archived requirement twice, with the archived copy tagged
`proposed` forever. `openspec/changes/archive/` is excluded from the scan, and
the exclusion is a test rather than a comment.

## Incidental: `xi-repl` is specified twice, in two shapes, disagreeing

`openspec/specs/xi-repl/spec.md` uses `# xi-repl Specification` plus
`## Purpose`, which the proposal noted as an anomaly with zero parseable
requirements. That is the shape `openspec archive` emits, `## Purpose` stub
included, so a first reading says archive produced it.

It did not. Checked:

| Location                                         | Shape                               | Requirements |
| ------------------------------------------------ | ----------------------------------- | ------------ |
| `openspec/specs/xi-repl/spec.md`                 | `## Purpose`, `### Entities`, prose | **0**        |
| `openspec/changes/xi-repl/specs/xi-repl/spec.md` | `## ADDED Requirements`             | **6**        |
| `openspec/changes/archive/`                      | empty                               | n/a          |

So the capability is specified twice. Six requirements sit unarchived in the
change, and a hand-written file in archive's output shape sits in the merged
tree carrying none of them. A reader who opens the merged specification, which
`openspec/project.md` names as the living source of truth, finds prose and no
requirements at all.

This is the first real instance of the class `[SS-007]`'s last scenario exists
for, and it is worse than that scenario describes: the file parses to no
requirements, the capability is not satisfied, and six requirements for it do
exist somewhere else. All three at once, and no artifact today reports any of
them.
