# Cross-links: what this change renders, and whose data it is

Task 1.2. Four other changes own data this change's views draw. This file names
each borrowed value the way its owning change spells it, names the view or
component that renders it, and then tests the proposal's "Related Capabilities
(unchanged)" claim rather than restating it. A borrowed value that cannot be
rendered without widening or renaming a field is recorded here as a finding, and
where one exists the claim is stated as false for that row.

The test applied throughout is the one the owning change would have to pass:
could the next person editing that change learn, from its own files or from this
one, that a view depends on the field they are about to move. Everything below
was read out of the committed specs and out of `crates/` as of this change's
branch. Nothing was compiled, because eleven concurrent crate rewrites are in
flight; every claim about code is a claim about what the source says, not about
observed behaviour.

## 1. xi-sources-observability (merged into `openspec/specs/`)

Merged, so its spec is at `openspec/specs/xi-sources-observability/spec.md` and
is the living contract rather than a proposal. Twelve of the 131 invocations
(`lab/nix-error-dx/logs/_help-tree.txt`) are its surfaces: four scopes (`os`,
`home`, `darwin`, `system`) times `sources log`, `sources log tail` and
`sources events`.

| Spelled, in that change                                                                                                                                             | Rendered by, in this change                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `xi.sources.tick` root span fields `sources_id`, `remote`, `actor_name`, `outcome`, `duration_ms`                                                                   | `status.report` KeyVal, one block, `outcome` through Outcome and `duration_ms` through `DurationMeasured`                                     |
| phase span fields `phase`, `outcome`, `duration_ms`, `old_sha`, `new_sha`                                                                                           | `status.report` StatusList, one row per phase, the glyph and the severity word from `outcome`                                                 |
| `Phase` = `Fetch`, `Verify`, `Resolve`, `Build`, `Activate`, `Hook`, with `FULL_TICK` the first five in order (`crates/xi-sources-observability/src/fields.rs:114`) | the StatusList row names, in `FULL_TICK` order, with `Hook` present only when it ran                                                          |
| `EventKind` = `fetch`, `advance`, `verify`, `build`, `activate`, `hook`, `lock-wait` (`crates/xi-core/src/sources/events.rs:60`)                                    | `inventory.list`, grouped by kind, because a second row of `xi sources events` is another thing rather than another attribute of one subject  |
| `EventRecord` fields `ts`, `kind`, `sources_id`, `remote`, `outcome`, `old_sha`, `new_sha`, `duration_ms`, `message`                                                | the `inventory.list` row columns; `message` is the only free-text cell, so it is the one the measure wraps                                    |
| `EventsResponse { schema_version, events }`                                                                                                                         | `machine.json`, as the Envelope's `data`; see finding 2                                                                                       |
| the nine Prometheus metric names, plus `xi_sources_otlp_export_failures_total`                                                                                      | nothing. The exporter is a machine surface with its own text-exposition format, and no view of this change draws it                           |
| `/healthz`'s reason strings `last-tick-failed` and `stale-lock`                                                                                                     | nothing directly. Both are already spellings an operator could type, so a later `doctor.report` folding them passes `Spelling::new` unchanged |

**The claim, verified.** No field above needs widening or renaming to be
rendered. Every outcome is already a closed three-value enumeration (`ok`,
`degraded`, `failed`) that maps onto Outcome without inventing a fourth, every
duration is already an integer count of milliseconds, and the field vocabulary
is explicitly closed by that change's own first requirement, which is what makes
a StatusList over it safe: a capability wanting to record something outside the
vocabulary records an event instead, so the set of columns cannot grow
underneath the view.

**Finding 1, two phase vocabularies that overlap without matching.** `Phase` has
six values and `EventKind` has seven, and they are not the same set: `Phase` has
`Resolve`, which `EventKind` does not, and `EventKind` has `advance` and
`lock-wait`, which `Phase` does not. A renderer treating them as one vocabulary
invents rows nobody defined. This is not a schema change in either direction, it
is a constraint on task 4.4: the glyph-to-intention table must declare which of
the two sets it covers, and the "complete in both directions" check must run
against that set rather than against the union. Both sets are already kebab-case
on the wire, so neither needs an `as_str` added for a view to print it.

