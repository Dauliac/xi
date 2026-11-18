# Capability: xi-output-architecture

## ADDED Requirements

### Requirement: The design system is three crates, one per token tier

The design system MUST be three crates under `design-system/`:
`xi-design-primitive` for raw values, `xi-design-semantic` for meanings and
their bindings, and `xi-design-component` for shapes. `xi-tokens` and `xi-ui`
are retired into them.

A crate MUST name the crate directly below it and MUST NOT name one further
down. `xi-design-primitive` MUST have zero dependencies. `xi-design-semantic`
MUST depend on `xi-design-primitive` and `xi-view` and nothing else.
`xi-design-component` MUST depend on `xi-design-semantic` and `xi-view` and
nothing else.

The `xi-view` edge is sideways rather than downward and is permitted at both
upper layers for one reason: `xi-view` carries what happened and has no field an
ink could go in, so naming it cannot smuggle a presentation decision. It is
forbidden at `xi-design-primitive`, which names nothing at all, because a crate
that names nothing cannot smuggle anything and that property is what makes it
safe for a consumer's vocabulary to resolve against the same single table a
renderer uses.

This supersedes the two-crate arrangement of `xi-output-design-system`, under
which `xi-tokens` held four of the six levels and three of the five adjacency
joints were enforced by nothing.

#### Scenario: A skipped layer does not compile

- **GIVEN** `xi-design-component`, whose manifest lists `xi-design-semantic` and
  `xi-view`
- **WHEN** a source file in it names any item of `xi-design-primitive`
- **THEN** the build fails with `E0433`, an unresolved crate
- **AND** the failure is not a lint, so there is no attribute that allows it and
  no configuration that downgrades it

#### Scenario: The level ladder and the crate ladder agree

- **GIVEN** `Level`, which names all six levels and whose `below` states the
  adjacency rule as data
- **WHEN** each level is asked which crate owns it
- **THEN** `Primitive` answers `xi-design-primitive`, `Intention`, `Atom` and
  `Molecule` answer `xi-design-semantic`, `Component` answers
  `xi-design-component`, and `View` answers that no design-system crate owns it
- **AND** no level answers with two crates

#### Scenario: The glyph characters have exactly one home

- **GIVEN** the glyph vocabulary, which before this change was split across
  `xi-core` (`meaning -> characters`), `xi-tokens` (`meaning -> intention`) and
  `xi-ui` (`meaning -> characters` again), reconciled by a vendored TSV snapshot
- **WHEN** the table is moved into `xi-design-primitive`
- **THEN** `xi-ui/src/glyphs.rs`'s copy and
  `tests/corpus/xi-core-glyph-table.tsv` are both deleted
- **AND** no crate declares a glyph character that another crate also declares
- **AND** the architecture gate's `renderer-names-consumer` class stays green,
  because nothing names `xi-core`: the table moved below it rather than being
  imported from it

### Requirement: A layer's public API does not mention a layer below the one beneath it

A public item of `xi-design-semantic` MUST NOT mention an `xi-design-primitive`
type anywhere in its signature, and a public item of `xi-design-component` MUST
NOT mention an `xi-design-primitive` type or a type `xi-design-semantic` holds
as an implementation detail. A re-export is the one move that defeats a crate
graph, so the prohibition is absolute and carries no allowlist.

Two types that are public in `xi-tokens` today MUST move rather than be excused.
`Scheme` moves up into `xi-design-semantic`, because a scheme is a resolution
mode and not a raw value: `xi-design-primitive` holds the triples a scheme
chooses between and does not know that it is choosing.

`Rgb` was specified as becoming private to `xi-design-primitive`. It cannot be,
and the correction is worth stating because it moves where the guarantee lives.
The semantic tier reads an entry's channels to build an `Ink`, so the value tier
must export the type. What makes a renderer unable to reach it is not privacy
but the two facts below: `xi-design-component`'s manifest omits the value tier,
and `Ink::rgb` returns the **semantic** tier's own `Rgb` rather than handing
back the one it read. Ten duplicated lines buy a boundary that needs no
allowlist.

#### Scenario: A re-export fails the gate

- **GIVEN** `xi-design-semantic`
- **WHEN** it adds `pub use xi_design_primitive::Rgb;`
- **THEN** the `layer-reexport-leak` class fails the build
- **AND** the report names the item, the type path, and the crate the path is
  rooted in

#### Scenario: The check runs on the pinned toolchain

- **GIVEN** that the workspace pins stable `rustc 1.95.0` and that
  `nix/checks.nix` runs `xi-arch` inside the Nix build
- **WHEN** rustdoc JSON is attempted, as this requirement first specified
- **THEN** `cargo rustdoc -- -Z unstable-options --output-format json` refuses
  with "1 nightly option were parsed", and the rustup nightly that exists on a
  developer's machine is not present in the Nix build
- **AND** the class MUST therefore be a source scan on stable, because a check
  that passes locally and cannot run in the gate is not a gate
- **AND** the rustdoc-JSON mechanism is filed as a follow-up rather than
  dropped, since it is the only thing that closes the first blind spot below

