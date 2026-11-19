# Measurement: the fifth hue

Task 4.1. The requirement "Amber means in flight, and warning takes a fifth hue"
makes the fifth hue conditional on a measurement, and this is it.

## What was asked

> A candidate fifth hue is admissible if, in both schemes, under deuteranopia,
> protanopia and tritanopia simulation, its ΔE2000 against each of the other
> four hues is at least 10.

Twenty-four distances: 4 incumbents x 3 simulations x 2 schemes.

## Method

`scripts/measure_hue_separation.py`. It was outside the repository when these
figures were taken, in a personal scratch library, which meant **none of them
could be checked on a clean clone**. Bead **xi-thzx** vendored it; the colour
science is unchanged, and what was added is reading the values straight out of
`design-system/primitive/src/palette.rs`, measuring the `ansi_256` and `ansi_16`
tiers as well as the 24-bit one, and a no-argument report. Every figure below
that is still live has been re-run from the in-tree copy.

One scope limit, stated here because it bounds the whole document: the twenty
four distances were taken at the **24-bit** tier only. That was the only tier
the tool could reach at the time. `measurement-t1kr.md` shows what that scope
misses, both for the pair it fixes and for violet itself, which collides with
`danger` at the `ansi_16` tier.

sRGB is linearised, converted to XYZ under D65, then to CIE L\*a\*b\*, and pairs
are compared with CIEDE2000. Dichromacy is simulated with Viénot, Brettel &
Mollon (1999): linear RGB is taken to LMS, the missing cone's response is
replaced by the combination of the other two that its absence collapses the
gamut to, and the result is taken back to RGB and clamped.

Three caveats, stated because the number is a heuristic and not a clinical
result:

- The simulation models a **complete** dichromat. Anomalous trichromacy, the
  common case, separates better than this reports, so every figure here is a
  lower bound.
- CIEDE2000 was fitted to small differences on surface colours under controlled
  lighting. On simulated colours on an emissive display it ranks pairs usefully,
  but the absolute value carries less weight than the ordering.
- A terminal's own theme sits underneath and is not modelled at all.

## The baseline, which changed how the criterion had to be read

Measured before any candidate was proposed, so the incumbent palette is the
control rather than an assumption.

| scheme | normal | deuteranopia | protanopia | tritanopia |
| ------ | ------ | ------------ | ---------- | ---------- |
| dark   | 34.0   | 10.1         | 11.7       | **0.7**    |
| light  | 26.0   | **6.3**      | 11.9       | **0.3**    |

Those are worst pairs over the whole four-hue palette. Three of the eight cells
are below 10 **before this change touches anything**:

- dark, tritanopia: green vs cyan at 0.7.
- light, deuteranopia: red vs amber at 6.3.
- light, tritanopia: red vs amber at 0.3.

The second of those independently confirms a claim `xi-output-tokens` already
makes about `Scheme::Light`, which is worth noting because it is the only check
available on whether the method is sound:

> red, amber and green are not mutually separable under deuteranopia on a light
> ground at any saturation, "and the mitigation is structural rather than
> chromatic".

Measured at 6.3, so the document was right and the tool agrees with it.

The dark-scheme tritanopia collision at 0.7 appears to be **new information**:
nothing in `xi-output-design-system` records it. Filed separately rather than
fixed here, because repainting green or cyan is not this change's business and
the structural mitigation (glyph plus severity word) covers it the same way it
covers the light scheme.

**The consequence for the criterion.** Read as "every pair in the palette clears
10", it is unsatisfiable: the incumbent four already fail it in three cells, so
no choice of fifth hue could pass. Read as written, "**its** ΔE2000 against each
of the other four", it is a statement about the candidate's own separations and
it is both satisfiable and the question actually being asked: may this hue join
a palette that is not otherwise changing. The second reading is the one applied.
The helper gained a `--candidate` flag so the verdict reports that row rather
than the whole matrix, because conflating the two makes an incumbent collision
read as the candidate's fault.

## Candidates rejected

Hypothesis from the spec: violet to magenta, on the ground that deuteranopia and
protanopia preserve the blue-yellow axis, and amber, green, red and cyan occupy
four of the five regions along it.

Each figure is the candidate's own worst separation from the four incumbents.

### Dark scheme

Re-measured cell by cell when the tool was vendored, because eight of these
twenty four numbers turned out not to be reproducible from the inputs this
document states. Both tables are kept, corrected first and as-published second,
since a measurement document that quietly swaps a number is no better than one
nobody can check.

