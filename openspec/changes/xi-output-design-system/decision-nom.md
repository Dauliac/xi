# Decision: open question 4, `nom` behind a flag

Resolves task 1.3, which gates section 10. `nom` here is
`nix-output-monitor`, the external Haskell tool the repo ships as a devshell
and module option (`nix/devShells.nix:27`, `modules/nixos/package.nix:44`,
`modules/shared/lib/wrapper.nix:56`), not the Rust parser-combinator crate.

## The question, verbatim

From `proposal.md`, Open Questions, item 4:

> `nom` staying behind a flag for one release assumes the flag can be
> honoured once `proxy.rs` no longer pipes. Confirm that keeping both paths
> alive does not force the old double-rendering back in for the flag's
> lifetime; if it does, a clean break is better than a flag that reintroduces
> the defect this change exists to remove.

`design.md` carries the same conditional in its Risks section: "the one-way
door on stdout. Mitigated by shipping `Json` in the same change and keeping
`nom` behind a flag for one release, subject to open question 4."

## What the double rendering is, in this change's own words

The proposal's Why opens with it: xi "runs `nix --log-format internal-json
--verbose` and pipes the stream straight into `nom`; no crate in the
workspace deserialises it", so "xi can only forward bytes, and it forwards
two renderings of them at once." `ANALYSIS.md` F9 names the consequence:
"the error is printed three times, once streamed, once in nix's own `last N
log lines` block, once more inside nom's `┏━ 1 Errors:` box", and attributes
it architecturally: "the root cause of (1) and (2) is architectural", xi
"has no model of the failure and cannot do anything but forward bytes."

Re-measured against the current captures, over the 39 cases where
`meta.json`'s `exit_human` is non-zero: stock nix prints 597 lines, xi prints
3 410 (5.7x), of which 362 lines are nom's `┏`/`┃`/`┗` error box in 19 cases
and 147 lines are nom's `DerivationReadError ... cannot decode byte sequence
starting from 226` crash in 9 cases. 509 of xi's 3 410 lines, a seventh of
everything xi prints on a failure, is nom rendering what xi also printed or
nom reporting its own crash. `ANALYSIS.md`'s table states 3 452 rather than
3 410 for the same measurement; the captures were retaken after it was
written and the difference is bookkeeping, not a change in the finding.
`b08-check-phase/xi.txt` is the canonical specimen: the string
`assertion failed: port <= 65535` appears at lines 36, 57 and 81, which are
the streamed copy, nix's own truncated-log block, and nom's box.

## Finding 1: nom owns the stream exclusively, and the workspace already pays for it

Five sites pipe to nom today. The proposal's Impact section says
`crates/xi/src/proxy.rs` "stops piping to `nom`. This is the behavioural
centre of the change", and that is wrong on the file: `proxy.rs` only routes
`nix <verb>` to the matching `xi` verb and contains no pipeline. The actual
sites are `crates/xi-core/src/command.rs:1267` (`Build::run`, the builder
every scope's switch, boot, test and build goes through),
`crates/xi-flake/src/lib.rs:1248` (`run_with_nom`, used by `build`, `check`,
`ci`, `fmt`, `test`), `crates/xi-develop/src/enter.rs:295` (the devshell
prebuild), `crates/xi-remote/src/remote.rs:1740`
(`build_on_remote_with_nom`, nom reading an ssh stream), and
`crates/xi-flake/src/lib.rs:1680`, which is different in kind: it forwards
`--no-nom` to `nix-fast-build`, which links nom itself.

Every one of the first four has the same shape: nix's stdout is piped and its
stderr merged into it (`.stderr(Redirection::Merge)`,
`.stdout(Redirection::Pipe)`), and the whole thing becomes nom's stdin. nom is
therefore the only reader. The workspace already contains the proof that this
costs something: `crates/xi-remote/src/remote.rs:1827` says, in a comment
written long before this change,

> `// nom consumed the output, so we need to query the output path separately`
> `// Run nix build again with --print-out-paths (it will be a no-op since`
> `// already built)`