**Finding 2, two machine envelopes, and only one nesting keeps both specs
true.** This change's `xi-output-reference` makes `xi.agent/v1` the one machine
schema, and design.md rejects "a second machine schema for the `Json` renderer"
outright. The merged observability spec requires that an events query print "a
two-row envelope: a schema version header followed by body rows". Those are
different objects. `xi.agent/v1` is
`{schema, command, generated, duration_ms, data, errors, warnings}`
(`crates/xi-agent/src/schema.rs:13`), while the events reply is
`EventsResponse { schema_version: u32, events: Vec<EventRecord> }` carrying
`SOURCES_SCHEMA_VERSION = 1` (`crates/xi-core/src/sources.rs:758`). The only
reading that satisfies both is nesting: `machine.json` emits the `xi.agent/v1`
Envelope with `data` set to the whole `EventsResponse`, so the inner
`schema_version` is still present and still the header the merged requirement
asks for. Replacing the inner envelope would break a merged requirement, which
this change has no mandate to do. Note that the `--json` flag's help text on
`xi <scope> sources events` already reads "Emit the house JSON envelope", and
"the house envelope" means `SOURCES_SCHEMA_VERSION` there and `xi.agent/v1` in
`xi agent`, so the phrase is ambiguous in the CLI today. Task 1.4 (open
question 5) is where that gets settled, and the nesting above is what makes it a
`v1` widening rather than a `v2`. Task 1.4's own artifact,
`decision-agent-envelope.md`, reaches the same conclusion independently and is
the authority on the version question; this entry records only the dependency,
which is that `machine.json` over `xi sources events` is the one place where a
merged capability's envelope ends up inside this change's.

**What breaks if that change moves.** Renaming any of the five tick-span fields
or the nine event-record fields changes `status.report`'s label column and
`inventory.list`'s header row, both golden-tested by task 2.8. Adding a `Phase`
variant adds a StatusList row and owes a glyph-table entry, and because the
table is complete in both directions a new phase with no entry fails task 4.4's
unit test rather than rendering blank. Adding an `EventKind` variant adds an
`inventory.list` group. Widening `outcome` past three values is the one
genuinely breaking move, because the four semantic hues are fixed and a fourth
outcome would have no intention to resolve.

## 2. xi-binary-cache (proposed, `openspec/changes/xi-binary-cache/`)

Two seams, and they are not the same seam. The **pull** side is what
`xi-output-live`'s cache band renders, and its data comes from nix's
`internal-json` stream rather than from this capability at all. The **push**
side is `cache.push.tty` and `cache.push.ci`, and it has no stream today.

### 2a. The pull side, and whether the band may draw a Bar

The band's requirement ("The cache band separates free from fetched",
`specs/xi-output-live/spec.md`) says the cache is named from the copy-path
event's source-store field, not guessed. That is exactly right against the
corpus: a copy-path activity's `fields[1]` is the source store
(`specs/xi-nixlog-model/spec.md`), so the band reads the cache's identity out of
nix's event and never out of `[cache.<name>]`. The consequence is worth stating
plainly, because it is the strongest part of this seam: `pull_url`,
`pull_public_key`, `preset`, `provider`, `bucket`, `account_id` and `match` are
every one of them **causes** of what appears in the band, and not one of them is
**read** by it. Renaming any of them cannot break the band.

The units, which is the question that decides the Bar:

| Activity, as the corpus reports it | Unit                             | Reaches, in `s02-substitute-remote` |
| ---------------------------------- | -------------------------------- | ----------------------------------- |
| kind 101, the file transfer        | bytes, compressed on the wire    | 1 189 356                           |
| kind 100, the copy-path            | bytes, uncompressed in the store | 1 189 320                           |
| kind 103, the aggregate            | paths                            | 1                                   |

