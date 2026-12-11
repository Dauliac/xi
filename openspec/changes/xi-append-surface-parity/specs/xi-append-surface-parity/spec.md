# Capability: xi-append-surface-parity

## ADDED Requirements

### Requirement: The non-interactive surface renders the build's structure

When no pinned region is open, xi MUST still render its own view of the build's
dependency graph. The structural view MUST NOT be reachable only from the live
surface.

#### Scenario: A piped build reports its structure

- **GIVEN** `isatty(stderr)` is false
- **WHEN** a build runs that builds more than one derivation
- **THEN** the output names the derivations xi observed and their outcomes
- **AND** the output is append-only, containing no cursor-movement sequence

#### Scenario: A failing piped build reports which derivation failed

- **GIVEN** a build that fails in one of several derivations, on a piped stream
- **WHEN** it fails
- **THEN** the output names the failing derivation as xi's own row
- **AND** nix's own error block is still present unaltered

### Requirement: One view, two compositions

The live surface and the append-only surface MUST compose the same view value.
Neither MUST construct its own projection of the build graph.

#### Scenario: Both surfaces agree on what was built

- **GIVEN** the same recorded build session
- **WHEN** it is composed for each surface
- **THEN** both name the same derivations with the same outcomes

### Requirement: The append surface renders transitions, not frames

The append-only composition MUST emit rows on state change rather than on a
repaint cadence, so that a long build does not duplicate its block per log line.

#### Scenario: A long build does not repeat its block

- **GIVEN** a piped build emitting many thousands of log lines
- **WHEN** it completes
- **THEN** the number of structural rows emitted is proportional to the number
  of derivations and their state changes, not to the number of log lines

#### Scenario: A rapid sequence of transitions is rate-limited

- **GIVEN** a build whose derivations change state faster than a reader can
  follow
- **WHEN** the append surface renders them
- **THEN** rows are coalesced rather than emitted one per transition

### Requirement: Nix's own output is passed through unaltered

Adding a structural view MUST NOT change the bytes of any message block nix
produced, and MUST NOT suppress any.

#### Scenario: An error block survives verbatim

- **GIVEN** a build that fails with a multi-line error block
- **WHEN** the append surface renders the run
- **THEN** that block appears byte-for-byte as nix wrote it

#### Scenario: A foreign line survives

- **GIVEN** a line on the stream that is not structured output
- **WHEN** the append surface renders the run
- **THEN** that line appears unaltered