and then issues a second ssh round trip to recover the out path that nix
already printed and nom already ate. That is the exact defect in miniature:
because xi does not read the stream, xi has to ask again. `xi-nixlog` exists
to make xi the reader. One process can be the reader. There is no arrangement
in which both xi and nom read the same pipe.

## Finding 2: nom cannot be asked to render less

The flag's premise is that nom can be made to coexist. nom's entire
command-line surface, read from the installed binary, is three flags:

```
Flags:
  --version  Show version.
  -h, --help Show this help.
  --json     Parse input as nix internal-json
```

There is no flag that suppresses the error box, no flag that disables the
redraw, no flag that limits it to one band, and no protocol by which it
cedes the cursor. nom renders its whole opinion or it is not in the pipeline.
It also does not detect that it is not on a terminal: fed 400 lines of
`logs/b08-check-phase/internal.jsonl` with its output piped, the first bytes
it emits are `ESC[?25l`, the cursor-hide sequence, and it emits `ESC[?25h` on
the way out. A renderer that hides the terminal's cursor while writing into a
pipe is not a renderer that can be composed with another one.

The same experiment surfaced a second fact: nom spawns
`nix eval --extra-experimental-features nix-command --impure --raw --expr
builtins.currentSystem` at startup. In this worktree that resolves through
xi's own nix wrapper (`nix/overlays.nix:20`, "the `nix` binary goes through
`xi nix`"), the wrapper's `XI_BIN` target does not exist, and nom died with
`ExitFailure 127` after printing a four-line GHC `HasCallStack` backtrace to
the operator. That particular failure is an artifact of an uncompiled
worktree, but the shape of it is not: under `wrapAlias` or the nixWrapper
overlay, nom re-enters xi as a subprocess, and when it cannot it prints a
Haskell backtrace on a surface this change spent eleven spec deltas making
attributable.

## Finding 3: a tee reintroduces the defect by construction, and makes it worse

The only mechanism by which both renderers could be live is for xi to
duplicate the stream: tee the bytes to nom's stdin and to `xi-nixlog`, or
parse and re-emit internal-json for nom to re-parse. Either way both
renderers then hold a complete model of the same build and both draw it. That
is not a risk of the double rendering, it is the double rendering, defined.
And it is strictly worse than today, because today only nom redraws. With a
tee, two processes perform cursor-relative redraw on one terminal:
`xi-output-live` requires that each frame be written inside one
synchronised-update transaction with the cursor hidden, the block erased, the
log lines written and the block redrawn ("One transaction per frame"), while
nom concurrently hides the cursor and rewrites its own table on the same
rows. Neither can honour "the reserved height is held until freed rows are
consumed" when another process is moving the cursor between frames. The
measured outcome of two uncoordinated redrawers is not a degraded display, it
is an indeterminate one, which `xi-output-live`'s retirement requirement
exists specifically to avoid even in the single-renderer case.

## Finding 4: the only honest coexistence is "nom instead of xi's live view", and it voids the change's acceptance criteria

If both cannot draw, the flag can only mean: when nom is on, xi's live region
does not open and xi's failure rendering stands aside. That is not "nom on
top of xi", it is "nom instead of xi", which is a different and more honest
option than the one the proposal wrote down. Stated that way it is checkable,
and it fails:

- **The glyph table breaks in both directions.** `xi-output-tokens` requires
  that "every glyph a surface prints MUST be documented, and every glyph
  documented MUST still be printed" (SC-ODS-025), enforced against a table
  that caught `┬` by the unused direction. nom prints `┏ ━ ┃ ┗` and its own
  spinner and status marks, none of which have a row, and none of which xi
  can add a row for, because xi does not choose them and nom's version can
  change them.
- **It draws the box the change forbids.** `xi-output-views` requires that
  "no surface MUST draw a four-sided border", with `audit_frames.py`
  expecting zero boxes "on any surface, live or otherwise". nom's error
  rendering is a four-sided box. Enabling nom makes a documented prohibition
  conditional on a flag, which is the same as not having it.
