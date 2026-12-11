# Proposal: xi-spec-status-traceability

## Why

Nothing in this repository can answer "is this requirement implemented". Not
because the information is hard to find, but because the two artifacts that look
like they answer it are both measuring something else, and the gap between them
has grown large enough to be measured rather than argued about.

### 1. Task checkboxes measure intent, not code

`openspec list` prints a completion ratio per change. Taken literally, 30 of 37
changes have done nothing. That is false, and one case proves it:

| Signal           | Value                                                                                                                                                                                                      |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `openspec list`  | `xi-sources-observability   0/25 tasks`                                                                                                                                                                    |
| On disk          | `crates/xi-sources-observability/src/` holds 11 modules: `config.rs`, `events.rs`, `fields.rs`, `journald.rs`, `lib.rs`, `metrics.rs`, `otlp.rs`, `redact.rs`, `rotating.rs`, `server.rs`, `subscriber.rs` |
| Its own task 1.1 | "Land `specs/xi-sources-observability/spec.md`"                                                                                                                                                            |
| That file        | exists, `openspec/specs/xi-sources-observability/spec.md`, 7 requirements                                                                                                                                  |

So the change has shipped a crate, landed its spec, and reports zero. In the
other direction, its task 2.1 names `crates/xi-sources/src/observability.rs`, a
path that does not exist and cannot, because the crate was named
`xi-sources-observability` instead. The checkbox list is stale in both
directions at once: unchecked work that is done, and checkable work that was
redefined.

A checkbox is a claim an author types once and nobody rereads. It cannot drift
toward the code because it has no connection to it.

### 2. `openspec/specs/` is not a living source of truth yet

`openspec/project.md` says "Design work: this directory". The archive step is
what makes that true, and it has never run:

| Measure                                        | Count                      |
| ---------------------------------------------- | -------------------------- |
| Active changes                                 | 37                         |
| Archived changes (`openspec/changes/archive/`) | **0**                      |
| Capabilities in `openspec/specs/`              | 3                          |
| Requirements in `openspec/specs/`              | 22                         |
| Requirements in change deltas                  | 336, across 50 delta files |

So 94% of the specified surface sits in proposals, and the three capabilities
that did reach `openspec/specs/` got there without an archive. One of them,
`openspec/specs/xi-repl/spec.md`, contains **zero** `### Requirement:` headings;
it is written as Purpose plus Entities prose. Its change reads
`xi-repl 0/30 tasks`. A tool reading that file finds no requirements, which is
indistinguishable from a capability that is fully satisfied.

### 3. `bd` knows about work, not about satisfaction

674 beads, 653 open. Beads is the right tool for what it does and it is not
this: a closed bead means somebody finished a task, which is upstream of whether
a requirement holds. `xi-m89v` in `crates/xtask/arch-allowlist.json` is recorded
as CLOSED while the violation it was meant to remove is still allowlisted,
"waiting on a spec decision". Closed bead, unsatisfied rule.

### The case that motivated this, and what it actually shows

The reported symptom was "the xi ci is not working because xi does not
reimplement with nix-fast-build". Measured, that sentence contains three
separate facts, and the word "implemented" is ambiguous across all three:

| Fact                                    | Evidence                                                                                                                                                            | True?  |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| The nix-fast-build backend exists in xi | `crates/xi-flake/src/lib.rs:1626` (`has_nix_fast_build`), `:1653` (`build_all_nix_fast_build`), dispatched at `crates/xi-flake/src/ci.rs:815`                       | yes    |
| It is documented and configurable       | `docs/guides/ci.md`, `.xi.toml [ci] backend`, `config.toml [build] ci_backend`, all three module systems expose `ci_backend = "nix-fast-build"`                     | yes    |
| xi uses any of it in its own CI         | `xi ci` appears in **no** workflow. `build.yaml` runs `nix build -L --no-link`; `check.yaml` runs `just check`; `test.yaml` runs `nix develop --command cargo test` | **no** |

The backend is implemented. The dogfooding is not. Today there is no artifact in
which those are different answers, because there is no requirement that says xi
validates its own flake with `xi ci`, and therefore nothing that can report it
as unmet.

Worse, the pipeline is red for a fourth reason nobody has connected to any spec:
`.github/workflows/test.yaml:55` and `:76` pass `--no-nom` to `xi os switch` and
`xi darwin switch`. That flag was deliberately removed, and
`crates/xi-deploy/src/unified_args.rs:391` is a test named
`the_removed_no_nom_flag_is_rejected`. The workspace asserts the flag is
rejected while the workspace's own CI passes it. Two artifacts in one repository
holding opposite positions, both green in their own terms.