The total exists and it is reported by nix. `resSetExpected` (a `result` whose
`type` is 106) naming activity kind 100 carries 288 bytes for
`s01-substitute-local` and 1 189 320 for `s02-substitute-remote`, and it arrives
on the id of the kind-103 aggregate rather than on the kind-100 activity whose
kind it names. So, answering the question task 1.2 asks directly: **the cache
band MAY draw a Bar, bound to the kind-100 activity id, denominated in
uncompressed store bytes.** It is a total nix reported, which is the test
`xi-output-components` sets, but it originates in the narinfo the remote cache
served, so it is a third party's declaration rather than anything xi measured,
and it can be revised upward mid-transfer. That is what makes the "a fill never
decreases and never fills early" scenario load-bearing here rather than merely
defensive.

The compressed figure must not be the numerator against that denominator, and
`xi-binary-cache` is what turns that from a 36-byte curiosity into a real gap:
`optimize_store_uri` appends `compression=zstd` to every target URI, and
`multipart-upload=true` on top for `s3://` (`crates/xi-core/src/cache.rs`,
`optimize_store_uri`). The corpus measured `cache.nixos.org`, where the
compressed figure happened to exceed the uncompressed one by 36 bytes; against a
zstd-compressed target the two diverge by whatever zstd achieves, in the other
direction. Either way the ratio is not 1, so merging the ids fabricates a wrong
proportion, which is the defect `specs/xi-nixlog-model/spec.md`'s "never merged
across ids" requirement exists to prevent. Open question 1 stays open and
nothing here closes it: every cache capture substitutes exactly one path, so
contention between transfers remains unobserved.

One honest gap, recorded rather than resolved. The corpus has `file://`
(copy-path, no file-transfer) and `https://` (both) captures. Every URI
`xi-binary-cache` assembles for a configured target is `s3://`, and the registry
presets (`cache.lix.systems`, `nix-community.cachix.org`, `devenv.cachix.org`,
`cache.garnix.io`) are `https://`. **`s3://` substitution is unmeasured**:
nothing in the corpus says whether it emits a file-transfer activity at all. The
band's existing degrade rule covers it ("it shows the counts without a transfer
row, rather than waiting for a channel that will never report end"), so the band
is safe, but it is safe by a rule rather than by evidence, and one `s3://`
substitution capture is the cheap way to turn that into evidence.

Also worth recording for whoever wires the pull side: `pull_url` is read today
only by `xi cache doctor` (`crates/xi/src/cache/mod.rs:139`). No
`--option substituters` or `--option trusted-public-keys` wiring exists anywhere
in `crates/`, so that requirement of `xi-binary-cache` is unimplemented. When it
lands, the band gains a row naming the new cache and nothing else changes, which
is precisely `xi-output-views`'s "a cache flag adds one row" scenario,
satisfiable with no change to either spec.

### 2b. The push side, which has no channel at all

| Spelled, in that change or its code                                                                   | Rendered by, in this change                                                                                                |
| ----------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `QueueConfig { max_size, expiry_secs, drain_interval_secs }` (`crates/xi-core/src/cache_queue.rs:22`) | `status.report` KeyVal; the measured capture already prints it as `(max_size: 100, expiry: 7d, drain_interval: 300s)`      |
| `QueueEntry { store_path, target, enqueued_at, retry_count, last_error }` (`:43`)                     | `status.report` StatusList, one row per entry, `store_path` in the recessed store-path ink and `target.name` in the accent |
| `DrainResult { succeeded, failed, expired, missing }` (`:197`)                                        | Summary, four counts; `expired` and `missing` are the "absence is not a failure" case and are not findings                 |
| the `Pending` / not-mounted credential state from `Secret::from_file`                                 | `doctor.report` HealthCheck, one check per credential file, as the `xi cache doctor` capture already does                  |
| `required = true`'s push failure propagating to the switch's exit code                                | nothing drawn. It is an exit code, which `Report::is_failure` already produces                                             |
| the "no match, no default, no push" warning naming the resolved remote                                | a `Note` on `status.report`, once, below the record rather than wrapped into a value                                       |

