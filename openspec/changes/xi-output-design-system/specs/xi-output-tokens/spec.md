# Capability: xi-output-tokens

## ADDED Requirements

### Requirement: Three layers, resolved in one direction only

Tokens form three layers: palette primitives, semantic intentions, component
tokens. A view MUST name a component token, a component token MUST resolve
exactly one intention, and only the intention layer MAY resolve a primitive.

#### Scenario: A view cannot reach a primitive

- **GIVEN** any renderer emitting a styled run
- **WHEN** the style is resolved
- **THEN** the chain is component to intention to primitive, and no renderer
  references a primitive by name

#### Scenario: The rule holds in the reference document too

- **GIVEN** `lab/nix-error-dx/design/xi-design-system.html`
- **WHEN** `audit_tokens.py` runs
- **THEN** zero primitives appear outside the palette block, including inside
  SVG presentation attributes, and zero component rules resolve a primitive

#### Scenario: A displayable may not name an intention directly

- **GIVEN** any atomic value a console prints: a duration, a rate, an origin,
  a delta, a count of remaining work, a git rev
- **WHEN** it is emitted
- **THEN** it names a subcomponent, and the subcomponent names the intention
- **AND** emitting the intention at the call site is a failing check, not a
  style preference

#### Scenario: The rule was prose, and prose did not hold it

- **GIVEN** the reference document before the subcomponent layer existed
- **WHEN** its atoms are counted by the ink each wore
- **THEN** a measured duration appears in 7 different inks across 145
  occurrences, a git rev in 5 across 10, and a predicted duration in 2 across
  16, because every call site chose for itself
- **AND** this is the evidence that the layering rule needs a gate rather
  than a paragraph

### Requirement: Composition has six levels, and each names only the one below

Everything xi prints MUST sit at exactly one of six levels: primitive,
intention, atom, molecule, component, view. A level MUST NOT name anything
but the level directly below it.

#### Scenario: An atom is one value and a molecule is several in a fixed order

- **GIVEN** `⏸ 24 deps remain`
- **WHEN** it is classified
- **THEN** it is a molecule composing a glyph, a count, a unit and a label,
  and not an atom
- **AND** the molecule owns their order and spelling, so no call site can
  reorder, respell or recolour a part

#### Scenario: A molecule's atoms are documented, not individually marked

- **GIVEN** a molecule rendered anywhere
- **WHEN** its markup is inspected
- **THEN** the molecule carries one class and its atoms carry none, because
  the molecule owns their presentation and marking each would triple the
  markup while buying nothing

#### Scenario: The level of a surface is derived from its structure

- **GIVEN** any specimen or component
- **WHEN** its level is assigned
- **THEN** one line with no aligned column is a molecule, more than one line
  or an aligned column is a component, and an invocation name is a view
- **AND** the assignment is regenerated rather than hand-maintained, because
  a hand-written level is a cache with no invalidation

#### Scenario: Elision is a molecule and the primitives are six

- **GIVEN** the component inventory, historically stated as seven primitives
- **WHEN** Elision is tested against the level rule
- **THEN** it owns no alignment, no wrapping and no tier fallback, so it is a
  molecule, and the layout primitives are Frame, Tree, StatusList, Bar,
  KeyVal and Summary

### Requirement: Every console atom is named and bound to one intention

The atoms a console line is built from MUST be enumerated, each MUST resolve
exactly one intention, and the inventory MUST be reachable by a reader rather
than living only in a checker.

#### Scenario: The inventory is closed and small

- **GIVEN** the atom inventory
- **WHEN** it is enumerated
- **THEN** it contains `at-dur`, `at-dur-pred`, `at-rate`, `at-rev`,
  `at-origin-local`, `at-origin-remote`, `at-path-work`, `at-path-input`,
  `at-path-store`, `at-installable` and `at-remote`
- **AND** the molecules are `mol-elision`, `mol-remain`, `mol-inflight`,
  `mol-delta-over` and `mol-delta-under`
- **AND** a shape earns a row only where it appears in more than one
  component, which is where drift can occur

#### Scenario: An identity is inked by what the operator can do with it

- **GIVEN** a path in the working tree, an installable, and a store path
- **WHEN** each is rendered
- **THEN** the first two take the accent intention, because they are what the
  operator acts on and retypes
- **AND** the store path takes the most recessed ink, because it is ground
  truth that cannot be opened and must never compete with the path above it
- **AND** before this rule a store path wore three different inks across 28
  occurrences, one of them brighter than the openable path

#### Scenario: A shape with no shape is declared, not gated

- **GIVEN** a derivation name, a unit or a label
- **WHEN** a checker looks for it
- **THEN** no pattern distinguishes it from any other word, so it is owned by
  the component or molecule that places it rather than gated by a regex
- **AND** the inventory states which atoms are gated and which are declared,
  so the limit of the gate is documented rather than discovered

#### Scenario: A value is a field, or it is part of a sentence

