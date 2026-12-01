# Capability: xi-otel-tracing

## ADDED Requirements

### Requirement: Traces are silent until a collector is named

xi MUST NOT open a socket, resolve a hostname, or construct an exporter unless a
collector endpoint has been named. A build with no OTEL configuration MUST
behave byte for byte as it does today on stderr, and the default cargo build
MUST NOT link the OpenTelemetry client stack at all.

#### Scenario: No configuration, no exporter

- **GIVEN** no `OTEL_*` variable is set and no endpoint is configured
- **WHEN** `xi build .#pkg` runs
- **THEN** no exporter is constructed and no network connection is attempted
- **AND** stderr is byte-identical to the same invocation before this change

#### Scenario: The default build links no exporter

- **GIVEN** a default-feature build of the `xi` binary
- **WHEN** its dependency tree is inspected
- **THEN** no `opentelemetry`, `opentelemetry_sdk` or `opentelemetry-otlp` crate
  appears in it

#### Scenario: An unreachable collector does not fail the command

- **GIVEN** an endpoint that refuses connections
- **WHEN** `xi build` runs and succeeds
- **THEN** the command exits zero
- **AND** the export failure is logged and counted, never raised to the caller

### Requirement: The standard OTEL environment is honoured

xi MUST read the OpenTelemetry environment variables an operator already has
set, and MUST NOT require an xi-specific name for anything the specification
already names. The precedence MUST be: `OTEL_SDK_DISABLED` and
`OTEL_TRACES_EXPORTER=none` suppress export unconditionally; otherwise
`OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` wins over `OTEL_EXPORTER_OTLP_ENDPOINT`. An
endpoint that fails validation MUST be reported naming the variable it came
from, and MUST NOT be silently ignored.

#### Scenario: A collector already in the environment is used

- **GIVEN** `OTEL_EXPORTER_OTLP_ENDPOINT=http://collector:4318`
- **WHEN** `xi build` runs
- **THEN** spans are exported to that endpoint over OTLP/HTTP

#### Scenario: The traces-specific endpoint takes precedence

- **GIVEN** both `OTEL_EXPORTER_OTLP_ENDPOINT=http://general:4318` and
  `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=http://traces:4318`
- **WHEN** xi resolves its endpoint
- **THEN** it uses `http://traces:4318`

#### Scenario: The SDK kill switch is obeyed

- **GIVEN** a valid endpoint and `OTEL_SDK_DISABLED=true`
- **WHEN** `xi build` runs
- **THEN** no exporter is constructed

#### Scenario: A malformed endpoint names its source

- **GIVEN** `OTEL_EXPORTER_OTLP_ENDPOINT=collector:4318`, with no scheme
- **WHEN** xi resolves its endpoint
- **THEN** the failure names `OTEL_EXPORTER_OTLP_ENDPOINT`

#### Scenario: The service name is the operator's to choose

- **GIVEN** `OTEL_SERVICE_NAME=nix-ci`
- **WHEN** spans are exported
- **THEN** their resource carries `service.name=nix-ci`
- **AND** with the variable unset, `service.name` is `xi`

### Requirement: One root span per invocation

Every xi invocation that runs a nix command MUST produce exactly one root span,
named for the verb that ran, under which every other span of that invocation
hangs. The root span MUST carry the verb and the invocation's outcome, and MUST
NOT carry the raw command line.

#### Scenario: A build is one trace

- **GIVEN** export is enabled
- **WHEN** `xi build .#pkg` runs
- **THEN** exactly one root span exists for the invocation
- **AND** it is named for the `build` verb
- **AND** every activity span of that run is a descendant of it

#### Scenario: A failure is recorded on the root

- **GIVEN** a build that exits non-zero
- **WHEN** the invocation ends
- **THEN** the root span's status is error

### Requirement: Inbound W3C trace context is adopted

When a valid `TRACEPARENT` is present in the environment, the invocation's root
span MUST be a child of it, so that xi run from a CI job or from another traced
tool appears inside that caller's trace rather than as an orphan. An invalid or
absent `TRACEPARENT` MUST yield a new trace, never an error.

#### Scenario: xi nests under its caller

- **GIVEN** `TRACEPARENT` naming trace `4bf9...` and span `00f0...`
- **WHEN** `xi build` runs with export enabled
- **THEN** the root span's trace id is `4bf9...`
- **AND** its parent span id is `00f0...`

#### Scenario: A malformed traceparent starts a fresh trace

- **GIVEN** `TRACEPARENT=garbage`
- **WHEN** `xi build` runs
- **THEN** a new trace id is generated and the command is unaffected

### Requirement: A span per nix activity, parented as nix parents it

Each nix activity admitted by the granularity filter MUST become one span,
opened when its `start` is observed and closed when its `stop` is observed. Its
parent MUST be the span of the activity nix named as its parent, and MUST NOT
depend on which span the draining thread happens to be in. A parentless activity
MUST hang from the invocation's root span. A `stop` for an activity never
started MUST be ignored rather than raised.

#### Scenario: Concurrent builds are siblings, not a chain

- **GIVEN** a stream in which build A starts, build B starts, A stops, B stops
- **WHEN** spans are produced
- **THEN** A and B are both children of the enclosing `Builds` activity
- **AND** B is not a child of A

