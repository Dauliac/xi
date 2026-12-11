# Design

## The four section 1 artifacts

Section 1's work is recorded in its own files rather than folded into this one,
because the evidence behind each conclusion is longer than the conclusion and
stays useful next to it:

- `cross-links.md` tabulates every value this change's views borrow from
  `xi-sources-observability`, `xi-binary-cache`, `xi-deploy-unified-verb` and
  `xi-push-target-pull`, spelled as its owning change spells it, and tests the
  claim "none of their schemas change here" rather than repeating it. **The
  claim is false for three rows**, all added fields rather than widened or
  renamed ones. It also settles whether the cache band may draw a Bar.
- `decision-nom.md` resolves open question 4 as a clean break.
- `decision-agent-envelope.md` resolves open question 5 as a `v1` extension.
- `invocation-map.md` maps all 131 invocations to seventeen views and names the
  holes, with a proposed absorption for each.
- `substitution-evidence.md` records the measured cache channel across the three
  substitution cases, including the one finding a single-path capture
  structurally cannot produce, and states the stall that is still unobserved.

## Where the evidence comes from

Every number in `proposal.md` is reproducible from `lab/nix-error-dx/`:

```bash
bash harness/run.sh                                  # 41 flake cases
XI_LAB_SUBSTITUTER=https://cache.nixos.org \
  bash harness/run.sh s02                            # the cache cases
python3 harness/analyze.py                           # the failure statistics
python3 harness/subcheck.py                          # the substitution channel
```

The second evidence base, added after the first pass turned out to cover only
the streaming surfaces, measures xi's own output rather than nix's. Run from the
repo root, which has to be a flake because several probes default to the current
directory:

```bash
XI=target/debug/xi python3 lab/nix-error-dx/harness/cli_harvest.py \
    lab/nix-error-dx/logs/_help-tree.txt     # 131 invocations, recursively
XI=target/debug/xi bash lab/nix-error-dx/harness/cli_probe.sh \
    lab/nix-error-dx/logs/_cli               # 21 read-only invocations
```

`cli_probe.sh` counts the crate-path leak mechanically and prints the tally, so
SC-ODS-015 is a gate rather than an observation.

The rendering decisions, and the reasoning behind the rejected alternatives, are
in `lab/nix-error-dx/design/xi-design-system.html`, held to fifteen checkers
(`design/README.md` lists what each one catches). The findings are in
`lab/nix-error-dx/ANALYSIS.md` as F1 to F10.

## The decision that shapes everything else: own the model

xi can forward bytes or it can own a model. It cannot do a little of both, which
is what today's double rendering actually is. Owning the model means `xi-nixlog`
deserialises the stream into typed values and every renderer works from those
values, never from text.

The consequence worth stating up front: **this is a one-way door for stdout.**
Anything parsing xi's human output breaks. That is why `Json` is specified in
the same change rather than deferred, so there is a stable target to move to on
the same day the human output changes.

## The first pass specified fifteen invocations out of 131

Worth stating plainly, because it shaped everything that follows. The view set
was derived from the failure corpus, the corpus is a set of broken builds, and
so every view in the first pass was a view of a build: `build`, `cache.push`,
`deploy`, the failure report, the debug session. That is roughly fifteen
invocations. The CLI exposes 131.

The other hundred-odd answer a question about settled state, print a reference
surface, or emit machine output. They were not judged and found adequate; they
were never looked at. The audit in `proposal.md` is what looking at them found,
and the four defects it names are consistent across all of them precisely
because no vocabulary governed any of them.

**The consequence for sequencing is the useful part.** `status.report`,
`inventory.list`, `doctor.report`, `plan.dry` and `help.usage` read xi's own
data structures. They need `xi-tokens` and `xi-ui` and nothing else: no
`xi-nixlog`, no activity graph, no live region, no timing cache. So they can
ship before the parser exists, and they cover the large majority of invocations.
Ordering the work by `xi-nixlog` first, as an earlier draft of `tasks.md` did,
orders it by how interesting the work is rather than by what it unblocks.

