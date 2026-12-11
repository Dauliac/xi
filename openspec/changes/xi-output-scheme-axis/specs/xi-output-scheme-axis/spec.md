# Capability: xi-output-scheme-axis

## ADDED Requirements

### Requirement: The ground is a fourth independent cascade axis

The capability cascade MUST resolve the ground the output lands on as an axis of
its own, with three answers: dark, light, and unknown. It MUST NOT be gated by
the tier, the colour decision or the redraw decision, and it MUST NOT gate any
of them.

#### Scenario: A piped stream still resolves a ground

- **GIVEN** `isatty(stderr)` is false and `NO_COLOR` is unset
- **WHEN** the cascade runs
- **THEN** colour is allowed and redraw is append-only, as before
- **AND** a ground is resolved independently of both

#### Scenario: NO_COLOR does not change the ground

- **GIVEN** a tty with `NO_COLOR` set and a ground-declaring environment
- **WHEN** the cascade runs
- **THEN** the resolved ground is unchanged by `NO_COLOR`

#### Scenario: The ground does not change the redraw decision

- **GIVEN** two ttys identical but for their declared ground
- **WHEN** the cascade runs for each
- **THEN** both resolve the same redraw answer

### Requirement: An unknown ground constrains colour depth rather than guessing

When the ground cannot be determined, output MUST be restricted to the 16-colour
ANSI representation of each palette entry, so that the reader's own theme
resolves the ink. It MUST NOT fall back to the dark scheme's 24-bit or
256-colour values.

#### Scenario: Unknown ground emits indexed colour

- **GIVEN** an environment declaring no ground
- **WHEN** a severity marker is rendered with colour allowed
- **THEN** the emitted SGR selects a 16-colour ANSI index
- **AND** no 24-bit or 256-colour sequence is emitted

### Requirement: A recession level has no ground-independent index

An ANSI index is ground-correct only for a hue. The reader's theme defines what
`red` is; it does not define what _quieter than the line above_ is, because
recession is a step toward a background this axis has just said it cannot name.
Under an unknown ground a recession level MUST therefore be emitted as the
reader's own default foreground, and MUST NOT be emitted as an index.

The measurement that forces this is in `design-system/primitive/src/palette.rs`
lines 284-301. The light half resolves `ink-1` and `ink-2` both to index 0,
which is black, and the dark half resolves them to 15 and 7, which are bright
white and white. Emitting either set under an unknown ground makes body text
invisible against one of the two grounds - the light half on a dark terminal,
the dark half on the light CI log viewer this change exists for - so neither
half may be emitted when the ground is not known.

#### Scenario: A recession level is left to the reader's foreground

- **GIVEN** an environment declaring no ground
- **WHEN** a value at a recession level is rendered with colour allowed
- **THEN** no SGR colour sequence is emitted for it
- **AND** the text is still written

#### Scenario: A hue is still indexed under the same ground

- **GIVEN** the same environment
- **WHEN** a severity marker is rendered beside it
- **THEN** the marker carries a 16-colour ANSI index
- **AND** the four hues remain four distinct indices

#### Scenario: A known ground may emit full depth

- **GIVEN** an environment declaring a dark ground at a tier permitting colour
- **WHEN** a severity marker is rendered
- **THEN** the emitted SGR may carry the entry's 24-bit value
- **AND** the 256-colour form `sgr.rs` emits today satisfies this

#### Scenario: Severity survives the depth reduction

- **GIVEN** an unknown ground
- **WHEN** warning and danger rows are rendered
- **THEN** each still carries its own severity glyph and severity word
- **AND** the two rows differ as text with every escape byte stripped

### Requirement: The ground is detected without probing the terminal

Ground detection MUST read environment variables only. It MUST NOT write a query
sequence to any stream and MUST NOT wait for a response.

#### Scenario: An explicit request wins

- **GIVEN** `XI_THEME=light`
- **AND** an environment that would otherwise resolve a dark ground
- **WHEN** the cascade runs
- **THEN** the ground is light

#### Scenario: COLORFGBG naming a light background

- **GIVEN** `COLORFGBG=0;15` and no `XI_THEME`
- **WHEN** the cascade runs
- **THEN** the ground is light

#### Scenario: COLORFGBG naming a dark background

- **GIVEN** `COLORFGBG=15;0` and no `XI_THEME`
- **WHEN** the cascade runs
- **THEN** the ground is dark

#### Scenario: An unparsable COLORFGBG is unknown, not a guess

- **GIVEN** a `COLORFGBG` value that does not parse as background index
- **WHEN** the cascade runs
- **THEN** the ground is unknown

#### Scenario: Nothing declared is unknown

- **GIVEN** neither `XI_THEME` nor `COLORFGBG` is set
- **WHEN** the cascade runs
- **THEN** the ground is unknown

### Requirement: A surface does not choose its own ground

A `Surface` MUST take its ground from the resolved capabilities it is
constructed with. No constructor MUST default to a scheme on the consumer's
behalf.

#### Scenario: Construction carries the resolved ground

- **GIVEN** capabilities resolving a light ground
- **WHEN** a surface is constructed from them
- **THEN** ink resolves through the light scheme

#### Scenario: No production surface selects a scheme at its call site

- **GIVEN** the workspace's production sources
- **WHEN** scheme selection is audited
- **THEN** no non-test call site names a scheme
