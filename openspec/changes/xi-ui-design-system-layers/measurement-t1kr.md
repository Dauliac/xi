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

That count is **historical**, and a reader who runs the tool today will get a
different one: `just measure-hues` now tallies the cells it measured, per tier
and overall, instead of anybody copying a figure into prose. Three of eight was
exact against the palette at b2d58e2 and was stale one commit later at 23810f7,
where repainting `p-red-l` took the 24-bit count to one of eight. The count
moves whenever the palette does, which is the whole reason it is printed rather
than written down. What does not move is the conclusion it supports: a palette
with any failing cell cannot satisfy a universal bar, and it has had one
throughout.

The criterion applied here is therefore **floor-preserving** rather than
absolute: a pair that cleared 10 before must still clear 10 after, and a pair
already below it must not get worse. That is weaker than the spec sentence and
it is the strongest criterion the incumbent palette admits. Stating it is the
point: a fix measured against an unsatisfiable bar either fails for the wrong
reason or quietly redefines the bar.

## Method

`scripts/measure_hue_separation.py`, the same tool `measurement-fifth-hue.md`
used, so the figures are comparable with that file's. It lived outside the
repository when this document was first written, which is the defect the
"Reproducibility" section below records; bead **xi-thzx** vendored it, and every
figure in this file has been re-run from the in-tree copy against the in-tree
palette.

sRGB is linearised, converted to XYZ under D65, then to CIE L\*a\*b\*, and pairs
are compared with CIEDE2000. Dichromacy is simulated with Viénot, Brettel &
Mollon (1999): linear RGB is taken to LMS, the missing cone's response is
replaced by the combination of the other two that its absence collapses the
gamut to, and the result is taken back to RGB and clamped.

The three caveats are carried unchanged from the Method section of
`measurement-fifth-hue.md`, because nothing here improves on them. Cited by
section rather than by line, because the line numbers moved when that file was
re-measured:

- The simulation models a **complete** dichromat. Anomalous trichromacy, the
  common case, separates better than this reports, so every figure here is a
  lower bound.
- CIEDE2000 was fitted to small differences on surface colours under controlled
  lighting. On simulated colours on an emissive display it ranks pairs usefully,
  but the absolute value carries less weight than the ordering.
- A terminal's own theme sits underneath and is not modelled at all.

A fourth caveat is **added** by vendoring rather than carried, because the
in-tree tool can now measure the two index tiers and the first sixteen entries
are not the tool's to know: `ansi_16` colours 0 to 15 are whatever the
operator's terminal theme defines them as, and the tool uses the xterm default.
So an `ansi_16` figure here is a measurement of a default, which is a weaker
claim than the other two tiers make. The `ansi_256` cube, 16 to 255, is fixed by
the specification and carries no such hedge.

One consequence worth spelling out: a **0.0** above and below means
"indistinguishable under this model", not "bit-identical on a display".

## Reproducibility, which used to undermine every number in this file

This section recorded the most serious thing the measurement found: the tool was
outside the repository, so **nobody with a clean clone could check any figure
here, or any figure in `measurement-fifth-hue.md`.** Bead **xi-thzx** discharged
it by vendoring, and the history is kept because the alternative it rejected is
still the better answer if the ruling below ever changes.

The two options the bead left open were to vendor the script, or to implement
the measurement in Rust. The second was not taken and the reason is a cost, not
a preference. A CIEDE2000 implementation plus the Viénot projection would have
to land in `xi-design-primitive`, whose whole argument is raw values and zero
dependencies, or behind a dev-dependency that
`design-system/semantic/tests/bdd_manifest_discipline.rs` fails the build on.
Vendoring buys reproducibility without asking that question; it does not answer
it, and it does not make the answer less interesting.

What vendoring costs: `python3`, for anybody reproducing a figure. Not for the
build, not for the test suite, not for `just check`. The devShell does not ship
a Python, so `just measure-hues` needs one on `PATH`.

### What it does and does not change about the regression test

The regression test `design-system/semantic/tests/bdd_hue_separation.rs` worked
around the missing tool, and **vendoring changes nothing about it**, which is
worth saying plainly because the opposite is the natural assumption.