The two cheapest items are cheaper still and are not design work at all:
deleting the `Location: crates/…` footer from the error reporter is one change
at one site that reaches all 131 invocations, and re-enabling clap's `help`
subcommand is one line.

## Strip first, then build

The temptation is to add the new layer alongside the old decoration and migrate
call site by call site. That produces exactly the state this change exists to
end: two renderings of the same thing, which is the defect already costing 5.8x
the output volume.

So everything aesthetic comes out first, and the surface it comes out of was
counted rather than estimated:

| what                          | count    | spread    |
| ----------------------------- | -------- | --------- |
| yansi styling call sites      | 254      | 27 files  |
| direct `println!`/`eprintln!` | 384      | 47 files  |
| non-ASCII glyph literals      | 63 lines | 20 files  |
| `yansi`                       | -        | 8 crates  |
| `inquire` prompts             | -        | 7 crates  |
| `indicatif` bars              | 4        | 2 crates  |
| `color-eyre` configured       | -        | 16 crates |

The first three were restated once, after the gate of task 14.1 measured what
had been hand counted as 249/26, 395/48 and 450 lines. The yansi figure rose
because the hand count matched `.method(` only and missed the UFCS spelling; the
stream figure fell because `xtask`'s own reporter, doc-comment mentions and
`#[cfg(test)]` sites are not operator-facing call sites; and 63 is not a
corrected 450 but a different quantity, the string-and-char-literal subset of
it. The 450 is lines carrying a non-ASCII character anywhere, comments included:
the gate still reports it and deliberately never ratchets it. Task 14.5 is sized
by the 63. Section 14 of `tasks.md` states each difference in full.

**Output is deliberately monochrome in between.** That reads like a regression
and is not one: `Plain` is the renderer specified first regardless,
byte-identical for fixed input, and it is what the golden tests run against.
Stripping to plain produces that baseline early instead of late, and every
rendering task afterwards is a diff against a recorded `logs/_cli-plain/` rather
than against a memory of how it used to look.

Three of the four `indicatif` bars are deleted rather than ported, because they
have no measured denominator. A fabricated fill is the defect `Bar` exists to
prevent, so porting one would carry the defect across the boundary on day one.

## Why the boundary is a dependency edge and not a convention

A layering rule that lives in a style guide is a preference, and this document
has now been wrong about that twice: the token rule was prose for three passes
and the page broke it in 260 places, and the composition rule was prose for
three passes and `⏸ 24 deps remain` sat at the wrong level the whole time. Both
only became real when a checker could fail.

The same argument applies one level up. "Consumers should not choose colours" is
a sentence; **a consumer that cannot name a colour** is a dependency graph. So:

```
consumers:  xi-core  xi-deploy  xi-flake  xi-nixos  xi-home  ...
                │
                │ depend on, and on nothing else in the UI
                ▼
         ┌──────────────────────┐
         │  xi-view  (facade)   │   view models + the Renderer trait
         │  no colour crate     │   no terminal, width or prompt crate
         └──────────────────────┘
                ▲
                │ implement it
      xi-ui   xi-tokens   xi-live
```

Both sides point at the middle. That is the whole of the inversion, and three
properties fall out of it that a convention cannot give:

- **A consumer cannot name a colour**, because the type it returns has no field
  a colour could go in. The rule stops being something to remember.
- **Adding a renderer touches no consumer.** `Json` and `Plain` are not special
  cases bolted on; they are two more implementors, which is why the stdout break
  can ship with a stable machine target on the same day.
- **A consumer's test needs no terminal.** It builds a model and renders it with
  `Plain`. No environment variable, no tty, no global.

The last one is the reason the facade may not depend on a renderer. A facade
that re-exports its implementation is not a boundary, it is a longer import
path, and the test would drag a terminal in through the back door.

**Composition happens once**, at the binary's entry point, where the capability
cascade has already decided the tier, the colour and the stream. A global
renderer in a library is that composition root smuggled downward, and it makes
the boundary untestable while looking tidy, which is the worst combination
available.