**The claim, verified, for the queue surfaces.** The `xi cache status` capture
in `crates/xi-view/tests/corpus/cache-status.out` prints one identical
permission-denied error three times, once under each of three queued paths,
which is the measured defect behind SC-ODS-017. Folding it needs no new field:
the three entries already carry an identical `last_error: String` and an
identical `target.name`, so HealthCheck folds on a pair that is already there.
The remedy `Run xi cache retry to flush the
queue` already appears exactly once
in that capture, so the dedup in `Remedies::push` has nothing to fix on this
surface. No widening, no rename: the claim holds.

**Finding 3, `cache.push.tty` is specified as a live view and has no event
source.** `xi-output-views` closes the view set at seventeen including
`cache.push.tty` and `cache.push.ci`, and `Board::is_failure`'s own
documentation in `crates/xi-view/src/views.rs` names `cache.push` as one of the
four board-bodied streaming views. But the push is `nix copy` spawned with
`--quiet` twice, with `stdout(Stdio::null())`, collected through `.output()`, so
it blocks until the copy finishes and yields one trailing stderr blob
(`push_via_nix_copy`, `crates/xi-core/src/cache.rs`). There is no
`--log-format internal-json`, therefore no activity ids, no byte totals and no
per-path transitions during a push. A live view over that surface can render the
set of targets and their terminal outcomes, and nothing in between.

This is a behavioural prerequisite in `xi-binary-cache`'s code, not a schema
change: dropping the two `--quiet` flags, adding `--log-format internal-json`,
and replacing `.output()` with a streamed child widens no field and renames
nothing, so the "none of their schemas change here" claim survives finding 3
intact. What does not survive is any reading of `cache.push.tty` that assumes
transfer rows. **Until that prerequisite lands, `cache.push.*` may draw no Bar
and state no byte figure, only a count of targets and a count of queued
entries**, which is already the shape `xi-output-views` permits: "a step count
is not a percentage", and "a count may overlap, a bar may not".

**What breaks if that change moves.** Renaming `QueueEntry.last_error` or
`QueueEntry.target.name` breaks the fold SC-ODS-017 is acceptance-tested on, and
the failure mode is not a compile error in a renderer, it is the three
duplicated error lines coming back. Dropping `QueueConfig.expiry_secs` or
`drain_interval_secs` removes rows from a KeyVal block that
`crates/xi-view/tests/corpus/cache-status.out` pins. Changing
`optimize_store_uri`'s compression parameter changes the ratio between the two
byte denominators, which does not break the band, because it reads them
separately by construction, but it does change every number a reader compares
between the wire figure and the store figure, so the band must keep spelling
which of the two it is stating.

## 3. xi-deploy-unified-verb (proposed)

This is the one where the claim does not hold everywhere.

