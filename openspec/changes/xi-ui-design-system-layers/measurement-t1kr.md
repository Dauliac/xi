# Measurement: bead xi-t1kr, `success` against `accent` under tritanopia

`measurement-fifth-hue.md` found this collision while measuring something else,
filed it rather than fixing it, and recorded the number it had: 0.7. This file
discharges it, and the first thing it has to say is that **0.7 was the best of
three tiers and the tier on the wire was the worst**.

## What the bead said

Dark scheme, tritanopia simulation:

| intention | entry       | value     |
| --------- | ----------- | --------- |
| `success` | `p-green-d` | `#3DDC97` |
| `accent`  | `p-cyan-d`  | `#5AD8FF` |

0.7 ΔE2000 apart. A reader with no S cones saw one colour where the token layer
had decided two meanings, which is the defect the layer exists to prevent,
arriving through the values rather than through a call site.

## The bead understated it, and the correction is the finding

A `Primitive` carries three tiers: a 24-bit triple, an `ansi_256` index and an
`ansi_16` index. 0.7 is the 24-bit figure. It is not the figure an operator
receives.

`design-system/component/src/sgr.rs:58` is the only site that writes a
**`design-system` `Ink`** to a stream, and it writes one form:

```rust
write!(out, "\u{1b}[38;5;{}m", ink.ansi_256())?;
```

`Ink::rgb` and `Ink::ansi_16` are never selected, and the comment above that
line says why: no capability axis distinguishes a 16-colour terminal from a
24-bit one, so a renderer choosing between them would be inventing an axis.
Verified by reading the file, and by confirming `sgr.rs:58` is the only
non-test caller of `Ink::rgb`, `Ink::ansi_256` or `Ink::ansi_16` across
`design-system/` and `crates/`.

### The stronger claim, and why it was wrong

A draft of this document said `sgr.rs:58` was the only site in the workspace
that emits a colour at all, and offered a search for `38;5;` and `38;2;` as the
evidence. Both the claim and the method were wrong, and the method is the
instructive half: it **structurally cannot** find a site that emits through
`nu-ansi-term`, because that crate assembles the escape itself and no `38;5;`
appears in xi's source. A search that cannot reach the counterexample is not
evidence of its absence.

The counterexample is real and it meant the bug went on shipping.
`crates/xi-repl/src/theme.rs` keeps a **second copy of the palette**, because
reedline's `Highlighter` trait requires `nu_ansi_term::Style` for its
`StyledText` buffer, and `Ink::style` there emits
`nu_ansi_term::Color::Rgb(r, g, b)` at a live terminal. That copy kept
`#5AD8FF` through the repaint, so the collision survived in `xi repl`'s input
line, on the **24-bit** tier.

Nothing caught it. The vendored snapshot the join test compares against,
`crates/xi-repl/tests/corpus/xi-design-semantic-palette.tsv`, held the old
value too, so the two stale copies agreed with each other and the test stayed
green - which that test predicted, in its own words: "a snapshot cannot notice
the day `xi-design-semantic` changes."

Both copies are repainted now. Bead xi-1jrz is the drift detection, because a
second copy with no comparison is the defect; the stale value was only its
symptom.

So what shipped was xterm **81** against xterm **79**, and those measure
**0.0** apart. The same colour. Measuring only the 24-bit tier is how a
collision that was total on the wire read as 0.7 in the bead.

## The premise, checked before it was accepted

The spec sentence `measurement-fifth-hue.md` was written against reads "its
ΔE2000 against each of the other four hues is at least 10". Read as a property
of the whole palette, **it is unsatisfiable, and that was confirmed rather than
assumed.** Three of the eight scheme-by-simulation cells already failed before
this change touched anything:

| scheme | simulation   | pair                     | ΔE2000 |
| ------ | ------------ | ------------------------ | ------ |
| dark   | tritanopia   | `success` vs `accent`    | 0.7    |
| light  | deuteranopia | `danger` vs `in-flight`  | 6.3    |
| light  | tritanopia   | `danger` vs `in-flight`  | 0.3    |

The criterion applied here is therefore **floor-preserving** rather than
absolute: a pair that cleared 10 before must still clear 10 after, and a pair
already below it must not get worse. That is weaker than the spec sentence and
it is the strongest criterion the incumbent palette admits. Stating it is the
point: a fix measured against an unsatisfiable bar either fails for the wrong
reason or quietly redefines the bar.

## Method

`~/.cache/claude/scratch/measure_hue_separation.py`, the same tool
`measurement-fifth-hue.md` used, so the figures are comparable with that file's.

