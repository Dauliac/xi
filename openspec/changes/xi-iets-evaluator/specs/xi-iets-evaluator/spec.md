# Capability: xi-iets-evaluator

## ADDED Requirements

### Requirement: An alternative evaluator needs no new xi abstraction

Selecting a Nix client other than `nix` MUST work through the override that
already exists. Whole-process selection MUST require no xi code change at all,
and per-command selection MUST be expressible as a single decision on the
invocation shape xi already computes. Capability `iets-backend-contract` owns
which shapes may be routed.

#### Scenario: A whole-process swap needs no code change

- **GIVEN** an unmodified xi binary
- **AND** a path whose basename is `nix` that resolves to an alternative client
- **WHEN** that path is exported as `XI_NIX_BIN` and any xi command is run
- **THEN** the alternative client serves the command
- **AND** no xi source file was edited to make that happen

#### Scenario: An override named for the alternative client is rejected as a mistake

- **GIVEN** `XI_NIX_BIN` pointing at a binary whose basename is not `nix`
- **WHEN** a command that evaluates is run
- **THEN** the failure is attributable to the override's basename
- **AND** the operator is not left reading a Nix evaluation error for a
  command-line dispatch problem

#### Scenario: Per-command routing stays one decision

- **GIVEN** a build that routes some invocation shapes to an alternative client
- **WHEN** the routing is read
- **THEN** it is one decision over the invocation shape xi already computes
- **AND** no trait, registry, plugin interface or configuration subsystem was
  introduced to express it

### Requirement: A measurement without its conditions does not count

Every performance number that enters the decision MUST carry the conditions that
produced it. A number recorded without them MUST NOT be used to justify or
reject adoption.

#### Scenario: A recorded number carries its conditions

- **GIVEN** a timing of any xi command under either client
- **WHEN** it is written into the decision record
- **THEN** it states whether the Nix evaluation cache was enabled
- **AND** whether the run was the first or a repeat
- **AND** which flake was evaluated
- **AND** the non-evaluation floor measured on the same host in the same session

#### Scenario: A bare nix baseline from the shell is rejected

- **GIVEN** a host where `nix` on `PATH` is a `#!` wrapper that re-enters xi
- **WHEN** a baseline is taken by invoking `nix` directly from a shell
- **THEN** that baseline is rejected as measuring the wrapper
- **AND** the baseline is retaken through xi's own binary resolution

#### Scenario: An unreproduced observation does not support a projection

- **GIVEN** a single reported slow run that does not reproduce on re-measurement
- **WHEN** a speedup for that command is estimated
- **THEN** the estimate is labelled as arithmetic on an unreproduced observation
- **AND** it does not appear in the go or no-go decision as evidence

### Requirement: An alternative evaluator does not change what is realised

Swapping the client MUST NOT change the identity of what Nix produces. A
difference in output identity is a correctness failure and MUST stop adoption
regardless of the speedup measured.

#### Scenario: Store paths are identical across clients

- **GIVEN** the same installable in the same flake at the same revision
- **WHEN** it is realised once through `nix` and once through the alternative
  client
- **THEN** both report the same store path

#### Scenario: A divergence stops adoption

- **GIVEN** a measured speedup that meets the adoption threshold
- **AND** one installable whose store path differs between the two clients
- **WHEN** the decision is made
- **THEN** the outcome is no-go
- **AND** the divergent installable is recorded

#### Scenario: Redaction survives the swap

- **GIVEN** a command whose invocation carries a cache URL whose credentials are
  redacted today
- **WHEN** the same command is served by the alternative client
- **THEN** the credentials are redacted in the output and the logs identically

### Requirement: A command with no alternative backend stays on nix and says so

Commands the alternative client cannot serve MUST continue to work, and the
operator MUST be able to tell which client served any command.

#### Scenario: Lock-file mutation stays on nix

- **GIVEN** an alternative client that implements no lock-file command
- **WHEN** `xi update` is run with that client selected
- **THEN** the lock file is updated correctly
- **AND** nix served the invocation

#### Scenario: A remote flake root stays on nix

- **GIVEN** an alternative client that does not support remote flake roots
- **WHEN** an xi command is given an installable whose flake root is remote
- **THEN** the command succeeds
- **AND** the operator can determine which client served it

#### Scenario: The serving client is discoverable

- **GIVEN** any xi invocation under a non-default client
- **WHEN** its output or logs are read
- **THEN** which client served it is discoverable without re-running the command

### Requirement: The change concludes with a written decision

The effort MUST end in a recorded go or no-go. An abandoned branch is not an
outcome.

#### Scenario: A no-go is recorded as a result

- **GIVEN** measurements showing the speedup does not justify the risk
- **WHEN** the change is closed
- **THEN** the decision record states no-go
- **AND** it carries the numbers and the conditions that produced it
- **AND** it names what would have to change for the question to be reopened

#### Scenario: A go names its scope

- **GIVEN** measurements that justify adoption
- **WHEN** the decision record states go
- **THEN** it names which invocation shapes are routed
- **AND** it names the commands that permanently stay on nix
- **AND** adoption is opt-in with nix as the fallback
