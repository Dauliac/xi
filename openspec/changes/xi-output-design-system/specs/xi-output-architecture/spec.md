# Capability: xi-output-architecture

## ADDED Requirements

### Requirement: A consumer emits a view model and never formatted bytes

Code that knows what happened MUST NOT decide how it looks. A consumer
constructs a value describing the outcome and hands it over.

#### Scenario: The alternative was measured, not assumed

- **GIVEN** the workspace before this boundary exists
- **WHEN** presentation decisions taken at a call site are counted
- **THEN** there are 254 styling call sites in 27 files, 384 direct
  `println!`/`eprintln!` in 47 files, and 63 source lines carrying a
  non-ASCII glyph inside a string or char literal
- **AND** those figures replace an earlier hand count of 249/26, 395/48 and
  450 lines, restated here because a number that changes silently cannot be
  told from a typo: the yansi count was an undercount that matched `.method(`
  only and so missed the UFCS spelling (`Paint::green(&x)`, one whole file in
  `xi-develop`); the stream count included `xtask`'s own reporter, three
  doc-comment mentions and two `#[cfg(test)]` sites, none of which are
  operator-facing call sites; and 450 was never the literal count at all but
  the count of lines carrying a non-ASCII character anywhere, comments and
  doc prose included, which `cargo run -p xtask -- inventory` still reports
  as a diagnostic (450 lines in 88 files) but deliberately never ratchets
- **AND** that is why a duration wore seven inks and a store path three:
  each decision was taken where the data happened to be

#### Scenario: A consumer cannot name a colour

- **GIVEN** any crate that is not part of the UI definition
- **WHEN** its source is searched for a styling symbol
- **THEN** there are none, because the type it returns has no field a colour
  could be put in

#### Scenario: A consumer cannot write to a stream

- **GIVEN** any crate that is not the composition root or the renderer
- **WHEN** its source is searched for `println!`, `print!`, `eprintln!` or a
  direct handle to stdout
- **THEN** there are none; it returns a view model to its caller instead

#### Scenario: The same outcome renders four ways with no consumer change

- **GIVEN** one view model produced by a consumer
- **WHEN** it is rendered by the Line, Tui, Json and Plain renderers
- **THEN** all four succeed without the consumer being recompiled against
  any of them, which is the test that the model carries data and not
  presentation

### Requirement: The facade is the only UI crate a consumer may name

`xi-view` is the facade: the view models and the `Renderer` trait, and
nothing else. A consumer MUST depend on `xi-view` alone. `xi-tokens`,
`xi-ui`, `xi-live` and `xi-nixlog` are the UI definition and MUST NOT appear
in any consumer's manifest.

#### Scenario: The dependency graph is inverted at the facade

- **GIVEN** the workspace dependency graph
- **WHEN** the edges into the UI are listed
- **THEN** consumers depend on `xi-view`, and `xi-ui`, `xi-tokens` and
  `xi-live` also depend on `xi-view`
- **AND** no edge runs from a consumer to a renderer, nor from a renderer to
  a consumer, so neither can reach the other's internals

#### Scenario: The facade carries no presentation dependency of its own

- **GIVEN** `xi-view`'s manifest
- **WHEN** it is read
- **THEN** it names no terminal, colour, width or progress crate, because a
  facade that depends on a renderer is not a facade, it is a re-export

#### Scenario: Adding a renderer touches no consumer

- **GIVEN** a new `Renderer` implementation
- **WHEN** it is added
- **THEN** no consumer crate's source or manifest changes, which is the
  property dependency inversion is bought for

### Requirement: Presentation dependencies live below the facade only

A terminal, colour, width, prompt or progress crate MUST appear only in the
UI definition. Today they are spread across the workspace: `yansi` in 8
crates, `inquire` in 7, `indicatif` in 2, `textwrap` in 1, and `color-eyre`
in 16.

#### Scenario: The banned set is explicit and checked

- **GIVEN** `yansi`, `owo-colors`, `colored`, `console`, `crossterm`,
  `ratatui`, `indicatif`, `comfy-table`, `tabled`, `textwrap`,
  `unicode-width`, `terminal_size`, `dialoguer` and `inquire`
- **WHEN** the workspace manifests are read
- **THEN** each appears only in `xi-tokens`, `xi-ui` or `xi-live`
- **AND** a new crate added to that list fails the check until it is placed

#### Scenario: A prompt is a UI surface like any other

- **GIVEN** an interactive confirmation
- **WHEN** it is requested
- **THEN** the consumer asks the facade for a decision and receives an
  answer, rather than calling a prompt library itself, because a prompt
  chooses glyphs, colours and a layout exactly as a report does

#### Scenario: The error reporter is a renderer, not a dependency

- **GIVEN** a failure travelling out of a consumer
- **WHEN** it reaches the operator
- **THEN** it has been rendered by the UI definition from a failure model
- **AND** no consumer configures a reporter's formatting, which is how a
  path into xi's own crates reached the screen on seven of seven failing
  invocations

### Requirement: Composition happens once, at the binary's root

The concrete renderer MUST be chosen in exactly one place. Every other crate
receives it, or receives nothing and returns a model.

#### Scenario: One construction site

- **GIVEN** the workspace
- **WHEN** renderer construction is searched for
- **THEN** it occurs once, in the binary's entry point, where the capability
  cascade has already resolved the tier, the colour decision and the stream

#### Scenario: A library crate holds no global renderer

- **GIVEN** any library crate
- **WHEN** it is inspected for a global, a `once_cell`, a `lazy_static` or a
  thread-local holding a renderer or a style
- **THEN** there are none, because a global renderer is the composition root
  smuggled into a library and it makes the boundary untestable

#### Scenario: A test renders without a terminal

- **GIVEN** any consumer's unit test
- **WHEN** it asserts on output
- **THEN** it constructs the view model and renders it with `Plain`, with no
  terminal, no environment variable and no global state involved

### Requirement: The boundary is enforced by a gate, not by convention

A layering rule that nothing checks is a preference. The architecture MUST
be verified mechanically, in the same build that runs the tests.

#### Scenario: The gate reads the manifests, not the prose

- **GIVEN** the workspace
- **WHEN** the architecture gate runs
- **THEN** it reports zero consumer-to-renderer edges, zero presentation
  dependencies above the facade, and zero direct stream writes outside the
  composition root
- **AND** it fails the build on any of them

#### Scenario: The gate reports what it cannot see

- **GIVEN** a presentation decision a manifest cannot reveal, such as a glyph
  literal embedded in a format string
- **WHEN** the gate runs
- **THEN** it states that this class is checked by source scan rather than by
  manifest, and reports the count it found, so the limit of the check is
  documented rather than discovered later
