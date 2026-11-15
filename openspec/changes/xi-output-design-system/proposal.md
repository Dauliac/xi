# Proposal

## Why

xi has no model of what nix tells it. Today `crates/xi/src/proxy.rs` runs
`nix --log-format internal-json --verbose` and pipes the stream straight into
`nom`; no crate in the workspace deserialises it (confirmed by grepping every
`internal-json` call site). With no model of the work, xi can only forward
bytes, and it forwards two renderings of them at once.

Measured against a 43-case corpus in `lab/nix-error-dx/` (41 deliberately
broken flake cases, 39 of which fail, plus two store-level cache cases), each
captured in six renderings:

- **xi today is 5.8x stock nix's volume** across the 39 failing cases: 597
  lines becomes 3 452. `b07-long-log` goes from 29 lines to 2 094, a 72x
  amplification. The error is printed **three times**: once streamed, once in
  nix's own `last N log lines` block, once more inside nom's error box.
- **0 of 39 failures print a path an operator can open.** Nix prints the
  store copy of the source. The lab's own first measurement of this was an
  artifact of using `path:` flakerefs, and is corrected in `ANALYSIS.md` F1:
  with `git+file:` the paths are real, which is precisely why xi must know
  which flakeref form it resolved before it can rewrite anything.
- **The cause is printed last.** Median 8 lines of irrelevant trace precede
  it, worst case 25. Only 15 of 39 leave the cause as the final line.
- **`--show-trace` is a volume knob, not a detail knob**: median 1.8x, max
  9.7x, with no new structured information.
- **Log truncation is positional, not semantic.** `log-lines = 25` keeps the
  last 25 lines; `b07`'s only real error sits at line 1 961 of 2 002,
  seventeen lines outside the window.
- **Only 8 of 39 cases populate `file`/`line`/`column`** in `internal-json`;
  the rest leave them null, including every build failure. `msg` is not a
  message, it is the fully rendered terminal block with ANSI escapes inside a
  JSON string, and `raw_msg` still contains escapes in 23 of 39 cases.

**The corpus measures what nix says. A second audit measures what xi says on
its own surfaces**, which is where most invocations actually live: of the 131
invocations the CLI exposes (enumerated by `harness/cli_harvest.py`), only
about fifteen stream a build. `harness/cli_probe.sh` runs twenty-one read-only
ones and finds four defects that recur across all of them:

- **Seven of the twenty fail, and all seven print a path into xi's own
  crates.** `xi os info` on a non-NixOS host ends with
  `Location: crates/xi-nixos/src/nixos.rs:1434`. The operator is given a line
  number inside xi instead of the one fact they could act on.
- **Absence is reported as failure.** `xi vm list` in a flake declaring no VMs
  exits 1 with nix's `does not provide attribute` error, naming the internal
  `xi-vm-manifest` output the operator never asked for.
- **A remedy is repeated once per row.** `xi doctor` prints
  ``Run `xi update` to refresh`` seven times, once per stale input;
  `xi cache status` repeats one `Permission denied` under each of three
  queued paths.
- **Internal spellings reach the screen.** `xi deploy -n` answers
  `mechanism: SystemManager` and `destination: refuse (NotAdopted)`, which are
  Rust enum variants rendered through `Debug`, and exits 0 while describing a
  run that would refuse.

Two more, smaller but first-impression-shaped: `xi help` exits 2 with
`unrecognized subcommand 'help'` and suggests `repl`, and a misspelled command
falls through to clap's default rendering, which shares no vocabulary with any
other xi surface.

Separately, `internal-json` has a trap that a naive parser will not survive:
**`type` is numbered in two independent spaces**, one for activities on
`start` and one for results on `result`. In the corpus `type=105` appears 10
times as a build start and 106 times as a progress result. A parser keyed on
`type` alone silently merges unrelated events and looks correct on small
inputs.

The design work that answers all of this lives in
`lab/nix-error-dx/design/xi-design-system.html`, verified by fifteen
checkers. This change is that document turned into capabilities, so the
implementation has a contract rather than a reference picture.

## What Changes

- **A three-layer token system, with two namespaces.** Palette primitives,
  semantic intentions, component tokens. A view names a component, a
  component names one intention, only the intention layer resolves a
  primitive. Crucially the token set splits in two: **design tokens** (dotted,
  internal, fixed at build time) and **config keys** (public `.xi.toml`
  surface). They were one notation and that hid the difference.
