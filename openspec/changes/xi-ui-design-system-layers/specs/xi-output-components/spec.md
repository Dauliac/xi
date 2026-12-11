# Capability: xi-output-components

## ADDED Requirements

### Requirement: A heading is a row with a level, not a call-site format

A title MUST be a component row carrying its own level. Two levels are required
and two are enough: an h1 for a view's own name and for the name of a framed
block, and an h2 for a group inside one. The row MUST own its ink, its
trailing-colon convention, and the vertical space before and after it.

The level MUST be a property of the row rather than an argument a caller chooses
freely, because the failure this whole design exists to prevent is six callers
rounding one threshold six ways.

#### Scenario: Every heading in the current output lands on a level

- **GIVEN** `xi show`, whose output opens with a line naming the operation and
  then names `packages`, `devShells`, `checks`, `formatter`, `overlays`,
  `nixosModules` and `homeManagerModules`
- **WHEN** it is drawn from rows
- **THEN** the operation line is h1 and each output category is h2
- **AND** the two levels resolve different inks
- **AND** the blank line between groups comes from the row's vertical space and
  not from a `println!` at the call site

#### Scenario: Help sections are headings too

- **GIVEN** a command's usage, which groups its commands under section names
- **WHEN** it is drawn
- **THEN** each section name is an h2 and the command descriptions beneath it
  are body prose
- **AND** the usage component composes the two rather than formatting either

#### Scenario: A third level is a design change, not a parameter

- **GIVEN** a surface that appears to want an h3
- **WHEN** the row set is consulted
- **THEN** there is no h3 to name, so the surface either nests a framed block
  with its own h1 or states why a third level is needed
- **AND** adding one is an amendment to this requirement rather than an argument
  at a call site

### Requirement: Body prose is a row, so grey is not a choice

A block of body text, which is what a description and a help paragraph are, MUST
be a component row owning the body ink and the wrapping. A caller MUST NOT be
able to pick the ink of a sentence.

#### Scenario: The description column is prose

- **GIVEN** the trailing descriptions in `xi show`, such as
  `Yet another nix cli helper` and `Check that the project tree is
  formatted`
- **WHEN** they are drawn
- **THEN** they are prose rows, wrapped at the measure minus the indent
- **AND** a row with no description draws the empty marker, which is its own row
  with its own single spelling, rather than a hyphen typed at the call site

### Requirement: Separators, frames and ascii art are rows

The characters that structure a surface MUST be rows, each with one spelling.
This requirement names the four that exist in the output today and closes the
set against a fifth being typed rather than added.

| row                 | what it draws                                                                       |
| ------------------- | ----------------------------------------------------------------------------------- |
| qualifier separator | the rule between a name and the target it resolves to, as in `default :: nix-shell` |
| column separator    | the rule between tally columns                                                      |
| frame rule          | the bracket drawn down the left of a block, with its corners and its continuation   |
| transfer panel      | an icon paired with a count, as a pull or a push, with its alignment                |

Ascii art that carries colour is a row by the same argument as a glyph: it is
vocabulary, the reader learns it once, and a second spelling of it is drift
rather than expression.

#### Scenario: The qualifier separator has one spelling

- **GIVEN** every view that qualifies a name with a target, which in `xi show`
  is `default :: nix-shell`, `treefmt :: treefmt-check`,
  `nixWrapper :: nixpkgs-overlay`, `sources :: nixos-module` and the
  `vm-test-run-` rows
- **WHEN** they are drawn
- **THEN** the separator, its spacing and its ink come from the one row
- **AND** no call site contains the separator as text

#### Scenario: A frame is drawn by the row, including its corners

- **GIVEN** a framed block
- **WHEN** it is drawn
- **THEN** the opening corner, the continuation down the left, the inner rules
  and the closing corner all come from the frame row
- **AND** the row draws the continuation for every line of the block's content,
  so a block that grows cannot lose its left edge

#### Scenario: A box-drawing character outside the rows fails the gate

- **GIVEN** any crate, including the component layer
- **WHEN** a box-drawing character appears in a format string anywhere other
  than the row that owns it
- **THEN** it is a finding, by the same class that finds a delimiter outside the
  layers

### Requirement: A diff is one component family with two modes

