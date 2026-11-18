# Design: xi-ui-design-system-layers

## The pyramid, and how xi's six levels sit on it

The standard three-tier token pyramid is: **primitive** tokens holding raw
values with no context, **semantic** tokens naming a role and pointing at a
primitive, and **component** tokens naming one element and pointing at a
semantic. Two rules come with it. Name for role, not for appearance, so
`text-secondary` outlives a rebrand where `gray-text` does not. And do not chain
aliases: a semantic points at a primitive, never at another semantic.

xi's ladder already is that pyramid with the middle tier split in three:

| tier      | xi levels                       | what it owns                                                                         |
| --------- | ------------------------------- | ------------------------------------------------------------------------------------ |
| primitive | `primitive`                     | an RGB triple, a character, a column count, a scale step                             |
| semantic  | `intention`, `atom`, `molecule` | a meaning and its one resolution; a value that carries one; several in a fixed order |
| component | `component`                     | a shape that owns alignment, wrapping, elision or tier fallback                      |

`view` sits above all three and is the consumer's. It is not part of the design
system; it is what the design system is used to build.

The split of the middle tier is not an extra tier. `intention` is the semantic
token proper. `atom` and `molecule` are _bindings_ of a semantic token to a
value shape, which is the thing the pyramid calls a component token and which xi
needed one level lower because a terminal has no DOM to attach a style to. So
the mapping is exact, and the reason to collapse six levels onto three crates
rather than six is that only three of the five joints carry a risk a compiler
can hold.

## Rule 1: three crates, and what makes them hermetic

```
crates/
  design-system/
    primitive/      xi-design-primitive      0 dependencies
    semantic/       xi-design-semantic       primitive, xi-view
    component/      xi-design-component      semantic, xi-view
  xi-view/          the facade               0 dependencies
  xi-core/ ...      consumers                xi-view only
```

### What each crate holds

**`xi-design-primitive`.** The palette as RGB triples. The glyph character
table, one copy, moved down from `xi-core/src/glyph.rs` and
`xi-ui/src/glyphs.rs`. The Unicode width table and `UNICODE_VERSION`. The raw
space scale and the raw motion thresholds. No meaning anywhere: a value here
cannot say what it is for, and there is no type in the crate that pairs a value
with a role.

Zero dependencies, including `xi-view`. A crate that names nothing cannot
smuggle anything, and that is what makes it safe for the glyph table to live
here where both a renderer and (via a view model) a consumer's meaning can reach
the same single copy.

**`xi-design-semantic`.** `Intention`, still opaque, now with five hues and four
ink levels. `Ink`. `GlyphRole`, which for the first time can resolve both halves
(a character from below, an intention from beside) so the three-crate split of
the vocabulary ends here. `ComponentToken` and its rows. The eleven atoms and
the five molecules, plus the rows Rule 3 adds. The capability cascade. Width
classification, and wrapping, which belongs beside width because both are
measure decisions (this is `xi-8zsl`, the textwrap edge no task owned).

**`xi-design-component`.** `Pen`, `Surface`, the six layout primitives, the
eight components, elision, SGR, the JSON envelope, `Line`. Plus the new shapes
Rule 3 names. This is the first crate allowed to write a byte, and it stays the
only one.

### What makes the boundary real

Cargo does most of it. `component`'s manifest lists `semantic` and `xi-view`. It
does not list `primitive`, so `xi_design_primitive::RED_D` in `component` is
`E0433`, an unresolved crate. That is not a lint that can be allowed and not a
convention that can erode; the code does not build.

The one thing that defeats a crate graph is a re-export. If `semantic` writes
`pub use xi_design_primitive::Rgb;`, then `component` reaches a primitive
through a path cargo permits, and the rule is back to being prose. So:

> **`semantic`'s public API MUST NOT mention a `primitive` type, and
> `component`'s MUST NOT mention a `primitive` or a `semantic`-internal one.**

Stated that absolutely, with no allowlist, because an allowlist here is the
thing that rots. Two types in `xi-tokens` are public today and must move rather
than be excused:

- `Scheme` is public and the renderer needs it. It moves **up** into `semantic`,
  where it belongs: a scheme is a resolution mode, which is a semantic concept,
  not a raw value. `primitive` holds the two triples a scheme chooses between
  and does not know that it is choosing.
- `Rgb` is public and nothing outside needs it. It becomes private to
  `primitive`. `Ink` already answers `rgb()` with its own type, and `Ink` is an
  answer with no inverse, which is why it may cross.

That gives the crossing rule a shape a machine can check with no exceptions
list: enumerate every public item in a layer's rustdoc JSON, walk its type
paths, fail on any path rooted in a crate below the one directly beneath.
`xtask arch` gains this as a fourth class, `layer-reexport-leak`.

### Why not six crates, or three modules

Six crates would make the `intention` to `atom` joint structural too, at the
cost of two more manifests and a split of the file where an atom declares its
intention, which is the one place that pairing is readable. That joint is
already held by `Intention` being opaque with no public constructor, which is a
stronger guarantee than a manifest, so a crate there buys nothing.

