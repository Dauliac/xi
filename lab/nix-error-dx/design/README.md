# design/

The visual proposal that comes out of the corpus in `../logs`.

Two pages, both standalone and self-contained:

| File                    | What it is                                                                                                                                                                      |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `xi-design-system.html` | The reference. Tokens, the subcomponent/component/view hierarchy, the seventeen views with their feature map and decision tree, the fleet-deploy design argument, architecture. |
| `xi-diagnostics.html`   | The narrower first pass: the failure corpus, before/after mockups, capability ladder. Kept because its evidence sections are the argument the design system rests on.           |

Run the checkers against either.

`xi-diagnostics.html` is a single self-contained page: before/after terminal
mockups for six real failures, the token system, and the crate decomposition.
Every "before" block is verbatim captured output from `../logs`, not a
reconstruction, so the page cannot drift from the evidence without someone
noticing.

## Regenerating the inlined typeface

The page inlines Iosevka as two base64 `@font-face` payloads rather than linking
a CDN, because the Artifact CSP blocks external hosts and a silent fallback
would change every column measurement on the page. `*.b64` are kept so the page
can be rebuilt without re-running the subsetter.

```bash
R=$(fc-match -f '%{file}' 'Iosevka Nerd Font:style=Regular')
B=$(fc-match -f '%{file}' 'Iosevka Nerd Font:style=Bold')
U='U+0020-007E,U+00A0,U+00AB,U+00BB,U+00B7,U+2018-201D,U+2022,U+2026,'\
'U+2190-2193,U+2211,U+2500-257F,U+2580-2593,U+25A0,U+25B2,U+25B6,U+25C0,'\
'U+25CB,U+25CF,U+2713,U+2714,U+2716,U+2717,U+27F3,U+21BB,U+23F1,U+23F5,'\
'U+23F8,U+26A0,U+00D7,U+2212'

for pair in "Regular:$R" "Bold:$B"; do
  n=${pair%%:*}; f=${pair#*:}
  nix shell nixpkgs#python3Packages.fonttools --command \
    pyftsubset "$f" --unicodes="$U" --layout-features='' --no-hinting \
      --desubroutinize --output-file="iosevka-$n.ttf"
  nix shell nixpkgs#woff2 --command woff2_compress "iosevka-$n.ttf"
  base64 -w0 "iosevka-$n.woff2" > "iosevka-$n.b64"
done
```

13 MB of Nerd Font becomes 8 KB per weight. The unicode set is exactly the
glyphs the page uses: ASCII, the box-drawing block the frame vocabulary draws
with, the severity marks, and the guillemets nix wraps flake-input URLs in.

The page is written with `__FONT_REGULAR__` / `__FONT_BOLD__` placeholders and
the payloads are spliced in before publishing. Re-splice after any edit that
reintroduces them.

## Checking it

Fifteen checkers, all exiting non-zero on failure, so they compose into one
sweep:

```bash
P=xi-design-system.html
for s in check_markup check_tiers audit_tiers audit_glyphs audit_advice \
         audit_invocations audit_locations audit_frames audit_measure \
         audit_tokens audit_semantics audit_components audit_width \
         audit_glyph_table audit_taxonomy; do
  printf '%-20s ' "$s"
  python3 "$s.py" "$P" >/dev/null 2>&1 && echo PASS || echo FAIL
done
python3 count_panes.py "$P"      # reports only, never fails
python3 selftest_gates.py "$P"   # each new gate, against its own defect
```

`selftest_gates.py` exists because a checker that has only ever run against a
clean page has been shown not to crash, which is not the same as working. It
injects the exact regression each of the newest gates claims to catch and
asserts a non-zero exit.