What the gate can and cannot see is stated rather than left to be discovered.
Manifest edges and dependency placement are checkable exactly. A glyph literal
inside a format string is not a manifest fact, so it is checked by source scan,
and the gate prints which class it checked how.

## The layering rule was prose, and prose did not hold it

The three-layer rule has been in this design from the first draft: a view names
a component, a component names exactly one intention, only the intention layer
resolves a primitive. It was never enforced, and the reference document broke it
in **166 places**, every one of them by writing the ink straight into the line
rather than naming what the value was.

The cost is measurable, and it is not aesthetic:

| atom                 | occurrences | distinct inks                 |
| -------------------- | ----------- | ----------------------------- |
| a measured duration  | 145         | **7**                         |
| an origin            | 52          | 4, of which 2 carried meaning |
| a bar cell           | 38          | 5, of which 3 carried meaning |
| a predicted duration | 16          | **2**                         |
| a git rev            | 10          | **5**                         |

Some of those splits were meaning: a delta that is good news should not be inked
like one that is bad news. The rest was drift, which is simply what happens when
every call site picks for itself. A git rev wore the success intention in three
places, quietly claiming a clean tree.

So the atoms are now named. Ten subcomponents, each bound to exactly one
intention, each listed in the document so a reader can look one up, and
`audit_subcomponents.py` rejecting any value that names an ink directly. The
rule did not change; it became checkable.

Two decisions inside that are worth stating, because both went against the
majority of the existing usage:

- **A predicted duration resolves the same intention as a measured one.** The
  page's own rule is that the two never share a _spelling_, and the `~` is what
  carries it. Dimming the prediction as well would encode one distinction on two
  channels, which is exactly the error the glyph rule already forbids, and it
  breaks when either channel is stripped.
- **An emphasised duration loses its emphasis rather than keeping a second
  ink.** `BuildTimeline` inked the actual duration brighter than the median
  beside it. The word `median` already carries that, so the ink was redundant.
  If the column genuinely needs weight, that is a decision the component makes
  once, not one each call site makes for itself.

The rewrite was mechanical and its safety property is worth copying: markup may
move between layers, but **not one rendered character may change**.
`text_fingerprint.py` hashes every console block at every tier before and after.
All 380 renderings were byte-identical across the 166-span rewrite, which is
what makes the change reviewable at all.

## Why a config file carries a rung and not a store path

`StorePath`'s rule is that a location always prints both the actionable path and
the store path. Applying it to `.xi.toml` looked at first like an oversight to
fix, and it is the opposite.

A file evaluated through the store has a store identity, and that identity is
the ground truth because it survives a rebuild. A file xi reads from the
filesystem has none. Printing one would mean inventing it, which is the same
fabrication the always-both rule exists to prevent, pointed the other way.

What an operator actually needs for `.xi.toml`, `nix.conf` or
`bootstrap-receipt.json` is which **rung** supplied the value, because that is
what tells them which file to edit. So `ConfigLocation` carries the rung, and
`audit_locations.py` is scoped to store-evaluated files with the exemption
anchored on the location target rather than on any mention of the filename, so a
`.xi.toml` that genuinely was copied into the store is still held to the rule.

## Why the parse target needs a spec at all

`type` is numbered in two spaces. Observed in the corpus:

| Event                    | Is                                      | Payload, as observed                                           |
| ------------------------ | --------------------------------------- | -------------------------------------------------------------- |
| `start type=105`         | one build                               | `fields[0]` drv path, **`fields[1]` machine, empty for local** |
| `start type=102/103/104` | aggregates: realise, copy-paths, builds | empty text, used as a parent id                                |
| `start type=0`           | unclassified                            | the description is prose in `text`                             |
| `result type=101`        | one build log line                      | `fields[0]` the line                                           |
| `result type=104`        | phase change                            | `fields[0]` the phase name                                     |
| `result type=105`        | progress on an activity                 | `fields` = done, expected, running, failed                     |
| `result type=106`        | expected count per activity kind        | `fields` = activity kind, expected                             |