| candidate | normal | deuteranopia | protanopia | tritanopia | verdict      |
| --------- | ------ | ------------ | ---------- | ---------- | ------------ |
| `#D98CFF` | 31.8   | **6.7**      | 16.5       | **4.1**    | rejected     |
| `#FF8AD8` | 23.8   | **8.7**      | 13.1       | **2.1**    | rejected     |
| `#C792EA` | 30.8   | **7.0**      | 15.0       | **6.5**    | rejected     |
| `#E68AFF` | 31.0   | **5.4**      | 16.3       | **2.1**    | rejected     |
| `#FF79C6` | 21.3   | 12.8         | 16.9       | **0.9**    | rejected     |
| `#B388FF` | 34.0   | 11.8         | 19.3       | 20.4       | **admitted** |

As published, with the eight cells that do not reproduce in bold:

| candidate | normal | deuteranopia | protanopia | tritanopia | verdict      |
| --------- | ------ | ------------ | ---------- | ---------- | ------------ |
| `#D98CFF` | 31.8   | 6.7          | **11.7**   | **20.6**   | rejected     |
| `#FF8AD8` | 23.8   | 8.7          | **16.9**   | **4.6**    | rejected     |
| `#C792EA` | 30.8   | 7.0          | **14.4**   | **19.8**   | rejected     |
| `#E68AFF` | 31.0   | 5.4          | **12.6**   | **21.4**   | rejected     |
| `#FF79C6` | 21.3   | 12.8         | 16.9       | 0.9        | rejected     |
| `#B388FF` | 34.0   | 11.8         | 19.3       | 20.4       | **admitted** |

Every `normal` and `deuteranopia` cell reproduces exactly, as does every cell of
both rows the document actually reasons about and every cell of the light table
below. What does not reproduce is the `protanopia` and `tritanopia` column of
the four rows rejected on deuteranopia, and it fails under either scope: neither
the candidate's own worst separation nor the whole palette's produces the
published value, so this is not a candidate-versus-palette confusion. The
nearest thing to an explanation is `#D98CFF`, whose first three published cells
are exactly the whole-palette worst pairs for that run (31.8, 6.7, 11.7) while
its fourth is neither, which is what a row assembled from two runs looks like.

**No verdict changes, and that is not luck**: all four were rejected on
deuteranopia, the column that reproduces, and the corrected tritanopia figures
are worse than the published ones in every case, so each rejection now rests on
two failing columns instead of one.

The correction is the argument for the bead that produced it. These numbers were
unreproducible for as long as the tool lived outside the repository, so nobody
could have caught this by reading, and nobody did.

`#FF79C6` is the instructive failure. It clears every bar under both red-green
dichromacies and then collapses onto red at 0.9 under tritanopia, which is the
direction a reviewer reasoning only about the common cases would not have
checked. Its row reproduces to the decimal.

All figures in this section were re-measured against the incumbents as they
stood when the search was run, which means the **old** `p-cyan-d`, `#5AD8FF`.
Against the current cyan they would all move; see the superseded section below
for what that does to the admitted row.

### Light scheme

| candidate | normal | deuteranopia | protanopia | tritanopia | verdict      |
| --------- | ------ | ------------ | ---------- | ---------- | ------------ |
| `#8E24AA` | 34.6   | **3.0**      | 14.9       | 16.2       | rejected     |
| `#7B2CBF` | 29.1   | **6.8**      | 15.5       | 21.1       | rejected     |
| `#5E35B1` | 25.1   | **8.9**      | 15.3       | 16.9       | rejected     |
| `#6A1B9A` | 32.3   | 10.1         | 19.2       | 26.4       | marginal     |
| `#6D28D9` | 26.5   | 10.6         | 17.2       | 13.0       | **admitted** |

Every cell of this table reproduces exactly, which is worth stating given the
dark table above: whatever went wrong there was a transcription, not the method
and not the tool.

`#6A1B9A` clears the bar at 10.1 and was passed over for `#6D28D9` at 10.6.
Neither margin is comfortable, and the binding constraint in both schemes is the
same pair: the candidate against **cyan**. That is the finding worth carrying
forward. Violet and cyan are the two occupants of the blue end, so the fifth hue
was always going to be measured against cyan and nothing else.

## Superseded by bead xi-t1kr

Four numbers below are stale and the reproduce line above has been updated. An
earlier version of this note said two; re-running the before and after from the
in-tree tool shows that all four cells of the dark "Admitted" row were measured
against the old cyan, because cyan was violet's binding pair in every
simulation. It stops being the binding pair under `normal` and `tritanopia`
after the repaint, which is why those two cells move even though they are not
the ones the repaint was aiming at.

`p-cyan-d` was repainted `#5AD8FF` -> `#00B0B8` because dark `success` and
`accent` measured 0.7 CIEDE2000 apart under tritanopia - and 0.0 at the tier
`sgr.rs` emits, meaning the same colour to the operator. The binding pair this
document identifies **improves**: deuteranopia 11.8 -> 13.2, protanopia
19.3 -> 20.1. See `measurement-t1kr.md` for the full before/after at all three
tiers.

