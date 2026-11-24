# Proposal: xi-nix-fact-repository

## Why

Every xi command that touches Nix asks Nix the same questions over again, and
nothing in the workspace knows that two commands asked the same thing. There is
no single representation of "what this flake is", so each crate grew its own
partial one, and no rule prevents the next crate from growing a seventh.

The operator-visible cost is latency: `xi show` evaluates a flake, then
`xi build` evaluates it again a second later, then the devshell daemon evaluates
it a third time, and none of the three can see the others' answers. The
architectural cost is that formatting decisions have nowhere to live but the
call site, which is how a view model ends up carrying pre-joined prose.

### 1. Six partial representations, one per crate, measured at 02372bd

| Type                  | Where                                                 |
| --------------------- | ----------------------------------------------------- |
| `FlakeSummary`        | `crates/xi-agent/src/schema.rs:134`                   |
| `FlakeReference`      | `crates/xi-agent/src/schema.rs:238`                   |
| `FlakeFeatures`       | `crates/xi-core/src/checks.rs:188`                    |
| `DaemonFlakeArgs`     | `crates/xi-develop/src/args.rs:179`                   |
| `FlakeFacts`          | `crates/xi-develop/src/status.rs:82`                  |
| `FlakeOutputsPayload` | `crates/xi-develop/src/daemon/state_responder.rs:251` |

None is wrong. Each is a view of the flake shaped for one caller, which is
exactly what a domain without a repository produces: the shape follows the
consumer because there is no canonical shape to follow.

### 2. The command door exists; the data door does not

`crates/nix-command` already carries 26 public functions and 10 member manifests
name it. That door answers "how do I invoke Nix" and it works.

FOUR files locate the binary through `nix_command::find_real_nix_binary()` and
then hand-roll the invocation rather than using the builder:

- `crates/xi-core/src/nix_trust.rs`
- `crates/xi-develop/src/env_file.rs`
- `crates/xi-flake/src/lib.rs`
- `crates/xi-flake/src/locate.rs`

CORRECTION, recorded because a first draft of this proposal got it wrong and a
wrong motivation in a design artifact is how later work decomposes against a
lie. That draft said "eight files bypass it and spawn `nix` themselves", from a
grep for `Command::new("nix")` OR the loose pattern `"nix")`. The loose half
matched things like `ext == "nix"` at `crates/xi-flake/src/lib.rs:812`, a
file-extension check. Measured properly: **zero** files hardcode
`Command::new("nix")`, 25 files use `NixCommand::new`, and the four above use
only the locate half of the door. So there is no bypass problem. There is a
partial-use problem, which is smaller, and it is NOT this change's motivation.

### 3. It is the unresolved half of `xi-ui-design-system-layers`

That change closed at 54 of 55 tasks with all five structural rules at zero
findings, and left two P1 beads open that are both the same defect seen from the
rendering end:

- `xi-xoz7`: the component tier's inventory renderer has no production caller,
  while the facade's draws every row an operator sees and keeps only
  `description`.
- `xi-0jfi`: `InventoryItem.description` is one `Option<String>`, so a consumer
  holding several facts pre-joins them with a hand-typed separator.

Two independent agents measured the obvious fix and both declined it, because
moving cells out of `description` deletes them from the renderer operators
actually get. The ruling that resolves it is NOT "make the two renderers agree".
It is that a view may format however it likes - `xi show` and `xi os status` may
legitimately own different components - **provided the data comes from one
place**. `description`-as-a-smuggling-channel is the defect, and it exists
because there is no repository to take the facts from.

## What changes

A repository layer that owns every Nix-derived fact, and a rule that no crate
may obtain one except through it.

1. **One typed representation per fact family**, replacing the six partials.
2. **One access path.** The repository is the only thing that may call
   `nix-command` for a fact-producing invocation.
3. **A fourth `xtask arch` class** enforcing it, the way the three tier rules
   are enforced today: a finding fails the build, a known finding needs an
   allowlist entry naming a bead.
4. **A shared lifetime**, so a fact one command paid for is a fact the next
   command does not.

## The vocabulary problem, first

`cache` is already taken and heavily so: `crates/xi-core/src/cache.rs` uses the
word 126 times and means the **binary cache** - substituters, push queues,
`xi cache retry`. A second meaning would make every existing sentence ambiguous,
including the remedies an operator reads.

