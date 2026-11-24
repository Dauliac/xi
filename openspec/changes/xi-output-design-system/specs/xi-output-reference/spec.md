# Capability: xi-output-reference

## ADDED Requirements

### Requirement: The reference surfaces are governed even though no run is in progress

Help, the usage error, the machine envelope and the repl are not about a run:
help is read before anything happens, a usage error is the failure of an
invocation that never started, and the envelope is read by a program. They MUST
still obey the design system, because `--help` is the most-printed xi surface
and a parse error is the one failure that reaches an operator before xi's own
error path is entered.

#### Scenario: A surface is not exempt for having no run behind it

- **GIVEN** any of help, the usage error, the envelope or the repl
- **WHEN** it is rendered
- **THEN** it uses the same tokens and components as the streaming views, and is
  not permitted a vocabulary of its own

#### Scenario: A surface rendered by a dependency is still xi's output

- **GIVEN** a surface produced by a library rather than by xi's own renderer,
  such as clap's parse-error rendering
- **WHEN** an operator sees it
- **THEN** it is held to this capability, because the operator attributes it to
  xi regardless of which crate emitted it

### Requirement: `xi help` works and is the same as `xi --help`

The bare `help` subcommand MUST be accepted, because every adjacent tool accepts
it.

#### Scenario: The word and the flag agree

- **GIVEN** `xi help` and `xi --help`
- **WHEN** both run
- **THEN** both exit 0 and print the same page
- **AND** today `xi help` exits 2 with `unrecognized subcommand 'help'`

#### Scenario: A subcommand's help is reachable both ways

- **GIVEN** `xi help deploy` and `xi deploy --help`
- **WHEN** both run
- **THEN** both print the help for `deploy`

#### Scenario: A near-miss suggestion is plausible

- **GIVEN** an unrecognised subcommand
- **WHEN** a suggestion is offered
- **THEN** it is a command the operator could plausibly have meant
- **AND** today `xi help` is answered with the suggestion `repl`

### Requirement: A usage error is a located failure in xi's own frame

An argument-parsing failure MUST be rendered with the same Headline, Frame and
Remedies as any other located failure, with the span covering the offending argv
token instead of a file region.

#### Scenario: The invocation is the location

- **GIVEN** `xi buidl .#api`
- **WHEN** it fails to parse
- **THEN** the frame shows the invocation with the offending token underlined,
  and the suggestion is attached to that span

#### Scenario: A usage error has no store path and is not required to

- **GIVEN** a usage error's location line
- **WHEN** `audit_locations.py` checks it
- **THEN** it is exempt from the store-path rule, because a span of argv never
  was a file and printing a store path for it would be a fabrication

#### Scenario: The exit code stays 2

- **GIVEN** any usage error
- **WHEN** the process exits
- **THEN** the code is 2, distinct from 1 for a failure and 0 for success

#### Scenario: Every remedy offered is runnable

- **GIVEN** a usage error that suggests a command
- **WHEN** the operator runs that command verbatim
- **THEN** it works, which is why this capability depends on `xi help` being
  fixed first

### Requirement: Help puts worked examples above the exhaustive flag list

A help page MUST lead with what the command is for and the smallest set of
examples that distinguishes it, and MUST NOT require scrolling past every flag
to reach them.

#### Scenario: Examples precede flags

- **GIVEN** `xi deploy --help`
- **WHEN** it is printed
- **THEN** the worked examples appear above the flag list
- **AND** today the page is 392 lines carrying 73 distinct long flags, with the
  examples beginning at line 335, so 85% of it precedes them

#### Scenario: The full flag list remains reachable

- **GIVEN** a help page that elided flags
- **WHEN** it is printed
- **THEN** it states how many were elided and names the flag that shows them

#### Scenario: A group label is not a state annotation

- **GIVEN** the command groups on `xi --help`
- **WHEN** they are rendered
- **THEN** they are not bracketed, because brackets are reserved for state
  annotations such as `[dirty]`
- **AND** at Tier 0 a group label carries a colon, since dimness is gone and
  without it the label is ambiguous with a command

### Requirement: The machine envelope is `xi.agent/v1` and ignores the tier

Machine output MUST use the envelope `xi agent` already emits, and MUST produce
identical bytes regardless of terminal capability.

#### Scenario: One schema, not two

- **GIVEN** the `Json` renderer and the existing `xi agent` subcommands
- **WHEN** both emit an envelope
- **THEN** both carry `schema`, `command`, `generated`, `duration_ms` and
  `data`, with `schema` reading `xi.agent/v1`

#### Scenario: Capability is not consulted

- **GIVEN** the same command with stdout a tty, a pipe and a file, and with
  `NO_COLOR` set and unset
- **WHEN** the envelope is emitted
- **THEN** the bytes are identical in every case, because tier is a property of
  a terminal and there is no terminal on this path

#### Scenario: Progress stays on stderr

- **GIVEN** a machine invocation that reports progress
- **WHEN** it runs
- **THEN** stdout carries exactly one envelope and nothing else, and progress
  goes to stderr

### Requirement: A repl turn prints the value's kind as a word

`session.repl` MUST state the kind of each result in words, not only by colour,
so the classification survives at Tier 0.

#### Scenario: Kind survives without colour

- **GIVEN** a repl turn evaluating to an attribute set of three members
- **WHEN** it is rendered at Tier 0
- **THEN** the kind and the member count are still stated
- **AND** today the classification the daemon returns is spent only on choosing
  a colour, so Tier 0 loses it entirely

#### Scenario: A failed turn does not end the session

- **GIVEN** an expression that fails to evaluate
- **WHEN** it is reported
- **THEN** the error renders at one indent level with a Headline and Remedies,
  the full failure report is not used, and the prompt returns