sRGB is linearised, converted to XYZ under D65, then to CIE L\*a\*b\*, and pairs
are compared with CIEDE2000. Dichromacy is simulated with Viénot, Brettel &
Mollon (1999): linear RGB is taken to LMS, the missing cone's response is
replaced by the combination of the other two that its absence collapses the
gamut to, and the result is taken back to RGB and clamped.

The three caveats are carried from `measurement-fifth-hue.md:28-34` unchanged,
because nothing here improves on them:

- The simulation models a **complete** dichromat. Anomalous trichromacy, the
  common case, separates better than this reports, so every figure here is a
  lower bound.
- CIEDE2000 was fitted to small differences on surface colours under controlled
  lighting. On simulated colours on an emissive display it ranks pairs usefully,
  but the absolute value carries less weight than the ordering.
- A terminal's own theme sits underneath and is not modelled at all.

One consequence worth spelling out: a **0.0** above and below means
"indistinguishable under this model", not "bit-identical on a display".

## Reproducibility, which undermines every number in this file

The tool is outside the repository. **Nobody with a clean clone can check any
figure here, or any figure in `measurement-fifth-hue.md`.** That is the most
serious thing this measurement found, and it is filed as bead **xi-thzx** with
the two options it leaves open: vendor the script and shell out to it, or
implement the measurement in Rust, which needs a ruling first because the only
crates that could hold it are `xi-design-primitive`, whose whole argument is raw
values and zero dependencies, and a dev-dependency that
`design-system/semantic/tests/bdd_manifest_discipline.rs` fails the build on.

The regression test `design-system/semantic/tests/bdd_hue_separation.rs` works
around this instead of solving it, and the shape of the workaround matters.
Confirmed by reading it: it pins the measurement's **inputs**, every channel at
every tier for both entries, reached through `Intention::inventory` and then
through `ComponentToken`/`GlyphRole` so that a *remapping* fails it as well as a
repaint. It does not recompute a distance. The ΔE figures live in its doc
comments as prose.

Two limits follow directly. It cannot catch a **third** colour moving into the
gap, because it only knows about the pair. And its 11.2 bar is a number copied
from a run of the tool, so it fails on movement rather than on measurement.
What it buys is that no future move of either entry can land without a
re-measurement, which is the regression the bead needs and the most a crate with
this dependency closure can assert.

## The fix: one value, one line

`design-system/primitive/src/palette.rs`:

| entry      | before                 | after                  |
| ---------- | ---------------------- | ---------------------- |
| `p-cyan-d` | `#5AD8FF` / 81 / 14    | `#00B0B8` / 37 / 6     |

No intention was remapped. `accent` means "which thing" and `success` means "it
went well"; an operator needs both in one frame, so the meanings were never the
thing that was wrong. The value was.

`success` against `accent`, dark scheme, tritanopia:

| tier                            | before | after |
| ------------------------------- | ------ | ----- |
| 24-bit                          | 0.7    | 11.2  |
| `ansi_256`, what `sgr.rs` emits | 0.0    | 12.3  |
| `ansi_16`                       | 0.0    | 28.8  |

The weakest tier after the fix is the 24-bit one, at 11.2. An earlier draft
added "which is the tier nothing receives"; that is false. `xi repl`'s input
line receives exactly the 24-bit tier, through `theme.rs`'s second copy of the
palette and `nu-ansi-term`. So the number that matters least for `sgr.rs` is
the number that matters most for the repl, and 11.2 is the one to hold.

Dark-scheme 24-bit cells below 10 go from
`{green/cyan 0.7, danger/in-flight 5.5}` to `{danger/in-flight 5.5}`.

The floor-preserving criterion holds, and the pair that `measurement-fifth-hue`
calls the binding constraint on the whole palette, the fifth hue against cyan,
**improves**:

| simulation   | violet vs cyan, before | after |
| ------------ | ---------------------- | ----- |
| deuteranopia | 11.8                   | 13.2  |
| protanopia   | 19.3                   | 20.1  |

Both were constraints on the choice rather than happy results. Of **every**
candidate that clears 10 at both the 24-bit and the `ansi_256` tier - and three
brighter teals clear the first while failing the second, which is why the search
had to be tier-aware - `#00B0B8` is the one with the largest minimum separation
against every other entry in the scheme. That minimum is 11.2, and it is the
fixed pair itself.

That is a statement about **this candidate's own pairs**, not about the
palette. An earlier draft widened it to "nothing in the dark palette is tighter
than the thing being fixed", which contradicts the table fifteen lines above:
`danger`/`in-flight` sits at 5.5 and is untouched by moving cyan.
`design-system/primitive/src/palette.rs` carries the same parenthetical and
scopes it correctly; this document had widened it and is corrected here. The
whole point of the section below is that the fix must not be read as "the dark
palette clears 10".

