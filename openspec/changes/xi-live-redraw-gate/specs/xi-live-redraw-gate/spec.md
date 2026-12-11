# Capability: xi-live-redraw-gate

## ADDED Requirements

### Requirement: The redraw axis depends on a cursor, not on synchronised output

Whether the renderer may redraw MUST be decided by `isatty(stderr)` and whether
the terminal can address its cursor at all. It MUST NOT depend on whether the
terminal advertises synchronised output or styled underlines.

#### Scenario: A plain tty gets a region

- **GIVEN** a tty with `TERM=xterm-256color` and no `TERM_PROGRAM` on the
  synchronised-output list
- **WHEN** the capability cascade runs
- **THEN** redraw is allowed
- **AND** the tier is `Sgr`

#### Scenario: A dumb terminal gets no region

- **GIVEN** a tty with `TERM=dumb`
- **WHEN** the capability cascade runs
- **THEN** redraw is append-only, because the terminal cannot be asked to move a
  cursor

#### Scenario: A pipe gets no region

- **GIVEN** `isatty(stderr)` is false
- **WHEN** the capability cascade runs
- **THEN** redraw is append-only, naming "not a terminal" as the reason

#### Scenario: The allowlist still gates the higher tiers

- **GIVEN** a tty with `TERM=xterm-256color`
- **WHEN** the capability cascade runs
- **THEN** the tier is `Sgr`, so styled underlines and OSC 8 hyperlinks are not
  emitted
- **AND** redraw is still allowed

### Requirement: Synchronised-update markers are emitted only when advertised

A frame MUST bracket itself in `CSI ? 2026 h` / `CSI ? 2026 l` when and only
when the tier advertises synchronised output.

#### Scenario: A listed terminal gets the markers

- **GIVEN** a region on a tty whose tier is `Synchronised` or above
- **WHEN** a frame is committed
- **THEN** the frame is bracketed by the synchronised-update markers

#### Scenario: A plain tty gets a frame without markers

- **GIVEN** a region on a tty whose tier is `Sgr`
- **WHEN** a frame is committed
- **THEN** the frame contains no synchronised-update marker
- **AND** the frame's content is otherwise identical to the bracketed one

### Requirement: The region can be forced on or off

An operator MUST be able to override the redraw decision with `XI_LIVE`.
`XI_LIVE=0` MUST force the append-only surface. `XI_LIVE=1` MUST force a region
when `stderr` is a tty, and MUST NOT force one when it is not. On a tty,
`XI_LIVE=1` MUST take precedence over the tier, including `TERM=dumb`: the
override is the operator contradicting the `TERM` entry, which is what
`CLICOLOR_FORCE` already is for the colour axis, and it is the remedy xi itself
prints for a terminal refused as `TerminalCannotAddressCursor`. It MUST NOT move
the tier, so a forced region on a `dumb` terminal is an unbracketed, uncoloured
region and not a promoted terminal.

#### Scenario: Forcing the region off on a capable terminal

- **GIVEN** a tty that would otherwise get a region
- **AND** `XI_LIVE=0`
- **WHEN** a build runs
- **THEN** output is append-only and contains no cursor-movement sequence

#### Scenario: Forcing the region on

- **GIVEN** a tty whose tier is `Sgr`
- **AND** `XI_LIVE=1`
- **WHEN** a build runs
- **THEN** a region is opened

#### Scenario: Forcing the region on a terminal that describes no cursor

- **GIVEN** a tty with `TERM=dumb`
- **AND** `XI_LIVE=1`
- **WHEN** a build runs
- **THEN** a region is opened, because the operator has said something the
  `TERM` entry cannot
- **AND** the tier is unmoved, so the frame carries no synchronised-update
  marker and no colour

#### Scenario: Forcing the region on cannot override a pipe

- **GIVEN** `isatty(stderr)` is false
- **AND** `XI_LIVE=1`
- **WHEN** a build runs
- **THEN** output is append-only, because there is no cursor to move

### Requirement: The cascade's decision is inspectable

xi MUST expose the resolved capability axes and the reason each resolved as it
did, so that an absent region can be diagnosed without reading source.

#### Scenario: An operator asks why there is no live view

- **GIVEN** a terminal where redraw is append-only
- **WHEN** the operator asks xi to report its capabilities
- **THEN** it names the tier, the colour decision and the redraw decision
- **AND** for each suppression it names the specific reason variant that applied

#### Scenario: The report names the inputs that produced the answer

- **GIVEN** a terminal with `TERM=xterm-256color`, no `TERM_PROGRAM` and
  `isatty(stderr)` true
- **WHEN** the operator asks xi to report its capabilities
- **THEN** the report names `TERM`, `TERM_PROGRAM`, `XI_LIVE` and whether stderr
  is a terminal, each as it was read
- **AND** an unset variable is reported as absent rather than as an empty string

## Related specs

- `xi-output-design-system` - owns the capability-cascade requirement whose
  redraw half the first two requirements here supersede. It is not archived, so
  neither spec exists under `openspec/specs/` yet; whichever archives first, the
  other MUST be reconciled against it rather than merged blindly. The colour
  axis and the tier axis are untouched by this change and stay that spec's.
- `xi-output-live` - a second spec of that same change, and the one the second
  requirement here contradicts rather than merely narrows. Its requirement "The
  pinned block is redrawn by erase-and-rewrite, not a scroll region" says each
  frame is written "inside one synchronised-update transaction", and its
  scenario "One transaction per frame" says the erase, the log lines and the
  redraw all sit "between the synchronised-update begin and end markers". After
  this change that is true only at `Tier::Synchronised` and above; a Tier 1 tty
  gets the same frame with no markers around it. Whichever change archives
  first, that requirement MUST be reworded to hold the markers conditional
  rather than deleted - the erase-and-rewrite half, the "no DECSTBM" half and
  the pass-through half are all untouched here and are still that spec's.
- `xi-ui-design-system-layers` - owns the layering this change obeys rather than
  modifies: `design-system/semantic` decides, `crates/xi-live` draws, and only
  the composition root (`crates/xi/src/live.rs`) reads `TERM`, `XI_LIVE` or
  `isatty`. The `XI_LIVE` override is therefore a field on `Environment` and a
  rule in the cascade, never a lookup at a call site.
