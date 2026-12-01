# Design

## The seam

```text
nix --log-format internal-json          (xi-core/src/nixlog.rs:97)
            |
            v
drain_into(reader, target, suppress)    (xi-core/src/nixlog.rs:246)
            |
            |  session.observe_line(&line) -> Line        <- already there
            |  show(target, &classified, &suppress)       <- already there
            |  monitor.graph(graph_view::of(&session))     <- already there
            |
            +--> spans:  ActivityStarted -> open a tracing span
                         ActivityStopped -> close it
                         SetPhase        -> close the previous phase, open one
                                            |
                                            v
                            tracing_subscriber::Registry
                                   |              |
                                   v              v
                            InfoFormatter   OpenTelemetryLayer
                            (stderr, as    (installed only when a
                             today)         collector is named)
```

One loop, because `drain_into` is already the only one: bead xi-w0ie collapsed
three per-crate copies into it, and `xi-remote` drains an ssh build's log
through the same function from its own thread. A local build, a remote build and
a `nix copy` all arrive here, so all three get spans from one change.

Spans are **`tracing` spans**, not OTEL spans. `xi-core` already depends on
`tracing` (it calls `debug!` in `drive`), so emitting them adds no dependency
anywhere below the root, and the decision about whether a span becomes an
exported OTLP span stays with `setup_logging`, which is where every other
composition decision in this binary already lives. A build with no collector
configured creates spans that no layer records, which is the cheapest thing
`tracing` does.

## Why the parent is explicit, and never the current span

Nix interleaves concurrent activities on one stream. Sixteen builds, each with
its own children, arrive line by line in whatever order they happen. The
thread-local current-span stack that `span.enter()` and `in_scope` maintain can
represent a _stack_, and an activity graph is a _forest_: entering a span for
build B while build A is open would make A the parent of B because A happens to
be on the stack, which is a false statement about the build.

So every span is created with an explicit parent: `span!(parent: &id, ...)`,
where `id` comes from a map of `ActivityId` to span id, and the root activities
(`parent: 0` on the wire, modelled as `None` at `activity.rs`) take the
invocation's root span. No span is ever entered. `tracing-opentelemetry` sets a
span's start time when it is created and its end time when it closes, which is
what the forest needs and is independent of entry.

The map is the only new state: `BTreeMap<ActivityId, tracing::Span>`, dropped
with the loop. A `stop` for an id never started is a no-op rather than a panic,
the same way the existing fold treats one.

## Phase spans, and the limit they ship with

Nix does not open a child activity per build phase. It reports a phase _label
change_ on the build activity (`ResultPayload::SetPhase`, folded at
`session.rs:220`). So a phase span opens on the label change and closes when the
next label arrives, or when the build stops, whichever comes first.

This has a stated limit rather than a hidden one:

- the duration of the final phase is the time until the build's `stop`, which is
  correct, but a build that dies between phases attributes the gap to the phase
  that was last named;
- a derivation whose builder never reports phases (anything not using the stdenv
  phase machinery) gets no phase spans at all, only the build span.

Both are properties of the producer. Inventing phase boundaries nix did not
report would be the failure mode `graph_view.rs` already refuses for `elapsed`.

## Granularity, and why it is a kind filter

"Fine grained" and "unbounded" are not the same request. `QueryPathInfo` fires
once per path per substituter and `FileTransfer` once per HTTP request, so a
cold `nixos-rebuild`-shaped evaluation produces tens of thousands of them.
Shipping those on by default would make the first trace an operator sees a trace
their collector drops.

The default set is the kinds that correspond to work a human waits on: `Build`,
`BuildWaiting`, `Substitute`, `CopyPath`, `CopyPaths`, `Realise`, `FetchTree`,
`PostBuildHook`, plus the synthesised phase spans. `QueryPathInfo`,
`FileTransfer`, `OptimiseStore` and `VerifyPaths` are opt-in. The filter reads
`ActivityKind`, which is already an exhaustive enum with an `Other(u64)` arm, so
a kind nix adds later is excluded by default rather than silently included.