- **GIVEN** a store path after a column gap, and the same store path as an
  argument inside a runnable command line
- **WHEN** each is rendered
- **THEN** the first takes its atom's intention and the second does not,
  because inside running text the enclosing construct owns the ink
- **AND** without this distinction the rule recolours the word "local" in
  prose and the `--local` flag, which is how a shape-gated rule starts lying

#### Scenario: One distinction is carried on one channel

- **GIVEN** a measured duration and a predicted one
- **WHEN** both are rendered
- **THEN** they resolve the **same** intention, because the `~` already
  carries the distinction, and encoding it a second time in ink would break
  when either channel is stripped

#### Scenario: A delta's two directions are two subcomponents

- **GIVEN** a timing delta that is slower than usual and one that is faster
- **WHEN** both are rendered
- **THEN** they resolve different intentions, warning and success, because
  the difference between them is meaning rather than drift

#### Scenario: The reader can look up any class

- **GIVEN** a subcomponent class used anywhere
- **WHEN** the reader looks for it in the reference document
- **THEN** it has a row stating what it is, its example, its intention and
  why that intention
- **AND** a class absent from that table, or a table row naming no class, is
  a failing check

#### Scenario: Moving markup between layers changes no rendered character

- **GIVEN** a rewrite that moves a value from naming an ink to naming a
  subcomponent
- **WHEN** every console block is re-rendered at tiers 0 through 3
- **THEN** every rendering is byte-identical to before the rewrite, because
  the layer a colour is chosen at is invisible to a terminal

### Requirement: Design tokens and config keys are spelled apart

A design token is internal, fixed when xi is built, and written dotted
(`measure.live`). A config key is public `.xi.toml` surface, edited by the
operator, and written as its table and key (`[timing] min_ratio`). The two
MUST NOT share a notation.

#### Scenario: A token named at a call site must be declared

- **GIVEN** any prose or wire note citing a dotted name
- **WHEN** `audit_tokens.py` runs
- **THEN** every cited dotted name has a declaring token-table row, so a
  token invented at a call site fails the check

#### Scenario: Runtime tokens are prefixed and documented

- **GIVEN** a token measured in terminal cells, lines, or renderer
  milliseconds
- **WHEN** it is declared
- **THEN** it carries the `--xi-` prefix, "defined but never referenced in
  CSS" is its correct state, and its value is printed in a token table so a
  reader can see it

### Requirement: Four semantic hues, and severity never depends on hue alone

The intention layer defines exactly four hues: danger, warning, success,
accent. `help` and `info` are ink levels, not hues. Severity MUST carry a
distinct glyph **and** the severity word, so that removing colour removes no
information.

#### Scenario: help and info are not separable under deuteranopia

- **GIVEN** the candidate `help` and `info` hues
- **WHEN** their separation is measured under deuteranopia simulation
- **THEN** ΔE is 0.4, which is why both are demoted to ink levels rather than
  kept as hues

#### Scenario: Stripping colour loses nothing

- **GIVEN** any diagnostic at Tier 1 or above
- **WHEN** it is re-rendered at Tier 0 with no colour
- **THEN** the severity is still stated by its glyph and its word

#### Scenario: Light mode cannot pass, and says so

- **GIVEN** the light palette
- **WHEN** red, amber and green are checked for mutual separability under
  deuteranopia on a light ground
- **THEN** they are not separable at any saturation, and the mitigation is
  structural rather than chromatic

### Requirement: A glyph and its ink always agree

Each state glyph is assigned one intention. A renderer MUST NOT emit a glyph
in an ink the glyph table does not assign it.

#### Scenario: A warning is never rendered as ignorable

- **GIVEN** the warning glyph
- **WHEN** it is emitted
- **THEN** it carries the warning intention, never a recessed ink level

#### Scenario: A completed transfer stops being an arrow

- **GIVEN** a transfer that has finished
- **WHEN** its row is rendered
- **THEN** the direction arrow is replaced by the success glyph, rather than
  an arrow being re-inked to success

#### Scenario: The pairing is checked exhaustively

- **GIVEN** the reference document
- **WHEN** `audit_semantics.py` runs
- **THEN** every non-ASCII glyph in every console is attributed to its
  innermost styling span and compared against the table, with zero mismatches

### Requirement: One glyph carries one meaning

A glyph MUST NOT serve two unrelated purposes, because a checker cannot
verify a glyph's intention while the glyph is overloaded.

#### Scenario: The separator stopped doubling as an empty bar cell

- **GIVEN** `·`, previously both a fact separator and a bar's unfilled cell
- **WHEN** the Bar component is rendered
- **THEN** its unfilled cell is a block element, placing the whole component
  in one Unicode block and leaving `·` with only its separator meaning

#### Scenario: The chain separator stopped doubling as a cursor

- **GIVEN** `▸`, previously both "then" in an ordered chain and "you are
  here" in a stepping session