A code diff and a data diff MUST be one component family rather than two
implementations. The difference between them is what a line means, not how a
change is marked, and the added, removed and changed intentions already exist as
glyph roles.

#### Scenario: Both modes draw a change the same way

- **GIVEN** a code diff and a data diff over the same three changes
- **WHEN** both are drawn
- **THEN** the added, removed and changed markers are the same glyphs with the
  same intentions in both
- **AND** what differs is only the unit a row covers: a line of text in one, a
  field in the other

#### Scenario: The existing diff call sites are ported

- **GIVEN** `crates/xi-develop/src/diff.rs` and `crates/xi-diff/src/lib.rs`,
  both of which contain raw escapes today
- **WHEN** they are ported
- **THEN** they compute a diff model and the component draws it
- **AND** neither crate contains a presentation byte

### Requirement: A composed view is a block its consumers can build

A view assembled from the inventory MUST be a `Block` variant whose model lives
in the facade. A model that lives beside its drawing code cannot be built by any
consumer, so the view can only ever be driven by its own test.

#### Scenario: Every renderer answers for a new block

- **GIVEN** a view added to the block inventory
- **WHEN** the workspace is compiled
- **THEN** each renderer's exhaustive match over `Block` fails until it handles
  the new variant
- **AND** the block census fails until the variant appears in it

#### Scenario: A streaming surface is not counted as a component

- **GIVEN** a block whose view redraws while work is in progress
- **WHEN** it is classified
- **THEN** it is counted apart from the eight components, which are the
  inventory for the surfaces that do not stream

#### Scenario: A consumer builds the view without naming the component tier

- **GIVEN** a crate that may not depend on `xi-design-component`
- **WHEN** it assembles the view
- **THEN** every type it needs is reachable from the facade
- **AND** the facade carries each fact in its own vocabulary, because a semantic
  atom named here would be a dependency cycle

### Requirement: A block whose length the producer chooses holds a listing

A block whose row count is decided by the process being watched MUST hold its
rows in a `Listing`, so a long one states what it folded rather than filling the
screen.

#### Scenario: A folded row is counted, not dropped

- **GIVEN** a block with more rows than its surface can spend
- **WHEN** it is drawn
- **THEN** the omission is drawn with its count and its reason
- **AND** the block's tally still counts every row, including the folded ones

#### Scenario: A folded failure is still a failure

- **GIVEN** a block whose failing row has been folded out of view
- **WHEN** the block is asked whether it failed
- **THEN** it answers yes
- **AND** the answer does not depend on how many rows the surface could show

### Requirement: The dependency-graph view is assembled only from rows

A dependency-graph view MUST be built, and it MUST be built from existing rows
plus the rows this change adds, with no format string at the view's own level.
It is the closure argument for the inventory: it needs eight rows at once, which
is more than any surface in `xi-output-design-system` exercises.

xi does not have this view today. The block it is modelled on is
nix-output-monitor's, and `decision-nom.md` records why xi no longer pipes into
nom; there is no graph renderer, no tally header and no sum row anywhere in
`crates/`. So this is new output, not a restyling.

#### Scenario: The view names its composition and nothing else

- **GIVEN** the dependency-graph view
- **WHEN** its source is read
- **THEN** it names a frame rule, an h1 title, the `Tree` primitive, the
  revision and duration atoms, the flag molecule, a glyph role per node, a
  column separator with tally cells, a transfer panel and the `Summary`
  primitive
- **AND** it contains no format string that places a character of its own

#### Scenario: A row the view needs and does not have is the next row

- **GIVEN** an attempt to assemble the view
- **WHEN** it cannot be completed from the row set
- **THEN** the missing shape is added as a row with its own justification
- **AND** the gap is recorded, because a row discovered by composition is better
  evidence that the set was sized correctly than a count is

#### Scenario: Elapsed and predicted durations keep their one intention

- **GIVEN** a node that is in flight, showing an elapsed duration and a
  predicted one
- **WHEN** both are drawn
- **THEN** they resolve the same intention, because the prediction marker
  already carries the distinction and a second channel repeating it breaks when
  either is stripped
- **AND** the node's own row carries the in-flight intention, which after this
  change is amber
