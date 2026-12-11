# Capability: xi-flake-build

## ADDED Requirements

### Requirement: [BB-001] Building every output is one command with no backend choice

Building all outputs of a flake MUST be a single code path. No flag, environment
variable, or configuration key may select between build strategies.

A choice is only worth exposing when a caller can make it better than the tool
can. Nothing a caller knows about their flake tells them which strategy to pick,
which is why the selection machinery produced two defects and no benefit.

#### Scenario: No interface exposes a build strategy

- **GIVEN** the full command-line surface, environment variables, project
  configuration and user configuration
- **WHEN** a caller looks for a way to select a build strategy
- **THEN** none exists
- **AND** the help output names no strategy

#### Scenario: Removing the choice removes the failure mode

- **GIVEN** a machine where an optional external build tool is absent
- **WHEN** every output of a flake is built
- **THEN** it succeeds
- **AND** no configuration value can put it into a state that fails for want of
  a tool

### Requirement: [BB-002] Nix is the only external program required

The build path MUST require no executable other than `nix` itself, and MUST NOT
fetch anything over the network in order to begin building.

An external tool fetched at build time cannot be audited from the lockfile,
cannot be refreshed by update tooling, and makes an offline mode untrue.

#### Scenario: An offline build does not reach the network to start

- **GIVEN** a flake whose inputs are already in the store, and an offline
  request
- **WHEN** every output is built
- **THEN** no network fetch is attempted on xi's behalf before building
- **AND** the build proceeds

#### Scenario: Every dependency of the build path is visible to Nix

- **GIVEN** the build path's dependencies
- **WHEN** a reader asks what revision of each is used
- **THEN** every answer is recorded where Nix can report it
- **AND** no revision is pinned in program source

### Requirement: [BB-003] Nix schedules the work; xi decides only what to submit

Realisation MUST be submitted to Nix as a single invocation carrying every
selected installable. xi MUST NOT implement its own pool of concurrent build
processes.

Nix already schedules against its configured job limits, substitution limits,
daemon build slots and remote builders. Independent invocations contend for
those limits without knowledge of each other, and each pays a separate
evaluation of the flake's common ancestry.

#### Scenario: One invocation carries the whole set

- **GIVEN** a flake with many buildable outputs
- **WHEN** they are built
- **THEN** they are submitted together
- **AND** the number of build processes xi starts does not grow with the number
  of outputs

#### Scenario: The caller's job limits are the ones that apply

- **GIVEN** a configured limit on concurrent jobs
- **WHEN** many outputs are built
- **THEN** the limit observed is the one Nix was given
- **AND** xi does not impose a second, independent limit of its own

### Requirement: [BB-004] Which outputs are buildable comes from the shared taxonomy

The set of outputs to build MUST be derived from the workspace's single source
of truth for output categories. The build path MUST NOT re-derive which
categories are buildable.

#### Scenario: A newly recognised category needs no change here

- **GIVEN** a new output category added to the shared taxonomy and marked
  buildable
- **WHEN** every output of a flake is built
- **THEN** outputs in that category are included
- **AND** no edit to the build path was required

#### Scenario: A non-buildable category is not submitted

- **GIVEN** a flake declaring outputs the taxonomy marks as not derivations
- **WHEN** every output is built
- **THEN** those outputs are not submitted for realisation
- **AND** their presence does not fail the run

### Requirement: [BB-005] An outcome is attributed per derivation, from structured events

Progress and outcomes MUST be read from Nix's structured event stream and
attributed to individual derivations. They MUST NOT be recovered by scraping a
rendered progress view.

A single invocation only gives the same reporting granularity as
one-process-per-derivation if each failure can be traced to its derivation from
the stream. Without that, consolidating into one invocation trades reporting
quality for scheduling quality, and the whole approach fails.

#### What the stream actually provides, measured

This requirement originally forbade recovering outcomes "by parsing rendered
human output". That wording was written before the stream was measured, and as
written it forbids the only implementation Nix permits. Recorded here rather
than quietly worked around, with the evidence in
`measurement-failure-attribution-in-internal-json.md`.

On Nix 2.34.7, under `--keep-going --log-format internal-json`:

| Fact                                        | How it arrives                                      |
| ------------------------------------------- | --------------------------------------------------- |
| which derivations are being built, with ids | `start` type 105, `.drv` path in `fields[0]`        |
| per-derivation build log lines              | `result` type 101, carrying the activity id         |
| which derivation FAILED                     | `msg` at `level: 0`, `.drv` path inside its payload |
| which derivations SUCCEEDED                 | inferred: built, and named in no failure            |

There is no structured outcome. The `stop` event of a failed build is
byte-identical to the `stop` of one that succeeded, and no `result` type carries
a status.

So the obligation this requirement imposes is narrower than its first wording:
the set of derivations MUST be enumerated from structured activity events, and
the failure MUST be tied to a derivation by its store path. Extracting that path
from a `level: 0` diagnostic satisfies this requirement. Reading it back out of
a drawn progress tree does not, and that is what the prohibition is for.