- **WHEN** either is rendered
- **THEN** a chain step is `→` and a cursor is `▸`, so neither glyph carries
  two meanings and `audit_semantics.py` can bind each to one intention

### Requirement: The reader's glyph table is complete in both directions

Every glyph a surface prints MUST be documented, and every glyph documented
MUST still be printed. A checker keeping its own table complete says nothing
about whether a reader can look a glyph up.

#### Scenario: Nothing prints undefined

- **GIVEN** every glyph appearing in a console specimen
- **WHEN** the reference document's glyph table is consulted
- **THEN** each one has a row giving its word, its intention and its role
- **AND** before this was checked, 29 glyphs were printed with no definition,
  including `⋮` eleven times, against a table of 13 rows

#### Scenario: Nothing is defined that is no longer used

- **GIVEN** a glyph with a row in the table
- **WHEN** the specimens are scanned
- **THEN** it still appears in at least one
- **AND** this direction is what caught `┬`, left behind when the span
  pointer stopped needing a tee

### Requirement: Space, measure and motion are distinct families with distinct types

`indent`, `gap` and `block` MUST be distinct types even at equal values,
because retuning one is not retuning another. `measure` is one value per
surface, and the wrap limit MUST subtract the indent rather than add it.

#### Scenario: The right edge does not move with nesting

- **GIVEN** a surface with measure `M` and content at indent `I`
- **WHEN** the wrap limit is computed
- **THEN** it is `M - I`, so the right edge lands on the same column at any
  nesting depth

#### Scenario: Measure is counted in display columns

- **GIVEN** content containing a two-cell glyph or a combining mark
- **WHEN** the measure is applied
- **THEN** width is counted in display columns, never bytes or codepoints

#### Scenario: The live measure is measured, not chosen

- **GIVEN** the live components
- **WHEN** `measure.live` is set
- **THEN** it equals the widest row those components actually produce, and
  `audit_measure.py` re-checks it on every edit

### Requirement: Motion collapses to zero under four conditions

Every duration MUST collapse to `t.instant` below Tier 2, on `TERM=dumb`,
under `NO_COLOR`, or when the reader prefers reduced motion. Nothing animates
a severity.

#### Scenario: A severity never fades

- **GIVEN** an error or a warning
- **WHEN** it is rendered
- **THEN** it appears at full strength immediately, because a fading error is
  a lie about when it happened

#### Scenario: Reduced motion is honoured without losing state

- **GIVEN** a reader who prefers reduced motion
- **WHEN** a live region updates
- **THEN** every state change is still rendered, with no animation between
  states

### Requirement: Capability tiers are detected, and Tier 0 carries the whole message

Tiers 0 to 3 are: bytes; SGR colour and weight; styled underlines plus
synchronised output; OSC 8 hyperlinks. A component MAY get plainer as the tier
drops and MUST NOT become ambiguous.

#### Scenario: Nothing goes blank at Tier 0

- **GIVEN** every component
- **WHEN** rendered at Tier 0
- **THEN** each produces non-trivial, unambiguous text

#### Scenario: A tier variant is never inert

- **GIVEN** a component that declares a tier difference
- **WHEN** rendered at Tier 0 and at Tier 3
- **THEN** the two differ, unless the difference is a hyperlink rather than
  characters, in which case the identical text is correct

### Requirement: Redraw and colour are independent axes

Whether the renderer may redraw is decided by `isatty(stderr)` and the tier.
Whether it may use colour is decided by `NO_COLOR`, `CLICOLOR_FORCE` and
`TERM`. Neither MUST gate the other.

#### Scenario: CI is coloured and append-only

- **GIVEN** `isatty(stderr)` is false and `NO_COLOR` is unset
- **WHEN** output is produced
- **THEN** it is append-only **and** coloured, which is Tier 1 rather than
  Tier 0

#### Scenario: A tty with NO_COLOR still redraws

- **GIVEN** a tty at Tier 2 with `NO_COLOR` set
- **WHEN** output is produced
- **THEN** the pinned region is still redrawn, with no colour

### Requirement: Wide and Fullwidth glyphs are forbidden in aligned surfaces

Wide and Fullwidth glyphs are two cells under every configuration, so a
renderer MUST NOT emit one into an aligned surface. Ambiguous glyphs are
permitted as one declared capability dependency, not as a per-glyph
exception.

#### Scenario: No Wide or Fullwidth glyph in any console

- **GIVEN** the reference document
- **WHEN** `audit_width.py` runs
- **THEN** zero Wide or Fullwidth glyphs are found, across 1 668 non-ASCII
  glyph occurrences

#### Scenario: Ambiguous doubling is handled by retirement, not exception

- **GIVEN** a terminal configured for double-width ambiguity
- **WHEN** an aligned surface would be rendered
- **THEN** the surface retires itself as it already does for a terminal too
  narrow to hold it, because in that mode every box-drawing character doubles
  at once