| Spelled, in that change or its code                                                                                                                     | Rendered by, in this change                                                                                                                                      |
| ------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DeployScope` (`--scope {system,user,all}`)                                                                                                             | `plan.dry` ResolvedPlan, row `scope`, carrying the rung that answered                                                                                            |
| `DeployMechanism` = `Nixos`, `Darwin`, `SystemManager` (`crates/xi-deploy/src/unified_args.rs:66`), a `clap::ValueEnum`                                 | `plan.dry` row `mechanism`. `ValueEnum` yields `nixos`, `darwin`, `system-manager`, which pass `Spelling::new`; `Debug` yields `SystemManager`, which it rejects |
| `Decision` = `ActivateLocal(LocalReason)`, `RolloutFleet { targets, reuse_cached_digest }`, `Refuse(RefuseReason)` (`crates/xi-deploy/src/decision.rs`) | `plan.dry` row `destination`, verdict first                                                                                                                      |
| `LocalReason` = `FleetMember`, `Dirty`, `NothingToFanOutTo`, `Forced`; `RefuseReason` = `NotAdopted`                                                    | that same row's parenthetical reason                                                                                                                             |
| `PushBackend` (`--backend`), which already carries `as_str`                                                                                             | `plan.dry` row `backend`; the measured capture already prints `auto`, a real spelling                                                                            |
| `fleet-digest` and its `reuse_cached_digest: bool`                                                                                                      | `plan.dry`, as a provenance rung on the fleet row rather than a row of its own                                                                                   |
| `verified-at`, the state-dir marker written by a clean local activation                                                                                 | `status.report` KeyVal, the dirty/clean boundary's evidence                                                                                                      |
| `Phase` = `Kexec`, `Disko`, `Install`, `Activate`, only `Activate` implemented (`crates/xi-deploy/src/push/args.rs:172`)                                | `deploy.tty`'s StepBoard membership, which is known before the run, which is the property that earns StepBoard its place                                         |
| the ordered host set, with copy and activate per host                                                                                                   | the host board, one row per host, two phase columns, never two lists                                                                                             |
| the deprecation notice naming `xi deploy` on each superseded verb                                                                                       | a `Note` on stderr, once per invocation                                                                                                                          |

**Finding 4, `RefuseReason`, `LocalReason` and `AdvanceReply` carry no
operator-facing spelling, and `Spelling` will not take them.** The measured
capture is `crates/xi-view/tests/corpus/deploy-plan.out`, five lines, of which
`mechanism: SystemManager` and `destination: refuse (NotAdopted)` are two
`Debug` renderings. `DeployMechanism` is a `clap::ValueEnum`, so its spelling
exists for free. `RefuseReason` and `LocalReason` are not flag values and never
were: they are reasons the tree produces, with no flag that selects them and no
`as_str` or `Display` on either type (`crates/xi-deploy/src/decision.rs`, the
`LocalReason` and `RefuseReason` definitions). `Spelling::new` rejects a bare
`UpperCamel` identifier by construction, which is the entire mechanism by which
`NotAdopted` stops being reachable, so a mapping has to exist somewhere. Adding
an `as_str` to each is a method, not a schema change, so the claim survives in
the letter: no field widened, none renamed. In spirit it is an addition
`xi-deploy-unified-verb` owes or must explicitly delegate to the view layer, and
it is the same shape of addition for `xi-push-target-pull`'s `AdvanceReply`
below. Note also that SC-ODS-018's second half, "the resolved spellings match
the flags that select them", is unsatisfiable for these types, because no flag
selects a reason; for a reason the test has to be that the spelling matches the
documentation.

**Finding 5, the row labelled `build strategy` carries `--mode`'s value, and
`--build-strategy`'s value is printed nowhere.** `DeployPlan` has five fields
and the last is `build_mode: PushMode` (`crates/xi-deploy/src/plan.rs:32`).
`print_plan_to` writes it under the label `build strategy` through `{:?}`, which
is why the capture reads `build strategy: Closure`. But `xi deploy` exposes both
`--mode` (a `PushMode`) and `--build-strategy` (a `BuildStrategy`, `Interleaved`
or `Batched`, `crates/xi-deploy/src/unified_args.rs:217`), and `DeployPlan`
carries no `build_strategy` field at all. `plan.dry` requires every resolved row
to name the rung that answered it, and a row whose label names one ladder while
its value comes from another cannot carry a correct provenance. Fixing it means
relabelling the row `mode` and then either adding a `build_strategy` row, which
**requires `DeployPlan` to gain a field**, or stating the omission. **For this
row the claim "none of their schemas change here" is false**: either
`DeployPlan` widens by one field, or `plan.dry` knowingly omits a resolved flag,
and the omission contradicts `xi-deploy-unified-verb`'s own "every auto-detected
decision has a forcing flag" read together with this change's requirement that
every flag map onto the existing layout additively. The same reasoning applies
to `--copy-via`: `DeployPlan` carries no `copy_via`, so the proposal's Impact
line about the deploy view consuming `CopyVia` "as already resolved by
`effective_mode`" is imprecise. `effective_mode` neither takes nor returns a
`CopyVia` (`crates/xi-deploy/src/push/args.rs:415`); it takes
`remote_build: bool` and a `SourcesTransport`.

**Finding 6, the host board's generation column has no producer.**
`xi-output-views` requires that each host row state that host's current
generation, with the target generation stated once on the seam. Nothing in
`crates/xi-deploy/` computes a generation number: `push/discover.rs` knows which
nix **profile** a generation is registered in, and
`crates/xi-nixos/src/generations.rs` reads numbers out of
`/nix/var/nix/profiles`, which is the **local** machine only.
`RefLineage.active_generation: Option<GenerationId>` exists in the merged
sources model (`crates/xi-core/src/sources.rs:310`) and is also per-scope-local.
For a fleet row the number would have to come back from the target, and nothing
brings it back. **This is a new field rather than a widened one, so for this
column the claim is false.** The cheap alternative, costing no new query, is
`AdvanceReply::Advanced { new_head }`'s sha, already on the wire for a
`target-pull` host: it answers "is this host at the sha I pushed" without
answering "which generation", and the two are not interchangeable on a host
whose generations advanced for some other reason. Settle this before the host
board is called specified.

**What breaks if that change moves.** Adding a `DeployMechanism` variant adds a
`plan.dry` value and nothing else, because the spelling comes from `ValueEnum`.
Adding a `LocalReason` or `RefuseReason` variant adds a reason with no spelling,
which is a failing `Spelling::new` at the porting site and therefore a loud
failure rather than a `Debug` leak, which is the intended design. Adding a
`Phase` variant adds a StepBoard row, and because the board's membership is
known before the run the new phase shows as waiting rather than as absent, which
is what `xi-output-views` specifies. Changing the decision tree's **order**
changes nothing in any view: `plan.dry` prints the verdict and the rung, not the
traversal.

## 4. xi-push-target-pull (proposed)

| Spelled, in that change or its code                                                                                                             | Rendered by, in this change                                                                                                                                |
| ----------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SourcesTransport` = `OperatorCopy`, `TargetPull`, with `as_str` giving `operator-copy` and `target-pull` (`crates/xi-deploy/src/push/args.rs`) | `plan.dry`'s transport row, and the host board's copy column, which reads `target-pull` where the target fetched for itself                                |
| `PushMode::TargetPull`, which `effective_mode` returns when the transport resolved to `TargetPull` (`:415`)                                     | `plan.dry` row `mode`; its `ValueEnum` spelling is `target-pull`, byte-identical to `SourcesTransport::as_str`'s, so the two rows cannot disagree in print |
| `AdvanceNow { to_sha }`                                                                                                                         | the host row's target, as a sha, in the git-rev ink                                                                                                        |
| `AdvanceReply::Advanced { new_head }`                                                                                                           | the host row's reached state                                                                                                                               |
| `AdvanceReply::NotFastForward`                                                                                                                  | the host row's failure reason; the row keeps its place and its reason, per the host-board requirement                                                      |
| `AdvanceReply::Busy`                                                                                                                            | the host row's state, in the warning intention rather than the failure one, because the caller is told to retry                                            |
| the refusal naming `operator-copy` as the available fallback when the relay cannot connect                                                      | `report.failure`, with `operator-copy` as the remedy's spelling, already a flag value and so already a spelling                                            |
| the four-rung ladder (CLI flag, per-host `[[push.hosts]]`, table-level `[push] sources-transport`, compiled floor `operator-copy`)              | the provenance column on `plan.dry`'s transport row, which is the one column distinguishing `plan.dry` from the other three state views                    |