- **SC-ODS-002 is unachievable while nom is in the pipeline.** "No failure
  prints its error text more than once." nom's box is the third copy,
  measured in 19 of 39 cases. xi can suppress its own streamed copy and nix's
  truncated block, and it still cannot suppress nom's.
- **SC-ODS-001 and SC-ODS-008 go with it.** Not more lines than stock nix is
  not reachable while 509 lines of nom output are in the budget, and "no
  console line exceeds 100 display columns at any tier" is a statement about
  a renderer xi controls.
- **Ambiguous width, the one declared capability dependency, lands on the
  wrong renderer.** `xi-output-live` retires aligned surfaces when
  double-width ambiguity is detected, "because every box-drawing character
  doubles at once and no per-glyph substitution helps". nom's output is
  entirely box drawing, has no retirement path, and cannot be told about the
  terminal xi detected.

So an operator who enables the flag does not get "the new renderer plus nom".
They get a surface with no glyph table, no width guarantee, no tier floor,
no retirement path, no single-copy guarantee, and no `Plain` equivalent for
golden tests: precisely the ad-hoc presentation the token and architecture
deltas exist to end. The flag would ship the defect, under a name that
suggests continuity.

## Finding 5: the flag's promise, that nobody is stranded, is already false

The proposal justifies the flag as keeping "an operator who prefers it" from
being stranded. nom is already absent from a large part of the surface it is
nominally on:

- **Elevated builds never had it.** `Build::elevate`'s own doc comment says
  the elevation path "has no concept of the `nom` pipeline. `Self::nom` is
  therefore ignored once this is set; an elevated build's output is nix's
  own plain, streamed build log"
  (`crates/xi-core/src/command.rs:1193` onward), and
  `crates/xi/src/system/mod.rs:118` repeats it at the call site. The most
  recent commit on this branch, `7551caf`, elevates `xi system build/switch`'s
  build step, which moves one more verb off nom.
- **The `nix-fast-build` backend uses its own copy.** `xi ci` and `xi test`
  with `ci_backend = "nix-fast-build"` do not pipe at all; xi forwards
  `--no-nom` and nix-fast-build's embedded nom renders
  (`crates/xi-flake/src/lib.rs:1657` onward). The flag means something
  different there, which matters for task 10 below.
- **It crashes on a tenth of the corpus.** 147 lines across 9 of 39 cases,
  before anything real is printed. `ANALYSIS.md` already recommends, as a
  standalone cheap fix, to "fix nom's UTF-8 locale crash or stop shipping its
  output when it fails".
- **It is 16 invocations out of 131.** `logs/_help-tree.txt` carries
  `--no-nom` on `build`, `check`, `ci`, `deploy`, `develop`, `fmt`, `run`,
  `test`, `darwin build`, `home build`, `os boot`, `os build`,
  `os build-image`, `os build-vm`, `os test` and `system build`. The switch
  verbs reach the same builder through the same field
  (`crates/xi-nixos/src/args.rs:289`), so the eligible set is a little larger
  than sixteen and nowhere near 131.

Keeping a flag alive for one release to protect a path that is already
ignored under elevation, already replaced on the nix-fast-build backend, and
already broken on a tenth of the corpus, buys nothing that can be stated
without qualification.

## The third option the question did not list

The question offered two: flag, or clean break. There is a third worth naming,
and half of it is adopted below.

- **nom only where xi's live region has retired** (narrow terminal, ambiguous
  width). Rejected: retirement happens precisely when the terminal cannot
  render an aligned block, and nom's output is nothing but ambiguous-width box
  drawing with no retirement path of its own. This hands the hardest case to
  the renderer least able to cope with it.
- **nom only on non-tty or CI.** Rejected: nom emits the cursor-hide sequence
  into a pipe, measured above, so it does not distinguish the case; and CI is
  Tier 1 in this change, redraw off and colour on, which is a renderer
  decision nom cannot be told about.
