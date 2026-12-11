# How to run CI

`xi ci` validates and builds a flake in one command. It is more thorough than
`nix flake check`: it verifies your `flake.lock` is in sync, evaluates every
system, runs your eval-time tests, checks your `lib` deeply, and only then
builds everything.

## Run it

```sh
xi ci
```

By default this runs against `.` in your current directory. Pass a flake ref to
target something else: `xi ci github:you/repo`.

If any step reports FAIL, `xi ci` exits non-zero.

## What `xi ci` does for you

`xi ci` groups a validation stage (fast, parallel) and a build stage (slower):

| Step             | What it checks                                       | Skip flag           |
| ---------------- | ---------------------------------------------------- | ------------------- |
| Lock check       | `flake.lock` is in sync with `flake.nix`             | `--no-lock-check`   |
| Eval all systems | Every declared system evaluates cleanly              | `--no-eval`         |
| Health check     | `xi doctor` diagnostics (input freshness, branch)    | `--no-health-check` |
| Eval tests       | `lib.runTests` evaluates (assertion failures caught) | `--no-test`         |
| Lib eval         | `lib` deep-evaluates                                 | `--no-lib-eval`     |
| Build            | Every buildable output builds                        | `--no-build`        |

Each step reports name, status (ok / warn / FAIL), duration, and detail.

## How the build step works

There is one build path and nothing to select. `xi ci` and `xi build --all`
aggregate every buildable output of your flake into a single derivation and hand
that to one `nix build`, so the flake's shared ancestry is evaluated once rather
than once per output, and Nix schedules the leaves against your own `max-jobs`.

The aggregate is xi's own: it ships with xi, so the build path fetches nothing
from the network and `xi ci --offline` works on a cold store.

### `--backend` was removed

`--backend`, `XI_CI_BACKEND`, `[ci] backend` in `.xi.toml` and
`[build] ci_backend` in `config.toml` no longer select anything. They are still
accepted so a working configuration keeps working, they are ignored, and xi
warns by name when it sees one. They will stop being accepted in a future
release, so remove them.

The `nix-fast-build` backend is gone with them, as is the `auto` setting this
section used to document. `auto` described a probe of your `PATH` that never
ran: the config key was promoted to an explicit choice first, so a missing
`nix-fast-build` was a hard failure instead of the fallback the docs promised.

## Discover extra outputs

`xi ci` builds packages, checks, devShells, apps, and system configurations
automatically. For custom outputs (`containers`, `images`, etc.), list them in
`.xi.toml`:

```toml
[ci]
extra-outputs = ["containers", "images"]
```

## Validate a monorepo

```sh
xi ci --recursive
```

Walks every `flake.nix` under the project root, runs CI on each, and reports: "N
of M subflake(s) failed CI".

## Fast pre-merge check (no build)

```sh
xi ci --no-build
```

Runs validation only. Useful in pull-request pipelines where a downstream job
does the full build.

## Collect every failure

```sh
xi ci --continue-on-error
```

By default `xi ci` stops at the first FAIL. This flag runs every step and
reports all failures at the end.

## Restrict to the current system

```sh
xi ci --current-system-only
```

Skip cross-system evaluation. Right for local dev; wrong for release CI.

## Disallow import-from-derivation

```sh
xi ci --no-ifd
```

## Standalone checks

If you only want `nix flake check`:

```sh
xi check
```

## Build without CI validation

```sh
xi build .#hello                # single package
xi build --all                  # every output, in one aggregate
xi build --recursive            # subflakes too
```

## Useful CI flags

```sh
xi ci --keep-going           # keep going on build failures
xi ci --show-trace           # detailed eval errors
xi ci --max-jobs 4           # limit parallelism
xi ci --dry-run              # print the plan without executing
xi ci --offline              # no network access
```

### Log capture

There is no flag for plain output any more, and you no longer need one. The old
`--no-nom` existed to stop `nix-output-monitor` from redrawing a live build tree
into your captured log; xi no longer pipes through it, so there is nothing left
to switch off. A captured `xi ci` log is append-only by construction.

If something downstream parses that output, do not parse the human text. It is
written for a person to read and its bytes are not a contract. Read the
`xi.agent/v1` envelope instead, which `xi agent` emits as one JSON object per
line. See [The `xi.agent/v1` Envelope](../../reference/agent-envelope.md) for
the contract and [CLI Reference: Agentic](../../reference/cli.md#agentic) for
the subcommands.

## See also

- [CLI Reference: `xi ci`](../../reference/cli.md#xi-ci--ci-pipeline)
- [Configuration Reference: `[ci]`](../../reference/configuration.md)
