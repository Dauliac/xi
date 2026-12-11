# Capability: xi-output-tokens

## ADDED Requirements

### Requirement: Amber means in flight, and warning takes a fifth hue

`in-flight` MUST resolve amber. An operator reading a running build reads amber
as the thing that is working right now, and every build tool they use spends
amber that way. Today `in-flight` resolves `accent`, which is cyan, and amber is
`warning`.

`warning` MUST therefore move to a fifth hue. This breaks `xi-output-tokens`'
fixed count of four, and the count was never the claim: the claim was that
`help` and `info` measured at ΔE 0.4 under deuteranopia simulation, which is not
a separation. A fifth hue is admissible exactly if it measures as one.

#### Scenario: The candidate hue is measured before it is adopted

- **GIVEN** a candidate fifth hue, in both the dark and the light scheme
- **WHEN** its ΔE2000 is computed against each of the other four hues under
  deuteranopia, protanopia and tritanopia simulation
- **THEN** it is admissible only if every one of those twenty-four distances is
  at least 10
- **AND** the threshold is 10 and not lower because the pair this project
  already rejected measured 0.4, so a threshold near that would prove nothing

#### Scenario: Violet to magenta is the hypothesis, and the reason is stated

- **GIVEN** that deuteranopia and protanopia collapse the red-green axis and
  preserve blue-yellow
- **WHEN** the four existing hues are simulated
- **THEN** amber lands at the yellow pole, green beside it as an olive, red
  below it as a brown, and cyan at the blue pole
- **AND** the one unoccupied region is violet to magenta, which simulates as a
  dark desaturated blue, separable from cyan by lightness and from amber by the
  preserved axis
- **AND** that makes magenta the first candidate measured, not the adopted
  answer

#### Scenario: A failed measurement has a written fallback

- **GIVEN** that no candidate clears 10 against all four hues in all three
  simulations
- **WHEN** the fallback is applied
- **THEN** `warning` and `in-flight` share amber
- **AND** they are separated on the glyph channel and the severity-word channel,
  which the design already requires to carry severity alone at Tier 0
- **AND** `in-flight` does not revert to cyan, because the measurement being
  inconvenient is not a reason to keep a hue the operator reads wrongly

#### Scenario: Tier 0 is unaffected either way

- **GIVEN** any renderer at Tier 0, where no hue is emitted at all
- **WHEN** an in-flight row and a warning row are drawn
- **THEN** both carry their distinct glyph and their distinct severity word
- **AND** the bytes are identical to what they were before the hue moved

### Requirement: The glyph characters are a primitive, not a consumer's constant

The glyph character table MUST live in `xi-design-primitive`. A character is a
raw value with no meaning attached, which is the definition of the bottom tier,
and the table's present home in `xi-core` is what forced the vocabulary to be
split across three crates with two copies of the same column.

`xi-design-semantic` MUST bind a meaning to a character from below and to an
intention of its own, so a `GlyphRole` resolves both halves in one place for the
first time.

#### Scenario: The five rows awaiting a home get one

- **GIVEN** `AWAITING_A_ROW`, which names `work-waiting`, `delta-faster`,
  `transfer-pull`, `transfer-push` and `elision-column` as meanings `xi-core`
  has no row for
- **WHEN** the table moves into `xi-design-primitive`
- **THEN** each of the five gets a character in the one table
- **AND** `AWAITING_A_ROW` is deleted, because there is nothing left for it to
  record

#### Scenario: The table is complete in both directions

- **GIVEN** the table in `xi-design-primitive` and the roles in
  `xi-design-semantic`
- **WHEN** they are checked against each other
- **THEN** a character with no role and a role with no character are both errors
- **AND** the check is a unit test inside the design system rather than a
  snapshot of another crate's constant

### Requirement: Wrapping is a measure decision and sits beside width

Prose wrapping MUST live in `xi-design-semantic`, beside width classification,
because both answer how many display columns something occupies and a wrapper
that disagreed with the width table would be the same drift one layer out.

This closes `xi-8zsl`, the `xi-search -> textwrap` edge that the architecture
gate reports and that no task in `xi-output-design-system` owns. The allowlist
entry for it records that "wrapping is a measure decision and belongs in the
token layer beside width"; this is that sentence as a requirement.

#### Scenario: The textwrap edge goes

- **GIVEN** `crates/xi-search`, whose manifest lists `textwrap`
- **WHEN** its wrapping call sites are ported to `xi-design-semantic`
- **THEN** the manifest edge is removed
- **AND** the `xi-8zsl` entry is dropped from `crates/xtask/arch-allowlist.json`
  by `--bless`, which can only remove

#### Scenario: Wrapping subtracts the indent

- **GIVEN** a block of prose to be drawn at an indent
- **WHEN** it is wrapped
- **THEN** the limit is the measure minus the indent, in display columns
- **AND** the columns are counted by the same table width classification uses,
  with no second Unicode dependency anywhere in the design system

### Requirement: A derivation kind is a row, because a type knows it even when a pattern does not

The semantic layer MUST carry a row for a derivation kind: `nixos-module`,
`nix-shell`, `lib`, `module`, `nixpkgs-overlay` and the rest of the closed set.
Each kind MUST resolve one constant intention, so the same kind wears the same
ink in every view that prints it.

`xi-output-tokens` declined this row, and the stated reason was that "no pattern
distinguishes `openssl-3.4.1` from any other word and a checker that pretended
otherwise would recolour prose". That reason is sound about a checker reading
bytes and does not reach a type: a kind is not discovered by scanning output, it
is known by the consumer that computed it and it arrives in a view-model field
whose type is the closed enumeration.

#### Scenario: The kind arrives typed, so no pattern is needed

- **GIVEN** a consumer that has resolved a flake output to a kind
- **WHEN** it fills the view model
- **THEN** the field's type is the closed kind enumeration and not a string
- **AND** no renderer matches a pattern against a name to decide what it is

#### Scenario: A new kind must state its intention to compile

- **GIVEN** the kind-to-intention resolution, written as a match with no
  wildcard arm
- **WHEN** a kind is added to the enumeration
- **THEN** the crate does not compile until the new kind states which intention
  it resolves

#### Scenario: Prose is not recoloured

- **GIVEN** the word `lib` appearing inside a description or a help paragraph
- **WHEN** that text is drawn
- **THEN** it is body prose and carries body ink
- **AND** the kind row is reached only through the typed field, so there is no
  path by which running prose is matched against the kind table

### Requirement: A flag is two rows and a molecule, not a bracketed word

`default` and `dirty` MUST be separate atoms resolving separate intentions,
because they are separate meanings: `default` is informational and `dirty` is a
warning about the tree. The delimiters MUST be owned by one molecule that
carries both, with the delimiter ink and the content ink distinct.

#### Scenario: One spelling of a flag, everywhere

- **GIVEN** every view that prints a flag, which today is `xi flake show` and
  `xi search` via `xi_core::nix_value::render_entry`
- **WHEN** a flag is drawn
- **THEN** the delimiters, their spacing and their order come from the molecule
- **AND** no call site can reorder, respell or recolour them, because the
  molecule owns its parts as a constant

#### Scenario: The ordering invariant survives the move

- **GIVEN** `render_entry_orders_name_version_default_dirty_tags`, which pins
  name, then version, then default, then dirty, byte-identically across
  `xi flake show` and `xi search`
- **WHEN** `render_entry` is deleted and the two views fill view models
- **THEN** a test over the view model and its rendering pins the same order
- **AND** the two views remain byte-identical to each other