A filtered-out activity does not break the tree: its children reparent to the
nearest _included_ ancestor. Dropping a subtree because its root was noisy would
hide the build underneath it.

## What the attributes may say

The redaction boundary already exists (`xi-sources-observability/src/redact.rs`)
and `redact::lint` scans the tree for log and metric calls that name a
secret-shaped key. Span attributes are the same class of surface, so the rule is
stated as a requirement and not left to judgement:

- allowed: derivation path, store path, phase name, activity kind, builder name
  (an `Origin`, already modelled), store URI, substituter URI, byte and path
  counts, exit status;
- forbidden: the invocation's raw `argv` or environment. `nix` takes
  `--option access-tokens` and `--builders` with userinfo in the URL, so argv is
  a credential-bearing string in the general case. The verb is an attribute; the
  command line is not.

## Alternatives considered

**Export OTEL spans directly from `xi-core`.** Rejected: it would put the
`opentelemetry` client stack in a library every binary in the workspace links,
and would make `xi-core` name an export target. `bdd_composition_root.rs`'s
`one_construction_site` exists to stop exactly this shape for renderers, and the
clock rule at `graph_view.rs:28-30` says the same thing about time.

**Reconstruct the span tree after the run, from the returned `Session`.** Killed
by measurement rather than by taste. The model has no timestamps anywhere
(`grep Instant|SystemTime|Duration|elapsed` over `crates/xi-nixlog/src` returns
one comment), because nix's internal-json has none to parse. Every duration in
such a tree would be fabricated, and the replay path (`tests/corpus/`) would
produce traces indistinguishable from real ones. This is the attractive option
on paper: it needs no change to the hot loop and it would work on a captured
log. It cannot produce a true duration, so it is out.

**Enter spans on the draining thread.** Killed by the forest argument above.

**A new `xi-otel` crate.** Fails the deletion test: `otlp.rs` compiles today
with `--no-default-features --features otlp` (measured), so a new crate would be
a copy of a file that already works, plus a second feature table. The only thing
genuinely wrong with it is the hardcoded tracer scope, which is an argument, not
a crate.

**Extract `otlp.rs` out of `xi-sources-observability` into a shared crate.**
Deferred, not rejected, with the trigger written down: do it when a second
non-`sources` consumer needs the exporter, or when a reader of
`crates/xi/Cargo.toml` is misled by the `sources` in the dependency name into
thinking the CLI links the gitops daemon. Until then the cost is one comment in
the manifest explaining why the CLI names a `sources` crate, against the cost of
a crate, a manifest, a feature table and two spec documents that say the same
thing twice.

## Gates the implementation must not trip

- `crates/xi/tests/bdd_composition_root.rs::one_construction_site`: the second
  layer is installed in `setup_logging` and nowhere else.
- `crates/xi/src/logging.rs`'s four existing guards: the suppressed bytes of the
  formatter are asserted byte-identical, severity must stay legible as text, the
  ink must stay present, and no operator-facing level may print a path into xi's
  own crates. Adding a layer must leave all four passing untouched.
- `redact::lint` over the new span macros.
- `xtask` arch gates: `edges.rs` (no consumer names a renderer), `streams.rs`
  (no stream write outside the composition root), `presentation.rs`.
- `xi-nixlog`'s manifest discipline test: this change adds no dependency to that
  crate, and should not.
- The `otlp` feature must remain off in the default build. A `cargo tree` with
  default features must show no `opentelemetry`.

## What this change deliberately does not measure

Whether a real collector accepts the result. The existing
`bdd_sources_otlp_export.rs` builds the pipeline without a reachable collector
on purpose (`otlp.rs:237`), and this change keeps that posture: a test that
needs a collector is an integration environment, not a unit gate. The end-to-end
check is a task, run by hand against a local collector, and task 6 says so
rather than pretending a unit test covers it.
