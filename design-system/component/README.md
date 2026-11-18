# `xi-design-component`

The shape layer: six layout primitives, eight components, and one `Renderer`.

```text
consumers  ->  xi-view (facade)  <-  xi-design-semantic  <-  xi-design-component
 what          what happened         how a          what shape
 happened                            meaning        it takes
                                     resolves
```

`xi-view` carries meaning and has no field an ink could go in.
`xi-design-semantic` turns a meaning into ink, glyph, space and measure, and
makes an `Intention` unnameable at a call site. `xi-design-component` is the
first crate in the ladder allowed to write a byte, and it is where alignment,
wrapping, elision and tier fallback live.

## What is unrepresentable here

- **A fill drawn from a prediction.** `Fill::of` takes a `DeterminateBar`. A
  `DurationPredicted` and an `IndeterminateBar` are both type errors at that
  call. The indeterminate case is `Sweep`, which has no method returning a
  proportion.
- **A silent cap.** No primitive takes a slice. They take `Drawn`, whose only
  public constructor takes a `Listing` whole, so a capped sequence arrives with
  its omission or it does not arrive. The in-line half is `Fitted`, whose fields
  are private and whose one constructor measures the drop itself; every column
  in this crate that carries caller-supplied text goes through `Pen::fitted`, so
  a value too wide for the surface is cut to fit and says so.
- **A colour chosen at a call site.** `Pen` has no method taking a colour. A
  caller names a `ComponentToken` or a `GlyphRole` and the ink is resolved from
  it, so the glyph and the hue cannot be chosen in two places.
- **An envelope that reads the terminal.** `write_envelope` takes a
  `core::fmt::Write` and nothing else. There is no argument a tier could arrive
  on.

## Dependencies

`xi-view` and `xi-design-semantic`, and nothing else.
`tests/bdd_manifest_discipline.rs` records the judgement, names the three
candidates that were weighed and refused, and fails the build on a third edge. A
presentation crate _is_ permitted here - `xi-design-component` is part of the UI
definition - which is exactly why the choice is written down rather than
enforced by a ban.

## Tests

Every file in `tests/` is named for the requirement it checks, and every test is
named for a scenario in
`openspec/changes/xi-output-design-system/specs/xi-output-components/spec.md`.

| file                               | what it holds                                                    |
| ---------------------------------- | ---------------------------------------------------------------- |
| `bdd_layout_primitives.rs`         | the six, and the properties a type could not carry               |
| `bdd_components.rs`                | the eight, and the fourteen-is-six-plus-eight arithmetic         |
| `bdd_elision.rs`                   | elision mandatory on every truncating primitive                  |
| `bdd_prose_wrapping.rs`            | display columns, and the limit subtracting the gutter            |
| `bdd_envelope_ignores_the_tier.rs` | SC-ODS-021                                                       |
| `bdd_tier_fallback.rs`             | Tier 0 carries the whole message; colour and redraw stay apart   |
| `bdd_glyph_characters.rs`          | the vocabulary this crate prints against the one it does not own |
| `bdd_corpus_surfaces.rs`           | real captures, with their defects gone                           |
| `bdd_manifest_discipline.rs`       | the dependency judgement, as a regression                        |
