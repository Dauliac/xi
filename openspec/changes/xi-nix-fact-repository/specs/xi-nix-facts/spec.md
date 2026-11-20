# Capability: xi-nix-facts

## ADDED Requirements

### Requirement: Nix state is three modules, split by what can be tested

Nix-derived state MUST be owned by three crates, each with a different
relationship to the world:

- `nix-command` builds invocations. It already exists and does not change.
- `nix-facts` holds the typed representation of what Nix said, and decodes
  it from Nix's output. It MUST perform no IO.
- the fact store owns lifetime and invalidation, and is the only module that
  obtains a fact by running anything.

`nix-command` and `nix-facts` MUST NOT name any `xi-*` crate, and both MUST
remain publishable on their own. This is the dependency inversion the
operator required of "the nix internal representation": consumers name the
representation, never the reverse, and the property lives in the manifests
rather than in a convention.

The split is three rather than two because decode and invalidation are
different risks with different test shapes. Decode is verified against
captured Nix output. Invalidation can only be verified by CONSTRUCTING state
that ought to be stale - and if decode sat in the same module, that
construction would have to run Nix, which means the test would need a store,
a flake, and a way to dirty it. In practice such a test is not written, and
invalidation is the half that can serve a wrong answer in silence.

#### Scenario: The representation cannot name a consumer

- **GIVEN** `crates/nix-facts/Cargo.toml`
- **WHEN** any `xi-*` crate is added to any of its dependency tables
- **THEN** its own manifest test fails the build, naming the dependency
- **AND** the failure is not a lint, so no attribute allows it

#### Scenario: A fact can be built without Nix

- **GIVEN** a test with no Nix store, no flake and no network
- **WHEN** it constructs a fact as a literal value
- **THEN** it compiles and runs
- **AND** every invalidation rule is reachable from that literal, so the
  staleness behaviour is assertable without running Nix

#### Scenario: Decode is verified against real output and not a paraphrase

- **GIVEN** output captured verbatim from a real `nix` invocation, committed
  as a fixture
- **WHEN** `nix-facts` decodes it
- **THEN** the resulting fact is asserted field by field
- **AND** the fixture is the bytes Nix produced rather than a
  hand-written approximation of them

### Requirement: A Nix fact has exactly one owner

Every piece of state xi learns from Nix MUST be obtained through the fact
store. No consumer may run a fact-producing Nix invocation itself.

This replaces the six partial representations that exist today
(`FlakeSummary` and `FlakeReference` in `xi-agent`, `FlakeFeatures` in
`xi-core`, `DaemonFlakeArgs`, `FlakeFacts` and `FlakeOutputsPayload` in
`xi-develop`), each of which is a view of the flake shaped for one caller
because there was no canonical shape to follow.

A gate class MUST enforce it, phrased as the five existing structural rules
are phrased and failing the build the same way. A violation that exists on
the day the class lands MUST take an allowlist entry naming the bead that
removes it, which is the same ratchet the architecture gate already uses.

#### Scenario: A consumer that asks Nix directly fails the gate

- **GIVEN** a crate that is not the fact store
- **WHEN** it runs a Nix invocation that produces a fact
- **THEN** `cargo run -p xtask -- arch` reports a finding naming the file
  and the line
- **AND** the build fails unless an allowlist entry names a bead for it

### Requirement: A fact survives the process that learned it

A fact collected by one xi command MUST be available to the next, so that
the second command does not pay for it again. This holds for the async
devshell, the repl, `xi build` and `xi show` alike.

Three lifetimes MUST be served: within one invocation, across processes
while the develop daemon is running, and across processes with no daemon.
The third is the one with no precedent in this workspace and is the one a
cold `xi show` depends on.

#### Scenario: A second command does not re-evaluate

- **GIVEN** `xi show` has evaluated a flake and the flake has not changed
- **WHEN** `xi build` asks for the same fact
- **THEN** it is served without invoking Nix again

#### Scenario: A cold command with no daemon is still served

- **GIVEN** no develop daemon is running
- **AND** a previous xi invocation recorded a fact for this flake
- **WHEN** a new xi process asks for it
- **THEN** it is served from the on-disk store

### Requirement: A stale fact is never served, and staleness is proven by test

The fact store MUST NOT serve a fact whose subject has changed. A slow
correct answer is a latency complaint; a fast stale answer is a wrong build,
so correctness takes precedence over the speed-up this capability exists to
deliver.

The identity of a fact MUST NOT be `flake.lock` alone. The lock pins inputs
and says nothing about the flake's own source, and xi is used on dirty
worktrees continuously because that is what the devshell is for.

Whatever identity is chosen, the design MUST state what that identity cannot
detect, and the implementation MUST carry a test that fails when a change
the identity claims to cover goes undetected. The blind spot MUST be
recorded where a reader of the code will find it, in the manner of the
architecture gate's declared blind spots.

A cold miss MUST always be correct. Nix remains the source of truth; the
store memoises answers and never becomes authoritative over them.

#### Scenario: Editing the flake without touching the lock invalidates

- **GIVEN** a recorded fact about a flake's outputs
- **WHEN** `flake.nix` is edited and `flake.lock` is untouched
- **THEN** the next request for that fact does not serve the recorded value

#### Scenario: The staleness guard is proven to fire

- **GIVEN** the test that asserts a changed subject invalidates its fact
- **WHEN** the invalidation rule is deliberately broken
- **THEN** that test fails
- **AND** the proof is recorded, so the guard is known to fire rather than
  assumed to

#### Scenario: An undetectable change is declared rather than hidden

- **GIVEN** a change the chosen identity provably cannot detect
- **WHEN** a reader looks for the limits of the store
- **THEN** that limit is stated in the source beside the identity
- **AND** it is reported by the same mechanism that reports the
  architecture gate's blind spots
