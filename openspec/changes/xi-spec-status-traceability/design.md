# Design: xi-spec-status-traceability

## What this mechanism can and cannot know, decided first

Everything below follows from one limit, so it goes at the top rather than in a
caveats section at the bottom where nobody reads it.

**A marker records that a person pointed at a file.** It does not record that
the file satisfies the requirement. No static analysis here reads a
requirement's prose, and none could: the requirements in this tree are
paragraphs of English containing words like "MUST remain publishable on its
own".

Three designs were available and two of them lie:

| Design                                                      | What it would claim    | Why it was rejected                                                                                                         |
| ----------------------------------------------------------- | ---------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| Boolean per requirement                                     | "implemented"          | A single bit cannot distinguish an author's comment from a passing test, and readers will take the strong reading           |
| Coverage percentage                                         | "84% implemented"      | An aggregate over two incomparable kinds of evidence, which is a number that cannot be wrong and therefore cannot be useful |
| Five states, one of them meaning "nothing can falsify this" | where declarations are | what is built                                                                                                               |

The states are the design. Everything else is plumbing.

## Why not reuse the three signals that already exist

Each was considered properly, because adding a fourth tracking artifact to a
repository that has three is a cost that needs justifying.

**Task checkboxes.** They record what an author intended to do, at the moment
they wrote it down. `xi-sources-observability` reads `0/25` with eleven modules
shipped and its own spec landed, and names a path
(`crates/xi-sources/src/observability.rs`) that never existed. The artifact has
no connection to the tree, so it cannot drift toward it; it can only drift away.
Fixing the checkboxes by hand would restore the number and restore nothing about
the mechanism that lost it.

**`bd`.** Beads owns work state and does it well across 674 issues. But a closed
bead means a task finished, which is upstream of whether a requirement holds.
The counter-example is already recorded in this repository:
`crates/xtask/arch-allowlist.json` carries `xi-m89v` as CLOSED while the
violation it was created to remove is still allowlisted, "waiting on a spec
decision". Closed bead, live violation, and both records honest.

**`openspec status`.** It reports artifact completion: does this change have a
proposal, a design, deltas, tasks. Four of four for both changes in this
session, neither of which has a line of implementation. It answers "is the plan
written", which is the question it should answer.

None of the three is broken. The fourth fact simply has no owner.

## Identity: hand-typed, bracketed, per capability

### Why not derive it from the title

Zero adoption cost, which is the whole appeal with 358 requirements to cover.
Rejected because the titles here are sentences, and sentences get edited: "Nix
state is three modules, split by what can be tested" is a title somebody will
tighten. Every marker pointing at its slug breaks on that edit, and the author
tightening a sentence has no reason to expect they are touching an interface.

A retitle under hand-typed identities changes nothing. That is the property
worth paying for.

### Why not derive it from position

Rejected on evidence from this repository rather than on principle.
`crates/xtask/arch-allowlist.json` records what positional keys cost: the
architecture gate keyed violations by `path:line` until an entry needed
re-pinning by hand because a doc comment grew and pushed an unchanged
declaration thirty-three lines down the file. Its own note draws the conclusion
in capitals, "A KEY IS NEVER A LINE NUMBER", and the reason given is the one
that matters here: an entry needing re-pinning whenever nearby prose is edited
trains a reader to update it without rereading what it asserts.

The same argument applies twice over in this design: once to requirement
identity, once to the marker. Both are keyed by the thing that does not move.

### Scope and spelling

`[SS-001]`, in the heading, after `Requirement:`. Unique within its capability;
the capability directory name supplies the rest, so a full reference is
`xi-spec-status/SS-001`.

Measured rather than assumed: `openspec 1.15.0` accepts the bracket prefix,
echoes the full heading in validator output, and `openspec archive` copies it
byte for byte into the merged specification. Recorded with method in
`measurement-archive-preserves-ids.md`. That measurement retires the risk the
proposal flagged, and it found two parser rules the design had wrong, which is
the reason it was run before any code was planned.

## The marker: a comment, keyed by file, in any text file

```rust
// satisfies: xi-flake-ci/CI-004
```

```yaml
# satisfies: xi-flake-ci/CI-009
```

**Keyed by file, never by line.** Same lesson as above. Moving a marker within
its file changes nothing in the report.

**Any text file, not just Rust.** This matters more than it looks, and the
motivating case proves it. "xi validates its own flake with `xi ci`" is
satisfied by a line in `.github/workflows/`, not by a function. A mechanism that
only read Rust comments could not express the single requirement that started
this whole investigation, and would have reported the capability as fully
covered while the pipeline sat red.

**Multiple markers per requirement, multiple requirements per file.** Both are
normal. A requirement about a crate's dependency discipline is satisfied by a
manifest and a test; a test module often covers several requirements.

## The five states, and which one the gate cares about

| State      | Condition                                         | Gate                                |
| ---------- | ------------------------------------------------- | ----------------------------------- |
| `dangling` | marker names an identity no specification defines | **always fails**                    |
| `unkeyed`  | requirement has no identity                       | fails above baseline, ratchets down |
| `missing`  | identity exists, no marker names it               | never fails                         |
| `claimed`  | markers exist, none in a test file                | never fails                         |
| `verified` | at least one marker in a test file                | failing to stay here fails          |

