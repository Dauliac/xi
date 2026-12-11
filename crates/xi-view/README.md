# xi-view

The facade between code that knows **what happened** and code that knows **how
it looks**.

## The one rule

> A consumer emits a view model and never formatted bytes.

Every other rule in this crate is that one made structural.

```text
consumers:  xi-core  xi-deploy  xi-flake  xi-nixos  xi-home  ...
                |
                | depend on, and on nothing else in the UI
                v
         +----------------------+
         |  xi-view  (facade)   |   view models + the Renderer trait
         |  no colour crate     |   no terminal, width or prompt crate
         +----------------------+
                ^
                | implement it
      xi-design-component   xi-design-semantic   xi-live
```

Both sides point at the middle. Three properties fall out of that, and a
convention cannot give any of them:

- **A consumer cannot name a colour**, because the type it returns has no field
  a colour could go in. There is no `Color`, no `Style`, no `Ink` and no `Glyph`
  in this crate, and `tests/bdd_manifest_discipline.rs` fails the build if one
  appears.
- **Adding a renderer touches no consumer.** `Line`, `Tui`, `Json` and `Plain`
  are four implementors of one trait, not four special cases.
- **A consumer's test needs no terminal.** It builds a model and renders it with
  `Plain`. No environment variable, no tty, no global.

## What belongs here, and what belongs in `xi-design-component`

| here (`xi-view`)                    | there (`xi-design-component`, `xi-design-semantic`, `xi-live`) |
| ----------------------------------- | -------------------------------------------------------------- |
| what happened, as data              | what it looks like                                             |
| `Outcome`, `RowState`, `SkipCause`  | the hue and the glyph each one resolves to                     |
| `Bar` and its measured total        | how many cells it is wide and what fills them                  |
| `KeyVal` and its rows               | the padding, the separator, the ink                            |
| `Elision` and its count             | the spelling of "and 3 more"                                   |
| the `Renderer` trait                | `Line`, `Tui` and `Json`, which implement it                   |
| `Plain`, which needs nothing at all | everything that needs a terminal                               |

The manifest names **no** dependency at all, not merely none from the banned set
(`yansi`, `owo-colors`, `colored`, `console`, `crossterm`, `ratatouille`,
`indicatif`, `comfy-table`, `tabled`, `textwrap`, `unicode-width`,
`terminal_size`, `dialoguer`, `inquire`, `color-eyre`). A facade that depends on
a renderer is a re-export.

## The shape

- `semantics` - the vocabulary: `Outcome`, `RowState`, `SkipCause`, `Timing`,
  `Unit`, `Elision`, `Listing`, `Remedy`, `Absence`, `Rung`, `Spelling`,
  `PathRef`, `Origin`, `Note`, `Subject`.
- `primitives` - the six layout primitives, closed: `Frame`, `Tree`,
  `StatusList`, `Bar`, `KeyVal`, `Summary`. `Elision` is deliberately not a
  seventh: it owns no alignment, no wrapping and no tier fallback, so it is a
  molecule every primitive _composes_ rather than a peer.
- `components` - the eight components, closed: `HealthCheck`, `Inventory`,
  `ResolvedPlan`, `ConfigLocation`, `StepBoard`, `UsageBlock`, `ReplTurn`,
  `Envelope`.

  The spec delta names the inventory component `InventoryGroup`. In the code the
  `Block` variant is `Inventory`, and `InventoryGroup` is its row type, as
  `Finding` is to `HealthCheck`, `Step` to `StepBoard` and `PlanRow` to
  `ResolvedPlan`. The property the component has and no primitive does is
  unchanged: it counts groups, and it states the groups it withheld
  (`Inventory::hiding` names the flag that reveals them), which is a fact about
  the _set_ that no single group can carry. Only the name differs; the spec
  delta should be amended to match before it is archived.
- `views` - `ViewName` (closed at seventeen), `Block` (closed at fourteen: six
  primitives plus eight components), `Report`, `Board`, `View`.
- `renderers` - the `Renderer` trait, and `Plain`.
- `json` - a tiny ordered JSON value, so `Envelope` needs no `serde`.

## Why one `render(&View)` rather than a visitor

`Renderer` has exactly one required method:

```rust,ignore
fn render(&self, view: &View, out: &mut dyn core::fmt::Write)
  -> core::fmt::Result;
```

A renderer dispatches on `Block`, not on `ViewName`. The two axes that churn are
therefore kept apart: **a new view** is assembled from existing blocks under a
new name and no renderer changes, and **a new renderer** is one `impl` and no
consumer changes. A per-component trait method would have made every new
component a breaking change for four renderers, and a visitor would have moved
the traversal into the trait where every implementor has to reimplement it
identically.

The trait is object-safe, because the composition root picks one implementation
at run time after the capability cascade has resolved the tier, the colour
decision and the stream. It names no `std::io`: a `core::fmt::Write` is enough,
which is exactly what makes "a test renders without a terminal" true by
construction rather than by discipline.

## What is unrepresentable on purpose

- **A fabricated bar.** `Bar::measured` takes a `NonZeroU64`. There is no
  constructor taking a percentage, and no field a fraction could be written
  into. A total that has not arrived is `Bar::Indeterminate`, never zero. (Three
  of the four existing `indicatif` bars are being deleted rather than ported
  because they have no measured denominator; this type is what stops them coming
  back.)
- **A silent skip.** `RowState::Skipped` carries a `SkipCause`, and every
  variant of `SkipCause` names a cause. There is no unit variant and no `Option`
  to leave `None`.
- **A silent cap.** `Listing::capped` computes the `Elision` itself, and
  `Elision` holds a `NonZeroUsize` plus a non-optional reason.
- **Cross-block alignment.** `KeyVal` owns its rows and exposes `key_width()` as
  a method over _its own_ rows. There is no settable width field and no handle
  on a sibling block.
- **A `Debug`-spelled value in a plan.** `PlanRow` takes a `Spelling`, whose
  constructor rejects a bare `UpperCamel` identifier, which is the shape of a
  Rust variant name and of nothing an operator types. `mechanism: SystemManager`
  is no longer reachable, while `github:NixOS/nixpkgs` and `Juliens-MacBook-Pro`
  still are.
- **A remedy printed per row.** A remedy belongs to the finding; `Remedies`
  deduplicates by command, so seven stale inputs produce one `xi update`.

## `Plain`

`Plain` is the **reference, or conformance, renderer**: zero dependencies, pure
`core::fmt`, ASCII only, byte-identical for fixed input. It exists so the trait
has a conformance implementation and so any consumer can unit-test without a
terminal. It consults nothing: not `isatty`, not `TERM`, not `NO_COLOR`, not a
width.

The styled renderers (`Line`, `Tui`) and the machine target (`Json`) live in
`xi-design-component`. `Plain` lives here only because it needs nothing, which
is the condition the facade's manifest rule actually checks. It sits behind the
default-on `plain` feature so moving it later is a feature flip rather than a
refactor.

## Tests

- `tests/bdd_view_models.rs` - one test per specification scenario, named after
  the scenario sentence.
- `tests/bdd_corpus_fixtures.rs` - the measured corpus. Each test reads a real
  capture from `lab/nix-error-dx/logs/_cli/`, hand-builds the view model that
  should have produced it, renders it with `Plain`, and asserts that every
  semantic fact the capture carried survives. It does **not** byte-match the old
  output: the old output is the thing being replaced.
- `tests/bdd_manifest_discipline.rs` - the facade rule as a regression.