| Checker                | The defect it catches                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check_markup.py`      | Unbalanced tags.                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `check_tiers.py`       | A specimen that goes blank, or inert, at Tier 0.                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `audit_tiers.py`       | A `t-only0` alternative added without wrapping the rich version, printing both.                                                                                                                                                                                                                                                                                                                                                                                   |
| `audit_glyphs.py`      | A codepoint outside the inlined subset, which falls back at a different metric.                                                                                                                                                                                                                                                                                                                                                                                   |
| `audit_advice.py`      | Shell advice printed at a debugger prompt, where it cannot be run.                                                                                                                                                                                                                                                                                                                                                                                                |
| `audit_invocations.py` | A specimen with no command showing what produced it.                                                                                                                                                                                                                                                                                                                                                                                                              |
| `audit_locations.py`   | A file location with no store path beneath it. Scoped to files evaluated _through the store_: a span of argv and a file xi read from disk (`.xi.toml`, `nix.conf`, `bootstrap-receipt.json`) have no store identity by construction, so they are exempt and carry their rung instead.                                                                                                                                                                             |
| `audit_frames.py`      | A box edge: any corner or vertical at column 0. Only the top edge of a live region is real. Previously matched the single string `╭─` and carried an exemption list, which is how `BuildBox` drew a three-sided container in the HEAVY forms (`┏━ ┃ ┣━ ┗━`) through two passes. The pattern now covers the light, heavy and rounded sets and there is no exemption list. A tree connector is indented, so it is untouched; chrome starts at column 0.             |
| `audit_measure.py`     | A console line over 100 columns, which wraps and destroys the alignment.                                                                                                                                                                                                                                                                                                                                                                                          |
| `audit_tokens.py`      | A primitive reached past the intention layer (including in SVG attributes), a dead token, an undocumented runtime token, a class with no rule, or a token invented in a wire note.                                                                                                                                                                                                                                                                                |
| `audit_semantics.py`   | A glyph carrying an ink the glyph table does not assign it, such as a warning triangle in ghost ink. Checks ~1 600 glyphs.                                                                                                                                                                                                                                                                                                                                        |
| `audit_components.py`  | A component named and never shown, a specimen showing a part no component owns, or a specimen with no tier floor.                                                                                                                                                                                                                                                                                                                                                 |
| `audit_width.py`       | A Wide or Fullwidth glyph in a console, which is two cells under every configuration and so breaks alignment everywhere.                                                                                                                                                                                                                                                                                                                                          |
| `audit_glyph_table.py` | A glyph printed in a specimen that the page's own Glyph table does not document, **and** a glyph documented that nothing prints. `audit_semantics.py` keeps the _checker's_ glyph table complete; this one keeps the _reader's_. On its first run: 29 glyphs printed with no definition, including `⋮` eleven times, against a table of 13 rows.                                                                                                                  |
| `audit_taxonomy.py`    | A displayable that is not an atom or a molecule. Five directions: a value placed as a field wearing a raw ink (`<span class="i3">18 MiB/s</span>` instead of `.at-rate`), a class resolving zero, two or the wrong number of intentions, or reaching a primitive, a class no table lists, a specimen with no `id`/`data-level`/`data-domain`, and an index entry resolving to nothing. This is the mechanisation of the layering rule, which until now was prose. |

`audit_tokens.py` is the one that found the most. On its first run: 14 literal
hexes inside the intention layer, 33 inside the SVG figures (which also meant
every diagram drew its emphasis in the **light** accent while in dark mode), 7
dead custom properties, 5 runtime tokens the reader could never see a value for,
and one class used 35 times with no rule behind it.

`tokenise_svg.py` and `retire_dot_fill.py` are the one-pass fixes for two of
those: the first routes figure hues through `var(--accent)` and friends, the
second stops `·` doing double duty as both a fact separator and a bar's empty
cell, which no checker could catch precisely because the glyph was overloaded.

Three mutators exist because fixing these by hand is how they got introduced:
`align_views.py` snaps a view's right-aligned fields and rules to one measure,
`renumber.py` renumbers the section badges positionally and rebuilds the nav
from the headings, and `extract_styles.py` moves inline style attributes into
the component token layer. `render_spec.py <page> <name> [tier]` prints one
specimen as the plain text a terminal would show, which is the fastest way to
see an alignment bug.

`check_markup.py` is tag balance only.

### The one defect class the gates do not catch

A column that starts at 28 on nine rows and at 27 on three. It passes every
checker, looks aligned in a diff, and is visibly crooked on screen. Four of
these were introduced while writing the State and Reference sections and found
only by rendering the specimen and reading it:

```bash
python3 render_spec.py xi-design-system.html status.report 3
python3 render_spec.py xi-design-system.html status.report 0
```

An automated version was written and then **removed**, which is worth recording
so it is not written again. Detecting a misaligned column means distinguishing a
table from a tree, and a tree's rows legitimately place fields at adjacent
columns because they are at different depths. Teaching the checker about
right-aligned columns (fields sharing an end, not a start) cut the false
positives from 398 to 58, but of those 58 only about four were real. A gate that
is wrong nine times in ten gets ignored, and then so do the other fourteen.
Render the specimen and look at it instead.

## Six levels, and the three things generated from them

`taxonomy.py` is the single source: eleven atoms, five molecules, each with its
shape, its one intention and the reason for it. Three parts of the page are
generated from it and from the specimens, because all three go stale the first
time anything is added:

| Region          | What it is                                            |
| --------------- | ----------------------------------------------------- |
| `GEN:atoms`     | the atom table                                        |
| `GEN:molecules` | the molecule table, with the **Composes** column      |
| `GEN:index`     | the hamburger index: every part, by level then domain |

```bash
python3 annotate_specs.py xi-design-system.html --apply   # id, level, domain
python3 gen_index.py      xi-design-system.html --apply   # the three regions
python3 show_index.py                                     # read it back
```

The level of a specimen is **derived, not declared**: one line with no column
gap is a molecule, more than one line or an aligned column means it owns layout
and is a component, a lowercase dotted name is a view. That test classified all
eighty. The first draft carried seven hand-written overrides and six of them
were wrong, including one specimen called `Installable` that turned out to be
the diagnostic for an installable which does not resolve (now `NoSuchOutput`).
One override survives, and it says why in the source.

Two findings fell out of doing the identity family properly:

- A store path wore **three** different inks across 28 occurrences, one of them
  brighter than the openable path printed above it, which inverts the whole
  point of printing both.
- `Elision` was counted among the seven components, which is why the reuse
  matrix is 7x5. It owns no alignment, no wrapping and no tier fallback. It is a
  molecule, and the seven are six.

## The layering rule, and why it needed a gate

The page has always said a view names a component, a component names exactly one
intention, and only the intention layer resolves a primitive. Nothing enforced
it, and the page broke its own rule in 166 places by writing the ink straight
into the span. Measured before the subcomponent layer existed:

| atom                 | occurrences | distinct inks                 |
| -------------------- | ----------- | ----------------------------- |
| a measured duration  | 145         | **7**                         |
| an origin            | 52          | 4, of which 2 carried meaning |
| a bar cell           | 38          | 5, of which 3 carried meaning |
| a predicted duration | 16          | **2**                         |
| a git rev            | 10          | **5**                         |

`subcomponents.py` names the ten atoms and binds each to one intention;
`convert_subcomponents.py` was the one-pass rewrite; `audit_subcomponents.py`
keeps it that way. The rewrite is safe to repeat because `text_fingerprint.py`
asserts the thing that must not change:

```bash
python3 text_fingerprint.py "$P" > /tmp/before.txt
python3 convert_subcomponents.py "$P" --apply
python3 text_fingerprint.py "$P" /tmp/before.txt   # 380 renderings, identical
```

Markup may move between layers; not one rendered character may change. All 380
block renderings (95 blocks at four tiers) were byte-identical across the
166-span rewrite.

## The surfaces that do not stream

The first pass specified the streaming views only: build, cache push, deploy,
the failure report and the debug session. That is roughly fifteen of the 131
invocations `xi` exposes. Sections `State` and `Reference` cover the rest,
specified against xi 4.5.0's actual bytes rather than against an idea of them.

Regenerate that evidence from the repo root, which has to be a flake because
several probes default to the current directory:

```bash
XI=target/debug/xi python3 lab/nix-error-dx/harness/cli_harvest.py \
    lab/nix-error-dx/logs/_help-tree.txt          # 131 invocations
