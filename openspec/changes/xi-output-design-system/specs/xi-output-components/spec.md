# Capability: xi-output-components

## ADDED Requirements

### Requirement: Six layout primitives compose every surface

The layout-primitive inventory is closed at six: Frame, Tree, StatusList,
Bar, KeyVal, Summary. A new surface MUST be assembled from these rather than
introducing a part at a call site.

It was stated as seven for three passes, with Elision among them. Elision
owns no alignment, no wrapping and no tier fallback, so by the level test it
is a molecule rather than a layout primitive. Every component still owns an
Elision; that is a composition relationship, not peerage.

#### Scenario: Every primitive is shown, not merely named

- **GIVEN** the reference document
- **WHEN** `audit_components.py` runs
- **THEN** no component is named without a specimen, and no specimen shows a
  part no component owns

#### Scenario: Each specimen declares its tier floor

- **GIVEN** all 80 specimens
- **WHEN** they are checked
- **THEN** each declares a tier floor, so the floor rule is verifiable per
  specimen rather than in aggregate

#### Scenario: The non-streaming surfaces reuse the primitives

- **GIVEN** `status.report`, `inventory.list`, `doctor.report` and `plan.dry`
- **WHEN** their component lists are read
- **THEN** `status.report` is KeyVal, Absence and Remedies with nothing new,
  and the other three add one component each, which is the evidence that the
  primitive set was sized correctly rather than fitted to the streaming views
  it was derived from

### Requirement: Eight components carry the surfaces that do not stream

The component inventory grows by exactly eight for the state and reference
surfaces: HealthCheck, InventoryGroup, ResolvedPlan, ConfigLocation,
StepBoard, UsageBlock, ReplTurn and Envelope. Each MUST justify itself by a
property none of the existing seven primitives has.

#### Scenario: Each new component names the property that earns it

- **GIVEN** a proposed component for a non-streaming surface
- **WHEN** it is added
- **THEN** it states what it does that KeyVal, StatusList, Tree, Bar, Frame,
  Elision and Summary cannot: HealthCheck folds instances under one finding,
  InventoryGroup counts a group, ResolvedPlan carries a provenance column,
  ConfigLocation carries a rung where a store path would be, StepBoard has a
  membership known before the run, UsageBlock groups commands, ReplTurn pairs
  an expression with a typed value, and Envelope ignores the tier entirely

#### Scenario: A view made of one component is still a view

- **GIVEN** `machine.json`, which is the Envelope component and nothing else
- **WHEN** the inventory is checked
- **THEN** no separate specimen is required, and the view's entry says so,
  because drawing the same block twice is a maintenance cost with no reader
  benefit

### Requirement: A Bar requires a measured total

A Bar MAY be drawn only where the total was reported by nix. A predicted
quantity MUST be rendered as a number, never as a fill.

#### Scenario: A build gets no bar

- **GIVEN** a running derivation
- **WHEN** its row is rendered
- **THEN** no fill is drawn, and the elapsed and expected durations are shown
  side by side, because nix reports no progress inside a build

#### Scenario: A transfer keeps its bar

- **GIVEN** a transfer whose byte total arrived on its own activity id
- **WHEN** its row is rendered
- **THEN** a determinate fill is drawn against that total

#### Scenario: A fill never decreases and never fills early

- **GIVEN** a determinate bar whose denominator is revised upward mid-transfer
- **WHEN** the fill is recomputed
- **THEN** the drawn fraction does not decrease, and the last cell is not
  filled until the work is complete

#### Scenario: No total yet is indeterminate, not zero

- **GIVEN** a transfer that has moved bytes but reported no total
- **WHEN** its row is rendered
- **THEN** an indeterminate sweep advances one cell per `spin.frame` and
  carries no proportion at all

### Requirement: A StatusList row that did not run says why

Every row carries a glyph, a name, and where applicable a duration and a
note. A row in a non-run state MUST state its reason rather than a placeholder.

#### Scenario: A skipped phase names its cause

- **GIVEN** a phase that never ran because an earlier phase failed
- **WHEN** its row is rendered
- **THEN** it reads as skipped **and** names the phase that failed

### Requirement: A KeyVal block aligns within itself, never across blocks

The key column is padded to a shared width inside one block. Alignment MUST
NOT be shared across blocks.

#### Scenario: Short keys stay near their values

- **GIVEN** two KeyVal blocks in one report with very different key lengths
- **WHEN** each is rendered
- **THEN** each pads to its own widest key, so a short key in one block is
  not pushed away from its value by a long key in another

### Requirement: Every truncating component owns an Elision

A component that drops content MUST state what was dropped and how much. A
silent cap is forbidden.

#### Scenario: An omission is visible

- **GIVEN** any component that truncates
- **WHEN** it renders
- **THEN** the count of omitted items is printed, because an omission the
  reader cannot see is a lie by volume

#### Scenario: A collapsed subtree is a count, not five identical rows

- **GIVEN** a set of items in one identical state
- **WHEN** nothing distinguishes them yet
- **THEN** they collapse to a single counted line, in both directions: an
  all-waiting subtree and an all-queued host set follow the same rule

### Requirement: The reuse matrix's holes are reasoned, not accidental

Five cells of the 7x5 matrix are empty. Each MUST have a stated reason, and a
matrix is permitted to have holes.

#### Scenario: Frame is absent from live surfaces

- **GIVEN** the live build and fleet surfaces
- **WHEN** the matrix is read
- **THEN** Frame is absent, because a located diagnostic inside a region
  redrawn every 100ms is a contradiction, and the frame is deferred to the
  report

#### Scenario: Bar is absent wherever numbers have stopped

- **GIVEN** the failure report, the debug session and the check report
- **WHEN** the matrix is read
- **THEN** Bar is absent from all three, because animating a value that is
  already final is a lie about whether work continues

### Requirement: A component owns its own alignment, elision and tier fallback

A call site MUST NOT re-implement any of the three, because a threshold
rounded differently at six call sites is six behaviours.

#### Scenario: A collapse threshold lives in one place

- **GIVEN** a component that collapses past a contributor count
- **WHEN** six surfaces use it
- **THEN** the threshold is read from the component, not restated per surface