- **nom only for the devshell prebuild** (`enter.rs:36`), the one build with
  no xi live region open around it. Rejected on consistency rather than
  mechanism: it is the same stream and the same undocumented glyph
  vocabulary, and SC-ODS-025 is a workspace-wide claim, not a per-surface one.
- **nom retained on PATH as an operator-invoked tool, with xi out of the
  pipeline. Adopted, then reversed.** See the amendment below: the PATH half
  of this bullet was undone by `c0c977f` and only the bypass half survives.
  As adopted, it read: the module option `programs.xi.nom.enable` /
  `xi.nom.enable` keeps putting `pkgs.nix-output-monitor` on PATH through
  `mkToolPackages` (`modules/shared/lib/wrapper.nix:56`); xi simply stops
  invoking it. An
  operator who prefers nom runs `nom build .#foo`, or
  `XI_UNWRAP=1 nix build .#foo |& nom --json` using the bypass that already
  exists (`crates/xi/src/proxy.rs:16`, `--unwrap` with alias `--raw`, or
  `XI_UNWRAP=1`). There is no double rendering in that mode because xi is not
  in the pipeline: the operator chose nom's renderer instead of xi's, once,
  explicitly, at the shell.

## Decision

**CLEAN BREAK.** `nom` cannot stay behind a flag without reintroducing the
double rendering. The stream has one reader (Finding 1), nom cannot be asked
to render less (Finding 2), a tee is the defect by definition and strictly
worse than today (Finding 3), the only workable reading of the flag is "nom
instead of xi's live view" and that voids SC-ODS-001, SC-ODS-002, SC-ODS-008
and SC-ODS-025 along with the zero-box and glyph-table requirements
(Finding 4), and the continuity the flag was supposed to protect is already
partly absent (Finding 5).

xi stops invoking nom at all five sites, in the same change that lands
`xi-nixlog`. nom is retained on PATH where the module option asks for it, as
a tool the operator pipes into themselves, which is the named third option
above. **That last sentence no longer holds. See the amendment immediately
below; the conclusion stands, its retention does not.**

## Amendment, 2026-11-17: the retention was reversed

This record is amended rather than rewritten. The retention above was
genuinely adopted and then genuinely reversed, and the clean-break argument
leaned on it, so a reader has to be able to see that the premise changed.

**What changed.** Commit `c0c977f`, "remove the nom integration entirely",
deleted `programs.xi.nom.enable` / `xi.nom.enable` from all three Nix modules
and dropped nom from `mkToolPackages` in `modules/shared/lib/wrapper.nix`.
A grep for `nom` under `modules/` now returns nothing, while
`nixFastBuild.enable` survives in the same files, so the absence is real and
not a mis-read. xi therefore no longer places `nix-output-monitor` on any
operator's PATH.

**Why.** The operator decision behind `c0c977f` was that nom is not coming
back, so the vestigial surface goes rather than living on as an accepted and
ignored no-op. That reasoning was written for the flag surface, and it was
extended deliberately to the module option on the same grounds: an option
whose only remaining job is putting someone else's binary on PATH is not
xi's to own once xi has no relationship with that binary. Asked directly
whether the sweep had overshot, the operator confirmed on 2026-11-17 that
the removal stands and this record is what should move.

**What the clean break now rests on.** Less than it did, and this is the
honest cost. Finding 5 argued the continuity a flag would protect was
already partly absent; the retention was the offsetting half, the thing that
made "no flag" acceptable rather than merely correct. It is gone. What
survives is narrower and still true:

- nom is unchanged as a program and is still packaged in nixpkgs. An
  operator who wants it installs it themselves, through their own
  `environment.systemPackages`, `home.packages` or devshell, exactly as they
  would any other tool xi does not ship.
