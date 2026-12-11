# Measurement: task 10.2, SC-ODS-001 through SC-ODS-004

Discharges task 10.2 (bead xi-l5pq.11.2). Re-measured against the corpus after
the cutover landed, which is commits `4f3c05f` (stop piping to nom), `c0c977f`
(remove the integration), `8029956` (xi parses the stream), `671c10f` (the gate
learns the composition root), `91da635` (the root reads the host and `xi build`
draws) and `c876c82`.

`decision-nom.md` is the precedent this file follows: the numbers live in
tracked prose rather than in `lab/`, which is untracked and does not survive a
worktree.

## Result, in one table

| criterion  | states                                   | met     |
| ---------- | ---------------------------------------- | ------- |
| SC-ODS-001 | not more total lines than stock nix      | **no**  |
| SC-ODS-002 | no failure prints its error text twice   | **yes** |
| SC-ODS-003 | openable location, store path beneath it | **no**  |
| SC-ODS-004 | the cause is the first thing printed     | **no**  |

One of four. The three that are not met share one cause, stated under "Why three
are not met" below, and it is not the cutover.

## How this was measured

The 39 failing cases of the 44 in `lab/nix-error-dx/logs`, which is the set
`decision-nom.md` measured. `human.txt` is stock nix and is unchanged by any of
this work, so it was reused as the baseline rather than recaptured.

xi's side was recaptured by replaying each case's own `cmd` through the
working-tree binary, on a pty, cleaned with the harness's own `clean.py`, so the
counts are comparable with the committed captures:

```sh
script -qec "$CMD" /dev/null >"$OUT/$C.ansi" 2>&1 </dev/null
python3 harness/clean.py <"$OUT/$C.ansi" >"$OUT/$C.txt"
```

`harness/run.sh` was deliberately **not** used. It resolves its output directory
with `pwd -P`, which is correct for the symlink trap it documents and which
means it writes into the research checkout that `lab/` points at. Re-running it
from another worktree would overwrite that lane's corpus.

The binary measured is the working tree's `target/debug/xi`, not the `nix` shim
on PATH, which execs a pinned store build at commit `2ea9c82` and would have
measured the state before any of this.

## SC-ODS-001: not more lines than stock nix. NOT MET, 1.30x

Total lines across the 39 failing cases:

| rendering                        | lines | ratio to stock |
| -------------------------------- | ----- | -------------- |
| stock nix (`human.txt`)          | 597   | 1.00x          |
| xi before the cutover (`xi.txt`) | 3 410 | 5.71x          |
| xi now                           | 777   | 1.30x          |

2 633 lines removed, a 77 percent reduction, and the 597 and 3 410 reproduce
`decision-nom.md`'s figures exactly, so the baseline is the same one.

xi is still 180 lines over stock. Every one of those lines is xi's own surface
rather than nix's, and none of it comes from the live region or the parsed
stream:

| what                                                            | lines |
| --------------------------------------------------------------- | ----- |
| nix's own output, relayed                                       | 482   |
| blank                                                           | 100   |
| xi info lines (`> ...`)                                         | 86    |
| suggestion block entries                                        | 50    |
| suggestion block headers                                        | 22    |
| proxy routing notice (`> nix build -> xi build`)                | 19    |
| `Error: ... ExitStatus(Exited(1))`, a Debug-rendered Rust value | 19    |
| nom residue                                                     | 0     |

Note the first row: the nix output xi relays is **482 lines against stock's
597**. xi already prints less of nix than nix does. The overage is the 195 lines
of xi's own pre-existing surfaces, which section 10 never touched.

The two worst cases make the shape obvious. `f01-no-such-output` and
`x03-bad-installable` are 1 line of stock nix and 22 of xi, and the 21 extra are
a proxy notice, a `Building flake output` line, a blank, a seventeen-line
`Available attributes:` block and a Debug-rendered `ExitStatus`.

## SC-ODS-002: no failure prints its error text more than once. MET

**0 of 39** cases print an `error:` line more than once.

This is the criterion the cutover was for. `decision-nom.md` measured the error
appearing three times in 19 of 39 cases, once streamed, once in nix's own
truncated block and once inside nom's box. The nom-specific assertion that task
10.2 gained from that decision also holds:

| marker                 | before | now      |
| ---------------------- | ------ | -------- |
| cases with any residue | 19/39  | **0/39** |
| `┏`                    | 19     | 0        |
| `┃`                    | 324    | 0        |
| `┗`                    | 19     | 0        |
| `nix-output-monitor`   | 147    | 0        |
| `DerivationReadError`  | 147    | 0        |