## What changes

A requirement gets an identity, a satisfying site points back at it, and a
command reports the join.

1. **Requirement IDs.** A requirement may carry a stable ID in its heading. IDs
   are per capability and assigned by hand, never derived from title text or
   position.
2. **`satisfies:` markers.** A source file, test, manifest, or workflow may
   carry `satisfies: <capability>/<id>` in a comment. The file is the key.
3. **`cargo run -p xtask -- spec-status`**, reporting each requirement's state,
   with `--json` emitting `xi.spec-status/v1` and `--bless` ratcheting the
   baseline down.
4. **A `xi-spec-status` flake check**, next to `xi-arch` and `xi-inventory` in
   `nix/checks.nix`, failing on drift and only on drift.

### Five states, because "implemented" is not one bit

| State      | Meaning                                                                              |
| ---------- | ------------------------------------------------------------------------------------ |
| `unkeyed`  | the requirement has no ID, so nothing can point at it                                |
| `missing`  | ID exists, no marker anywhere names it                                               |
| `claimed`  | markers exist, all in non-test files: an author's assertion that nothing can falsify |
| `verified` | at least one marker sits in a test file, so a run can contradict it                  |
| `dangling` | a marker names an ID no spec defines                                                 |

`claimed` and `verified` are separated because they carry different weight, and
collapsing them is how a traceability matrix becomes decoration. A comment in
`src/` saying a requirement is met is worth exactly as much as the author's
attention that day. A marker on a test means something fails when it stops being
true.

### What the gate fails on, and what it refuses to fail on

Only `dangling`, plus a ratchet. **`missing` is never a build failure.**

336 of 358 requirements are proposals for work not started. A gate that failed
on those would land red across the whole tree, and
`crates/xtask/arch-allowlist.json` already records what that costs: "A gate that
lands red with mostly false positives is the gate that gets ignored." That
lesson was paid for once in this repository and is not being re-bought.

So the report is the primary artifact and the gate is narrow:

- `dangling` always fails. A marker pointing at nothing is unambiguously wrong,
  and it is the failure mode that makes every other number untrue.
- `unkeyed` fails above a recorded baseline, ratcheting down only.
- A requirement that was `verified` and became `claimed` or `missing` fails.
  Losing evidence is a regression even when the count looks the same.

### Provenance decides whether `missing` is interesting

Requirements are read from both trees and tagged by where they came from:

- **living** (`openspec/specs/`): `missing` here is a real finding. The
  capability is merged; nothing is pending.
- **proposed** (`openspec/changes/*/specs/`): `missing` is the normal resting
  state and is reported as information.

This gives the archive step a consequence it has never had. Archiving is what
moves a requirement from informational to reported-against, which is a reason to
archive beyond tidiness, and the absence of that reason is a fair explanation
for why zero changes have been archived in nine days of work.

## What is explicitly NOT in scope

- **Proving that code satisfies a requirement.** A marker records that a person
  pointed at a file. Nothing here reads the requirement's prose and checks the
  code against it, and no report wording may imply otherwise. Requiring a test
  marker for `verified` is the mitigation, and it is a weaker claim than it
  looks: the test may assert the wrong thing.
- **Backfilling 358 IDs.** There is no flag day. IDs are added to the
  capabilities being worked on, `unkeyed` carries a ratcheting baseline, and the
  number goes down as changes land.
- **Fixing the CI defects this proposal measured.** The `--no-nom` breakage and
  the absent dogfooding are filed as beads. They are the evidence that motivated
  the mechanism, not its payload, and bundling a red-pipeline fix into a tooling
  change hides both.
- **Deriving IDs from requirement titles.** Zero backfill cost, and every
  retitle silently breaks every marker pointing at it. The titles in this tree
  are full sentences and get edited.
- **Replacing `bd` or the task checkboxes.** Beads keeps owning work state.
  Checkboxes keep recording author intent. This adds the third fact neither
  holds.

## Impact

- **Affected specs**: a new `xi-spec-status` capability. `openspec/project.md`
  gains the ID convention under Tracking.
- **Affected code**: `crates/xtask/src/` gains a `spec_status/` module and a
  `SpecStatus` subcommand; `crates/xtask/spec-status-baseline.json` is new;
  `nix/checks.nix` gains one check.
- **Affected docs**: `docs/by-feature.md` from `xi-docs-feature-index` links the
  report, which is the question its own State column is forbidden to answer.
- **Risk**: the ID-in-heading convention has to survive `openspec archive`
  merging a delta into a living spec. If archive rewrites headings, IDs move and
  every marker dangles at once. This is the one thing that must be measured
  before anything is built, and it is task 0.