Counted: 2 049 log lines, 106 progress results, 106 expectation results, 10
build starts.

`fields[1]` on a build start being the machine is the whole reason the origin
column is **read, not inferred**. Every build in the corpus reports it empty,
because the lab builds locally.

### The substitution channel has three denominators at once

From `s02-substitute-remote`, one path substituted from `cache.nixos.org`:

| activity id | kind | unit                             | reaches   |
| ----------- | ---- | -------------------------------- | --------- |
| `…9351`     | 101  | bytes, compressed on the wire    | 1 189 356 |
| `…9350`     | 100  | bytes, uncompressed in the store | 1 189 320 |
| `…9349`     | 103  | paths                            | 1         |

Keyed per id, `done` never exceeds `expected`. Merged across ids it appears to,
because the compressed total is larger than the uncompressed one. The first
analysis pass made exactly that mistake and reported a spurious overflow, which
is why `subcheck.py` now reports per id and why the spec says a bar binds to one
activity id.

Two more traps the corpus exposed:

- **`resSetExpected` names a kind in its payload but arrives on the aggregate's
  id.** In both cache cases the expectation for kind 100 arrives on the kind-103
  activity. Attaching the total to "the activity whose kind this is" attaches it
  to the wrong row.
- **A `file://` cache emits no file-transfer activity at all.** Only `https://`
  populates kind 101. A transfer display tested against a local cache is never
  exercised and looks correct the whole time.

## Why the history cache cannot be keyed by derivation path

A `.drv` hash covers every input, so it changes on exactly the rebuilds worth
comparing. Keying history by store path yields a store whose hit rate equals the
rate at which you did not need it.

`(pname, system, builder)` instead. `system` because an aarch64 build is not a
comparison for an x86_64 one. `builder` because comparing a laptop against a
64-core remote builder produces a delta that is entirely about the hardware, and
it comes free from `fields[1]`.

Concurrency is recorded alongside but is **not** part of the key: a derivation
built at `max-jobs 16` contends for cores against fifteen siblings and is
legitimately slower. When the recorded concurrency differs the delta is
suppressed and the previous duration shown bare, because a comparison that is
not valid is worth less than saying so.

## Why a build has no progress bar

An earlier draft drew `████████░░░░` against each running derivation. That bar
had no denominator: nix reports no progress inside a build, only log lines and
phase changes, so any fill was fabricated, and a fabricated fill is worse than
none because it invites estimation.

The rule: **a bar requires a measured total, a prediction gets a number.** Bytes
are measured. A duration is predicted from history, so it is rendered `18s` and
`~2m10s` side by side. The freed thirteen columns are what made room for the
expected duration in the first place.

This generalises into a spelling rule, because a prediction rendered in the same
ink as a measurement is a lie by typography: measured is bare (`1m04s`),
predicted carries `~`, a delta carries an arrow and a sign.

## Why redraw and colour are independent

A pipe is not a monochrome terminal. GitHub Actions and GitLab both render ANSI
colour in logs captured from a process that is not a tty. Conflating the two
axes would strip colour from exactly the surface where a human most needs to
find one failure in ten thousand lines.

| Question          | Decided by                                | Governs               |
| ----------------- | ----------------------------------------- | --------------------- |
| May I redraw?     | `isatty(stderr)`, and tier 2 or better    | the pinned region     |
| May I use colour? | `NO_COLOR`, `CLICOLOR_FORCE`, `TERM=dumb` | every intention token |

## Why there is no four-sided box

Box chrome survived two drafts on the theory that a redrawn block has an edge.
Laying the live surfaces out properly showed that only the **top** edge is real:
the sides belong to the terminal and the bottom moves every frame. A border also
forces a decision about what to do at 70 columns that a seam simply does not
have.

So a tty view opens its pinned region with one rule and divides it with named
seams; a CI view has no pinned region and uses seams only as separators.
`audit_frames.py` expects zero boxes anywhere.

## The display-width rule, restated