- **Everything aesthetic is stripped before anything is built.** The new
  layer lands on a surface with no competing opinions, because the competing
  opinions were counted first: 254 styling call sites across 27 files, 384
  direct stream writes across 47, 63 glyph-literal lines across 20, `yansi`
  in 8 crates, `inquire` in 7, `color-eyre` configured in 16. (Those first
  three replace a hand count of 249/26, 395/48 and 450 lines; the yansi one
  was an undercount, the stream one an overcount, and 63 is the
  string-and-char-literal subset of a 450 that counts non-ASCII anywhere
  including prose. Section 14 of `tasks.md` states each difference.) Output goes deliberately
  monochrome in between; `Plain` is the renderer specified first anyway, so
  that is the baseline the rest is measured against rather than a regression.
- **The boundary is a dependency edge, not a convention.** Consumers depend
  on `xi-view`, the facade: view models and a `Renderer` trait, with no
  terminal, colour or width dependency of its own. `xi-ui`, `xi-tokens` and
  `xi-live` depend on `xi-view` too, so no edge runs from a consumer to a
  renderer in either direction, and adding a renderer touches no consumer.
- **Six composition levels, eleven atoms, five molecules, and a gate that
  forbids anything else.** The layering rule existed from the first draft and
  nothing enforced it, so the reference document broke it in 260 places: a
  measured duration appeared in 7 different inks, a store path in 3, a git rev
  in 5. `⏸ 24 deps remain` was called an atom when it is a glyph, a count, a
  unit and a label composed. Each atom and molecule now resolves exactly one
  intention, is listed where a reader can find it, and naming an ink from a
  call site is a failing check rather than a style note.
- **A path is inked by what the operator can do with it.** A working-tree path
  and an installable take the accent, because they are what gets opened and
  retyped; a store path takes the most recessed ink, because it is ground
  truth that cannot be opened. It was wearing three inks, one of them brighter
  than the openable path printed above it.
- **A complete glyph table, checked in both directions.** 29 glyphs were
  being printed with no definition, `⋮` eleven times among them, against a
  table of 13 rows. A glyph nothing prints is also an error, which is what
  caught `┬`.
- **Four semantic hues, not six.** `help` and `info` are demoted to ink
  levels after measuring `help` at ΔE 0.4 from `info` under deuteranopia.
  Severity always carries a distinct glyph **and** the severity word, so
  stripping colour loses nothing.
- **Six composable layout primitives**: Frame, Tree, StatusList, Bar, KeyVal,
  Summary. Five cells of the reuse matrix are deliberately empty, and each
  hole has a stated reason. It was stated as seven for three passes, with
  Elision among them; Elision owns no alignment, no wrapping and no tier
  fallback, so it is a molecule. Every component still owns one, which is a
  composition relationship rather than peerage.
- **Eight further components for the surfaces that do not stream**:
  HealthCheck, InventoryGroup, ResolvedPlan, ConfigLocation, StepBoard,
  UsageBlock, ReplTurn, Envelope. Each must name a property the seven
  primitives lack; `status.report` adds none at all, which is the strongest
  available evidence that the primitive set was sized correctly rather than
  fitted to the streaming views it was derived from.
- **Capability tiers 0 to 3 with a floor rule**: a component may get plainer
  as the tier drops and may never become ambiguous. **Redraw and colour are
  independent axes**: `isatty` governs the pinned region, `NO_COLOR`/`TERM`
  govern colour. CI is therefore Tier 1 (no redraw, yes colour), not Tier 0.
- **Seventeen named views**, named for the invocation and conditions that
  produce them, with a feature map proving that every flag adds a row or a
  column and never a layout. Eight of the seventeen are the streaming views
  specified first; the other nine (`pipeline.tty`, `pipeline.ci`,
  `status.report`, `doctor.report`, `inventory.list`, `plan.dry`,
  `help.usage`, `machine.json`, `session.repl`) cover the hundred-odd
  invocations that stream nothing and had no vocabulary at all. A usage error
  is a **variant** of `report.failure`, not an eighteenth view, because the
  only difference is that the frame spans argv rather than a file.
- **Four prohibitions on state surfaces**, each written against measured
  behaviour rather than taste: a user-facing failure never names xi's own
  source; absence is an empty result with exit 0, not an error; a remedy
  belongs to the finding, not to the row; a printed value is one the operator
  could type.