The dark "Admitted" row, re-run against the current palette, with the binding
pair named because that is what changed:

| simulation   | published | now  | binding pair now |
| ------------ | --------- | ---- | ---------------- |
| normal       | 34.0      | 34.8 | violet vs red    |
| deuteranopia | 11.8      | 13.2 | violet vs cyan   |
| protanopia   | 19.3      | 20.1 | violet vs cyan   |
| tritanopia   | 20.4      | 20.6 | violet vs green  |

Every cell improves, so the admission still holds; the point of the table is
that "the binding constraint is the candidate against cyan" was a fact about one
palette and is now true in two simulations out of four.

An earlier version of this section said "the light row is unchanged, because
`p-cyan-l` did not move". That sentence is withdrawn, and how it failed is worth
more than the number it got wrong. `p-cyan-l` did move, at 23810f7, from
`#0B6EA8` to `#006294`; and while this correction was being written it had moved
back again in an uncommitted working tree. So the claim was not merely stale, it
was **unstable**, and no figure written here can settle it.

What is stable is the dependency, so that is what gets recorded. Violet's
binding pair in the light scheme is cyan in **all four** simulations, so the
light "Admitted" row is a fact about `p-cyan-l` and nothing else. Measured
cell by cell, `p-red-l`'s own repaint at 23810f7 moves none of the four, because
red is never the binding pair.

| `p-cyan-l` | normal | deuteranopia | protanopia | tritanopia |
| ---------- | ------ | ------------ | ---------- | ---------- |
| `#0B6EA8`  | 26.5   | 10.6         | 17.2       | 13.0       |
| `#006294`  | 24.7   | 11.3         | 16.0       | 10.8       |

Violet is admissible at either value, which is why this is a correction and not
a reopening. The direction is worth a reader's attention though: the darker cyan
buys deuteranopia and spends tritanopia, taking that cell to **10.8** against a
bar of 10. The light admission has the thinnest margin in the document and it
gets thinner whenever cyan darkens.

Do not quote either row as current. Derive it:

```
just measure-hues --scheme light --tier rgb --candidate violet
```

## Admitted

| intention | scheme | entry        | value     |
| --------- | ------ | ------------ | --------- |
| warning   | dark   | `p-violet-d` | `#B388FF` |
| warning   | light  | `p-violet-l` | `#6D28D9` |

All twenty-four distances at or above 10. Both rows reproduce exactly from the
in-tree tool when it is given the values of the day, which is not true of the
whole table above.

| scheme | normal | deuteranopia | protanopia | tritanopia |
| ------ | ------ | ------------ | ---------- | ---------- |
| dark   | 34.0   | 11.8         | 19.3       | 20.4       |
| light  | 26.5   | 10.6         | 17.2       | 13.0       |

**Both** rows are the figures at admission, against the cyan of the day, and
neither is a claim about the palette as it stands. For the dark row see
"Superseded by bead xi-t1kr" above, where every cell improves; for the light row
see the same section, where `p-cyan-l` turned out to have moved too and the row
with it. The admission survives both, which is the only thing this table is
still asserting. All twenty-four are at the 24-bit tier; the scope limit the
Method section states applies to this table too.

Reproduce with, which reads the values out of `palette.rs` instead of restating
them, so a repaint cannot leave the command agreeing with a palette that no
longer exists:

```
just measure-hues --scheme dark --tier rgb --candidate violet
just measure-hues --scheme light --tier rgb --candidate violet
```

The rejected candidates are not in the palette, so they are still spelled out,
and they have to name the **old** `p-cyan-d` because that is what they were
measured against:

```
python3 scripts/measure_hue_separation.py --candidate violet \
  red=FF6B6B amber=FFB340 green=3DDC97 cyan=5AD8FF violet=D98CFF
python3 scripts/measure_hue_separation.py --candidate violet \
  red=C62828 amber=B26A00 green=1F8A56 cyan=0B6EA8 violet=6A1B9A
```

Both forms run on a clean clone with a `python3` on `PATH`; `python3` is not a
build or test dependency, and `just check` does not call either. The devShell
does not ship a Python, so one has to be on `PATH` already.

## What this does not settle

The written fallback is not needed, since a candidate was admitted, and it stays
in the spec because a future repaint can reopen the question.

Amber moving to `in-flight` is task 4.3 and is not a measurement question: amber
was already in the palette and its separations are unchanged. What the
measurement decided is only where `warning` goes once amber is taken.

Tier 0 is unaffected either way, because no hue is emitted there at all. Task
4.4 asserts that as bytes rather than leaving it as an argument.