#### Scenario: A build log line's attribution is preserved

- **GIVEN** a `result` arriving on an activity beneath a build
- **WHEN** it is recorded
- **THEN** it is attached to that activity's span, not to the root

#### Scenario: A remote build says which builder

- **GIVEN** an `actBuild` whose machine field names `builder-01`
- **WHEN** its span is produced
- **THEN** the span carries that builder's name as an attribute
- **AND** a local build's span says local rather than carrying an empty name

#### Scenario: A substitution says which cache

- **GIVEN** a path substituted from `https://cache.example`
- **WHEN** its span is produced
- **THEN** the span carries the substituter URI and is distinguishable from a
  local copy out of the daemon

#### Scenario: An unterminated activity does not leak a span

- **GIVEN** a stream that ends with activities still open, because nix was
  interrupted
- **WHEN** the invocation ends
- **THEN** every open span is closed before the final flush

### Requirement: The inside of a derivation is legible

A build that reports phases MUST produce one span per reported phase, as a child
of its build span, so that the time inside a derivation is attributable to
`unpackPhase`, `buildPhase`, `checkPhase` and the rest. A phase span MUST end
when the next phase is reported or when the build stops, whichever comes first.
A build that reports no phases MUST produce no phase spans, and MUST NOT have
phases invented for it.

#### Scenario: Phases become spans

- **GIVEN** a build reporting `unpackPhase`, then `buildPhase`, then
  `installPhase`
- **WHEN** spans are produced
- **THEN** three phase spans exist, all children of that build's span
- **AND** each ends where the next begins

#### Scenario: A phaseless builder gets no invented structure

- **GIVEN** a derivation whose builder reports no phase
- **WHEN** spans are produced
- **THEN** the build span exists with no phase children

### Requirement: Span volume is bounded by activity kind

The set of activity kinds that produce spans MUST be bounded and MUST exclude,
by default, the kinds whose cardinality is proportional to the number of store
paths rather than to the amount of work: path-info queries, individual file
transfers, store optimisation and path verification. An operator MUST be able to
opt those in. An activity kind this model does not name MUST be excluded by
default rather than silently included.

#### Scenario: Path-info queries do not drown the trace

- **GIVEN** a stream with one build and four thousand `actQueryPathInfo`
  activities
- **WHEN** spans are produced with the default filter
- **THEN** no span is produced for a path-info query
- **AND** the build span is present

#### Scenario: The noisy kinds can be asked for

- **GIVEN** the same stream with file transfers opted in
- **WHEN** spans are produced
- **THEN** each file transfer produces a span

#### Scenario: Excluding a parent does not hide its children

- **GIVEN** an admitted activity whose nix parent was excluded by the filter
- **WHEN** its span is produced
- **THEN** it hangs from the nearest admitted ancestor, or from the root
- **AND** it is not dropped

#### Scenario: An unknown kind is excluded

- **GIVEN** an activity whose `type` this model does not name
- **WHEN** spans are produced with the default filter
- **THEN** no span is produced for it

### Requirement: No credential reaches a span attribute

A span attribute MUST NOT carry the invocation's raw argument vector or
environment, because nix accepts credential-bearing arguments such as
`--option access-tokens` and `--builders` with userinfo in a URL. The redaction
lint MUST cover span-producing call sites the same way it covers log and metric
call sites.

#### Scenario: The command line is not an attribute

- **GIVEN** `xi build --option access-tokens 'github.com=ghp_secret' .#pkg`
- **WHEN** spans are exported
- **THEN** no span attribute contains the token
- **AND** no span attribute contains the full argument vector

#### Scenario: The lint covers the new call sites

- **GIVEN** a span macro that names a secret-shaped key
- **WHEN** the redaction lint runs
- **THEN** it reports that call site

### Requirement: No trace context enters a derivation

xi MUST NOT add a trace context variable to the environment of any nix build.
Build environments are part of what nix hashes, so a per-invocation value there
would change every derivation hash on every run.

#### Scenario: The build environment is unchanged

- **GIVEN** export enabled with a `TRACEPARENT` in xi's own environment
- **WHEN** a derivation is built
- **THEN** the derivation's computed hash is identical to the same build with
  export disabled

### Requirement: The last batch is flushed on exit

The invocation MUST flush and shut down the exporter before the process exits,
on both the success and the failure path, so that the spans of a short command
are exported rather than dropped mid-queue. A shutdown failure MUST be logged
and MUST NOT change the process's exit status.

#### Scenario: A short command still exports

- **GIVEN** export enabled against a reachable collector
- **WHEN** a command that finishes well inside the batch latency window runs
- **THEN** its spans arrive at the collector

#### Scenario: A failing command still exports

- **GIVEN** export enabled and a build that exits non-zero
- **WHEN** the invocation ends
- **THEN** the spans produced before the failure are flushed
- **AND** the process's exit status is the build's, not the exporter's

### Requirement: The daemon's traces are unchanged

Making the exporter reusable MUST NOT change what the gitops daemon exports. The
daemon's tracer scope, batch latency ceiling and export-failure counter MUST
behave exactly as before.

#### Scenario: The daemon keeps its scope name

- **GIVEN** the daemon with OTLP enabled
- **WHEN** it exports a tick root span
- **THEN** the span's instrumentation scope is unchanged from before this change