- **A pinned live region** using the synchronised-output technique, with four
  non-optional safeguards: partial-line grace, resize retry, height
  anchoring, and permanent retirement when the terminal is too narrow.
- **One frame grammar for located evidence**: the rustc gutter (`-->`,
  `:::`, `|`, `=`). **No surface draws a four-sided box.** Only the top edge
  of a live region is real; the sides belong to the terminal and the bottom
  moves every frame.
- **A duration history cache** keyed by `(pname, system, builder)`, never by
  derivation path, because a `.drv` hash covers every input and so changes on
  exactly the rebuilds worth comparing. It supplies both the expected
  duration a live row needs and the regression delta a report prints.
- **A bar requires a measured total.** Nix reports no progress inside a
  build, so a per-derivation progress bar has no denominator and is removed;
  a build gets `18s` and `~2m10s` side by side instead. Bytes are measured,
  so transfers keep their bar.
- **A stepping debugger session**, `(derivation, phase)` as a cursor, built
  on the fact that `source $stdenv/setup` makes every phase a callable bash
  function.

## Capabilities

### New Capabilities

- `xi-output-tokens`: the three layers, the ink/space/measure/motion/glyph
  families, the two namespaces, the colour decision, and the tier detection
  cascade.
- `xi-output-components`: the seven primitives, their composition rules, and
  the reuse matrix with its justified holes.
- `xi-output-views`: the eight named views, the feature map, and the
  independence of redraw from colour.
- `xi-output-live`: the pinned region, its commit protocol, and its four
  safeguards.
- `xi-output-diagnostics`: the gutter grammar, location rewriting with the
  store path always shown, and applicability-tagged remedies.
- `xi-nixlog-model`: `internal-json` as typed values, including the two
  numbering spaces and the observed field layouts.
- `xi-output-timings`: the duration history cache, its key, its suppression
  rules, and the measured-versus-predicted spelling rule.
- `xi-output-debug`: the stepping session, its cursor, and its config.
- `xi-output-state`: the four non-streaming views (`status.report`,
  `doctor.report`, `inventory.list`, `plan.dry`) and the four prohibitions
  above, each with the measured behaviour it replaces.
- `xi-output-reference`: `xi help` working at all, the usage error in xi's own
  frame, examples above the flag list, the `xi.agent/v1` envelope as the one
  machine schema, and the repl turn's typed kind.
- `xi-output-architecture`: the facade, the inverted dependency, and the gate
  that keeps them. A consumer emits a view model and never formatted bytes;
  `xi-view` is the only UI crate it may name; every terminal, colour, width,
  prompt and progress dependency lives below the facade; composition happens
  once, at the binary's root.

### Related Capabilities (unchanged)

- `xi-sources-observability`: already merged into `openspec/specs/`. This
  change does not alter it; the new renderer is a consumer of structured
  events, not a replacement for the observability surface.
- `xi-binary-cache`: `xi-output-live`'s cache band renders what that
  capability pushes and pulls. No schema of its own is touched here.
- `xi-push-target-pull`, `xi-deploy-unified-verb`: the deploy view renders
  their phases. The flags and their precedence ladders are theirs; only the
  rendering is specified here.

## Impact

- **Affected code**:
  - `crates/xi/src/proxy.rs`: stops piping to `nom`. This is the behavioural
    centre of the change.
  - New `crates/xi-tokens`: no dependencies. Palette, intention, component,
    plus the tier detection cascade in one place so no renderer invents its
    own.
  - New `crates/xi-ui`: depends on tokens. Layout primitives with no opinion
    about nix. Prose wrapping measured in **display columns, never bytes**.
    Also home to the eight state and reference components, because each is a
    shape over data another crate already computed.
  - `crates/xi/src/main.rs` and every `thiserror`/`eyre` site: the error
    reporter stops printing `Location: crates/…`. This is the single
    highest-reach fix in the change, because it is the same reporter on every
    one of the 131 invocations.
  - `crates/xi/src/cli.rs`: re-enable clap's `help` subcommand and route parse
    errors through `report.failure · usage`.
  - New `crates/xi-live`: the pinned-block terminal. Owns the commit
    protocol and the safeguards, so nothing above it knows how a terminal
    scrolls.
  - New `crates/xi-nixlog`: no dependencies. The `@nix {…}` stream as typed
    values plus the activity graph it implies. Replaces nom.
  - New `crates/xi-timings`: the duration history. The only crate that writes
    outside the store, and deliberately failure-tolerant.
  - New `crates/xi-diagnostic`, `crates/xi-failure`, `crates/xi-remedy`,
    `crates/xi-view`: the diagnostic components, the failure model, remedies,
    and the `Renderer` trait with Line/Tui/Json/Plain implementations.
  - `crates/xi-deploy/src/unified_args.rs`: no flag changes, but the deploy
    view consumes `PushMode`/`CopyVia`/`remote_build` as already resolved by
    `effective_mode`.
