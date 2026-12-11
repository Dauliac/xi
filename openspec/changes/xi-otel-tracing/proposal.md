# Proposal

## Why

xi already knows the shape of a nix build in more detail than any OTEL collector
would ask for, and it already owns a working OTLP exporter. The two have never
been introduced.

### The exporter exists and the CLI cannot reach it

`crates/xi-sources-observability/src/otlp.rs:104` (`Trace::build`) builds an
HTTP/protobuf `SpanExporter`, a `BatchSpanProcessor` capped at the 5-second
latency ceiling its own spec names (`SPEC_BATCH_LATENCY_CEILING`,
`otlp.rs:166`), an `SdkTracerProvider`, and the `tracing_opentelemetry` layer a
subscriber stacks (`otlp.rs:141`). `FailureCounterLayer` (`otlp.rs:188`) already
counts export failures off the SDK's own internal log event.

Two facts keep it out of reach:

- the tracer scope is the literal `"xi-sources"` (`otlp.rs:127`), so every span
  it ever exports claims to come from the gitops daemon;
- `grep -rn xi-sources-observability crates/*/Cargo.toml` returns exactly one
  consumer, `crates/xi-sources-daemon/Cargo.toml:29`. The `xi` binary does not
  depend on the crate at all.

Measured, not assumed:
`cargo check -p xi-sources-observability
--no-default-features --features otlp`
finishes clean in 28s on this tree. The exporter does not need the `daemon`
feature, so the CLI can take the crate as a reader plus `otlp` and link no
journald, no prometheus and no HTTP server.

### The CLI installs one layer, and it is a formatter

`setup_logging` (`crates/xi/src/logging.rs`) ends in
`tracing_subscriber::registry().with(layer).init()`, where `layer` is a single
`fmt::layer()` carrying `InfoFormatter`. There is no span-aware layer, no
exporter, and no second layer of any kind.

### There are almost no spans to export anyway

`grep -rln "#\[instrument"` over `crates/` returns one file,
`crates/xi/src/clean/mod.rs`.
`grep -rn "info_span\|debug_span\|tracing::span\|
in_scope"` over every `.rs` in
the workspace returns nothing. xi has no span tree today, locally or remotely.
An exporter installed this afternoon would export a flat stream of events.

### "OTEL compatible" fails at the first thing an operator types

`grep -rn "OTEL_"` over `crates/`, `nix/` and `docs/` returns nothing. The only
way to name a collector anywhere in this tree is `XI_SOURCES_OTLP_ENDPOINT`
(`crates/xi-sources-observability/src/config.rs:222`) or the config key
`[sources.observability.otlp].endpoint` (`config.rs:34`), both of which say
`sources` and neither of which is what an operator with a collector already
running has in their environment.

### The fine-grained nix structure is already parsed

Nothing in this change needs to parse nix. `--log-format internal-json` is
already the only log format xi asks for (`READABLE_LOG`,
`crates/xi-core/src/nixlog.rs:97`), and:

- `ActivityKind` (`crates/xi-nixlog/src/event.rs:115`) names fourteen nix
  activity types, including `Build`, `Substitute`, `CopyPath`, `FileTransfer`,
  `BuildWaiting`, `QueryPathInfo` and `FetchTree`;
- `ActivityNode` (`crates/xi-nixlog/src/activity.rs:273`) carries the opening
  event, its `children` in start order, the `phase` it last reported, and
  whether a `stop` arrived;
- `actBuild`'s machine field is decoded to an `xi_view::Origin`, so a delegated
  build already says _which builder_ by name rather than "remote" (`activity.rs`
  module header);
- `Attribution` (`activity.rs:307`) resolves any line to its activity, the
  nearest build at or above it, and that build's derivation;
- `ResultPayload::SetPhase` (`event.rs:463`) is folded at `session.rs:220`, so
  `unpackPhase` / `buildPhase` / `checkPhase` are already observed per build.