## Why it works

Tritanopia discards the blue-yellow axis, which is the only axis a green and a
cyan differ on. Hue cannot buy the separation, so it has to be bought in L\*.

The tritanopia-projected L\* axis is crowded, which is what makes this a
measurement rather than a choice:

| intention   | projected L\* |
| ----------- | ------------- |
| `ink-1`     | 95.5          |
| `in-flight` | 85.5          |
| `ink-2`     | 78.7          |
| `danger`    | 77.7          |
| `success`   | 71.6          |
| `warning`   | 65.7          |
| `ink-3`     | 57.2          |
| `ink-4`     | 40.6          |

`#00B0B8` lands near 58, which is where `ink-3` already sits. It survives
there because chroma separates a teal from a grey: the four recession levels
resolve the `p-ash-*` near-greys, so a hue sharing a lightness with one of them
is still distinguishable, while a hue sharing a lightness with another **hue**
is not. That argument has a visible limit: `danger` at 77.7 sits 1.0 from
`ink-2` at 78.7, which bead xi-8k6m records as nearly colliding, so a hue
leaning on chroma alone is thinner reassurance than one separated in both.

## The price, stated rather than hidden

Luminance contrast on black falls from **12.70:1** to **7.90:1**. That clears
WCAG AA for body text on every dark ground this palette is used against, and it
stays above `p-red-d`'s **7.57:1**, so `accent` becomes quieter without becoming
the quietest hue in the scheme.

Buying chromatic discriminability with contrast is a real trade and no candidate
in the cyan family holds both: every entry above 8.1:1 that separates from the
green is a lavender, which collides with `p-violet-d`.

## Options rejected, with the cost of each

- **Move `success` instead.** The survivors are creams, which collide with
  amber, or teals, and a teal `success` is a cyan. The collision would move
  rather than close.
- **Swap `accent` and `warning`.** The collision becomes `warning` against
  `success` at 0.7, which is a **severity** pair. Strictly worse than the one
  being fixed: "it went well" against "look at this" is a distinction an
  operator acts on.
- **Demote `accent` to a recession level.** Separates it by construction and
  breaks `there_are_exactly_five_hues` in
  `design-system/semantic/src/intention.rs`, which is the assertion that the
  palette has a fixed hue budget.
- **A lavender.** Makes `accent` a purple beside the violet `warning`, undoing
  the measurement `measurement-fifth-hue.md` took to admit violet at all.

## What this does not fix

Stated at length so that the fix cannot be read as "the dark palette clears 10",
because it does not.

- **Dark, tritanopia, `danger` against `in-flight`: 5.5 at 24-bit, 5.8 at
  `ansi_256`.** A severity pair, arguably worse than the pair the bead names,
  and untouchable by moving the cyan: red and amber are already at opposite ends
  of every axis tritanopia keeps, so the separation would have to come from L\*
  on the crowded axis above, where `danger` at 77.7 is already within 1.0 of
  `ink-2`. Bead **xi-8k6m**.
- **The light scheme, which is worse.** `danger` against `in-flight` 0.3 under
  tritanopia and 6.3 under deuteranopia, and `success` against `accent` 7.1
  under tritanopia, the same pair this change just fixed in the dark
  scheme. Bead **xi-4xit**. The light `success`/`accent` pair is fixable the
  same way, and a value was deliberately not copied across from the dark fix:
  it wants its own measurement. `design-system/semantic/src/intention.rs`
  carries a comment saying so rather than a guess.

Both are named as a scenario in `bdd_hue_separation.rs`, pinned through the
inventory, so remapping `danger` or `in-flight` fails the test and forces the
measurement to be retaken against whatever pair replaced them.

What makes them survivable is the rule the layer was built on: severity never
rides on hue alone. The glyph and the severity word carry it, and Tier 0 carries
the whole message with no colour at all. That is a mitigation and not a fix,
which is why both are filed.

## Reproduce

```
python3 ~/.cache/claude/scratch/measure_hue_separation.py \
  red=FF6B6B amber=FFB340 green=3DDC97 cyan=00B0B8 violet=B388FF
```

Before, for the 0.7 and the two 0.0s:

```
python3 ~/.cache/claude/scratch/measure_hue_separation.py \
  red=FF6B6B amber=FFB340 green=3DDC97 cyan=5AD8FF violet=B388FF
```

Neither command runs on a clean clone. See bead xi-thzx above.