## SC-ODS-003: openable location paired with its store path. NOT MET, 0 paired

Of the 39 failing cases, **24 print a source location**. Of those:

- **15** point into `/nix/store/...`, which no editor opens usefully
- **9** point at a working-tree path
- **0** are paired with the store path printed beneath them

The pairing the criterion asks for does not exist anywhere in the corpus,
because nothing builds it yet.

## SC-ODS-004: the cause is the first thing printed. NOT MET, 19 of 39

**19 of 39** cases print something before the cause. The preamble is the same in
nearly every case: the proxy routing notice, a `Building flake
output` line, and
a blank. `b06-network-in-sandbox` is the worst at 14 lines before the cause.

The other 20 cases already lead with the cause, which they do because nix does.

## Why three are not met, and what it is not

All three remaining failures are the **failure renderer, section 8**, which is
not built. `xi-failure`, `xi-diagnostic` and `xi-remedy` do not exist as crates;
`xi-view` carries the failure _model_ and nothing populates it from a build. So
xi relays nix's text in nix's order:

- SC-ODS-003 is task 8.2, location rewriting, "owns the store-path rewrite
  because it is the only place that knows both", and task 8.4, the gutter
  grammar that prints the store path beneath the location. Neither exists, so
  there is nothing to pair.
- SC-ODS-004 is task 8.1's ordering, "layer, kind, summary, location, folded
  frames". `xi-view`'s `Plain` renderer already writes the summary first, and
  the comment there says so: "the order is the requirement". Nothing routes a
  build failure through it.
- SC-ODS-001's residual 180 lines are xi's own surfaces, listed above. The
  suggestion block and the proxy notice are useful and are not defects; they are
  simply unbudgeted, and 19 of the lines are a `Debug`-rendered Rust enum
  reaching the screen, which is a defect in its own right.

**It is not the live region.** Frames are erased and rewritten in place, so a
frame costs nothing durable; the single frozen crash frame is the only line cost
the region can add, and these captures are of failures. The reframing is
recorded on bead xi-l5pq.11.2 and holds up in the numbers: the region
contributes none of the 180.

**The measurement is of a monochrome xi.** The live region renders through
`Plain::bare()`, the conformance renderer, on every tier (bead xi-dqc4). A later
re-measurement with `Line` will produce different figures for that reason and
not because anything regressed.

> **That last sentence was wrong, and `measurement-dqc4.md` records why.** The
> re-measurement after xi-dqc4 gives 777 lines and 1.30x, identical to the line,
> and one of four met. The corpus harness pins `TERM=xterm-256color`, which is
> not in `xi-tokens`' synchronised-terminal list, so `Unopened::new` opens no
> region in any of the 39 captures and opened none before the bead either. The
> block is absent from this corpus in **both** renderings, so no renderer
> selection can move a figure here. Stated here rather than only in the newer
> file, because a prediction left standing beside a number reads as
> corroborating it.

## What would move each number

- SC-ODS-001: route the failure through the failure renderer. The
  `Debug`-rendered `ExitStatus` was 19 lines and bead xi-1r9b has fixed the
  spelling, though not the line count: see the correction at the end. The
  suggestion block is a product decision, not a defect.
- SC-ODS-003 and SC-ODS-004: section 8. Neither is reachable before it.

Until then the honest statement is the one at the top: one of four met, the
headline ratio improved from 5.71x to 1.30x, and nom's 509 lines of
double-rendering are gone.

## Correction: 19 lines, not 18

The `ExitStatus` row above read 18 when this file first landed, and the count
was one short. The categoriser matched a line _starting_ with
`Error: Command exited with status`, and `x02-flake-check` reads
`Error: nix flake check failed: Command exited with status
ExitStatus(Exited(1))`,
prefixed by `execute_flake_check`'s own wrapper. Matching the Debug shape
anywhere in the line gives 19.

Restated here rather than quietly amended, for the reason `decision-nom.md`
gives for its own restatement: a number that changes silently cannot be told
from a typo. The finding is unchanged; only the bookkeeping was wrong.

Bead xi-1r9b fixed the rendering. The line count is unchanged at 777, because
the line is still printed, and it now reads
`Error: the command failed: exit code 1`. Removing the line altogether is a
separate question: nix has already said
`error: builder for ... failed with
exit code 1`, so xi's line is a second
statement of the same fact, and whether to drop it is a decision about what xi
says rather than about how it spells a value.
