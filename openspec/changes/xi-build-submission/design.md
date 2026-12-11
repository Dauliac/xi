# Design

## The seam

One function, and it is already the right one.

`crates/xi-flake/src/lib.rs:177` `execute_build_live` is documented as "the
shared build flow used by `build`, `check`, and `ci`". It takes a `&NixCommand`
that the caller has already assembled, and hands it to `xi-core`'s one reader.

So the change is entirely **upstream** of that function. Today each verb builds
its own `NixCommand` by hand; after this change each verb builds a `Plan`, asks
it for an `Invocation`, and turns that into the `NixCommand` it already passes
to the same seam. `execute_build_live` itself does not change, which is what
keeps the live-region plumbing, the `Monitor` hand-off and the stream reader out
of scope.

```
verb args ──▶ Plan ──▶ Invocation ──▶ NixCommand ──▶ execute_build_live
              │        │
              │        └─ NeedsMirror ──▶ flake-mirror ──▶ argv
              │
              └─ Installables | Aggregate | FlakeCheck
```

## Decision 1: `flake-mirror` is an extraction, and that is a withdrawal

**Chosen:** move the existing devour-flake implementation out of `xi-flake`.

**Withdrawn:** writing `flake-mirror` as a new crate against
`Invocation::NeedsMirror`'s contract.

This change was scoped as "create the missing crate" until the mirror was
measured. It is not missing. `xi-flake/src/lib.rs:1516-1552` already aims a
pinned devour-flake derivation at a flake ref via `--override-input flake`, and
`:1606` already performs the `flake/` prefix rewrite that `NeedsMirror`'s own
doc comment describes, with three unit tests at `:1811`, `:1825` and `:1845`.

What killed the original plan is the duplication it would have shipped: a second
`transform_override_inputs`, a second `DEVOUR_FLAKE_REV`, and a second place for
the two to drift. The rewrite is nine lines of index arithmetic over an argv
slice; two copies of it agreeing is not a property anything checks.

Recorded here rather than silently dropped, because the next phase reading
`NeedsMirror`'s doc in isolation would conclude the same wrong thing.

## Decision 2: the backend belongs to `flake-mirror`, not to `Plan`

`Plan::Aggregate { flake_ref }` carries no backend. The code has two:
`CiBackend::{Auto, DevourFlake, NixFastBuild}`, resolved by
`xi-flake/src/lib.rs:1633` in the order CLI flag, then `.xi.toml`
`[ci] backend`, then `detect_nix_fast_build()`.

**Chosen:** `flake-mirror` takes the resolved backend and owns both argv shapes.
`Plan::Aggregate` stays as it is.

**Rejected:** a `Plan::Aggregate { flake_ref, backend }`.

The planner's own manifest states the rule this would break: an edge to
`flake-mirror` "would let the planner learn how a mirror is materialised, which
is exactly the coupling the split exists to prevent"
(`crates/xi-build-plan/Cargo.toml`). A backend _is_ a materialisation choice.
`nix-fast-build` is a different binary with a different argv, not a flag on the
same one, so putting it in `Plan` would mean the planner emitting argv for a
program it is forbidden to know about.

`resolve_backend` stays in `xi-flake` and the resolved value is passed in,
because the resolution reads `.xi.toml` and `$PATH`, and `flake-mirror` must be
pure for the same reason `xi-build-plan` is.

## Decision 3: `N = 1` stays on `Plan::Installables`

**Chosen:** one installable is a one-element `Plan::Installables`, not a special
case.

**Rejected:** keeping today's hand-built `NixCommand` for the single-installable
path and using the planner only for `N > 1`.

The rejected option looks cheaper and is the more expensive one: it leaves two
code paths that have to agree about `BUILD_FLAGS`, and `--keep-going`'s comment
(`xi-build-plan/src/lib.rs:34-37`) says the flag is load-bearing for reporting
granularity. A flag that is present on one path and absent on the other is the
defect the planner exists to centralise away.