This proposal therefore says **fact** and **fact store**, never "cache", for the
new concept. `FlakeFacts` at `crates/xi-develop/src/status.rs:82` already uses
the word in this sense, so the term is adopted rather than invented.

## The module split, ruled by the operator 2026-11-20

Three crates, not one. Recorded as
`docs/adr/0001-three-crates-for-nix-state.md`.

| Crate                  | Owns                                               | IO                       | Names an xi crate?        |
| ---------------------- | -------------------------------------------------- | ------------------------ | ------------------------- |
| `nix-command` (exists) | how to INVOKE Nix                                  | none, it builds commands | no, and must not          |
| `nix-facts` (new)      | what Nix SAID: types plus decode                   | none                     | no, and must not          |
| the fact store (new)   | lifetime and invalidation, with the three adapters | yes                      | may, but never a consumer |

The operator's requirement was that "the nix internal representation of xi
should be an independent module to be sure of the maintainability and deps
inversion with consumer of it". `nix-command` already satisfies exactly that one
layer down - standalone, `publish = true`, dependencies are `subprocess` and
`thiserror` and nothing else - so this is a precedent to copy rather than a
property to invent.

WHY THREE AND NOT TWO, which is the part worth keeping: decode and invalidation
are different risks with different test shapes. Decode is tested against
captured Nix output. Invalidation can only be tested by CONSTRUCTING state that
should be stale - and if decode sits in the same module, that test has to go
through it, so it needs a real store, a real flake and a way to dirty it. That
test then does not get written, and invalidation is the half that silently
serves a wrong answer. Splitting it out is what makes the dangerous half
assertable at all.

The seams both pass the one-adapter-is-hypothetical test: `nix-facts` has two
real adapters of its input (live Nix output, and fixtures), and the fact store
has three (in-memory, daemon-hosted, on-disk).

## The hard part: lifetime and invalidation

This is where the change lives or dies, and it deserves the design document
rather than this file. Three lifetimes exist and they are not the same problem:

| Scope                              | Holder                       | Already exists?                                                                                                        |
| ---------------------------------- | ---------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| One process, one invocation        | an in-memory memo            | no                                                                                                                     |
| Across processes, devshell running | the develop daemon           | PARTLY - `daemon/state_responder.rs` and `state_meta.rs` already answer state queries, including `FlakeOutputsPayload` |
| Across processes, no daemon        | on-disk, under the state dir | no                                                                                                                     |

The daemon is the natural seat for the second, and the catalogue in
`daemon/state_meta.rs` is evidence the shape is already half-built. The third is
what makes a cold `xi show` fast and is the one with no precedent here.

### The invalidation hazard that decides the design

**A fact keyed on `flake.lock` alone is wrong for xi's primary use case.**
`flake.lock` pins inputs; it says nothing about the flake's own source. xi is
used on dirty worktrees constantly - that is what the devshell is for - so a
store keyed on the lock would serve a stale output list the moment somebody
edits `flake.nix`, and would do it silently.

So the key has to include the source tree's state, and that forces a question
this change must answer explicitly rather than assume:

- Is the key the git tree hash, which is wrong for untracked files?
- The mtimes of the flake's own files, which is wrong across checkouts?
- Nix's own eval-cache identity, if it can be read rather than reimplemented?

A wrong answer here is worse than no store at all: a slow correct answer is a
latency complaint, a fast stale answer is a wrong build. The design document
must state the key, state what it cannot detect, and carry a test that proves
staleness is caught - the same discipline
`design-system/semantic/tests/bdd_published_snapshot.rs` applies to the palette,
which caught two real drifts in one day this week.

### What is explicitly NOT in scope

- Reimplementing Nix's eval cache. If Nix's own identity can be read, read it.
- Making the store authoritative over Nix. It memoises answers; Nix remains the
  source of truth, and a cold miss must always be correct.
- Changing any renderer. The rendering split stays legitimate; only the data
  path moves.

## Impact

- **Affected specs**: a new `xi-nix-facts` capability. `xi-output-architecture`
  gains the fourth gate class.
- **Affected code**: `crates/nix-command` (the door it sits on), the six partial
  representations and their call sites, and `crates/xtask/src/arch/` for the new
  class. The four partial-use sites are incidental, not the motivation.
- **Unblocks**: `xi-xoz7` and `xi-0jfi`, which are waiting on facts having an
  owner rather than on any rendering decision.
- **Risk**: the invalidation key. Everything else here is mechanical.
