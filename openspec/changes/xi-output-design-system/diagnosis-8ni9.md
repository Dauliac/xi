# Diagnosis: bead xi-8ni9, the region that retired after one frame

On a real build the live region committed one frame, erased itself and went
append-only for the rest of the run. Four retirements could have done it.
This records which, how it was determined, and the two leads that were
wrong, because both would have led somewhere else.

## The answer

**`Retirement::TooNarrow { needed: 116, available: 80 }`.**

The block was as wide as the longest line the build happened to emit.
`Host::view` put nix's last line into a `Value::Text`, nothing bounded it to
the surface's measure, and the first nix line wider than the terminal
retired the region permanently. 116 is exactly the width of `  doing:  `
plus nix's own

```text
error: builder for '<store path>' failed with exit code 1;
```

The fit check was right. The row it was handed was wrong.

## How it was determined

The region was asked for a reason. `Retirement` already implements a full
operator-facing `Display` carrying the numbers, and its module already asked
for this:

> A region that has silently become append-only and a region that was never
> allowed to exist look identical from the outside, and the two want
> different things said about them: the first is worth one line of
> explanation to an operator wondering where the block went, the second is
> the CI case and wants nothing said at all.

So `report_retirement` was added at the root, and the real build then said:

```text
> the block needs 116 columns and the terminal has 80, so the live region
  retired rather than wrap every row
```

Two control runs settled the rest, both on the same case and recipe with
only the pty's width changed by `stty`:

| pty width | result                                         |
| --------- | ---------------------------------------------- |
| 80        | `TooNarrow { needed: 116, available: 80 }`      |
| 100       | `TooNarrow { needed: 116, available: 100 }`     |
| 200       | **no retirement; the block survived the build** |

The 200-column run is the proof that width was the whole cause. The
100-column run is the proof that xi reads the real `ioctl`, since the
reported figure tracked the forced size.

## Both leads were wrong, and one mattered

**`PartialLine`, the grace, was the favoured lead.** It cannot fire on this
path. `Driver::line` is the only thing that feeds the queue and it feeds
`format!("{text}\n")`, so `Pending` never holds an unterminated tail. The
larger implication that was drawn from it, that the retirement policy was
designed against line-oriented output and nix is not line-oriented, does not
follow. The policy is fine.

**`TooShort`, via a `script(1)` pty with a 0x0 winsize, was the other.** It
does not fire either, and the worry behind it is also retired: the forced
100-column run reported 100, so `winsize()` is reading the real size and the
earlier 80 was the pty's genuine default rather than `Measure::FALLBACK`. The
capture method has **not** been measuring a fallback-sized terminal.

One related correction belongs here anyway: the harness exports
`COLUMNS=100`, and xi never reads it. xi reads `tcgetwinsize`. Every capture
in `measurement-dqc4.md` was taken at the pty's real 80 columns, not at 100.
The figures are unaffected, because no region opens under the harness's
pinned `TERM` at all, but the variable is not doing what its presence
suggests.

## What the fix is

`write_keyval` in `xi-ui` now fits a `Value::Text` to what the surface has
left, which is what `write_status_list` beside it has always done. The two
differed and only one of them was ever reached by a region. `Pen::fitted`
already existed, already budgets `measure - used`, and already reserves one
column for the elision glyph.

`Value::Text` only. It is the one variant whose length is unbounded by
construction: a `Count` is a number and a unit, a `State` is a word, an
`Origin` is an enum. A `Path` can be long and is deliberately left whole,
because a store path is the actionable thing in the row and SC-ODS-003 asks
for it printed rather than elided.

## A second defect found by fixing the first

With the fit in place the frozen crash frame became ten rows: the fitted
text, six blanks, a row holding only the elision glyph, and the key column
lost.

A `nix` `internal-json` message is not one line. Its error carries the
builder's last log lines inside the same message, so `Host::observed` was
handed one `&str` containing newlines, and `Pinned::rendered` splits a drawn
block on `\n`. One key-value row became ten rows.

The design already names this. `xi-tokens` says it on
`Refusal::ControlCharacter`: "a newline or a tab inside a row is a layout
defect", and `AlignedSurface` refuses one. Nothing refused it here because
the headline reaches a renderer without passing an aligned surface.

`Host::observed` now keeps the first line. The field's own doc already said
it holds "the *latest* thing worth showing rather than the parse": the first
line is the summary, the rest is detail, and the whole message has already
scrolled past in the log above the block.

## After

The same case, same recipe, 80-column pty:

```text
error: builder for '<store path>' failed with exit code 1;
       last 4 log lines:
       > preparing workspace
       ...
─ building
  doing:  error: builder for '<store path truncated at 80 columns>⋮
  lines:  5 seen
```

No retirement. Three rows, fitted, with the elision glyph saying the line
was cut short. The region now lives for the whole build rather than one
frame.

The frozen frame costs 3 lines on a capable terminal, which is the cost
`measurement-10-2.md` already budgeted for: "the single frozen crash frame
is the only line cost the region can add". It costs 0 on the corpus, where
no region opens.

## Method

The capture recipe is `measurement-dqc4.md`'s, unchanged, with `TERM`
overridden to a terminal in `xi-tokens`' synchronised list so that a region
opens at all, and `stty cols N rows 30` prepended inside the pty for the
control runs.
