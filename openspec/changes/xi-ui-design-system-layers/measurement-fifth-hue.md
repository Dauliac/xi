# Measurement: the fifth hue

Task 4.1. The requirement "Amber means in flight, and warning takes a fifth hue"
makes the fifth hue conditional on a measurement, and this is it.

## What was asked

> A candidate fifth hue is admissible if, in both schemes, under deuteranopia,
> protanopia and tritanopia simulation, its ΔE2000 against each of the other
> four hues is at least 10.

Twenty-four distances: 4 incumbents x 3 simulations x 2 schemes.

## Method

`~/.cache/claude/scratch/measure_hue_separation.py`, promoted to the scratch
library because this question recurs every time a hue is proposed.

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

| candidate | normal | deuteranopia | protanopia | tritanopia | verdict      |
| --------- | ------ | ------------ | ---------- | ---------- | ------------ |
| `#D98CFF` | 31.8   | **6.7**      | 11.7       | 20.6       | rejected     |
| `#FF8AD8` | 23.8   | **8.7**      | 16.9       | 4.6        | rejected     |
| `#C792EA` | 30.8   | **7.0**      | 14.4       | 19.8       | rejected     |
| `#E68AFF` | 31.0   | **5.4**      | 12.6       | 21.4       | rejected     |
| `#FF79C6` | 21.3   | 12.8         | 16.9       | **0.9**    | rejected     |
| `#B388FF` | 34.0   | 11.8         | 19.3       | 20.4       | **admitted** |

`#FF79C6` is the instructive failure. It clears every bar under both red-green
dichromacies and then collapses onto red at 0.9 under tritanopia, which is the
direction a reviewer reasoning only about the common cases would not have
checked.

### Light scheme

| candidate | normal | deuteranopia | protanopia | tritanopia | verdict      |
| --------- | ------ | ------------ | ---------- | ---------- | ------------ |
| `#8E24AA` | 34.6   | **3.0**      | 14.9       | 16.2       | rejected     |
| `#7B2CBF` | 29.1   | **6.8**      | 15.5       | 21.1       | rejected     |
| `#5E35B1` | 25.1   | **8.9**      | 15.3       | 16.9       | rejected     |
| `#6A1B9A` | 32.3   | 10.1         | 19.2       | 26.4       | marginal     |
| `#6D28D9` | 26.5   | 10.6         | 17.2       | 13.0       | **admitted** |

`#6A1B9A` clears the bar at 10.1 and was passed over for `#6D28D9` at 10.6.
Neither margin is comfortable, and the binding constraint in both schemes is the
same pair: the candidate against **cyan**. That is the finding worth carrying
forward. Violet and cyan are the two occupants of the blue end, so the fifth hue
was always going to be measured against cyan and nothing else.

## Superseded by bead xi-t1kr

Two numbers below are stale and the reproduce line above has been updated.
`p-cyan-d` was repainted `#5AD8FF` -> `#00B0B8` because dark `success` and
`accent` measured 0.7 CIEDE2000 apart under tritanopia - and 0.0 at the tier
`sgr.rs` emits, meaning the same colour to the operator. The binding pair this
document identifies **improves**: deuteranopia 11.8 -> 13.2, protanopia
19.3 -> 20.1. See `measurement-t1kr.md` for the full before/after at all three
tiers.

## Admitted

| intention | scheme | entry        | value     |
| --------- | ------ | ------------ | --------- |
| warning   | dark   | `p-violet-d` | `#B388FF` |
| warning   | light  | `p-violet-l` | `#6D28D9` |

All twenty-four distances at or above 10.

| scheme | normal | deuteranopia | protanopia | tritanopia |
| ------ | ------ | ------------ | ---------- | ---------- |
| dark   | 34.0   | 11.8         | 19.3       | 20.4       |
| light  | 26.5   | 10.6         | 17.2       | 13.0       |

Reproduce with:

```
python3 ~/.cache/claude/scratch/measure_hue_separation.py --candidate violet \
  red=FF6B6B amber=FFB340 green=3DDC97 cyan=00B0B8 violet=B388FF
python3 ~/.cache/claude/scratch/measure_hue_separation.py --candidate violet \
  red=C62828 amber=B26A00 green=1F8A56 cyan=0B6EA8 violet=6D28D9
```

## What this does not settle

The written fallback is not needed, since a candidate was admitted, and it stays
in the spec because a future repaint can reopen the question.

Amber moving to `in-flight` is task 4.3 and is not a measurement question: amber
was already in the palette and its separations are unchanged. What the
measurement decided is only where `warning` goes once amber is taken.

Tier 0 is unaffected either way, because no hue is emitted there at all. Task
4.4 asserts that as bytes rather than leaving it as an argument.
