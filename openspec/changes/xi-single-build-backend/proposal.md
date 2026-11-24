# Proposal: xi-single-build-backend

## Why

`xi ci` and `xi build --all` currently shell out to one of two external tools,
and the machinery that picks between them is the source of two filed bugs, a
runtime network fetch, and a dependency pinned where nothing can update it. The
replacement is not a Nix reimplementation. It is deleting a choice nobody
benefits from and reading a log format xi already models.

### 1. The selection path is broken in two independent ways

Both measured from a real operator report: plain `xi ci` printed
`Using nix-fast-build backend` and then
`Failed to run nix-fast-build (is it installed?): No such file or directory`.

| Bead      | Defect                                                                                                                                                                                                                                                                                                                    |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `xi-6jes` | `[build] ci_backend` in user config is promoted to an explicit choice at `crates/xi/src/interface.rs:432`, so `resolve_backend` takes its first arm (`crates/xi-flake/src/lib.rs:1632`) and never probes `$PATH`. A missing tool is a hard failure instead of a fallback.                                                 |
| `xi-b7fv` | `detect_nix_fast_build` (`lib.rs:1625`) has exactly two references in the workspace: its definition and one call in an arm that `interface.rs` makes unreachable. The documented `auto` behaviour never runs, and `--backend auto` cannot reach it because clap cannot distinguish an explicit `auto` from an unset flag. |

Neither is worth fixing if the flag goes away. With no `--backend` and no
`ci_backend` key there is no selection path left to get wrong, so this change
**deletes** both bugs rather than repairing them.

### 2. devour-flake is fetched from the network, pinned in Rust

`crates/xi-flake/src/lib.rs:1529` builds
`github:srid/devour-flake/{DEVOUR_FLAKE_REV}#default` with
`--override-input flake <your ref>`, where the revision is a Rust constant at
`lib.rs:106`.

Three consequences, all independent of the backend question:

- **`--offline` cannot work** on a cold store. The flag exists
  (`docs/guides/develop/ci.md` documents `xi ci --offline`) and the build path
  begins by fetching a third-party flake.
- **The pin is invisible to Nix.** It is not in `flake.lock`, so
  `nix flake metadata` cannot report it, `xi doctor` cannot check its freshness,
  and no update tooling touches it.
- **It is a supply-chain dependency for an expression.** devour-flake's whole
  mechanism is a wrapper flake whose `default` package depends on every output
  of its `flake` input. xi can emit that itself.

### 3. The pieces a native scheduler needs are already built

This is the part that makes the change tractable rather than ambitious.

| Piece                                           | Where it already exists                                                                                                                                                                                             |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Typed model of `nix --log-format internal-json` | `crates/xi-nixlog`, with `ActivityKind::{Build, Builds, Substitute, CopyPath, FileTransfer, BuildWaiting, QueryPathInfo, …}` decoded off the wire, plus `activity.rs`, `progress.rs`, `session.rs`, `graph_view.rs` |
| Output discovery                                | `step_eval_all_systems` at `crates/xi-flake/src/ci.rs:205` already runs `nix flake show --json [--all-systems]` and returns the parsed tree                                                                         |
| Which outputs are buildable                     | `FlakeOutputKind::Derivation` in `crates/xi-core/src/flake_output.rs:222`, which `openspec/project.md` names as the single source of truth for output categories                                                    |
| Concurrent orchestration of nix invocations     | `crates/xi-flake/src/ci.rs:621` already runs five validation steps under `std::thread::scope`                                                                                                                       |
| A live renderer to feed                         | `crates/xi-live`, which `xi-nixlog`'s module doc names as an implementor                                                                                                                                            |

`xi-nixlog`'s own module documentation states the rule this change depends on:
**"Nothing live can be built on text."** The scheduler is the first consumer
that needs exactly that, and it is the one thing `nix-fast-build` cannot give
us, because it forwards rendered output rather than structured events.

## What changes

One way to build every output of a flake. No `--backend` flag, no `ci_backend`
config key, no external tool but `nix` itself.

Three phases, each shippable alone and each reducing surface:

1. **Delete devour-flake.** xi emits the aggregator expression itself. One
   backend remains, the network fetch and the Rust-pinned revision are gone, and
   `--offline` becomes honest.
2. **Own the scheduling in Rust.** Discover via the `nix flake show --json` xi
   already runs, filter through `FlakeOutput`, then build with a single
   `nix build` carrying every installable, `--keep-going` and
   `--log-format internal-json`, consumed through `xi-nixlog` for per-derivation
   outcomes and progress. The `--backend` flag and the config key are removed
   here.
3. **Decide on `nix-eval-jobs` with a measurement, not an opinion.** Only if
   phase 2's numbers justify it, and only as an internal accelerator that never
   appears in the interface.

## What this is explicitly NOT

Stated first because the request that prompted this change asked for "a native
rust that handles eval and parallel build", and two thirds of that phrase
describe work this change refuses.

- **Not a Nix evaluator.** Evaluating a flake means running a lazy functional
  language with import-from-derivation and the full builtins surface.
  `nix-eval-jobs` is not a reimplementation either: it is C++ linking
  `libnixexpr`, Nix's own evaluator, forking workers that share one eval cache.
  The Rust options are FFI against an API with no stable C ABI, which would pin
  a Nix version and fight xi's Lix support, or Tvix, which is a separate
  multi-year project. `openspec/project.md` already concedes the premise: "Nix
  is required at runtime."
- **Not a builder.** The sandbox, cgroups, store protocol and substituter logic
  live in `nix-daemon`. A native parallel builder is a daemon reimplementation.
- **Not a worker pool.** This deserves its own line because it is the intuitive
  design and it is wrong here. See the design document: a single `nix build`
  carrying every installable already evaluates them in one process and schedules
  them against `max-jobs`, so hand-rolling a pool in Rust would replace Nix's
  scheduler with a worse one while also losing the shared eval cache.

What is actually being reimplemented is **the scheduler's driver**: which
installables to hand Nix, in what grouping, and how to report what came back.
That is where `nix-fast-build`'s value lives and it is portable.

## Impact

- **Affected specs**: a new `xi-flake-build` capability.
- **Affected code**:
  `crates/xi-flake/src/{lib.rs,ci.rs,args.rs,project_config.rs}`,
  `crates/xi/src/{interface.rs,config.rs}`, and the three
  `modules/*/package.nix` files that currently expose `ci_backend` and package
  `nix-fast-build`.
- **Deletes**: `CiBackend`, `DEVOUR_FLAKE_REV`, `detect_nix_fast_build`,
  `resolve_backend`, `build_all_nix_fast_build`, `build_all_for_flake_ref`, the
  `--backend` flag, `XI_CI_BACKEND`, and the `[ci] backend` /
  `[build] ci_backend` keys.
- **Closes**: `xi-6jes` and `xi-b7fv`, by removing the code they describe.
- **Breaking**: yes, and it needs a migration note. `--backend`,
  `XI_CI_BACKEND`, `[ci] backend` and `[build] ci_backend` all disappear. A
  config carrying them must warn rather than fail, because the operator who
  reported `xi-6jes` has `ci_backend = "nix-fast-build"` in their config today
  and an unknown-key hard error would be a second outage.
- **Risk**: the eval-cache question in phase 3, and per-output failure
  isolation. A single `nix build` fails the whole invocation without
  `--keep-going`, so the reporting quality of phase 2 rests entirely on
  `xi-nixlog` correctly attributing failures to derivations. That is assertable
  against committed fixtures and is task 2.6.