XI=target/debug/xi bash lab/nix-error-dx/harness/cli_probe.sh \
    lab/nix-error-dx/logs/_cli                    # 21 read-only invocations
```

Four defects recur across every state surface, and each is a rule in the page
rather than a styling preference:

| defect                                | measured                                                             |
| ------------------------------------- | -------------------------------------------------------------------- |
| a failure prints xi's own source path | 7 of the 20 probes fail; **all 7** print a crate path                |
| absence is reported as failure        | `xi vm list` with no VMs declared exits 1 with a nix attribute error |
| a remedy is repeated once per row     | `xi doctor` prints `xi update` seven times, once per stale input     |
| internal spellings reach the screen   | `xi deploy -n` prints `SystemManager`, a Rust enum variant           |

`cli_probe.sh` counts the first one mechanically, so it is a regression gate and
not a one-off observation.

Every number the State and Reference sections quote is re-derived by
`harness/cli_claims.py`, which exits non-zero when one has drifted:

```bash
cd lab/nix-error-dx && python3 harness/cli_claims.py logs/_cli
```

It earned its place immediately: of the eight claims written from reading the
captures by eye, three were wrong. `xi home status`'s widest line is 138 display
columns and not 151 (the first count included ANSI bytes), `xi develop status`
has six labels and not seven, and `xi deploy --help` is 392 lines carrying 73
flags rather than 118 and 31. A number nobody re-derives is a number that
drifts.

`check_tiers.py` enforces the page's central claim mechanically. Every console
specimen is re-rendered at tiers 0 through 3 by simulating the tier-switching
CSS, and two properties are asserted: no block renders to near-nothing at Tier
0, and no block carrying tier markup renders identically at Tier 0 and Tier 3
(which would mean the variant is inert). The Location component is exempt from
the second check, because its tier difference is the hyperlink rather than the
characters.

`audit_tiers.py` catches the specific defect that bit this page twice: adding a
`t-only0` plain-text alternative without wrapping the rich version in `t-min1`,
so at Tier 0 the terminal prints both spellings of the same line. It flags only
when a `t-only0` span's opening words also appear outside any tier wrapper,
since most blocks legitimately carry shared content with only a glyph or a badge
varying.

Run the whole sweep after editing any specimen.

## The capability tier system

The page's interaction is a tier simulator: one `data-tier` attribute on
`<html>` drives every console through these classes.

| Class                             | Shown when                    |
| --------------------------------- | ----------------------------- |
| `t-min1` / `t-min2` / `t-min3`    | tier is at or above 1 / 2 / 3 |
| `t-only0` / `t-only1` / `t-only2` | tier is exactly 0 / 1 / 2     |

The rule every specimen must satisfy: **Tier 0 carries the complete message.** A
component may get plainer, longer, or slower to scan as the tier drops. It may
not become ambiguous. That is what the two tier checkers verify.

Tiers: 0 bytes, 1 SGR colour and weight, 2 styled underlines plus synchronised
output, 3 OSC 8 hyperlinks, 4 side channels (notification, taskbar progress), 5
pixels (deliberately out of scope).

## The colour decision, in short

Four semantic hues, not six. `help` and `info` were demoted to ink levels after
measuring `help` at ΔE 0.4 from `info` under deuteranopia. Dark mode then passes
every check; light mode cannot, because red, amber and green are not mutually
separable on a light ground for deuteranopes at any saturation. The mitigation
is structural and non-negotiable: severity always carries a distinct glyph _and_
the severity word, so stripping colour loses nothing.

Re-run the check with the `dataviz` skill's validator after any palette edit:

```bash
node scripts/validate_palette.js "#c62828,#b26a00,#1f8a56,#0b6ea8" \
  --mode light --surface "#f4f6f5" --pairs all
node scripts/validate_palette.js "#ff6b6b,#ffb340,#3ddc97,#5ad8ff" \
  --mode dark  --surface "#07100f" --pairs all
```