#### Scenario: One failure among many is named

- **GIVEN** a set of outputs in which exactly one fails to build
- **WHEN** the run completes
- **THEN** the report names the derivation that failed
- **AND** it reports the others as having succeeded
- **AND** one failure does not abort the remaining work

#### Scenario: Several failures are each named

- **GIVEN** a set in which more than one output fails
- **WHEN** the run completes
- **THEN** every failure is named with its derivation
- **AND** the count reported equals the number that failed

#### Scenario: Attribution is proven without a store

- **GIVEN** a committed recording of a real structured event stream that
  contains a build failure
- **WHEN** the reporting logic reads it
- **THEN** the failure is attributed to the correct derivation
- **AND** the assertion runs with no store, no flake and no network

### Requirement: [BB-006] The build path accepts its Nix invoker

The module that submits work to Nix MUST receive its invoker rather than
constructing one, so that its behaviour is assertable without a store, a flake,
or a network.

The predecessor of this module did not, and the consequence is on record: its
strategy-resolution function had an unreachable branch that no test could reach,
and the branch's absence was discovered by an operator rather than by the suite.

#### Scenario: The selection logic is assertable in isolation

- **GIVEN** a test with no Nix available
- **WHEN** it exercises which installables would be submitted for a given flake
  description
- **THEN** the assertion runs and can fail
- **AND** no real evaluation occurs

#### Scenario: No branch is unreachable from a test

- **GIVEN** the decision logic of the build path
- **WHEN** its branches are enumerated
- **THEN** each one is reachable from a test through the accepted invoker

### Requirement: [BB-007] A removed selection key warns and is ignored

A configuration key or command-line flag removed by this capability MUST be
accepted and ignored, with a warning naming it, rather than rejected.

Configuration validation in this project rejects unrecognised keys with an
error, so deleting a key outright converts a stale setting into a hard failure
before any work begins. An operator whose setting no longer does anything has no
decision left to make, so there is nothing to stop their build for.

#### Scenario: An existing config carrying the removed key still runs

- **GIVEN** a user configuration that sets a build-strategy key
- **WHEN** any command that reads that configuration runs
- **THEN** it does not fail validation
- **AND** a warning names the key and states that the choice no longer exists
- **AND** the command proceeds

#### Scenario: A script passing the removed flag still runs

- **GIVEN** an invocation passing the removed strategy flag
- **WHEN** it runs
- **THEN** the argument is accepted and ignored
- **AND** a warning names it
- **AND** the flag is absent from help output

## Non-goals

Tasks 4.1 and 4.2. Recorded in the capability rather than only in the change,
because a capability outlives its change and these are the two questions that
will be re-opened by whoever reads "native build backend" and reasonably assumes
it means more than it does.

### A native Nix evaluator is out of scope

The request that prompted this capability asked for "a native rust that handles
eval and parallel build". Two thirds of that phrase describe work this
capability refuses.

Evaluating a flake means running a lazy functional language with
import-from-derivation and the full builtins surface. The two routes are both
closed:

- **FFI against `libnixexpr`.** There is no stable C ABI, so a binding pins a
  Nix version. That collides directly with Lix support, and the collision is
  measured rather than feared: `crates/nix-facts`'s
  `measurement-invalidation-key.md` probed sixteen flake states against three
  runtimes reachable from one devshell, and `fingerprint` is present in all
  sixteen on both CppNix releases and absent in all sixteen on Lix. Which
  runtime a consumer gets is decided by their own overlay order, so it is a
  property of the host and not of xi. A version-pinned evaluator would be
  choosing for them.
- **Tvix.** A separate multi-year project, not a dependency decision.

`nix-eval-jobs` is not a counter-example and it is worth saying why: it is C++
linking `libnixexpr`, forking workers that share one eval cache. It is Nix's own
evaluator, used differently, which is exactly the thing a Rust reimplementation
would not be.

### A native builder is out of scope

Realisation needs the sandbox, cgroups, store protocol and substituter logic
that live in `nix-daemon`. A native parallel builder is a daemon
reimplementation.

`openspec/project.md` already states "Nix is required at runtime", so the target
this capability aims at is **one** external binary, not zero. What it actually
reimplements is the scheduler's _driver_: which installables to hand Nix, in
what grouping, and how to report what came back.

#### Scenario: The capability depends on nix and on nothing else

- **GIVEN** a machine with `nix` and no other build tool installed
- **WHEN** every output of a flake is built
- **THEN** it succeeds
- **AND** no second external program is invoked

### `--skip-cached` was considered and not ported

`nix-fast-build --skip-cached` avoids touching outputs already present in a
cache. It is not ported, and the reason is that it buys nothing this capability
needs: `nix build` already substitutes rather than rebuilds, so the correctness
benefit is zero and the saving is download volume on outputs the caller asked
for.

If it is wanted later, the honest shape is a
`nix path-info --store
<substituter>` pre-pass, as its own change with its own
justification. It is not a gap in this one.