#### Scenario: The class states what a text scan cannot see

- **GIVEN** the `layer-reexport-leak` class
- **WHEN** its report is read
- **THEN** it declares that a value-tier type imported by **bare name** and then
  exposed is invisible to it, because both tiers declare an `Rgb` and
  `pub fn c() -> Rgb` names the tier nowhere a scanner can read
- **AND** it declares a public signature split across lines, a type re-exported
  through a third crate, and anything outside `src/**/*.rs`
- **AND** it names what stands in place of each: the `compile_fail,E0308`
  doctest on `Ink::rgb` pins the two `Rgb` types apart by error code, and the
  absent manifest edge makes the primary case `E0433`

#### Scenario: An alias is refused rather than resolved

- **GIVEN** that an alias is how a re-export or a public signature would hide
  from a text scan
- **WHEN** any crate writes `use xi_design_primitive::Rgb as Channels;`
- **THEN** the class fails the build, whether or not the import is public
- **AND** the prohibition is affordable because no such alias exists in the
  workspace, so forbidding it costs nothing and closes the cheapest evasion

### Requirement: No presentation byte originates outside the design-system crates

A colour, a glyph, a delimiter, a heading, a badge, an alignment or a frame MUST
be produced by `xi-design-component` or below. A crate outside `design-system/`
MUST NOT build a presentational string, including one it returns rather than
prints.

The architecture gate's first three classes cannot see this. They check manifest
edges, presentation dependencies above the facade, and stream writes outside the
composition root, and all three are green over
`crates/xi-core/src/nix_value.rs`, which writes `" [default]"` into a `String`
with `write!` and returns it. A fourth class, `formatting-outside-layers`, MUST
find that shape.

#### Scenario: A delimiter typed into a format string fails the gate

- **GIVEN** a crate outside `design-system/`
- **WHEN** it contains a **string literal** that is wholly a bracketed or
  chevroned token, or that contains a glyph of the design system's vocabulary,
  or a raw SGR escape
- **THEN** the `formatting-outside-layers` class fails the build
- **AND** `crates/xi-core/src/nix_value.rs`'s `[default]` and `[dirty]` sites
  are among the findings on the day the class lands

#### Scenario: The rule is narrowed to what a reader would call a label

- **GIVEN** that counting every bracketed token anywhere, in any literal, found
  382 bytes across 54 files in this tree
- **WHEN** a sample of those findings is read
- **THEN** the large majority are TOML table headers quoted back to the operator
  (`[sources.secrets.{name}] must be a table`) and test fixtures whose brackets
  belong to TOML or Nix rather than to this project
- **AND** the class MUST therefore count only a literal that **is** the
  bracketed token, and MUST skip `#[cfg(test)]` items, which together bring this
  tree to 25 bytes across 12 files
- **AND** the narrowing MUST be stated in the class's blind-spot list, because a
  label genuinely concatenated into a longer sentence is now missed
- **AND** the reason is that a gate landing red with mostly false positives is
  the gate that gets ignored, and then the day a real violation arrives nothing
  happens, which is the only day the rule was ever for

#### Scenario: The class states what it cannot see

- **GIVEN** the `formatting-outside-layers` report
- **WHEN** it is read
- **THEN** it declares that a delimiter assembled from `char` pushes and one
  arriving through a variable are both invisible to it
- **AND** it names the types that cover those cases instead, so the division
  between what the gate catches and what the type catches is written down rather
  than assumed

#### Scenario: The known violations are a ratchet, not an exemption

- **GIVEN** that both new classes are red in this tree on the day they land
- **WHEN** the findings are recorded in `crates/xtask/arch-allowlist.json`
- **THEN** every entry carries a bead and a reason, as the existing entries do
- **AND** a finding with no entry fails the build
- **AND** `--bless` can only remove entries and lower counts, never add one

### Requirement: The pen cannot be handed a delimiter

`Pen::plain` is the documented hole in `xi-ui`'s guarantee: the crate's own
documentation records that "what it cannot stop is a consumer typing the
character itself into `Pen::plain`". Under the rule above that hole is exactly
how a title or a label would be written, so it MUST narrow.

`Pen::plain` MUST take a `Prose` value rather than a `&str`. `Prose` is an
`xi-design-component` type whose only constructor refuses any character the
glyph table declares and any of the delimiter characters the gate class lists.
Arbitrary text remains printable, because a pen that writes no text is not a
pen, but it arrives as body prose with body prose's ink.

#### Scenario: Body text still prints

- **GIVEN** a description, a help paragraph, or any ordinary sentence
- **WHEN** it is passed through `Prose`
- **THEN** the constructor accepts it and the pen prints it
- **AND** it carries the body ink, chosen by the row and not by the caller

#### Scenario: A glyph typed by hand is refused

- **GIVEN** a caller that writes a status glyph or a box-drawing character into
  the text it hands the pen
- **WHEN** `Prose` is constructed
- **THEN** the construction refuses, naming the character and the row that owns
  it
- **AND** the refusal is the pen's only input path, so there is no second way in