### Why `missing` must never fail the build

336 of 358 requirements describe work not started. A gate failing on them lands
red across the entire tree on day one.

This is not a hypothetical. `crates/xtask/arch-allowlist.json` records the same
mistake being avoided at real cost in this repository: the
`formatting-outside-layers` class first found 382 findings in 54 files and was
narrowed by four measured refinements down to 12 in 5, and the note explains why
the work was done rather than shipping the 382: "A gate that lands red with
mostly false positives is the gate that gets ignored."

A `spec-status` gate failing on `missing` would be that gate, except worse,
because its findings would not even be false positives. They would be true
statements about unstarted work, which is the kind of red nobody can ever act on
and everybody learns to pass with `--no-verify`.

### Why `claimed` and `verified` are separate

A comment in `src/` asserting a requirement is met is an unfalsifiable claim. A
marker on a test is backed by something that fails when the behaviour stops.
Reporting both as satisfied produces a count that is an aggregate over two kinds
of evidence, which is precisely the percentage this design rejected in its first
table.

The honest reading of `verified` is still weak: the test may assert the wrong
thing. `[SS-004]` therefore constrains the report's wording, not just its
numbers, because a reader takes the strongest available reading of a summary
line and the summary line is all most readers see.

### Why losing `verified` is a failure

A requirement with a test marker, whose last test marker is deleted, is a
regression that no count catches: `verified` drops by one and `claimed` or
`missing` rises by one, and the total is unchanged. So the baseline records
state per identity, not just totals.

This is the one place a per-identity record is unavoidable, and it is the reason
the baseline is a file rather than a pair of integers.

## Provenance: the join that makes the report readable

Requirements come from two trees with different meanings for the same state:

| Tree                        | Heading spelling                                             | `missing` means                                         |
| --------------------------- | ------------------------------------------------------------ | ------------------------------------------------------- |
| `openspec/specs/`           | `## Requirements`                                            | a finding: the capability is merged, nothing is pending |
| `openspec/changes/*/specs/` | `## ADDED` / `MODIFIED` / `REMOVED` / `RENAMED Requirements` | the ordinary state of a proposal                        |

Both spellings are required and the measurement is why: a parser written against
the delta spelling alone finds zero requirements in every merged specification,
which is indistinguishable from a capability that is fully satisfied. That bug
would have shipped.

`openspec/changes/archive/` is excluded. Archive retains its own copy of the
delta beside the merged file, so scanning it double-counts every archived
requirement and tags the duplicate `proposed` permanently. Excluded by a test,
not by a comment, because the directory is empty today and a test is the only
thing that will still be true when it is not.

### The side effect worth naming: archiving acquires a consequence

Today, archiving a change is tidiness, and zero of 37 changes have been
archived. Under this design, archiving is what moves a requirement from
informational to reported-against. That is a reason to archive that did not
previously exist, and its absence is a fair explanation of the zero.

This is a deliberate incentive and not a side effect, but it is also not a
licence to archive early: archiving a change whose work is unfinished moves its
requirements into the group where `missing` is a finding, which is accurate and
will be noisy. The right order stays: finish, then archive.

## Where it lives, and the precedent it copies

`crates/xtask/src/spec_status/`, a `SpecStatus` subcommand, and a
`xi-spec-status` check in `nix/checks.nix` beside `xi-arch` and `xi-inventory`.

The shape is copied from `xtask arch` deliberately, down to the details that
look incidental:

- `--json` emitting a versioned envelope, `xi.spec-status/v1`, matching
  `xi.arch/v2` and `xi.inventory/v1`.
- `--bless` that **only ever ratchets down**, and refuses outright while any
  `dangling` finding exists.
- A baseline file carrying a `bead` per allowed `unkeyed` capability, because
  the arch allowlist's note records that requiring one is what stops an allowed
  violation decaying into a forgotten one.
- Prose worth keeping lives in a `NOTE` constant in Rust, not in the JSON. The
  arch allowlist learned this the hard way: its note array is regenerated on
  every `--bless`, and a sentence that lived only in the JSON was silently
  deleted by the next bless.

Copying an idiom the repository already enforces costs one reader one learning
curve instead of two.

## What this change deliberately does not do

- **Fix the CI defects it measured.** `.github/workflows/test.yaml:55` and `:76`
  pass a flag `crates/xi-deploy/src/unified_args.rs:391` asserts is rejected,
  and no workflow runs `xi ci`. Both are filed as beads. A red pipeline fixed
  inside a tooling change hides the fix in the tooling review and hides the
  tooling in the fix.
- **Catch the `--no-nom` class of defect.** A marker on `test.yaml` would not
  have caught it: the file would have declared it satisfies a CI requirement and
  said nothing about the flags it passes. Checking that the project's own
  pipelines invoke only flags its CLI accepts is a different gate, worth having,
  and not this one. Filed.
- **Backfill 358 identities.** No flag day. Identities are added to capabilities
  as they are worked on, `unkeyed` ratchets down, and the two changes in this
  session each ship with identities from the start as the working example.
