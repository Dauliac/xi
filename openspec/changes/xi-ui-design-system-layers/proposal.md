# Proposal: xi-ui-design-system-layers

## Why

`xi-output-design-system` built the ladder: six levels, primitive to view, with
the adjacency rule stated as "a value names the level directly below it, and
never further down". It made that rule unrepresentable at two of the five
joints. `Intention` has no public variant, the palette module is crate-private,
every atom has one field and no ink slot, every molecule owns its parts as a
constant.

It did not finish the job, and the three places it stopped are the three this
change is for.

### 1. The ladder has six levels and two crates, so three joints are prose

`xi-tokens` holds four levels at once: primitive, intention, atom and molecule.
Inside one crate, "primitive may not be named from the atom layer" is enforced
by `mod palette` being private, which works, and "intention may not be named
from the molecule layer" is enforced by nothing at all, because both are in
scope in the same crate. The joints that are structural are structural by
coincidence of what happened to need privacy, not by a rule a compiler holds.

The cost is already visible and already written down. `xi-ui/src/glyphs.rs`
opens with a table admitting that the glyph vocabulary is split across three
crates, that `xi-core` and `xi-ui` own the same column, and that the duplication
is "not reconcilable today":

> `xi-core` is a **consumer**, and the architecture gate's
> `renderer-names-consumer` class fails the build on an edge from here to there.
> `xi-tokens` carries no glyph character at all, on purpose, so there is nothing
> to import.

There is no crate low enough to hold a character. The drift is held by a
vendored TSV snapshot and a test instead of by structure. Task 15.6 records the
fix as "move the table down into `xi-tokens`", which cannot happen while
`xi-tokens` is also the crate the atoms live in, because then a consumer that
wants a character has to name the atom layer to get one.

### 2. The gate cannot see a string

`xtask arch` has three classes: manifest edges, presentation above the facade,
and stream writes outside the composition root. All three are green over
`crates/xi-core/src/nix_value.rs:107`:

```rust
if is_default {
  let _ = write!(rendered, " [default]");
}
```

That is a delimiter, a word and a position, chosen in a domain crate, and
returned as a `String` for a caller to place. It is the `xi show` output an
operator reads. It is not a manifest edge, not a presentation dependency, and
not a stream write, so no class fires. Demolition measured by those three
counters reports done while the formatting is still there.

### 3. The inventory was sized by what a regex can find, not by what a type can own

`xi-tokens/src/component.rs:22` states the rule that kept the inventory at
eleven atoms and five molecules:

> the things that are deliberately _not_ rows, a derivation name, a unit, a
> label, are owned by whatever places them, because no pattern distinguishes
> `openssl-3.4.1` from any other word and a checker that pretended otherwise
> would recolour prose.

Every word of that is true about a **checker**. None of it is true about a
**type**. `Fitted` and `Drawn` in `xi-ui` are the proof: neither is found by a
pattern, both have private fields and one constructor, and a silent cap is
unrepresentable rather than merely unlikely. The same technique applied to a
label, a heading or a badge costs nothing and gives the same guarantee, and the
objection the spec recorded does not reach it.

So a title is formatted at its call site. A derivation kind (`nixos-module`,
`nix-shell`, `lib`, `nixpkgs-overlay`) is formatted at its call site,
differently in each one. The `::` that separates a name from its target, the `|`
that separates tally columns, the `+- ...` frame around a block: all call-site
decisions, all invisible to every gate, all free to drift exactly the way the
166 ink sites drifted.

## What changes

Three hard rules, each made structural rather than checked.

**Rule 1: three hermetic layers, one crate each.** The six levels collapse onto
the three tiers of the standard token pyramid: primitive values, semantic roles,
component shapes. Each tier is a crate under `design-system/`. A crate names the
crate directly below it and nothing further. Naming a skipped layer is `E0433`,
an unresolved-crate error, not a lint and not a review comment.

**Rule 2: no presentation byte originates outside the layers.** A colour, a
glyph, a delimiter, a heading, a badge, an alignment or a frame MUST be produced
by `design-system/component` or below. A domain crate MUST NOT build a
presentational string, and a fourth gate class finds the ones that do by the
shape the first three cannot see.

**Rule 3: every graphical thing is a named row.** Titles at two levels, prose
blocks, kind badges, flag labels, qualifier and column separators, frame rules,
transfer counts, diffs: each becomes a typed row resolving exactly one
intention, constructed one way, reused everywhere. The inventory stops being
sized by what a regex can find.

And one semantic correction that falls out of actually looking at the output:
amber means _in flight_, because the operator reading a build reads amber as
"this is the thing that is working right now". Warning moves to a fifth hue,
subject to measurement.

## What this does not change

`xi-view` stays the facade with zero dependencies, and stays the only crate a
consumer names. The `Renderer` trait, the view models, and the inverted
dependency of section 15 are untouched. Every consumer crate's manifest is
unchanged. The six primitives and eight components keep their names and their
behaviour; they gain rows beneath them and a crate boundary above them.

This change does not finish the demolition that `xi-output-design-system`
sections 14 and 15 own. It makes two of those beads cheaper (`xi-8zsl`,
wrapping, lands beside width in the semantic layer; task 15.6, the glyph table,
becomes a move rather than an open question) and it leaves the rest where they
are.

## Cost, honestly

Two crates are retired into three, which is a mechanical but wide rename across
`crates/xi/`, `crates/xi-live/` and the two crates themselves. `xi show`'s bytes
change, from `[default]` to a delimited label, which breaks a test that exists
precisely to pin those bytes. A fifth hue needs a colour-vision measurement that
may come back negative, and the fallback is written into the spec rather than
discovered later.