Three modules inside `xi-ui` with `pub(in crate::semantic)` visibility would
enforce the joints inside the crate, but `lib.rs` can re-export across all three
and the compiler will not stop it. More decisively, it creates no crate below
`xi-core`, so the triplicated glyph table stays triplicated. That is the defect
with the most evidence behind it, and a layering that does not fix it is not
worth the churn.

## Rule 2: no presentation byte outside the layers

### The gate class the first three cannot replace

`xtask arch` gains `formatting-outside-layers`, a source scan over every crate
that is not in `design-system/`, failing on:

| shape                                                                                                                              | why it is presentation                                                                                                               |
| ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| a format string containing a bracket, chevron, pipe, bullet or box-drawing character around an interpolation                       | a delimiter is a design decision                                                                                                     |
| a format string containing a glyph that appears in the `primitive` character table                                                 | a glyph is vocabulary                                                                                                                |
| `write!`/`format!` whose result is returned as `String` from a `pub fn` whose name begins `render_`, `show_`, `fmt_` or `display_` | a function named for rendering is rendering                                                                                          |
| a raw SGR escape                                                                                                                   | already banned, never gated; `xi-core/src/style.rs` survived the last demolition because the inventory gate lists it as a blind spot |

The class states its own blind spots, as the other three do. It cannot see a
delimiter assembled from `char` pushes, and it cannot see one that arrives
through a variable. Those are left to Rule 3's types, which is the right
division: the gate catches the careless case, the type catches the determined
one.

### The escape hatch that has to narrow

`xi-ui`'s own documentation records the hole:

> What it cannot stop is a consumer typing the character itself into
> `Pen::plain` ... so the claim is "no path through this crate's API", not "no
> bytes in that shape can ever be emitted".

Under Rule 2 that claim is not good enough, because `Pen::plain` is exactly how
a consumer would write a title. `Pen::plain` takes a `&str` today; it comes to
take `Prose`, a `component`-layer newtype whose only constructor is the wrapper,
so arbitrary text can still be printed (a pen that writes no text is not a pen)
but it arrives as _body prose_ with body prose's ink, and it cannot carry a
delimiter or a glyph past the constructor's refusal.

### The concrete site this is for

`crates/xi-core/src/nix_value.rs::render_entry` is deleted. It builds
`[default]` and `[dirty]` with `write!` and hands back a `String`. Its callers
in `xi flake show` and `xi search` stop composing a string and start filling a
view model, and the label becomes `FlagLabel` in the component layer. Two inks,
one for the delimiter and one for the content, as the operator asked, and
`default` and `dirty` are separate rows because they are separate meanings: one
is informational, one is a warning about the tree.

`render_entry_orders_name_version_default_dirty_tags` exists to pin those exact
bytes across `xi flake show` and `xi search`. It is replaced by a test over the
view model and the rendered output, which pins the same invariant (name,
version, default, dirty, in that order) one layer up.

## Rule 3: the rows that are missing

Each row below resolves exactly one intention, is constructed one way, and
replaces formatting that is a call-site decision today.

### Semantic layer: new atoms and molecules

| row                | example                                                         | intention                                  | replaces                                       |
| ------------------ | --------------------------------------------------------------- | ------------------------------------------ | ---------------------------------------------- |
| `at-kind`          | `nixos-module`, `nix-shell`, `lib`, `module`, `nixpkgs-overlay` | one constant per kind, from a closed table | a bare word, coloured differently in each view |
| `at-flag-default`  | `default`                                                       | `ink-2`, informational                     | `" [default]"` in `nix_value.rs`               |
| `at-flag-dirty`    | `dirty`                                                         | `warning`                                  | `" [dirty]"` in `nix_value.rs`                 |
| `at-transfer-pull` | `369` under a pull glyph                                        | `accent`                                   | `AWAITING_A_ROW`'s `transfer-pull`             |
| `at-transfer-push` | `12` under a push glyph                                         | `accent`                                   | `AWAITING_A_ROW`'s `transfer-push`             |
| `mol-flag-label`   | a flag with its delimiters                                      | delimiter `ink-3`, content from the flag   | the brackets                                   |
| `mol-qualifier`    | `name :: target`                                                | separator `ink-3`                          | the `::` typed at each call site               |
| `mol-tally-cell`   | `✔ 536`                                                         | from the outcome glyph                     | a count beside a glyph                         |

`at-kind` is the row the old inventory refused, on the ground that no pattern
distinguishes a derivation kind from an ordinary word. True, and irrelevant: the
kind is not discovered by scanning output, it is known by the consumer that
computed it, and it arrives in a view model field whose type is the closed kind
enumeration. The pattern argument applies to a checker reading bytes. It does
not apply to a type on the way in.

### Component layer: new shapes