And every nix stream in the workspace is folded in exactly one place:
`drain_into` (`crates/xi-core/src/nixlog.rs:246`). Bead xi-w0ie collapsed three
copies of that loop into it, and `xi-remote` drains an ssh build through the
same function from its own thread (`drain`'s doc comment, `nixlog.rs:230`). One
seam covers local builds, remote builds and `nix copy` alike.

### The one thing the model does not have is time

`grep -rn "Instant\|SystemTime\|Duration\|elapsed"` over
`crates/xi-nixlog/src/*.rs` returns a single hit, and it is a comment:
`graph_view.rs:28` saying `elapsed` "needs a clock and a history. Nothing below
the composition root may read a clock". Nix's internal-json carries no
timestamps on any action. A span's start and end therefore exist only at the
moment a line is observed, which fixes where this change can live and kills one
of the alternatives outright (see `design.md`).

## What Changes

1. **The tracer scope becomes an argument.** `Trace::build` takes the scope name
   instead of hardcoding `"xi-sources"`; the daemon passes its own and keeps
   today's behaviour byte for byte.
2. **xi's composition root gains an optional second layer.** `setup_logging`
   installs the OTLP layer next to the formatter when, and only when, a
   collector has been named. Nothing else about the formatter changes.
3. **Standard OTEL environment variables are honoured**: `OTEL_SDK_DISABLED`,
   `OTEL_TRACES_EXPORTER`, `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`,
   `OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_SERVICE_NAME`, reusing the endpoint
   validator that already exists.
4. **Inbound W3C context is adopted.** A `TRACEPARENT` in the environment makes
   the invocation's root span a child of the caller's, so `xi build` inside a CI
   job appears under that job rather than as an orphan trace.
5. **One root span per invocation**, named for the verb that ran.
6. **A span per nix activity**, parented by nix's own `parent` id rather than by
   whatever span a thread happens to be in, emitted from `drain_into`, with
   attributes taken from the already-typed fields (derivation, builder, store,
   substituter).
7. **A span per build phase**, synthesised from `SetPhase`, so the inside of a
   derivation is legible and not one opaque bar.
8. **A granularity knob** that bounds span volume by activity kind, with the
   high-cardinality kinds off by default.
9. **A flush on the way out**, so the final batch is exported rather than
   dropped mid-queue.

## Non-Goals

Each of these is a thing a later phase would otherwise build.

- **No trace context inside a derivation.** A builder's environment is part of
  what nix hashes, so injecting a per-invocation `TRACEPARENT` into a build
  would change every derivation hash on every run and turn the binary cache into
  dead weight. Nix builds are observed from outside. This is not a limitation to
  be lifted later; it is the correct answer, and it is written here so nobody
  tries.
- **No metrics and no logs signal.** Spans only. The daemon's Prometheus set
  already exists (`metrics.rs`) and a CLI invocation has no loop to sample.
- **No async runtime.** The blocking `reqwest` transport and the SDK's own
  worker thread stay, for the reason `otlp.rs`'s header already gives: nothing
  else in that crate runs an executor.
- **No default endpoint, and no network traffic when unconfigured.** The
  exporter stack stays behind a cargo feature, so a build that does not ask for
  it links no `opentelemetry`.
- **No second config vocabulary.** No `[trace]` table, no `XI_OTLP_*` family.
  The CLI reads the standard OTEL variables and reuses `OtlpConfig`.
- **No timestamps added to `xi-nixlog`, and no clock read below the composition
  root.** `graph_view.rs:28-30` states the rule and this change keeps it: the
  span layer is what reads the clock, installed at the root.
- **No span per log line.** A `msg` or a `result` is at most an event on its
  activity's span.
- **No span for nix internals that internal-json does not expose.** No nix
  patch, no nix-daemon hook, no eval-level instrumentation.
- **No sampler configuration.** Always-on, parent-respecting. The granularity
  knob bounds volume by kind, which is the dimension that actually explodes; a
  probability sampler on top would make a build's span tree arrive with holes in
  it, which is worse than a smaller tree.
- **No new crate.** See `design.md` for the extraction this defers and the
  trigger that should un-defer it.
