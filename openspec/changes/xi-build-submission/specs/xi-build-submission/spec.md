# Capability: xi-build-submission

## ADDED Requirements

### Requirement: One decision decides what is submitted to Nix

Every verb that realises a Nix output MUST obtain its argv from a `Plan`, and
MUST NOT assemble a build invocation by hand. The three submission shapes (named
installables, the whole flake through a mirror, and `nix flake check`) MUST
remain distinct, because Nix accepts different argv for each.

#### Scenario: The build verb submits through a plan

- **GIVEN** `xi build .#hello`
- **WHEN** the verb assembles its invocation
- **THEN** the argv comes from a `Plan::Installables` holding one attribute
- **AND** no build argv is constructed at the call site

#### Scenario: The check verb keeps both of its shapes

- **GIVEN** `xi check` with an attribute and `xi check` without one
- **WHEN** each assembles its invocation
- **THEN** the first resolves `Plan::Installables` naming
  `.#checks.<system>.<attr>`
- **AND** the second resolves `Plan::FlakeCheck`
- **AND** neither resolves the other

#### Scenario: A flake check is never folded into an installable list

- **GIVEN** a flake with three `checks.*` outputs
- **WHEN** `xi check` runs with no attribute
- **THEN** the invocation is `nix flake check`
- **AND** it is NOT a `nix build` of the three check attributes

### Requirement: Several installables are one submission

`xi build` MUST accept more than one installable and MUST submit them in a
single Nix invocation, so the flake's shared ancestry is evaluated once rather
than once per installable.

#### Scenario: Two attributes become one invocation

- **GIVEN** `xi build .#toto .#tata`
- **WHEN** the verb runs
- **THEN** exactly one `nix build` process is started
- **AND** its argv names both attributes

#### Scenario: One attribute takes the same path as several

- **GIVEN** `xi build .#hello`
- **WHEN** the verb runs
- **THEN** the argv is produced by the same `Plan::Installables` code path as
  the two-attribute case
- **AND** no single-installable special case exists

#### Scenario: Every submission carries the reporting flags

- **GIVEN** any `Plan::Installables`, of any length
- **WHEN** its invocation is produced
- **THEN** the argv contains `--keep-going`
- **AND** the argv contains `--log-format internal-json`

### Requirement: A requested output link suppresses the plan's no-link

`--no-link` and `--out-link` are contradictory. When the operator has asked for
an output link, the submission MUST NOT also pass `--no-link`.

#### Scenario: An explicit out-link wins

- **GIVEN** `xi build .#hello --out-link ./result`
- **WHEN** the invocation is assembled
- **THEN** the argv contains `--out-link ./result`
- **AND** the argv does NOT contain `--no-link`

#### Scenario: No requested link keeps no-link

- **GIVEN** `xi build .#hello` with no `--out-link`
- **WHEN** the invocation is assembled
- **THEN** the argv contains `--no-link`
- **AND** no `result` symlink is created in the working directory

#### Scenario: Several installables with an out-link is refused

- **GIVEN** `xi build .#toto .#tata --out-link ./result`
- **WHEN** the verb runs
- **THEN** it fails with a message naming the conflict
- **AND** no Nix process is started

### Requirement: Every failure in a submission is reported

A submission carrying several derivations MUST report every derivation that
failed, not only the first, and MUST exit non-zero once.

#### Scenario: Two of three fail

- **GIVEN** `xi build .#a .#b .#c` where `.#a` and `.#c` fail
- **WHEN** the submission completes
- **THEN** both `.#a` and `.#c` are reported as failed
- **AND** `.#b` is reported as succeeded
- **AND** the exit status is non-zero

#### Scenario: A failure does not stop the siblings

- **GIVEN** `xi build .#a .#b` where `.#a` fails early
- **WHEN** the submission runs
- **THEN** `.#b` is still attempted

### Requirement: The mirror is reached through a hand-off the planner cannot complete

`Plan::Aggregate` MUST yield a hand-off rather than a complete argv, and the
crate that completes it MUST own the mirror reference, the input-override
rewrite and the backend choice. The planner MUST NOT name that crate.

#### Scenario: The aggregate plan hands off

- **GIVEN** `Plan::Aggregate` for a flake reference
- **WHEN** its invocation is requested
- **THEN** the result is a hand-off naming the flake reference and the
  passthrough
- **AND** it is not a complete argv

#### Scenario: The planner's manifest cannot name the mirror

- **GIVEN** the planner crate's manifest
- **WHEN** it is read as TOML
- **THEN** it declares no dependency on the mirror crate
- **AND** it declares no dependency on any `xi-*` crate

#### Scenario: An override input is retargeted at the mirror's flake input

- **GIVEN** a passthrough containing `--override-input nixpkgs github:x/y`
- **WHEN** the mirror completes the invocation
- **THEN** the argv contains `--override-input flake/nixpkgs github:x/y`

#### Scenario: Other passthrough arguments are untouched

- **GIVEN** a passthrough containing `--impure` and `--override-input a b`
- **WHEN** the mirror completes the invocation
- **THEN** `--impure` appears unchanged
- **AND** only the override input's name is rewritten

### Requirement: The mirror owns which backend materialises the aggregate

The existing backend choice MUST survive the extraction, and the resolved
backend MUST be an input to the mirror rather than a field on the plan.

#### Scenario: Both backends remain reachable

- **GIVEN** a configured backend of `devour-flake`, and then of `nix-fast-build`
- **WHEN** an aggregate build runs under each
- **THEN** each produces the argv for its own backend

#### Scenario: Backend resolution order is unchanged

- **GIVEN** a CLI backend flag, a `.xi.toml` `[ci] backend` value, and a
  `nix-fast-build` present on `$PATH`
- **WHEN** the backend is resolved
- **THEN** the CLI flag wins over the config value
- **AND** the config value wins over the detected binary

#### Scenario: The plan carries no backend

- **GIVEN** the aggregate plan type
- **WHEN** its fields are inspected
- **THEN** it holds only the flake reference
- **AND** it holds nothing naming a backend or a mirror derivation

### Requirement: The output taxonomy has one source

Any enumeration of a flake's buildable outputs MUST take its category list from
the workspace's existing output taxonomy, and MUST NOT restate it.

#### Scenario: Categories are supplied, not derived

- **GIVEN** a request to enumerate a flake's buildable attributes
- **WHEN** the enumeration runs
- **THEN** the category list is passed in from the existing taxonomy
- **AND** the enumerating code contains no literal category names

#### Scenario: A non-derivation leaf is skipped

- **GIVEN** a flake whose `apps.<system>` contains an app and whose
  `packages.<system>` contains a derivation
- **WHEN** buildable attributes are enumerated
- **THEN** the derivation is included
- **AND** the app is not
