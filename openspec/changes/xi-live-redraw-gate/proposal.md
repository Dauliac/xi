# Proposal

## Why

The animated build tree is implemented end to end and almost nobody can see it.
The path is complete: `crates/xi/src/interface.rs:822` opens the region for
`Self::Build`, `crates/xi-core/src/nixlog.rs:264-267` offers a `DependencyGraph`
whenever the graph changed, `crates/xi/src/live.rs:500-506` records it, and
`Driver::line` commits a frame per log line under the interval floor. None of
that runs unless the capability cascade grants redraw, and the cascade grants
redraw to seven terminals:

```
design-system/semantic/src/capability.rs:196-204
  SYNCHRONISED = [ kitty, wezterm, ghostty, alacritty, foot, contour, rio ]

design-system/semantic/src/capability.rs:314-315
  not advertised              -> Tier::Sgr
design-system/semantic/src/capability.rs:352-354
  tier < Synchronised         -> Redraw::AppendOnly(TerminalCannotSynchronise)
crates/xi-live/src/opening.rs:139-143
  AppendOnly                  -> Unopened::new = None
crates/xi/src/interface.rs:822-828
  None                        -> the plain append path
```

Measured on the reporting machine: `TERM=xterm-256color`, `TERM_PROGRAM=herdr`,
`COLORTERM=truecolor`, a real tty. Result: `Tier::Sgr`, `Redraw::AppendOnly`, no
region, raw `nix` text. The same holds for every xterm, every `gnome-terminal`,
every `tmux` and `screen` session, every `konsole`, and Terminal.app. The
feature is effectively unreachable outside a small set of GPU terminals.

## What Changes

The gate conflates two capabilities that are not the same capability.

**Redrawing a pinned region** needs a cursor to address: `CSI A` to go up and
`CSI 2K` to clear a line. Those are ANSI X3.64, universal in anything that is
not `TERM=dumb`, and predate every terminal on the allowlist by decades.

**Synchronised output** (`CSI ? 2026 h` / `l`) is an anti-flicker hint. It is
not a prerequisite for redrawing and `crates/xi-live/src/opening.rs:135-138`
already says so in as many words: _"The markers are a hint either way. A
terminal on the list that ignores them - the list is a list and not a probe -
loses nothing but the absence of flicker, because neither marker carries any
content."_

So:

- **`redraw_of` becomes `stderr_is_tty && tier_of(env) >= Tier::Sgr`.** A tty
  that is not `dumb` gets a region. `TERM=dumb` still does not, and a pipe still
  does not, which are the two cases `Redraw::AppendOnly` exists for.
- **The allowlist keeps the job it is actually good at**: gating Tier 2 and Tier
  3, which are styled underlines and OSC 8 hyperlinks - features that genuinely
  are not universal and genuinely do break when assumed.
- **The synchronised markers become conditional on the tier** rather than
  unconditional. Today `Region::commit` emits them without consulting the tier,
  and that is sound only because of the implication this change removes - a
  region could not exist below Tier 2.
  `crates/xi-live/tests/bdd_commit_protocol.rs:422` pins that implication
  against the whole environment space, deliberately, so that relaxing it
  elsewhere could not go unnoticed. This is that relaxation, so the test's
  premise is updated with it: markers present **if and only if** the tier
  advertises synchronised output.
- **`XI_LIVE=1|0` forces the region on or off.** `Driver::open` returning `None`
  is currently indistinguishable from a region that opened and drew nothing, and
  there is no way to answer "why is there no tree" without reading five files
  across three crates, which is what this investigation had to do. `1` forces a
  region on a tty (never on a pipe - there is no cursor to move and forcing one
  would corrupt a log). `0` forces the append path, which is also the escape
  hatch when a terminal does redraw badly.
- **A diagnostic surface for the cascade.** `xi doctor`, or a dedicated
  `--debug-capabilities`, prints the three axes and the reason each resolved as
  it did. `ColourSuppressed` and `AppendOnly` already carry their reasons as
  enum variants precisely so an operator can be told which one applied; nothing
  currently tells them.

## Risk, stated

A terminal that is a tty, is not `dumb`, and cannot address its cursor would get
a region that corrupts its output. The honest position is that this terminal is
hypothetical: cursor addressing is what `TERM` entries exist to describe, and
`dumb` is the name for not having it. `XI_LIVE=0` is the mitigation if one is
found, and the failure is cosmetic and recoverable rather than data-affecting.

The inverse risk is not hypothetical and is what ships today: every operator
outside seven terminals gets no live UI at all.

## Non-Goals

- **Probing the terminal.** `design-system/semantic/src/capability.rs:193-195`
  refuses it on the grounds that a query may never be answered and a renderer
  that blocks on startup is worse than one that is plain. That reasoning holds
  and nothing here changes it.
- **Reading terminfo.** A `terminfo` lookup for `cuu1`/`el` would be the
  rigorous version of "can this terminal address its cursor", and it is a new
  dependency and a new failure mode for a question whose answer is "yes unless
  `TERM=dumb`".
- **Changing what the region draws.** The graph view, the interval floor and the
  frozen failure frame are all unchanged.

## Impact

- `design-system/semantic/src/capability.rs` - `redraw_of`, and its tests.
- `crates/xi-live/src/region.rs` - the marker emission becomes tier-aware.
- `crates/xi-live/tests/bdd_commit_protocol.rs` - the premise it pins.
- `crates/xi/src/live.rs` - the `XI_LIVE` override in `read`/`environment`.
- Every verb already wired to a region or a board: `build`, `ci`, `test`.

## Spec delta note

The first two requirements supersede the redraw half of
`xi-output-design-system`'s capability-cascade requirement, which is not
archived yet. They are stated as ADDED because that target spec does not exist
under `openspec/specs/`; whichever change archives first, the other must be
reconciled against it rather than merged blindly.