An earlier version said ambiguous-width glyphs may begin a line and never sit in
an aligned column. `audit_width.py` was written to enforce it and found **1 423
violations in the design document alone**, because `─`, `│`, `└`, `█` and `·`
are every one of them ambiguous. A rule nothing can follow is not a standard.

- **Forbidden: Wide and Fullwidth.** Two cells under every configuration, so one
  in an aligned column is wrong everywhere. Measured: zero.
- **Permitted under one declared dependency: Ambiguous.** One cell under a Latin
  locale, two under an East Asian locale configured for double-width ambiguity.
  Not a per-glyph decision, because in that mode every box-drawing character
  doubles at once. One capability requirement, declared once, with the live
  region's existing retirement path as the response.

## Alternatives considered and rejected

- **Keep nom, wrap it.** Rejected: nom owns the rendering, so every decision in
  this change would become a patch to someone else's layout, and the
  double-printing is a consequence of not owning the model rather than a bug to
  patch out.
- **A single progress percentage for a fleet deploy.** Rejected: the lanes have
  different units (derivations, bytes, steps), the build work is shared across
  hosts so there is no per-host build fraction to average, and a combined number
  cannot answer the only question a deploy raises, which is whether the operator
  can walk away.
- **A host-major matrix including a build column.** Rejected for the same
  reason: writing `38/142` on five host rows repeats the same derivations five
  times and implies per-host building that is not happening. Build becomes a
  band above the table; the table holds only what is genuinely per host.
- **Two bordered lanes for copy and activate.** Rejected: a host past copying
  appears in both, so comparing two hosts means finding each of them twice. Both
  phases are per host over the same ordered set, which is one table with two
  columns.
- **Depth-layered build display.** Rejected: a derivation's depth is relative to
  whichever root you measure from, so it is not a fact about the derivation, and
  no operator acts differently on learning it.
- **Per-target progress bars in a multi-target build.** Rejected: closures
  overlap, so a count may overlap honestly but a bar implies a partition that
  does not exist.
- **One `state.report` view instead of four.** Rejected, and the separating
  question is what a _second row_ means. In `status.report` a second row is
  another attribute of one subject, so the rows are a record in schema order. In
  `doctor.report` it is another finding, so they sort by severity and carry a
  tally. In `inventory.list` it is another thing, so they group by kind and the
  count is the point. In `plan.dry` it is another decision, so every row owes a
  provenance column the other three have no use for. Sort order, tally,
  grouping, provenance: each needs exactly one and none of the others, so
  merging any two produces a column that is empty half the time, which is the
  test the feature map already applies to flags.
- **A `usage.error` view of its own.** Rejected: it is `report.failure` with the
  frame spanning argv instead of a file. Every component it needs already exists
  for nix's failures; none of them was reachable from the argument parser, which
  is a wiring problem and not a layout problem.
- **A separate crate for the state components.** Rejected: HealthCheck,
  InventoryGroup and ResolvedPlan are shapes over data `xi-flake`, `xi-core` and
  the config cascade already compute. They belong in `xi-ui` with the other
  layout primitives, and putting them elsewhere would make the crate boundary
  follow the subject matter rather than the layer.
- **A second machine schema for the `Json` renderer.** Rejected: `xi agent`
  already emits `xi.agent/v1` across seven subcommands, and a consumer facing
  two xi envelopes has to detect which one it got. The renderer adopts the
  existing schema, which is also what makes the stdout break survivable for
  anything already parsing xi. See open question 5 on whether widening it needs
  a version bump.

## Risks

- **The one-way door on stdout.** Mitigated by shipping `Json` in the same
  change and keeping `nom` behind a flag for one release, subject to open
  question 4.
- **The timing cache is state outside the store.** Mitigated by making it
  failure-tolerant by design: a missing or corrupt history degrades every
  prediction to silence, never to a wrong number.
- **Fifteen checkers encode the design document, not the implementation.** They
  prove the specification is self-consistent, which is not the same as proving
  the renderer obeys it. The crate-level work needs its own golden tests against
  the corpus, which is what the `Plain` renderer exists for.