**The claim, verified, with one exception.** `SourcesTransport` already carries
`as_str`, `Display` and `FromStr` over the exact CLI and TOML spellings, so the
transport row needs nothing added: this is the model case for what the other
enums should look like. `PushMode::TargetPull`'s derived `ValueEnum` spelling is
`target-pull`, which matches `SourcesTransport::as_str`'s exactly, so `plan.dry`
printing both rows cannot produce two spellings of one decision. The exception
is `AdvanceReply`: `Advanced { new_head }`, `NotFastForward` and `Busy`
(`crates/xi-sources-daemon/src/control.rs:274`) have no `as_str` and no
`Display`, so the host row's reason cell hits the same wall as `RefuseReason`.
Same verdict as finding 4: a method, not a schema change, but an addition
someone owes.

**Finding 7, the resolved transport is absent from `DeployPlan`, and
`resolve_build_mode` is a third ladder that disagrees with `effective_mode`.**
`effective_mode` takes `remote_build: bool` and
`sources_transport: SourcesTransport` and returns `PushMode::TargetPull` when
the transport resolved to `TargetPull`. `resolve_build_mode`, which is what
actually fills `DeployPlan.build_mode` (`crates/xi-deploy/src/plan.rs`,
`resolve_build_mode`), reads only `args.mode` and `args.remote_build` and never
consults the transport at all. So `xi deploy -n` cannot print `target-pull`
today unless the operator typed `--mode target-pull` explicitly, and
`DeployPlan` has no `sources_transport` field for a transport row to read.
`plan.dry`'s provenance requirement is exactly what exposes this: a row cannot
name the rung that answered when the resolver skipped three of the four rungs.
**For the transport row the claim is false**: `DeployPlan` must gain a
`sources_transport: SourcesTransport` field, or `resolve_build_mode` must call
`effective_mode` and the transport be derivable from the printed `PushMode`,
which it is not, because `OperatorCopy` plus `remote_build` collapses to
`PushMode::Sources` and loses the distinction.