- The bypass is untouched and is the part that actually matters for use:
  `nom build .#foo`, or `XI_UNWRAP=1 nix build .#foo |& nom --json` when
  their `nix` is xi's wrapper (`crates/xi/src/proxy.rs`, `--unwrap` with
  alias `--raw`, or `XI_UNWRAP` set to `1` or `true`). xi is not in that
  pipeline, so there is no double rendering.

**What this does not change.** Findings 1 through 4 are about whether two
renderers can own one stream, and none of them cited the retention. The
CLEAN BREAK conclusion is unaffected. What is affected is the claim that the
break costs an operator nothing, which was always the weakest sentence here
and is now weaker: the break is harder than this document originally said,
and the migration note says so in those words.

**Downstream.** `CHANGELOG.md` on `impl/migration-note` was written from the
unamended text and stated that nom "is retained on PATH where
`programs.xi.nom.enable` asks for it". That sentence was corrected in the
same commit as this amendment. `tests/flake-module/config.nix` still set
`nom.enable = true` against the deleted option and was corrected there too.
Tracked as bead `xi-ml8j`.

## Consequences for section 10

Section 10 as written is answerable but understated, and 10.1 names the wrong
file. It needs amending to:

- **10.1** Remove the nom pipeline from all five sites, not from `proxy.rs`:
  `xi-core/src/command.rs:1267` (and the `Build::nom` builder at
  `command.rs:1220` and its field, which become dead),
  `xi-flake/src/lib.rs:1248` (`run_with_nom`, plus `execute_build`'s
  `no_nom` branch at `lib.rs:158` and `execute_flake_check`'s at
  `lib.rs:1202`), `xi-develop/src/enter.rs:295`, and
  `xi-remote/src/remote.rs:1740` (`build_on_remote_with_nom`). `proxy.rs`
  routes, it does not pipe; the Impact section's claim that it is "the
  behavioural centre of the change" is a mislocation and should be corrected
  rather than implemented.
- **A new 10.x: delete the second ssh round trip.** With nom gone from the
  remote path, `remote.rs:1827`'s re-run of
  `nix build --print-out-paths` exists for no reason: xi reads the out path
  from the stream it now parses. This is a measurable win of the break, one
  fewer ssh invocation per remote build, and it should be asserted rather
  than left to tidy up later.
- **10.4 is wrong as stated for one backend.** "`--no-nom` becomes a no-op"
  holds for xi's own pipeline: `--no-nom` and `XI_NO_NOM`
  (`crates/xi-core/src/args.rs:390`), `[build] nom`
  (`crates/xi/src/config.rs:69`, default `true` at `config.rs:109`, applied
  at `crates/xi/src/interface.rs:333`) are all accepted and ignored, so no
  script and no `.xi.toml` breaks. But on the `nix-fast-build` backend
  `--no-nom` is forwarded to a tool that links nom itself
  (`xi-flake/src/lib.rs:1680`). There, xi MUST pass `--no-nom`
  **unconditionally**, regardless of the now-ignored flag, or
  nix-fast-build's embedded nom draws exactly the second live view this
  decision removes, on `xi ci` and `xi test`, which is where `pipeline.tty`
  and `pipeline.ci` land in task 12.1. A no-op flag that silently re-enables
  nom on one backend is the flag this decision rejected, arrived at by
  accident.
- **10.2 gains a nom-specific assertion.** Alongside SC-ODS-001 through
  SC-ODS-004, assert that no capture contains `┏`, `┃`, `┗` or the string
  `nix-output-monitor`, which is a direct check on the 509 lines measured
  above rather than an indirect one through the line-count ratio.
- **10.5 carries the migration note**, text below, rather than only
  documenting the stdout break.

Nothing in sections 0 through 9 is blocked by this decision; section 10 is,
and is now unblocked.

## Amendments the proposal and design need

This file is the decision; the following edits belong to whoever next touches
those documents, and are listed so the trail is explicit.

1. `proposal.md`, Migration: replace "`nom` stays available behind a flag for
   one release so an operator who prefers it is not stranded while the new
   renderer settles" with the clean break and the PATH retention.
