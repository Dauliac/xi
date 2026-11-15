# Capability: xi-output-state

## ADDED Requirements

### Requirement: The non-streaming surfaces are governed by measured behaviour

Of the 131 invocations `xi` exposes, the ones that build or activate are a
minority; the rest answer a question about state that is already settled. The
prohibitions in this capability MUST each name the behaviour they replace, so
that none of them is a style preference.

#### Scenario: Each prohibition is reproducible

- **GIVEN** any requirement in this capability
- **WHEN** it states what today's output does
- **THEN** `lab/nix-error-dx/harness/cli_probe.sh` reproduces it, and
  `lab/nix-error-dx/harness/cli_harvest.py` reproduces the invocation list it
  is measured over

#### Scenario: A prohibition without a measurement is not landed

- **GIVEN** a proposed rule for a non-streaming surface
- **WHEN** it cannot name the output it replaces
- **THEN** it is a preference rather than a defect, and belongs in the design
  document as a decision rather than here as a requirement

### Requirement: A user-facing failure never names xi's own source

An error reaching an operator MUST NOT contain a path into xi's own crates or
a line number within them. The operator cannot act on it, and it displaces the
location they can act on.

#### Scenario: A missing system profile says what is missing

- **GIVEN** `xi os info` on a host with no NixOS system profile
- **WHEN** it fails
- **THEN** the output names the profile path it looked for and the fact that
  this host is not NixOS, and contains no `crates/` path
- **AND** today it answers `No profile "system" found` followed by
  `Location: crates/xi-nixos/src/nixos.rs:1434`

#### Scenario: The probe counts the leak mechanically

- **GIVEN** the twenty-one read-only invocations in `harness/cli_probe.sh`
- **WHEN** the probe runs
- **THEN** zero of the failing invocations print a `crates/<name>/src/` path
- **AND** at the time of writing seven of seven failing invocations do

#### Scenario: A panic is the one exception, and says so

- **GIVEN** an unexpected internal error rather than a handled failure
- **WHEN** it is reported
- **THEN** it is labelled as a bug in xi, carries a report URL, and is the
  only case permitted to print internal detail

### Requirement: Absence is an empty result, not a failure

A question about things that do not exist MUST be answered with an empty
result and a zero exit code. Absence is an answer.

#### Scenario: No VMs declared is an empty inventory

- **GIVEN** `xi vm list` in a flake that declares no VMs
- **WHEN** it runs
- **THEN** it prints an empty inventory stating that this flake declares none,
  and exits 0
- **AND** today it exits 1 with nix's `does not provide attribute` error
  naming the internal `xi-vm-manifest` output

#### Scenario: An empty group is stated, not dropped

- **GIVEN** an inventory in which one group has no members
- **WHEN** it is rendered
- **THEN** the group appears with a count of zero rather than being omitted,
  because a dropped group and an unsupported group are indistinguishable to a
  reader who does not already know the schema

#### Scenario: A missing optional fact is rendered absent

- **GIVEN** a status report for a scope that has adopted no config repo
- **WHEN** it is rendered
- **THEN** the sources row is present and marked absent, rather than the row
  being omitted

### Requirement: A remedy belongs to the finding, not to the row

A remedy MUST be printed once per distinct finding, however many instances
that finding has.

#### Scenario: Seven stale inputs produce one remedy

- **GIVEN** a flake with seven inputs past the freshness threshold
- **WHEN** `xi doctor` reports them
- **THEN** the finding is one row, the seven instances fold beneath it, and
  `xi update` is printed exactly once
- **AND** today the remedy is printed seven times, once per input

#### Scenario: A repeated cause under queued items is stated once

- **GIVEN** a cache queue whose three entries all failed for the same reason
- **WHEN** `xi cache status` reports them
- **THEN** the cause appears once, attributed to all three
- **AND** today it is printed verbatim under each entry

#### Scenario: Instances are folded, never silently dropped

- **GIVEN** a finding with more instances than the fold threshold
- **WHEN** it is rendered
- **THEN** the omitted count is stated, because a silent cap is forbidden
  everywhere in this design

### Requirement: A printed value is a value the operator could type

Internal spellings MUST NOT reach the screen. A value that names a choice MUST
be spelled the way the flag, the config key or the documentation spells it.

#### Scenario: A resolved plan uses flag spellings

- **GIVEN** `xi deploy -n` on a host whose mechanism is system-manager
- **WHEN** the plan is printed
- **THEN** it reads `system-manager`, matching `--mechanism system-manager`
- **AND** today it reads `SystemManager`, a Rust enum variant rendered through
  `Debug`

#### Scenario: A refusal is stated as an outcome, not as a variant name

- **GIVEN** a plan that would refuse to run because no remote is adopted
- **WHEN** it is printed
- **THEN** the first line states that it would refuse and why, in words
- **AND** today it reads `destination: refuse (NotAdopted)`

### Requirement: A status report is a record of one subject

`status.report` MUST render attributes of a single subject as aligned keys in
a fixed order, with findings and remedies below them rather than interleaved.

#### Scenario: Labels share one column

- **GIVEN** a status report with labels of differing lengths
- **WHEN** it is rendered
- **THEN** every value begins in the same column
- **AND** today `xi develop status` aligns five of its six labels, with
  `last eval:` one column out

#### Scenario: A finding is not wrapped into a value

- **GIVEN** a status report carrying a warning about this scope
- **WHEN** it is rendered
- **THEN** the warning is a separate block below the record, wrapped to the
  measure
- **AND** today `xi home status` emits it as a single 138-column value

### Requirement: A dry run states its verdict first and its provenance always

`plan.dry` MUST lead with what would happen, and every resolved row MUST carry
the rung of the precedence ladder that decided it.

#### Scenario: The verdict precedes the detail

- **GIVEN** a plan that would refuse
- **WHEN** it is printed
- **THEN** the refusal and its reason are the first line, because the rest is
  moot

#### Scenario: Every row names the rung that answered

- **GIVEN** a resolved plan
- **WHEN** it is printed
- **THEN** each row carries the rung that supplied its value, using the same
  provenance that `xi sources status --explain` already computes, so the
  operator knows which file to edit

#### Scenario: A dry run exits non-zero when the real run would refuse

- **GIVEN** `xi deploy -n` resolving to a refusal
- **WHEN** it exits
- **THEN** the exit code is non-zero, because a plan that cannot run is not a
  successful outcome
- **AND** today it exits 0

### Requirement: An inventory states what it hid

`inventory.list` MUST announce anything it withheld and name the flag that
reveals it.

#### Scenario: Hidden groups are counted and the flag is named

- **GIVEN** an inventory with internal groups suppressed
- **WHEN** it is rendered
- **THEN** the count of hidden groups is stated along with `--all`

#### Scenario: A capped result set says how many were dropped

- **GIVEN** a search limited by `--limit`
- **WHEN** results are rendered
- **THEN** the number not shown is stated, because a silent cap misrepresents
  the result set

#### Scenario: An absent description is not a dangling separator

- **GIVEN** an output with no description
- **WHEN** its row is rendered
- **THEN** the description cell is explicitly empty rather than a trailing
  separator with nothing after it
- **AND** today `xi show` renders `nix-lib-docs - ` with nothing following