| shape           | example                                       | what it owns                                                                                  |
| --------------- | --------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `Title`         | `Dependency Graph:` at h1, `packages` at h2   | two levels, two inks, the trailing colon convention, and the vertical space before and after  |
| `ProseBlock`    | a help body, a description                    | body ink, wrapping at the measure minus the indent                                            |
| `Separator`     | the rule between tally columns                | the one spelling of a column rule                                                             |
| `FrameRule`     | the bracket drawn down the left of a block    | the box-drawing characters, the corners, and the continuation                                 |
| `TransferPanel` | `↓ 369` beside `↑ 12`                         | the icon-and-count pairing and its alignment                                                  |
| `Diff`          | a code diff, a data diff                      | one family, two modes; the added, removed and changed intentions already exist as glyph roles |
| `EmptyMarker`   | the trailing `-` on a row with no description | the one spelling of "nothing here"                                                            |

`Title` at two levels is what the operator asked for, and the h1/h2 distinction
has to be a property of the row rather than of the caller, because the whole
failure mode is six callers rounding a threshold six ways.

### The composition that proves the set

A dependency-graph view is the test, because it needs eight of these at once and
because xi does not have it. The block the operator pasted is
**nix-output-monitor's**, not xi's: `decision-nom.md` records the cutover, and
there is no `∑`, no `Downloads` header and no graph renderer anywhere in
`crates/`. So this is a new view, assembled only from rows:

```
FrameRule
  + Title(h1)                 "Dependency Graph:"
  + Tree                      the existing primitive
      + at-rev                 (3754687)
      + mol-flag-label         dirty
      + GlyphRole              outcome, per node
      + at-dur / at-dur-pred   elapsed, predicted
  + Separator + mol-tally-cell the Builds / Downloads / Host row
  + TransferPanel              the pull and push counts
  + Summary                    the existing primitive
```

If that view can be built with no new row and no call-site format string, the
inventory is closed. If it cannot, the thing it needed is the next row, and that
is a better sizing argument than counting.

## The hue correction, and its measurement

The operator reads amber as "this is the thing that is working right now", which
is how every build tool they use spends amber. Today amber is `warning` and
in-flight resolves `accent` (cyan). So:

- `in-flight` resolves **amber**.
- `warning` moves to a **fifth hue**, which breaks the spec's fixed count of
  four. The count was never the point; the point was that `help` and `info`
  measured at ΔE 0.4 under deuteranopia simulation, which is not a separation. A
  fifth hue is admissible exactly if it measures as one.

### Which hue, and the constraint that decides it

Deuteranopia and protanopia collapse the red-green axis and preserve
blue-yellow. Under simulation, amber lands at the yellow pole, green near it as
an olive, red below it as a brown, and cyan at the blue pole. Four of the five
regions a hue could occupy are taken, and the unoccupied one is **violet to
magenta**, which simulates as a dark, desaturated blue: separable from cyan by
lightness and saturation, and separable from amber by the preserved axis itself.

So the hypothesis is magenta, and it is a hypothesis and not a decision.
Acceptance:

> A candidate fifth hue is admissible if, in both schemes, under deuteranopia,
> protanopia and tritanopia simulation, its ΔE2000 against each of the other
> four hues is at least 10.

Ten because that is the conventional floor for "a reader does not have to
compare them side by side", and because the pair this project already rejected
measured 0.4, so a threshold anywhere near that proves nothing.

### If the measurement fails

Written down now rather than improvised then. If no candidate clears 10 against
all four in all three simulations, `warning` and `in-flight` share amber, and
are separated on the two channels the design already requires to carry severity
alone at Tier 0: the glyph (`⚠` against `⏵`) and the severity word. That costs
nothing at Tier 0, where there is no hue at all, and costs a glance at higher
tiers. It is the weaker outcome and it is still correct; what would not be
correct is leaving in-flight cyan because the measurement was inconvenient.

## Order of work, and why

1. The three crates, as a move with no behaviour change. Mechanical, wide, and
   it has to land first because every later row needs a crate to live in.
2. The fourth and fifth gate classes, red, with the known violations in the
   ratchet. A gate that lands green finds nothing on the day it matters.
3. The glyph table moves into `primitive` and the two duplicate copies and the
   vendored TSV go. This is task 15.6, unblocked.
4. The hue measurement, because the rows in step 5 name intentions and two of
   those intentions are what the measurement decides.
5. The new rows, semantic first, then component.
6. The dependency-graph view, which is the closure argument for the inventory.
7. `nix_value.rs::render_entry` and the rest of the call sites the fourth gate
   class lists.

Steps 1 and 2 are the whole of the hermeticity the operator asked for.
Everything after is inventory, and inventory is additive and parallelisable once
the crates exist.

## Plan drift noted

`openspec/changes/xi-output-design-system/tasks.md` has sections 4 and 5
entirely unchecked, while the code implements 4.1 through 4.8 and 5.1 through
5.6. That change's task list is stale, not its design. Reconciling it is not in
this change's scope and is filed separately so the staleness does not get
inherited.
