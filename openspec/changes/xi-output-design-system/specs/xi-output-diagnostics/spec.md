# Capability: xi-output-diagnostics

## ADDED Requirements

### Requirement: One gutter grammar for all located evidence

Located evidence MUST use a single gutter: `-->` for the location, `:::` for
a second location inside the same diagnostic, `|` for the body, `=` for a
note hanging at the margin. One left edge, so there is something to scan down.

#### Scenario: A second location shares one diagnostic

- **GIVEN** a build failure whose log line and whose source line are both
  relevant
- **WHEN** the diagnostic is rendered
- **THEN** both appear in one frame, the log under `-->` and the source under
  `:::`, rather than as two stacked frames

#### Scenario: Notes hang at the margin

- **GIVEN** a diagnostic with phase timings and a derivation path
- **WHEN** they are rendered
- **THEN** each is a `=` row at the margin, not indented with the body

### Requirement: The cause is printed first

The headline MUST state what failed before any context. Trace frames
belonging to code the operator did not write MUST be folded by default with
their count stated.

#### Scenario: The cause precedes the context

- **GIVEN** any corpus failure
- **WHEN** it is rendered
- **THEN** the cause is the first line, against stock nix's median of 8
  preceding lines of irrelevant trace

#### Scenario: Foreign frames are counted, not printed

- **GIVEN** a failure with frames in the operator's code and frames in
  nixpkgs
- **WHEN** it is rendered
- **THEN** the operator's frames are shown, the foreign ones are counted, and
  the means of expanding them is stated

### Requirement: A location shows both the path and the store path

A location in a file that was evaluated through the store MUST print the path
an operator can act on **and** the store path beneath it, every time. Neither
alone is sufficient.

#### Scenario: Both, never one

- **GIVEN** a diagnostic with a file location
- **WHEN** it is rendered
- **THEN** the actionable path is shown and the store path is printed beneath
  it in a recessed ink, because the store path is the only identity that
  survives a rebuild and the actionable path is the only one a human can open

#### Scenario: Relative is the special case and says so

- **GIVEN** a path resolved inside the working tree
- **WHEN** it is rendered
- **THEN** it carries an explicit `./` prefix, because relative means
  "relative to where you are standing", which is a claim

#### Scenario: A path from an input is prefixed by that input

- **GIVEN** a location inside a flake input rather than the working tree
- **WHEN** it is rendered
- **THEN** it is prefixed with the input, and MUST NOT be given a `./`
  prefix, which would claim it is the local tree

#### Scenario: Omission is not deferrable to a verbosity flag

- **GIVEN** a failure
- **WHEN** the derivation path is considered for omission
- **THEN** it is printed unconditionally, because an operator cannot ask for
  a verbosity flag retroactively and the build has already failed

#### Scenario: A location with no store identity is not given one

- **GIVEN** a location that never passed through the store: a span of argv, or
  a file xi read from the filesystem
- **WHEN** it is rendered
- **THEN** no store path is printed for it, because inventing one would be the
  same fabrication this requirement exists to prevent, pointed the other way

#### Scenario: A config file carries its rung instead of a store path

- **GIVEN** a diagnostic locating a problem in `.xi.toml`, `nix.conf` or
  `bootstrap-receipt.json`, which xi reads from the filesystem
- **WHEN** it is rendered
- **THEN** it uses the same gutter and carries, in place of the store path,
  the rung of the precedence ladder that file occupies, because the ground
  truth for an operator-owned file is which layer supplied the value

#### Scenario: The next rung down is named when one exists

- **GIVEN** a rejected config value that a lower rung also sets
- **WHEN** the diagnostic is rendered
- **THEN** the value the lower rung would supply is named along with its file
  and position, so the operator can see what deleting the line would do

#### Scenario: The exemption is anchored on the location, not the line

- **GIVEN** a store-evaluated file that happens to be named `.xi.toml`
- **WHEN** `audit_locations.py` checks its location line
- **THEN** it is still held to the store-path rule, because the exemption
  matches the location target rather than any mention of the name

### Requirement: A remedy is executable where it is printed

Advice MUST be runnable in the context that shows it. A shell command MUST
NOT be offered at a debugger prompt, and a debugger command MUST NOT be
offered in a shell report.

#### Scenario: In-session advice is a session command

- **GIVEN** a debugger session recap
- **WHEN** a remedy is printed
- **THEN** it is a command the session accepts, not a shell invocation the
  operator would have to leave the session to run

#### Scenario: The checker enforces it

- **GIVEN** the reference document
- **WHEN** `audit_advice.py` runs
- **THEN** every in-session suggestion is a session command

### Requirement: A suggestion states its applicability

Every suggestion MUST state its applicability. Only machine-applicable ones
MAY be applied automatically; the rest MUST be printed and never executed.

#### Scenario: A machine-applicable fix is tagged

- **GIVEN** a suggestion that is a mechanical edit, such as an option rename
- **WHEN** it is rendered
- **THEN** it carries the machine-applicable badge and names the command that
  would apply it

#### Scenario: A non-applicable suggestion is advice only

- **GIVEN** a suggestion requiring judgement
- **WHEN** it is rendered
- **THEN** it is not tagged machine-applicable and no apply command is offered

### Requirement: An author's message is framed, never reworded

Where a failure carries a message written by a human, xi MUST reproduce it
verbatim as the headline.

#### Scenario: A thrown message is verbatim

- **GIVEN** a failure raised by the flake's own code with a written message
- **WHEN** it is rendered
- **THEN** the message is the headline unchanged, because rewording it means
  overriding the one person who knew what went wrong

#### Scenario: A defect in the raising code is distinguished

- **GIVEN** an uncatchable abort rather than a catchable throw
- **WHEN** it is rendered
- **THEN** it is marked as a defect in the code that raised it, and only that
  case gets a "report this" remedy

### Requirement: Log selection is semantic, not positional

Lines MUST be selected by matching, not by position. The motivating case is a
2 002-line log whose only real error is at line 1 961, seventeen lines outside
nix's last-25 window.

#### Scenario: The real error is shown regardless of position

- **GIVEN** the `b07-long-log` corpus case
- **WHEN** its log window is rendered
- **THEN** the error line is included, with the elided counts stated around it

#### Scenario: No round trip to nix log

- **GIVEN** a failure whose log lines already arrived as events
- **WHEN** the window is rendered
- **THEN** no `nix log` subprocess is run, because every line already arrived
  as a discrete event

### Requirement: A gitignored file gets the remedy that actually works

Nix's advice for an untracked file is to add it. For a **gitignored** file a
plain add is a silent no-op, so xi MUST detect that case and correct the
remedy.

#### Scenario: Ignored, not merely untracked

- **GIVEN** a file absent from the store because it is gitignored
- **WHEN** the diagnostic is rendered
- **THEN** the ignoring rule is named and the remedy is the forcing form of
  the add, rather than the plain form that would do nothing
