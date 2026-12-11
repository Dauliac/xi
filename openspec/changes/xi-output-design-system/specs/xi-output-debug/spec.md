# Capability: xi-output-debug

## ADDED Requirements

### Requirement: The cursor is a derivation and a phase, and both are steppable

A debugger has a cursor and commands that move it. Here the cursor is
`(derivation, phase)`, and the session MUST be able to move it along both
coordinates independently.

#### Scenario: Phases are callable because the setup script defines them

- **GIVEN** a derivation environment with the stdenv setup script sourced
- **WHEN** the session starts
- **THEN** each phase function is callable by name, which is what makes
  phase-level stepping possible at all

#### Scenario: Sourcing is required, not implied by a dev shell

- **GIVEN** a dev shell entered without sourcing the setup script
- **WHEN** a phase function is called
- **THEN** it is undefined, so the session MUST source the script rather than
  assume a dev shell provides the phases

#### Scenario: One derivation can be realised alone

- **GIVEN** a cursor on a single derivation
- **WHEN** the operator continues to the next derivation
- **THEN** exactly that derivation is realised, not the whole closure

### Requirement: The session recaps the failure before the first prompt

A prompt with no context forces the operator to re-derive why they are there.
The failing output MUST be shown above the first prompt.

#### Scenario: The recap precedes the prompt

- **GIVEN** a session entered after a failure
- **WHEN** it starts
- **THEN** the failing log lines are printed first, bounded by a configured line
  count, with the full log one command away

### Requirement: A degraded session says what it cannot do

Entering without a kept build tree is the common case and MUST be stated plainly
rather than papered over.

#### Scenario: No kept tree is named as such

- **GIVEN** a failure that ran without failed-tree retention
- **WHEN** the session starts
- **THEN** it states that the working tree is gone, and the remedies offered are
  the ones that change that for next time

#### Scenario: Retention must be set before the failure

- **GIVEN** an operator who wants full fidelity
- **WHEN** the remedy is printed
- **THEN** it states that retention must be enabled **before** a build fails,
  because it cannot be applied retroactively

### Requirement: Everything injected is listed

The session MUST list every tool, dev shell and path change it injected. A debug
environment that cannot be characterised is not a debug environment.

#### Scenario: Injected tools are enumerated

- **GIVEN** a session with debug tools and optionally a dev shell merged in
- **WHEN** it starts
- **THEN** every injection is listed, so the operator knows how the environment
  differs from the build's own

#### Scenario: Injection never changes the output hash

- **GIVEN** debug tools added to a session
- **WHEN** they are injected
- **THEN** they enter the shell only, never the derivation, so the derivation's
  output hash is unchanged

#### Scenario: Extra tools are appended, never prepended

- **GIVEN** a session in its augmented path mode
- **WHEN** the path is assembled
- **THEN** debug tools are appended, so a tool the build itself relies on is
  never shadowed by a debug copy

### Requirement: The session names the command that produced each step

The session MUST print the command behind the step at the cursor, so an operator
can reproduce or audit it outside the session.

#### Scenario: A phase's own command is shown

- **GIVEN** a cursor on a phase
- **WHEN** the operator asks what runs
- **THEN** the command for that phase is printed, so it can be run or audited by
  hand

### Requirement: A non-idempotent phase warns before it is re-run

Re-running some phases on an existing tree is not safe. The session MUST warn
rather than silently corrupt the tree.

#### Scenario: A warning precedes a risky replay

- **GIVEN** a phase known not to be idempotent
- **WHEN** the operator replays it
- **THEN** a warning is shown first, and the replay proceeds only on
  confirmation

### Requirement: A derivation reference is resolved unambiguously or refused

A short reference that could match more than one derivation MUST be refused
rather than resolved.

#### Scenario: A too-short reference is refused

- **GIVEN** a store-hash prefix shorter than the configured minimum
- **WHEN** it is used as a reference
- **THEN** it is refused rather than resolved, so a collision can never be
  silent

#### Scenario: The full path always works

- **GIVEN** a complete store path
- **WHEN** it is used as a reference
- **THEN** it resolves, as the one form that is always unambiguous

### Requirement: The session is configurable, and every flag has a key

The session's behaviour MUST be configurable from `.xi.toml`, following the
existing rule that every flag has a config key and every key has a flag.

#### Scenario: Scalars precede sub-tables

- **GIVEN** the debug configuration table
- **WHEN** it is written
- **THEN** scalar keys appear before any sub-table, because TOML forbids adding
  a scalar to a table once a sub-table has been opened and a key written below
  one would land in the wrong table

#### Scenario: A mode with a plausible third value is not a boolean

- **GIVEN** the path mode setting
- **WHEN** it is typed
- **THEN** it is a string rather than a boolean, because a third mode is
  plausible and a boolean would have to be replaced rather than extended

#### Scenario: An unknown key is an error

- **GIVEN** a configuration containing a misspelled key
- **WHEN** it is loaded
- **THEN** loading fails naming the key, rather than silently ignoring it