Confirmed by reading it: it pins the measurement's **inputs**, every channel at
every tier for both entries, reached through `Intention::inventory` and then
through `ComponentToken`/`GlyphRole` so that a *remapping* fails it as well as a
repaint. It does not recompute a distance. The ΔE figures live in its doc
comments as prose. That is still true, because the test's dependency closure did
not change: a Rust test still cannot shell out to a Python script without a
dependency the manifest discipline forbids, and nothing about having the script
nearby alters what `xi-design-semantic` may link.

Two limits therefore still follow. It cannot catch a **third** colour moving
into the gap, because it only knows about the pair. And its 11.2 bar is a number
copied from a run of the tool, so it fails on movement rather than on
measurement. What it buys is that no future move of either entry can land
without a re-measurement.

What vendoring changes is the other half of that sentence: the re-measurement it
forces is now a command anybody can run, against the palette as it stands,
rather than an instruction to find a file that was never shipped. The test says
"re-measure before changing this"; before xi-thzx, that was not an action a
reader could take.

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

## What vendoring found, which is this document's own argument turned on it

Vendoring was meant to be a reproducibility chore. Running the whole palette
through all three tiers, which is what the no-argument report does and what
nobody had done before, produced a finding, and it is the same mistake this
document opens by diagnosing: **a tier measured for one pair and assumed for the
rest.**

`ansi_16` appears in this file exactly once, as the 28.8 in the fix table, where
it reads as the reassuring tier. Across the palette it is the **worst** of the
three, in both schemes:

| scheme | simulation | worst pair at `ansi_16`  | ΔE2000 |
| ------ | ---------- | ------------------------ | ------ |
| dark   | protanopia | `in-flight` vs `success` | 2.7    |
| dark   | tritanopia | `danger` vs `warning`    | 0.0    |
| light  | protanopia | `in-flight` vs `success` | 2.7    |
| light  | tritanopia | `danger` vs `warning`    | 0.0    |

`danger` against `warning` is a severity pair, and 0.0 is the same verdict the
bead's own collision got: one colour where the layer decided two meanings.
`p-red-d` and `p-violet-d` carry `ansi_16` 9 and 13, bright red against bright
magenta, which differ only on the axis tritanopia discards.

Three things keep this from being an emergency, and all three are reasons to
file it rather than reasons to dismiss it:

- Nothing emits that tier. `sgr.rs:58` writes `38;5;{ansi_256}` and `Ink::style`
  in `crates/xi-repl/src/theme.rs` writes the 24-bit triple, so `Ink::ansi_16`
  is carried and never selected. This is latent, not shipping.
- The first sixteen entries are the operator's theme to define. The figure above
  is the xterm default and not necessarily what anybody sees - which cuts both
  ways, since a theme can make it worse as easily as better.
- The structural mitigation applies here exactly as it does to the other two:
  the glyph and the severity word carry severity, and Tier 0 carries the whole
  message with no colour at all.

What it does change is the argument for the fifth hue.
`measurement-fifth-hue.md` admitted violet on 24 distances, all taken at the
24-bit tier, which is the same scope error that let the bead's collision read
as 0.7. Violet clears every bar at 24-bit and at `ansi_256`, and collides
totally with `danger` at `ansi_16`.
The candidate search was never tier-aware; this document's own fix was, and said
so ("three brighter teals clear the first while failing the second"). The tool
can now answer the question for any candidate, which it could not when violet
was chosen.

Reproduce:

```
just measure-hues --tier ansi_16
```

## Reproduce

The three tiers after the fix, read out of `palette.rs` rather than retyped, so
the command measures whatever the palette currently says and cannot drift from
it:

```
just measure-hues --scheme dark
```

One tier at a time, which is how the table above was built:

```
just measure-hues --scheme dark --tier rgb        # green vs cyan 11.2
just measure-hues --scheme dark --tier ansi_256   # green vs cyan 12.3
just measure-hues --scheme dark --tier ansi_16    # green vs cyan 28.8
```

Before, for the 0.7 and the two 0.0s. These have to name the old values
explicitly, because the old values are gone from the palette; `@81`, `@79`,
`@14` and `@10` are xterm indices, which is how the index tiers are spelled.
One command per row of the table above, in the same order:

```
python3 scripts/measure_hue_separation.py \
  red=FF6B6B amber=FFB340 green=3DDC97 cyan=5AD8FF violet=B388FF
python3 scripts/measure_hue_separation.py green=@79 cyan=@81
python3 scripts/measure_hue_separation.py green=@10 cyan=@14
```

Every command here runs on a clean clone with a `python3` on `PATH`.