**What breaks if that change moves.** Adding a `SourcesTransport` variant adds
one `plan.dry` value and one host-board column value, and because both read
`as_str`, neither needs a renderer change. Adding an `AdvanceReply` variant adds
a host-row state with no spelling, loudly. Changing the ladder's **shape**, a
fifth rung or a reordering, changes the provenance column's content and so the
`plan.dry` golden test from task 2.8, which is the intended coupling: the
provenance column exists so that moving a rung is visible rather than silent.

## Summary of findings

Three of the seven findings falsify "none of their schemas change here" for a
named row or column. Each of the three is a field that must be **added** rather
than widened or renamed, so none is a compatibility break for an existing
consumer of those changes.

1. `Phase` (six values) and `EventKind` (seven) are different sets, so task
   4.4's glyph table must declare which one it covers rather than the union. No
   schema change.
2. `xi.agent/v1` and `EventsResponse`'s `schema_version` are two envelopes, and
   only nesting the second inside the first keeps both specs true. No schema
   change. Feeds task 1.4.
3. `cache.push.*` is specified as a live view and has no event stream, because
   `nix copy` is spawned twice-`--quiet` with stdout null and collected via
   `.output()`. No schema change, but no Bar and no byte figure on that view
   until the spawn changes.
4. `RefuseReason`, `LocalReason` and `AdvanceReply` have no operator-facing
   spelling and `Spelling::new` rejects their `Debug` form. A method each, not a
   schema change. SC-ODS-018's "match the flags that select them" does not apply
   to a reason, which no flag selects.
5. `DeployPlan` has no `build_strategy`, and the row labelled `build strategy`
   prints `build_mode`. **Claim false for that row.**
6. The host board's generation column has no producer anywhere in `crates/`.
   **Claim false for that column.**
7. `DeployPlan` has no `sources_transport`, and `resolve_build_mode` ignores the
   transport ladder `effective_mode` honours. **Claim false for that row.**

Findings 5, 6 and 7 all land in `xi-deploy`, and all three are exposed by
`plan.dry`'s provenance column rather than by any of the sixteen other views.
That is the evidence that the provenance column earned its own view: it is the
only surface in this change that cannot be drawn at all unless the resolver
tells the truth about which rung answered.