- **Coordination**: none outside this repo.
- **Breaking?**: **Yes, for anyone parsing xi's stdout.** The `Json` renderer
  exists so that machine consumers have a stable target rather than
  screen-scraping, and `Plain` produces byte-identical text with no ANSI,
  which is how golden tests stay stable and `NO_COLOR` costs nothing.
  `--no-nom` becomes a no-op rather than an error.
- **Migration**: `nom` stays available behind a flag for one release so an
  operator who prefers it is not stranded while the new renderer settles.

## Success Criteria

- **SC-ODS-001**: Across the 39 failing corpus cases, xi's own output is
  **not more** total lines than stock nix's, against today's 5.8x.
- **SC-ODS-002**: No failure prints its error text more than once.
- **SC-ODS-003**: For every corpus case whose flakeref form permits it, the
  printed location is a path that opens in an editor, **and** the store path
  is printed beneath it. Both, every time, never one or the other.
- **SC-ODS-004**: The cause is the first thing printed, not the last.
- **SC-ODS-005**: A parser fed the corpus distinguishes a build start from a
  progress result, both spelled `type=105`, with no merged activities.
- **SC-ODS-006**: Every component renders non-empty, unambiguous output at
  Tier 0, and no component renders identically at Tier 0 and Tier 3 unless
  its tier difference is a hyperlink rather than characters.
- **SC-ODS-007**: With `isatty` false and `NO_COLOR` unset, output is
  append-only **and coloured**.
- **SC-ODS-008**: No console line exceeds 100 display columns at any tier.
- **SC-ODS-009**: No Wide or Fullwidth glyph appears in any aligned surface.
- **SC-ODS-010**: A bar is drawn only where a total was reported by nix; no
  bar is drawn for a build's duration.
- **SC-ODS-011**: A timing delta is printed only when it clears both
  `[timing] min_ratio` and `[timing] min_delta`, and is suppressed entirely
  when the recorded concurrency differs from the current run's.
- **SC-ODS-012**: A measured duration, a predicted one, and a delta are
  always distinguishable by spelling alone, with no colour.
- **SC-ODS-013**: A live region that cannot render correctly (terminal too
  narrow, or ambiguous-width doubling detected) retires itself and falls back
  to append-only, rather than drawing a misaligned block.
- **SC-ODS-014**: The `Plain` renderer's output is byte-identical across runs
  for a fixed input, so golden tests do not flake.
- **SC-ODS-015**: `harness/cli_probe.sh` reports **zero** invocations printing
  a `crates/<name>/src/` path, against today's seven of seven failures. A
  deliberate panic is the only exception, and is labelled as a bug in xi.
- **SC-ODS-016**: Every invocation that asks about things which do not exist
  exits **0** with an empty result. `xi vm list` in a VM-less flake is the
  acceptance case.
- **SC-ODS-017**: No remedy string appears more than once in any single
  invocation's output. `xi doctor` on the xi flake, which prints `xi update`
  seven times today, is the acceptance case.
- **SC-ODS-018**: No output contains a Rust type or variant name. `xi deploy
  -n` printing `SystemManager` or `refuse (NotAdopted)` is the acceptance
  case, and the resolved spellings match the flags that select them.
- **SC-ODS-019**: `xi help` and `xi --help` both exit 0 and print the same
  page, and `xi help <cmd>` matches `xi <cmd> --help`.
- **SC-ODS-020**: Every one of the 131 invocations maps to exactly one of the
  seventeen views. An invocation mapping to none is a specification gap, not a
  licence for a new layout.
- **SC-ODS-021**: A `machine.json` envelope is byte-identical with stdout a
  tty, a pipe and a file, and with `NO_COLOR` set and unset, and its `schema`
  reads `xi.agent/v1` rather than a second schema invented for this change.
- **SC-ODS-022**: `xi deploy -n` exits non-zero when the plan it resolves
  would refuse to run.
