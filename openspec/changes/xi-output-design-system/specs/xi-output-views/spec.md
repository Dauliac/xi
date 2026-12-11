# Capability: xi-output-views

## ADDED Requirements

### Requirement: A view is named for the invocation and conditions that produce it

A view name MUST describe what was run, never how it looks, so that one
situation produces one view.

#### Scenario: The naming rules out a sibling layout

- **GIVEN** a view
- **WHEN** it is named
- **THEN** the name is of the form `<command>.<condition>` (for example
  `build.ci`), because a view called "the wide tree layout" invites a second
  wide tree layout

#### Scenario: The set is closed at seventeen

- **GIVEN** the view inventory
- **WHEN** it is enumerated
- **THEN** it contains exactly `build.tty`, `build.ci`, `pipeline.tty`,
  `pipeline.ci`, `cache.push.tty`, `cache.push.ci`, `deploy.tty`, `deploy.ci`,
  `status.report`, `doctor.report`, `inventory.list`, `plan.dry`, `help.usage`,
  `machine.json`, `report.failure`, `session.debug` and `session.repl`, four of
  which are the CI rendering of another four

#### Scenario: Every invocation resolves to exactly one view

- **GIVEN** the 131 invocations `xi` exposes, enumerated by
  `lab/nix-error-dx/harness/cli_harvest.py`
- **WHEN** each is mapped to a view
- **THEN** every invocation names exactly one, and an invocation that names none
  is a gap in this specification rather than a case for a new layout

#### Scenario: A variant is not a view

- **GIVEN** a surface that differs from an existing view only in what its
  components are pointed at
- **WHEN** it is named
- **THEN** it takes that view's name with a variant suffix, as
  `report.failure · usage` does for a parse error, whose only difference is that
  the frame spans argv rather than a file

### Requirement: A flag adds a row or a column, never a layout

Every flag that changes what a run does MUST map onto the existing layout
additively. A feature that cannot name the row or column it adds is proposing a
new view.

#### Scenario: A cache flag adds one row

- **GIVEN** `xi build` with and without a cache flag
- **WHEN** both are rendered
- **THEN** they differ by one transfer row, and by nothing else

#### Scenario: A remote builder adds a column value, not a view

- **GIVEN** `xi build` with and without remote builders
- **WHEN** both are rendered
- **THEN** the origin column is present in both, reading `local` in one case and
  `@<machine>` in the other

#### Scenario: A second host adds a row

- **GIVEN** a single-host deploy and a fleet deploy
- **WHEN** both are rendered
- **THEN** they use the same bands and the same host-table columns, differing
  only in the number of host rows and the counts on the seam

#### Scenario: Concurrency adds nothing

- **GIVEN** a deploy with an activation concurrency limit
- **WHEN** it is rendered
- **THEN** no new element appears; the limit bounds how many activate cells can
  be busy, which the board already shows

### Requirement: A pipeline renders its steps as a band above the same build tree

`xi ci` and `xi test` run a declared sequence of named steps. The sequence is
known before the run starts, unlike a derivation graph, so the steps MUST be
rendered as a board whose membership is fixed and whose build step expands into
the Tree that `build.tty` already draws.

#### Scenario: A step that has not started is shown, not omitted

- **GIVEN** a pipeline whose later steps are still waiting
- **WHEN** it is rendered
- **THEN** every declared step has a row carrying its state, because the set is
  known upfront and omitting a waiting step would understate the work

#### Scenario: The build step is not a second layout

- **GIVEN** a pipeline that reaches its build step
- **WHEN** it is rendered
- **THEN** the build step expands into the same Tree as `build.tty`, indented
  one level, and no second tree layout exists

#### Scenario: A step count is not a percentage

- **GIVEN** a pipeline of four steps of unequal duration
- **WHEN** progress is shown
- **THEN** it is shown as `n of m`, never as a bar or a percentage, for the same
  reason build rows carry no bar: the steps are not commensurable

#### Scenario: A skipped step counts as done

