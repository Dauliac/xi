# Capability: iets-backend-contract

## ADDED Requirements

### Requirement: Routing keys on the invocation shape, not the command kind

Routing to an alternative Nix client MUST key on the command kind together with
the `nix flake` subcommand, because `CommandKind` alone cannot express which
invocations iets can serve. An unmapped shape MUST reach nix.

#### Scenario: Two Flake invocations route differently

- **GIVEN** iets selected as the backend
- **WHEN** `xi show` is served, which is the `Flake` kind with subcommand `show`
- **AND** `xi update` is served, which is the `Flake` kind with subcommand
  `update`
- **THEN** the first MAY be routed to iets
- **AND** the second MUST be routed to nix
- **AND** the two decisions are distinguishable from the routing key alone

#### Scenario: A kind with no subcommand still routes

- **GIVEN** an invocation whose shape is a kind with no `nix flake` subcommand,
  such as `Build` or `PrintDevEnv`
- **WHEN** it is routed
- **THEN** the absent subcommand is not treated as an unknown subcommand
- **AND** the decision is made on the kind

#### Scenario: An unmapped shape defaults to nix

- **GIVEN** an invocation shape the routing table does not name
- **WHEN** it is routed
- **THEN** nix serves it
- **AND** the default is not iets

#### Scenario: Adding a command kind forces a routing decision

- **GIVEN** a new `CommandKind` variant added to `nix-command`
- **WHEN** the routing table is read
- **THEN** the new variant has an explicit entry or falls to the nix default
- **AND** no variant is routed to iets by omission

### Requirement: Lock-file invocations never reach iets

An invocation that writes or verifies a flake lock file MUST be served by nix,
because no upstream iets command implements `nix flake lock`.

#### Scenario: Updating a lock file is served by nix

- **GIVEN** iets selected as the backend
- **WHEN** `xi update` is served
- **THEN** nix serves it
- **AND** the lock file is correct afterwards

#### Scenario: Verifying a lock file is served by nix

- **GIVEN** iets selected as the backend
- **WHEN** the lock-check step of `xi ci` is served
- **THEN** nix serves it
- **AND** the step reports lock drift as accurately as it does under nix alone

### Requirement: Store and settings invocations never reach iets

An invocation of the `Copy`, `PathInfo`, `Store` or `Config` kind MUST be served
by nix. iets holds no local store, and effective settings MUST come from the
client that speaks to the daemon.

#### Scenario: A store operation is served by nix

- **GIVEN** iets selected as the backend
- **AND** an invocation of the `Copy`, `PathInfo` or `Store` kind
- **WHEN** it is served
- **THEN** nix serves it

#### Scenario: Effective settings are read from the serving client

- **GIVEN** iets selected as the backend
- **WHEN** xi reads effective Nix settings
- **THEN** the values come from the client that will serve the next store
  operation
- **AND** not from a client whose view of the daemon's filtered settings differs

### Requirement: Interactive and non-evaluating invocations never reach iets

An invocation that spawns an interactive process or performs no evaluation MUST
be served by nix unless a probe has established that iets implements it. This
covers `Repl`, `Fmt`, `Run`, `Shell`, `Develop` and `Flake` with subcommand
`init`.

#### Scenario: A repl is served by nix

- **GIVEN** iets selected as the backend
- **WHEN** `xi repl` or any `<scope> repl` verb is served
- **THEN** nix serves it

#### Scenario: An unprobed interactive shape is not routed

- **GIVEN** an invocation shape that spawns an interactive process
- **AND** no recorded probe establishing that iets implements it
- **WHEN** it is routed
- **THEN** nix serves it

### Requirement: An input iets cannot evaluate is refused before it is handed over

An input on the upstream non-support list MUST NOT be handed to iets and then
diagnosed from its failure. The refusal MUST name the input, not the backend's
error.

#### Scenario: A remote flake root is not handed to iets

- **GIVEN** iets selected as the backend
- **AND** an installable whose flake root is remote, such as
  `github:owner/repo#attr` or a registry-resolved `nixpkgs#hello`
- **WHEN** the invocation is served
- **THEN** nix serves it
- **AND** the operator is not shown an iets error about an unsupported flake
  reference

#### Scenario: An override-input pointing at a remote flake is caught

- **GIVEN** iets selected as the backend
- **AND** an `--override-input` whose value is a remote flake reference
- **WHEN** the invocation is served
- **THEN** the remote reference is detected before the backend is chosen

#### Scenario: Impure evaluation is a routing input, not a runtime surprise

- **GIVEN** an invocation that xi emits `--impure` for
- **WHEN** the backend is chosen
- **THEN** the decision accounts for whether iets accepts, rejects or ignores
  that flag
- **AND** a backend that silently ignores it is treated as unsupported

### Requirement: Classic-mode delegation MUST NOT be the production mechanism

iets called as `nix` delegates what it cannot do to the real nix binary. A
shipped path MUST NOT depend on that delegation for correctness, because a
delegated invocation is indistinguishable from a served one.

#### Scenario: Delegation is not relied on in a shipped path

- **GIVEN** a shipped build that selects iets for some invocations
- **WHEN** an invocation iets cannot serve arrives
- **THEN** xi routed it to nix by its own decision
- **AND** correctness does not depend on iets having delegated it

#### Scenario: The spike may rely on delegation and must say so

- **GIVEN** a measurement taken with the whole process pointed at iets
- **WHEN** the result is recorded
- **THEN** it states that unsupported invocations were delegated rather than
  routed
- **AND** that measurement is not presented as evidence about routing

### Requirement: The backend binary MUST be identified exactly

iets is pre-1.0 and self-described as experimental. A measurement or a bug
report MUST identify the exact binary it was taken against.

#### Scenario: A measurement names the binary it used

- **GIVEN** any recorded iets measurement
- **WHEN** it is read
- **THEN** it names the upstream revision and the version string the binary
  reported

#### Scenario: The override target is verified before use

- **GIVEN** an override pointing at a path intended to be iets
- **WHEN** it is used
- **THEN** the path's basename is `nix`, so classic mode is selected
- **AND** the binary behind it is confirmed to be iets rather than nix
