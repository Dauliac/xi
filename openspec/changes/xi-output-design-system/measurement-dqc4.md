# Measurement: bead xi-dqc4, the live region drawing through `Line`

Re-measured after the composition root stopped selecting `Plain::bare()` for the
pinned block and started selecting `Line` from `xi-ui`.

This file exists because `measurement-10-2.md` made a prediction about this bead
and the prediction was wrong. It said:

> **The measurement is of a monochrome xi.** The live region renders through
> `Plain::bare()`, the conformance renderer, on every tier (bead xi-dqc4). A
> later re-measurement with `Line` will produce different figures for that
> reason and not because anything regressed.

The figures are **identical**, to the line. The reason is given under "Why the
corpus cannot see this change", and it is not that the change did nothing.

## The headline figures, unchanged

Same 39 failing cases, same method, same binary discipline:

| rendering               | lines | ratio to stock |
| ----------------------- | ----- | -------------- |
| stock nix (`human.txt`) | 597   | 1.00x          |
| xi before this bead     | 777   | 1.30x          |
| xi after this bead      | 777   | 1.30x          |

| criterion  | states                                   | met     | figure   |
| ---------- | ---------------------------------------- | ------- | -------- |
| SC-ODS-001 | not more total lines than stock nix      | **no**  | 1.30x    |
| SC-ODS-002 | no failure prints its error text twice   | **yes** | 0/39     |
| SC-ODS-003 | openable location, store path beneath it | **no**  | 0 paired |
| SC-ODS-004 | the cause is the first thing printed     | **no**  | 19/39    |

Still one of four, and the 597 reproduces exactly, so this is the same baseline
`decision-nom.md` and `measurement-10-2.md` measured. Two figures from the
previous bead also hold: `ExitStatus` appears 0 times, and nom residue is 0 on
every marker.

## Why the corpus cannot see this change

The corpus harness pins `TERM=xterm-256color`, which `run.sh` fixes so that
counts stay comparable between captures, and which the capture recipe
reproduces.

`xterm-256color` is not in `xi-tokens`' `SYNCHRONISED` list
(`crates/xi-tokens/src/capability.rs:196`), which holds kitty, wezterm, ghostty,
alacritty, foot, contour and rio. So `tier_of` returns `Tier::Sgr`, `redraw_of`
returns `AppendOnly(TerminalCannotSynchronise)`, and `Unopened::new` declines to
open a region at all.

**No region opens in any of the 39 captures, and none opened before this bead
either.** The block is absent from the corpus in both renderings, so the
renderer selection cannot move a corpus figure. Measured rather than reasoned:
searching all 39 cleaned captures finds 0 rows carrying the band rule and 0 rows
carrying the literal `band:` that `Plain` used to write.

This also retires the standing inference in `measurement-10-2.md` that "the
region contributes none of the 180". That was right, and for a stronger reason
than the one given there: on this corpus the region never runs.

## What was observed instead, on a terminal that can

One case captured twice, same pty recipe, only `TERM` differing:

| `TERM`         | region opens | band rule | ink     | `band:` |
| -------------- | ------------ | --------- | ------- | ------- |
| xterm-256color | no           | no        | no      | no      |
| xterm-kitty    | **yes**      | **yes**   | **yes** | no      |

The whole life of the region on the capable terminal, from the raw bytes, with
`ESC` written out:

```text
ESC[?2026h ESC[?25l this derivation will be built:\n
ESC[38;5;240m─ESC[0m building\n  doing:  this derivation will be built:\n  lines:  1 seen
ESC[?25h ESC[?2026l
```

That is the design system: a dim band rule where `Plain` wrote `band:`, and the
key column aligned. Run again with `NO_COLOR=1`, the same block arrives as
`─ building` with no escape byte in it at all, which is the tier floor and the
colour axis visible in a real stream rather than in a unit test.

## Two defects found by measuring, both filed

- **xi-8ni9**: the region commits exactly one frame and then erases itself and
  retires, so on a short build it is a single flash. Not caused by this bead:
  with `NO_COLOR=1`, where the block carries no escape at all, the erase is
  byte-identical and arrives after the same single frame.
- **xi-uv6i**: the frozen crash frame carries no severity, because `Host::view`
  builds `doing` and `lines` and nothing else, and `Region::close` uses its
  `Outcome` only to choose freeze over erase. This bead's tier-floor constraint
  is therefore satisfied by `Line` and **vacuous for this view**, which is worth
  saying plainly rather than reporting the constraint as met.

## A third defect, found and fixed here

`Terminal::admits` measured raw rows with `xi_tokens::columns`. Every byte of an
SGR sequence but the `ESC` is printable ASCII, so a coloured glyph measured 14
cells instead of 1, and a block displaying in 10 columns was refused at 20 with
`TooNarrow { needed: 23, available: 20 }`.

This was unreachable before this bead, because `Plain` writes no escape, so no
row the fit check ever saw could contain one. Selecting `Line` armed it. Fixed
by `xi_live::csi::styled_columns`, with a test that fails on the old measure.

It was first written in `xi-tokens`, beside the width vocabulary, and that
crate's own gate refused it: `no_source_line_carries_an_escape_sequence`, whose
reason is "this crate decides _which_ colour. Emitting one is `xi-ui`'s, and the
difference is the boundary". Recognising a sequence means knowing how `xi-ui`
spells a colour, which points the same way. It lives in `xi-live`'s `csi` module
instead, which was already the one file in that crate that knows escape syntax.

## Method

Unchanged from `measurement-10-2.md`, which is what makes the figures
comparable: the 39 failing cases replayed through the working tree's own
`target/debug/xi`, on a pty, cleaned with the harness's own `clean.py`.

```sh
script -qec "$CMD" /dev/null >"$OUT/$C.ansi" 2>&1 </dev/null
python3 harness/clean.py <"$OUT/$C.ansi" >"$OUT/$C.txt"
```

`harness/run.sh` was again not used, for the reason that file records: it
resolves its output directory with `pwd -P`, which is correct for the symlink
trap it documents and which means it writes into the research checkout that
`lab/` points at. The `nix` shim on PATH was again not used; it execs a pinned
store build.

`clean.py` interprets the sequences rather than stripping them, which is why it
is the right cleaner here: it replays `CSI A` and `CSI 2 K`, so an erased frame
correctly leaves no lines behind in the `.txt`, and the two `TERM` captures
above clean to byte-identical text despite differing by 162 raw bytes.