- **GIVEN** a pipeline whose steps all succeeded except one that was skipped
  (the routine shape of `xi ci` on a remote flake, whose health check skips)
- **WHEN** progress is shown
- **THEN** the count reads `m of m`, because `n of m` measures settledness -
  rows that will not change again - and a skipped row is as final as a settled
  one
- **AND** the skipped row keeps its skip cause; reaching the total conceals
  nothing the board does not still say

### Requirement: A deploy renders the same build tree as a build

A deploy's build is the same derivations as `xi build`, so it MUST use the same
Tree component rather than a summary line, for as long as the build is running.

#### Scenario: The single-host path does not lose the tree

- **GIVEN** `xi deploy <host>` while the build is still running
- **WHEN** it is rendered
- **THEN** the build band contains the full tree, identical to `build.tty`'s,
  differing only in the installable named at its root

#### Scenario: The build band collapses only when done

- **GIVEN** a deploy whose build has completed
- **WHEN** it is rendered
- **THEN** the build band is one line and the host band is the screen, because
  collapsing it earlier hides the thing most likely to be the problem

### Requirement: A host board shows each host exactly once

Copy and activate are both per host over the same ordered set. They MUST be
columns of one table, not separate lists.

#### Scenario: A host past copying is not listed twice

- **GIVEN** a fleet deploy where some hosts have copied and are activating
- **WHEN** the board is rendered
- **THEN** each host occupies exactly one row carrying both phases

#### Scenario: The generation column is the progress measure

- **GIVEN** a fleet deploy
- **WHEN** the board is rendered
- **THEN** each row states that host's current generation, the target generation
  is stated once on the seam, and no row repeats the target

#### Scenario: A mid-restart host is distinguishable

- **GIVEN** a host part-way through restarting services
- **WHEN** its row is rendered
- **THEN** the unit count shows progress rather than a final value, in the
  warning intention, because that is the state an operator must not walk away
  from

#### Scenario: A failed host keeps its row and its reason

- **GIVEN** a host whose copy failed
- **WHEN** the board is rendered
- **THEN** its row remains with its reason, it is never dropped, and the
  remaining hosts proceed unless fail-fast was requested

### Requirement: No percentage is averaged across phases

The phases have different units: derivations, bytes, steps. A combined
percentage MUST NOT be produced.

#### Scenario: No per-host build fraction

- **GIVEN** a fleet deploy whose closures overlap across hosts
- **WHEN** the board is rendered
- **THEN** no host row carries a build fraction, because the derivations are
  shared and such a fraction implies per-host building that is not happening

#### Scenario: A count may overlap, a bar may not

- **GIVEN** two targets whose closures share derivations
- **WHEN** remaining work is shown
- **THEN** it is shown as a count, which may honestly overlap, and never as a
  bar, which would imply a partition that does not exist

### Requirement: A CI view prints each fact once

An append-only log cannot redraw, so every fact MUST have exactly one home.

#### Scenario: The closing block is an exception report

- **GIVEN** a fleet deploy in CI where three hosts succeeded and two did not
- **WHEN** the closing block is printed
- **THEN** it lists only the hosts needing attention, with successes counted
  rather than relisted

#### Scenario: One event per transition

- **GIVEN** a host that copies then activates successfully in CI
- **WHEN** the log is read
- **THEN** that host appears twice, once per transition, which is the floor for
  an append-only log

### Requirement: A tty view marks its pinned region with one seam, never a box

Only the top edge of a redrawn region is real: the sides belong to the terminal
and the bottom moves every frame. No surface MUST draw a four-sided border.

#### Scenario: Zero boxes anywhere

- **GIVEN** the reference document
- **WHEN** `audit_frames.py` runs
- **THEN** zero four-sided boxes are found on any surface, live or otherwise

#### Scenario: A CI view has no opening rule

- **GIVEN** a CI rendering
- **WHEN** it is printed
- **THEN** it carries no opening rule, because nothing above it is being held
  still, and uses seams only as section separators