- **SC-ODS-023**: No renderer names an intention or a primitive at a call
  site. Every atomic value resolves its ink through a subcomponent, enforced
  at the type level so the alternative does not compile.
- **SC-ODS-024**: A measured duration, wherever it appears, resolves one
  intention. The acceptance test is the corpus: across every rendering, the
  set of inks a measured duration wears has size 1, against 7 in the
  reference document before this change.
- **SC-ODS-025**: Every glyph any surface prints has an entry in the glyph
  table, and every entry is still printed by some surface.

## Open Questions

1. The corpus proves the substitution event channel's **shape** but not its
   **volume**: each cache case substitutes exactly one path, so nothing
   observes contention between transfers, their ordering, or a stall among
   many. The cache band's concurrency behaviour rests on the same
   per-activity-id model and is unverified. A multi-path case is needed
   before `xi-output-live`'s transfer rows can be called settled.
2. `measure.live` is 63 columns because that is the widest row the live
   components currently produce, re-checked by `audit_measure.py`. It is a
   measurement of today's components, so adding a component can move it.
   Should it be a hard token the components are held to, or a derived value
   recomputed per release? Leaning toward the former with the checker as the
   gate, but the first component that genuinely needs 70 columns settles it.
3. The reuse matrix's `Frame` row is empty for live surfaces because a
   located diagnostic inside a region that redraws every 100ms is a
   contradiction. If a live surface ever genuinely needs to show a location
   (a stalled transfer naming its narinfo URL, say), that hole becomes a
   decision rather than a reasoned absence.
4. `nom` staying behind a flag for one release assumes the flag can be
   honoured once `proxy.rs` no longer pipes. Confirm that keeping both paths
   alive does not force the old double-rendering back in for the flag's
   lifetime; if it does, a clean break is better than a flag that reintroduces
   the defect this change exists to remove.

   **Resolved: clean break, with a named retention.** The assumption does not
   hold. `nom` is the exclusive reader of the piped `internal-json` stream at
   all five pipe sites, and the workspace already pays for that with a second
   ssh round trip whose own comment says so. Its whole CLI is three flags and
   none of them makes it render less. A tee is the double rendering by
   definition and is strictly worse than today, because two processes would
   redraw one terminal. The only workable reading of the flag is "nom instead
   of xi's live view", which voids SC-ODS-001, SC-ODS-002, SC-ODS-008 and
   SC-ODS-025 along with the zero-box and glyph-table requirements, so it is
   not a flag over one product but two unverifiable ones. The retention is the
   third option the question did not list: nom stays on PATH as an
   operator-invoked tool, out of xi's pipeline, so nobody loses the tool and
   xi stops competing with it for one terminal. Task 10 drops the flag.
   Evidence and the five pipe sites: `decision-nom.md`.
5. `xi.agent/v1` is today the schema of seven `xi agent` subcommands. The
   `Json` renderer widens it to every command that accepts `--json`, which
   adds `command` values without changing the envelope's shape. Decide whether
   that is a `v1` extension or needs `v2`. Leaning toward `v1`, because a
   consumer keying on `command` already has to tolerate values it does not
   know, but anything that parses `data` positionally per command would
   disagree, and that should be checked against `xi agent install`'s
   consumers before the first release that widens it.

   **Resolved: `v1` extension. No `v2`.** The rule that decides it: an
   extension may add members, and may add values to a field whose domain was
   published as open, and MUST NOT change the meaning, the requiredness or
   the type of a member for a `command` value that already exists. Widening
   adds `command` values and adds `data` shapes reachable only through those
   new values, so it touches none of the seven that exist and no `v1`
   consumer can observe a changed field. The bump is not merely unnecessary,
   it would be counterproductive: a `v2` carrying the same shape forces every
   consumer to hold two parsers that differ in nothing. The decision is
   conditional on obligations placed on task 9.2, two of which prevent a
   widening that would genuinely require `v2`; whoever picks up 9.2 must read
   them before widening anything. Evidence and the consumer search:
   `decision-agent-envelope.md`.
6. Of the eight components added for the non-streaming surfaces, `ReplTurn`
   is the one with no corpus behind it: the repl is Phase 0 and the typed
   classification it returns has not been captured across a range of
   expressions the way the nix log stream has. The component is specified from
   one observed shape, so a capture pass over the daemon's `ExprEval`
   responses should land before it is called settled.