2. `proposal.md`, Breaking?: keep "`--no-nom` becomes a no-op rather than an
   error" but qualify it with the nix-fast-build exception above.
3. `proposal.md`, Impact: correct the `proxy.rs` claim to the five real sites.
4. `proposal.md`, Open Questions 4: mark resolved, pointing here.
5. `design.md`, Risks, "the one-way door on stdout": restate the mitigation as
   `Json` plus `Plain` plus nom on PATH, and drop "subject to open question 4".
6. `design.md`, Alternatives: "Keep nom, wrap it" is already rejected there on
   the right grounds ("nom owns the rendering"); it can gain the measured
   reason, that nom's whole CLI is three flags and none of them is a way to
   render less.
7. `tasks.md`, section 10: the five bullets above.

## What changes for a user, and what the migration note must say

Behaviour that changes:

- Build output on the sixteen-odd streaming invocations is xi's own live
  region, not nom's table. On a failure the error is printed once, with its
  cause first and an openable path paired with its store path.
- `--no-nom`, `XI_NO_NOM` and `[build] nom = false` are accepted and ignored.
  No invocation newly fails, and no existing `.xi.toml` becomes invalid.
  **Superseded by `c0c977f`:** all three were removed outright. `--no-nom`
  now fails to parse, `XI_NO_NOM` is unbound, and `nom` under `[build]` is
  an unknown key that fails the whole config. Invocations do newly fail and
  existing `.xi.toml` files do become invalid. See the amendment above.
- `programs.xi.nom.enable` and `xi.nom.enable` keep evaluating and keep
  putting `nix-output-monitor` on PATH. What they no longer do is change xi's
  output. The three module files that auto-set `settings.build.nom = false`
  from them (`modules/nixos/package.nix:92`,
  `modules/home-manager/package.nix:78`, `modules/flake-parts/package.nix:78`)
  now set a key xi ignores, which is harmless but should be noted so the next
  reader does not take it for a live wiring.
  **Superseded by `c0c977f`:** both options were deleted, along with the
  `mkToolPackages` entry and the three auto-set blocks. Setting either one is
  now an evaluation error, not a no-op, and xi no longer puts
  `nix-output-monitor` on anybody's PATH. An operator who wants nom installs
  it themselves. See the amendment above.
- The 147 lines of `DerivationReadError ... cannot decode byte sequence
  starting from 226` that nine of thirty-nine failures opened with are gone,
  because the tool that printed them is no longer in the pipeline.
- Remote builds make one fewer ssh round trip.

The migration note must tell people, in this order: that xi no longer pipes
to nom and why in one sentence (xi now parses nix's log, and two renderers
cannot own one stream); that their flags and config keys still parse and are
ignored, so nothing to change (**superseded by `c0c977f`:** they no longer
parse, and the note must give the remedy, which is to drop the flag, unset
the variable and delete the key); that nom is still installed and still
works, invoked as `nom build ...` or as
`XI_UNWRAP=1 nix build ... |& nom --json` when their `nix` is xi's wrapper
(**superseded in part:** the invocations are right and still work, but xi no
longer installs nom, so the note must say the operator installs it
themselves);
that anything parsing xi's stdout should move to `--json`, which emits
`xi.agent/v1`, or to `Plain`, which is byte-identical for fixed input; and
that nom's output is not coming back behind a flag, with a pointer to this
file for the reason, so the question is not reopened as a preference.

## What this decision does not rest on

Two things were not measured and are not needed for the conclusion, but are
recorded so the limits of the evidence are visible rather than discovered
later. nom's full redraw sequence set on a real terminal was not captured:
the attempt aborted because nom's own startup `nix eval` resolves to xi's
wrapper in this worktree and exits 127, and the cursor-hide sequence on a
pipe was enough to settle the composability question. And no attempt was made
to patch nom, which is the alternative `design.md` already rejected on the
grounds that it makes every decision in this change a patch to someone else's
layout.