The visible consequence is stated as a requirement rather than buried: a
single-installable `xi build` gains `--keep-going` and
`--log-format internal-json`, which it already effectively had through
`CommandKind::Build`'s spec, and gains `--no-link`, which it did **not** have
unless `--no-link` was passed. See Decision 4.

## Decision 4: `--no-link` and `--out-link` have to be reconciled

`BUILD_FLAGS` contains `--no-link` unconditionally
(`xi-build-plan/src/lib.rs:38-40`). The `build` verb has an `--out-link` option
that it passes through (`xi-flake/src/lib.rs:268-273`), and a `--no-link` flag
of its own (`:264-266`).

`nix build --no-link --out-link path` is a contradiction, and whichever nix
resolves it to, the operator asked for the other one.

**Chosen:** `Plan::Installables`' argv keeps `--no-link`, and the verb omits the
plan's `--no-link` when `--out-link` was requested. The reconciliation is
expressed as a requirement with a scenario, so it is tested rather than
discovered.

**Rejected:** removing `--no-link` from `BUILD_FLAGS`. It is there because the
aggregate and the multi-installable cases have no single output to link, and
dropping it would litter the working directory with `result-*` symlinks for
every submitted attribute.

This is the one place the measurement found an actual conflict between the
planner as written and the verb as written. It is small, and it is the kind of
thing that becomes a bug report six months later if it is not written down now.

## Decision 5: partial failure is a behaviour change and is stated as one

With `--keep-going` and `N` installables, one `nix build` reports `N` failures
where today's sequential path would stop at the first.

**Chosen:** report every failure, exit non-zero once.

This is better behaviour and it is also a visible change for anything parsing
xi's output. It is listed in the spec so that the implementation does not
"improve" it back into first-failure-wins to keep a test green.

What this change does **not** decide: whether the exit code should distinguish
"some failed" from "all failed". Deferred explicitly. Today's path has one
non-zero code and nothing reads a richer one, so inventing a taxonomy here would
be speculative.

## Gates the implementation must not trip

- **`crates/xi-build-plan/tests/bdd_manifest_discipline.rs`** reads
  `xi-build-plan`'s own manifest as TOML and fails on an `xi-*` dependency or a
  `flake-mirror` dependency. Wiring the planner means adding it to the
  _workspace_ dependency table and to _`xi-flake`'s_ manifest, never the
  reverse.
- **`flake-mirror` must carry the same manifest guard**, for ADR
  `docs/adr/0001-three-crates-for-nix-state.md`'s stated consequence: a
  publishable crate stays xi-agnostic, and "the inversion is a property of the
  manifests, not a convention". `nix-facts` learned this the hard way: its own
  guard comment records eleven TOML spellings that got past a `std`-only check,
  each measured at exit 0 with a forbidden crate in `cargo tree`. Read the
  manifest as TOML, not as text.
- **`cargo xtask arch`**, the `renderer-names-consumer` and
  `consumer-names-renderer` classes. `flake-mirror` is a consumer in that gate's
  taxonomy and must name no renderer.
- **`crates/xi-core/tests/bdd_no_progress_bars.rs`** and the `indicatif`
  inventory rule (`crates/xtask/src/inventory/rules.rs:1137`). The extraction
  must not reintroduce a progress bar while moving code that used to have one.
- **`xi-core/src/flake_output.rs`** stays the single source of truth for the
  output taxonomy. `buildable_installables` takes `categories` as a parameter
  for exactly this reason (`xi-build-plan/src/lib.rs:117-122`); the caller
  supplies them from `FlakeOutput`, and no second list is written.

## What this design deliberately leaves open

- **Whether `xi ci` should use `Plan::Installables` with the full
  `buildable_installables` list instead of the aggregate.** The 5x measurement
  says no for a flake with shared ancestry, but `buildable_installables` exists
  and nothing calls it, so somebody intended a path that enumerates. Not decided
  here; `xi ci` keeps the aggregate.
- **Whether `Invocation::Ready`'s `Vec<String>` should become a typed argv.** It
  is a stringly-typed interface at a crate boundary. Left alone because changing
  it is a `xi-build-plan` API change and this change's premise is that the
  planner is already correct.
