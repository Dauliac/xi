# Tasks

Sections 1 and 2 are independent of each other and of everything else: section 1
touches only `xi-sources-observability`, section 2 only `xi-core` and
`xi-nixlog`'s consumers. Section 3 needs section 1 (it installs what 1 makes
reusable) and section 4 needs both 1 and 2 (there is nothing to export until
spans exist and a layer is installed). Sections 5 and 6 need 4.

## 1. Make the exporter reusable without changing the daemon

- [ ] 1.1 Give `Trace::build` the instrumentation scope name as an argument,
      replacing the hardcoded `"xi-sources"` at
      `crates/xi-sources-observability/src/otlp.rs:127`.
- [ ] 1.2 Update the daemon's call site to pass `"xi-sources"`, and assert in
      `tests/bdd_sources_otlp_export.rs` that the scope it passes is the scope
      the provider reports, so the daemon's behaviour is pinned by a test rather
      than by the absence of one.
- [ ] 1.3 Confirm `Trace::layer`'s `Registry` type parameter composes with the
      `xi` binary's subscriber stack, and relax it to a generic subscriber bound
      if it does not.
- [ ] 1.4 Add the comment to `crates/xi-sources-observability/src/otlp.rs`
      stating that the CLI is now a consumer, with the extraction trigger from
      `design.md` written out, so the next reader knows why a `sources` crate
      exports the CLI's spans.

## 2. Spans for the nix activity forest

- [ ] 2.1 Add the activity-kind filter: an exhaustive match over `ActivityKind`
      returning whether a kind produces a span, with the default set from
      `design.md` and `Other(_)` excluded.
- [ ] 2.2 Add the span map to `drain_into` (`crates/xi-core/src/nixlog.rs:246`):
      open a `tracing` span on `ActivityStarted` with an explicit parent
      resolved through the filter to the nearest admitted ancestor, close it on
      `ActivityStopped`, ignore a stop for an unknown id.
- [ ] 2.3 Attach the typed attributes: derivation path, builder (`Origin`),
      store and substituter URI (`StoreRef`), path and byte counts. No argv, no
      environment.
- [ ] 2.4 Synthesise phase spans from `ResultPayload::SetPhase`: close the
      previous phase span, open the next, close the last one when the build's
      `stop` arrives.
- [ ] 2.5 Close every still-open span when the loop ends, so an interrupted nix
      leaves no span unexported.
- [ ] 2.6 BDD guard over the existing corpus (`crates/xi-nixlog/tests/corpus/`):
      replay a captured stream through the loop with a recording subscriber and
      assert the span tree's shape, that concurrent builds are siblings, and
      that an excluded parent reparents rather than drops its children.
      Durations are not asserted, because a replayed corpus has no time in it.
- [ ] 2.7 Guard that the default filter produces no span for the path-info and
      file-transfer kinds, over a corpus entry that has thousands of them.

## 3. Install the layer at the composition root

- [ ] 3.1 Add `xi-sources-observability` to `crates/xi/Cargo.toml` with
      `default-features = false, features = ["otlp"]`, with the comment saying
      why the CLI names a `sources` crate.
- [ ] 3.2 Resolve the endpoint in `setup_logging` (`crates/xi/src/logging.rs`):
      `OTEL_SDK_DISABLED` and `OTEL_TRACES_EXPORTER=none` first, then
      `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`, then `OTEL_EXPORTER_OTLP_ENDPOINT`,
      reusing `config::validate_otlp_endpoint` and reporting the variable the
      value came from.
- [ ] 3.3 Install the OTLP layer and `FailureCounterLayer` beside the formatter,
      only when an endpoint resolved. The formatter's own four guards must still
      pass unchanged.
- [ ] 3.4 Set `service.name` from `OTEL_SERVICE_NAME`, defaulting to `xi`.
- [ ] 3.5 Adopt an inbound `TRACEPARENT` as the root span's parent; a malformed
      value starts a fresh trace and does not fail the command.
- [ ] 3.6 Open the per-invocation root span named for the verb, and record the
      outcome on it.
- [ ] 3.7 Flush and shut down on both exit paths, logging a shutdown failure
      without changing the exit status.
- [ ] 3.8 Guard: `setup_logging` with no OTEL variables set constructs no
      exporter, and the formatter's output is byte-identical.

## 4. Hold the non-goals

- [ ] 4.1 Guard that the default `cargo tree -p xi` contains no `opentelemetry*`
      crate.
- [ ] 4.2 Extend `redact::lint` to cover span-producing call sites, and add the
      case that fails on a secret-shaped span field.
- [ ] 4.3 Guard that no nix build environment gains a trace context variable:
      the computed derivation hash is identical with export on and off.
- [ ] 4.4 Guard that an endpoint which refuses connections leaves the command's
      exit status untouched.

## 5. Document it

- [ ] 5.1 Document the four environment variables, the granularity knob and the
      default kind set, in the same place xi's other environment variables are
      documented.
- [ ] 5.2 Say in the docs what the trace cannot tell you: nix reports no
      timestamps, so every duration is measured at observation; a phaseless
      builder has no phase spans; the excluded kinds are excluded.

## 6. Verify against a real collector

- [ ] 6.1 By hand, against a local OTLP collector: run a cold build with a
      remote builder and a substitution, and confirm the trace shows the
      `Builds` aggregate, per-derivation spans, phase spans inside one of them,
      the builder's name on the delegated build, and the substituter on the
      cache hit. Record what the collector actually received in a bead note.
      This is not a unit gate; `design.md` says why.
