# Design: xi-single-build-backend

## The decision that shapes everything: do not build a worker pool

The intuitive reading of "reimplement nix-fast-build in Rust" is: spawn a
bounded pool of `nix build` processes, one per derivation, and schedule them.
That is the wrong design and it is worth saying why first, because it is the
design this change will otherwise drift into.

`nix-fast-build` is a Python **driver**. It composes three things it did not
write: `nix-eval-jobs` for evaluation, `nix build` for realisation, and
`nix copy` for upload. Its pool exists because `nix-eval-jobs` streams one
derivation at a time and something has to consume that stream.

If xi hand-rolls the same pool, it pays twice:

| Cost                            | Why                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A worse scheduler               | `nix build` given N installables already schedules them against `max-jobs`, honours `max-substitution-jobs`, respects the daemon's build slots, and handles remote builders. N separate invocations each apply `max-jobs` independently, so they oversubscribe the machine, and measurement shows two of three processes sitting in `actBuildWaiting` on a shared lock rather than doing work. |
| Idle waiting instead of working | Measured: three concurrent processes over a shared dependency took 13s against 10s for the single invocation, and the gap grows with the depth of the shared closure.                                                                                                                                                                                                                          |

CORRECTION, recorded because this table had a third row that was false and the
error is load-bearing. It read: "N evaluations instead of one. Each
`nix build .#attr` process has its own evaluator ... One invocation with N
installables evaluates that ancestry once."

The second sentence is wrong. **One invocation with N installables evaluates the
shared ancestry N times**, exactly like N separate invocations. Measured on Lix
2.95.2 by counting `builtins.trace` firings: 1 installable fires once, 10
installables in one command fire ten times, and the same work reached through
one aggregate derivation fires once. With the shared binding made expensive, the
wall clock is 233ms, 1255ms and 240ms respectively.

The mechanism is that a flake's `outputs` is a function, so resolving each
installable calls it again and nothing memoised in the previous call is reused.
Full method in `measurement-eval-sharing-and-the-aggregate.md`.

So the shape is: **one `nix build`, and read the structured log.** Nix keeps its
scheduler; xi owns deciding what goes in and reporting what came out. What goes
in is not always a list of installables, and section "The aggregate is
permanent" below replaces what this document previously said about that.

## What is actually being replaced, layer by layer

Separating these is the whole analysis, because they have different answers and
the original request bundled them.

| Layer                                        | Who owns it today                                            | Portable to Rust?             |
| -------------------------------------------- | ------------------------------------------------------------ | ----------------------------- |
| Deciding which outputs exist                 | `nix flake show --json`, already called at `ci.rs:205`       | Already ours                  |
| Deciding which are buildable                 | `FlakeOutputKind::Derivation`, `flake_output.rs:222`         | Already ours                  |
| Evaluating an attribute to a derivation      | `libnixexpr`, via `nix`                                      | **No.** See below             |
| Scheduling realisation                       | `nix-daemon` plus `nix build`'s own queue                    | **No, and we do not want to** |
| Deciding the grouping and reporting outcomes | `nix-fast-build` (Python) or devour-flake (a Nix expression) | **Yes. This is the change**   |

The two "no" rows are the ones the original request called native eval and
parallel build. Evaluation means running a lazy functional language with
import-from-derivation; the Rust routes are FFI against an API with no stable C
ABI, which would pin a Nix version and collide with xi's Lix support (
`crates/nix-facts` already measured one such divergence, `fingerprint` absent on
Lix 2.95.2), or Tvix, which is a separate project of years. Realisation means
the sandbox, cgroups, the store protocol and substituter negotiation, all of
which live in the daemon.

Nothing here regrets that. `openspec/project.md` already states "Nix is required
at runtime", so the goal is **one external binary, not zero.**

## Why xi can do this well and nix-fast-build cannot

`nix-fast-build` reports by forwarding rendered output. xi has a typed model of
the wire: `crates/xi-nixlog` decodes `nix --log-format internal-json` into
`ActivityKind::{Build, Builds, Substitute, CopyPath, FileTransfer,
BuildWaiting, QueryPathInfo, …}`,
with `activity.rs`, `progress.rs`, `session.rs` and `graph_view.rs` on top. Its
module doc states the governing rule: **"Nothing live can be built on text."**

That changes what "per-output failure isolation" costs. nix-fast-build buys
isolation with one process per derivation. xi can buy it with one process and
`--keep-going`, attributing each failure to its derivation from the event
stream. Same reporting granularity, one invocation, Nix's own scheduler intact.

This is the load-bearing claim of the whole change, so it is the one that gets a
test against committed fixtures rather than a demo (task 2.6). `xi-nixlog`
already ships a corpus; if it cannot attribute a failure to a derivation, phase
2 does not ship.

## The remaining honest gap: pipelining

One `nix build` with N installables evaluates all N before realising any. A
streaming evaluator lets the first build start while the hundredth attribute is
still evaluating. That latency is the one real advantage left to
`nix-eval-jobs`, and this change refuses to guess whether it matters.

**Phase 3 is a measurement, and these are its terms:**

Measure, on a real flake, the split between evaluation wall-clock and
realisation wall-clock, in two states:

- cold store, nothing substitutable (realisation dominates)
- warm store, everything already built (evaluation dominates)

Then:

| Result                                                           | Decision                                                                                          |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Eval is a small fraction of total in both states                 | Do not reintroduce `nix-eval-jobs`. Pipelining optimises a rounding error and costs a dependency. |
| Eval dominates the warm case and the warm case is the common one | Reintroduce it as an **internal, optional accelerator**, never as a user-facing backend.          |

The second outcome is the only thing that may bring a second tool back, and even
then it does not come back as a `--backend` value. That distinction is the point
of the next section.

## Seam and depth: why the flag must go, not just get fixed

Using the vocabulary deliberately, because "just add a probe" is the cheap fix
and it is the wrong one.

**Today the backend is a shallow seam.** Two adapters sit behind it and they
differ only in which external binary gets executed. The choice is not
encapsulated: it leaks upward into `crates/xi/src/interface.rs:432`, into
`config.rs`'s `ci_backend` field and default, into `project_config.rs:333`'s
`[ci] backend` parser, into `args.rs:269`'s flag and `XI_CI_BACKEND`, and into
all three `modules/*/package.nix`. A caller cannot use `xi ci` without the
concept existing.

**Apply the deletion test.** Delete the seam and complexity vanishes from six
files and three Nix modules, and nothing reappears at the call sites, because no
caller ever wanted to choose. It was a pass-through. That is the definition of a
seam that should not exist.

**Apply the one-adapter rule.** After phase 2 there is one implementation, so
there should be no seam at all. If phase 3's measurement brings `nix-eval-jobs`
back, it becomes an **internal seam**, private to the implementation and used by
its own tests, not an interface a user learns. Internal seams are free;
interfaces are not.

**The replacement module is deep.** Its interface is roughly "given a flake ref,
build every buildable output and stream the outcome per derivation" and its
implementation holds discovery, filtering, installable construction, invocation,
event decoding, failure attribution and reporting. Small interface, large
implementation. That is the trade this change buys.

### The seam that must exist instead

One, and it is not user-facing: the scheduler must **accept** its Nix invoker
rather than construct one, so its tests run with no store, no flake and no
network.

The precedent exists and is confined to the wrong crate.
`crates/xi-deploy/src/push/engine.rs:217` declares `pub trait Nix` and six test
files in `crates/xi-deploy/tests/` drive it with fixture implementations.
`xi-flake` has nothing equivalent: it calls `NixCommand` concretely everywhere.

That absence is not incidental, it is the causal explanation for `xi-b7fv`.
Measured: **zero tests anywhere in the workspace name `resolve_backend` or
`CiBackend`.** `xi-flake` has two integration test files, both view tests, and
seven inline test modules, none touching backend selection. A dispatch function
whose auto-detect arm was unreachable sat there undetected because nothing could
call it without a real Nix.

So the scheduler takes its invoker as a parameter from the first commit. Not for
purity: because the last module in this area that did not is the reason this
change exists.

## The aggregate is permanent, not scaffolding

This section replaces the earlier plan, in which phase 1 vendored the wrapper
flake and phase 2 deleted it again on the grounds that "enumerating installables
makes an aggregator unnecessary".

Measured, the aggregate is the only one of the three submission shapes whose
evaluation cost does not grow with the number of outputs, and it gives up
nothing to get that:

| Submission                | Evals of shared ancestry | Build parallelism                                | Per-derivation reporting           |
| ------------------------- | ------------------------ | ------------------------------------------------ | ---------------------------------- |
| N concurrent processes    | N                        | yes, but independent `max-jobs` and lock waiting | yes, across N streams              |
| 1 command, N installables | N                        | yes, one goal graph                              | yes, one stream                    |
| 1 aggregate derivation    | **1**                    | yes, peak equals `max-jobs`                      | yes, every leaf plus the aggregate |

Both fears about the aggregate were tested and both are unfounded. Building an
aggregate over ten leaves emitted **eleven** `actBuild` events, one per leaf
plus the aggregate, so reporting granularity is identical. A second probe with
four leaves that each take real time reached **peak concurrency 4** under
`--max-jobs 4`, with all four open before any closed and the aggregate building
last, so the aggregate is just the final node in the graph.

So there are three plan variants, not two:

| Surface                               | Plan            | Why                                                                                                 |
| ------------------------------------- | --------------- | --------------------------------------------------------------------------------------------------- |
| `xi build .#a .#b .#c`                | `Installables`  | N is small and the user named exactly these; N evaluations is the honest cost of what was asked for |
| `xi build --all`, `xi ci` build stage | **`Aggregate`** | N is the whole flake, so O(1) evaluation instead of O(N)                                            |
| `xi check`                            | `FlakeCheck`    | `nix flake check` takes no installables                                                             |

### The tension this creates, and it is not resolved here

The aggregate must know which output categories to depend on, and it has to know
that **inside Nix**, because evaluating the list in Nix is exactly what makes it
one evaluation. But `openspec/project.md` names
`crates/xi-core/src/flake_output.rs` as the single source of truth for output
categories, and that is Rust.

devour-flake's own list covers `packages`, `apps`, `checks`, `devShells`,
`nixosConfigurations`, `darwinConfigurations` and
`legacyPackages.<system>.homeConfigurations`. xi's taxonomy has 19 categories,
so a vendored aggregator either duplicates the taxonomy in Nix or is narrower
than xi's own model of a flake.

Three options, and the choice needs its own measurement rather than a
preference:

1. Generate the Nix aggregator from the Rust taxonomy, keeping one source.
2. Have the Nix side enumerate generically over whatever the flake declares, so
   neither side holds a list.
3. Accept the duplication and add a test asserting the two agree.

Option 2 is the most attractive and the least obviously possible.

## The crates, and where the seams are

This section was absent from earlier revisions of this document, which is why
the crate decomposition lived only in bead notes. It is the answer to "atomic
crates that do one thing well, with facade and dependency inversion".

### The lens: split by what can be tested, not by noun

ADR 0001 split Nix state into three crates on the explicit ground that decode
and invalidation are different risks with different test shapes, and that
folding them together means the invalidation test needs a real store and
therefore never gets written. The same lens here yields three new crates.

A tempting decomposition names the nouns: a mirror module, a parallel-build
module, a parallel-eval module. Two of those three describe work Nix does. Build
parallelism is the daemon's, bounded by `max-jobs`. Evaluation is `libnixexpr`'s
and is serial. Writing either in Rust means replacing something that already
works, and the worker-pool measurement in
`measurement-eval-sharing-and-the-aggregate.md` shows what that costs.

### The three

| Crate                                       | Subject                                                                                                   | Testable without                                                  |
| ------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| `nix-flake-output` (extract from `xi-core`) | the output taxonomy: which categories exist and which are buildable                                       | Nix, a store, a network, fixtures. Pure data                      |
| `flake-mirror` (new)                        | the consumer-flake text, the `flake/` override rewrite, the argv contract, and where the expression lives | Nix and a store. Asserts generated text and argv                  |
| `xi-build-plan` (new)                       | request plus output tree to a submission plan                                                             | Nix, a store, a network. One committed JSON tree in, one argv out |

All three are `publish = true` and name no `xi-*` consumer, copying
`nix-command`, which is already exactly that: publishable, with `subprocess` and
`thiserror` as its only dependencies and zero xi crates. Consumers name the
abstraction and never the reverse, and `xtask arch`'s edge class keeps it true
rather than leaving it to convention.

`xi-view` remains the facade: named by everyone, naming nobody.

### Why the taxonomy has to leave `xi-core`

Not tidiness. Two concrete reasons:

- 10 crates already name `FlakeOutput`, across 527 lines in
  `xi-core/src/flake_output.rs`.
- The mirror's category list has to be **generated** from the taxonomy, and a
  generator cannot depend on `xi-core` without pulling in the world.

### Why `flake-mirror` is a crate and not a function

An earlier revision of this document said the mirror was "a vendored Nix
expression plus argv construction" and concluded it was therefore not a crate.
The premise was right and the conclusion did not follow.

Apply the deletion test. Delete it and five things reappear, scattered:

1. the expression's home, today a GitHub URL plus `DEVOUR_FLAKE_REV`
2. the `flake/` rewrite, today `transform_override_inputs`
3. the argv contract: the attribute is `#default`, the input is named `flake`
4. the taxonomy-to-Nix generation of the category list
5. the policy for where the expression lives on disk

### The two new crates are siblings with no edge between them

`Plan::Aggregate` is data. The composition root hands it to `flake-mirror`, so
the planner never learns how a mirror is materialised and the mirror never
learns how a plan was chosen. Both read the taxonomy; neither names the other.

### The port the pipeline needs is not the one `xi-deploy` has

`xi-deploy/src/push/engine.rs` declares `pub trait Nix` with
`build(&self, installable) -> Result<String>`: it returns a finished store path.
A pipeline whose entire purpose is a live event stream cannot use a port that
hands back a completed value, because it would have to buffer and discard the
stream the view depends on. So the build path needs its own streaming port. Two
different ports, and conflating them would lose the animation.

## Phase 1 in detail, and the materialisation question, measured

devour-flake's mechanism is a wrapper flake with an input named `flake` and a
`packages.default` depending on every output of that input, aimed with
`--override-input flake <ref>`.

The tempting replacement is `nix build --expr` with `builtins.getFlake`. It is
wrong here: `getFlake` on a dirty local path needs `--impure`, which also opens
environment access and changes evaluation semantics for every CI run. Trading a
network fetch for `--impure` is not an improvement.

So phase 1 **vendors the wrapper flake into xi's own package** and builds it
from the store path, keeping `--override-input`. The mechanism is unchanged and
now owned: no network, no third-party revision, no Rust constant, and
`--offline` becomes true rather than advertised.

### What the mirror does NOT need, measured on Lix 2.95.2

The intuitive reading is that the mirror needs a generated `flake.nix` plus a
`flake.lock` materialised into a temporary working directory, with code to track
whether that directory exists and regenerate it when stale. Three probes say
otherwise.

| Expected need             | Measured                                                                                                                                                                                 |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| a generated `flake.lock`  | **None.** With `inputs.flake = { }`, an input declared with no url at all, nix writes no lock. Built from a writable directory, and the directory still held only `flake.nix` afterwards |
| a writable temp directory | **None.** The mirror builds from a read-only store path. `nix store add-path`, then build the aggregate with `--override-input`: exit 0, all target packages built                       |
| staleness tracking        | **Not representable.** Adding identical mirror text twice yields the identical store path. Changed text is a different path, and a changed xi package supplies it                        |

So on the packaged path there is nothing to manage. Existence and currency are
both answered by Nix's own content addressing.

### The one real residue

Nix prints
`warning: not writing modified lock file of flake 'path:/nix/store/...'` on
every invocation from a read-only path, and `--no-write-lock-file` does **not**
suppress it. Tested directly.

xi therefore filters that line, exactly as `should_filter_check_line` already
filters two `nix flake check` noise lines today. One function, not a module.

### Where materialisation is still real, and where it lives

Only off the Nix-packaged path: `cargo run` during development, and
`cargo install` from crates.io, since the crate is publishable. There no store
path exists and the embedded text has to be written somewhere. The content hash
is the natural key, which makes staleness decidable rather than heuristic, and
the building blocks already exist: `xi_core::dirs::xdg_cache_dir`,
`write_atomic` under `xi-core`'s sources module, and two generated-cache
precedents in `xi-flake`'s locate module and `xi-develop`'s offline hook.

That concern is a **private module inside `flake-mirror`**, not a separate
crate. Splitting it out would leave `flake-mirror` as a string plus argv, which
is shallow, and hand the caller the ordering obligation "materialise first, then
build argv". Kept inside, the interface is
`Mirror::prepare(cache_root) -> MirrorRef` and the implementation hides codegen,
hashing, store-versus-cache resolution and atomic write.

It is a genuine **internal seam** rather than a hypothetical one, because two
real adapters sit at it: the store path injected by the Nix packaging, and the
materialised cache directory. Number of consumers is not the test; the deletion
test and depth are.

### Phase 2 does NOT delete the wrapper

An earlier revision of this section ended by saying phase 2 would delete the
vendored wrapper because enumerating installables makes an aggregator
unnecessary. That is false and the measurement reversed it: N installables cost
N evaluations of the shared ancestry, so the aggregate is the only submission
shape whose evaluation cost is flat in the number of outputs. The wrapper is
permanent. See "The aggregate is permanent, not scaffolding" above, and task 2.8
in `tasks.md`, which is struck for the same reason.

## `--skip-cached` probably does not need porting

`nix-fast-build --skip-cached` avoids touching outputs already in a cache.
`nix build` already substitutes rather than rebuilds, so the correctness benefit
is zero and the saving is download volume on outputs we asked for.

Not treated as a requirement. If an operator wants it, the honest shape is a
pre-pass with `nix path-info --store <substituter>` over the installable set,
and that is a separate change with its own justification. Recorded here so the
next reader does not assume it was overlooked.

## Migration, which is the only part that can hurt a user today

`--backend`, `XI_CI_BACKEND`, `[ci] backend` and `[build] ci_backend` all
disappear. The operator who reported `xi-6jes` has
`ci_backend = "nix-fast-build"` in their config right now.

And the failure mode here is worse than "a stale key lingers", which is what a
first pass at this paragraph assumed. Measured: `crates/xi/src/config.rs`
validates with `reject_unknown`, against per-table allowlists, and
`"ci_backend"` is the first entry of the `BUILD` const at `config.rs:275`.
`reject_unknown` **returns an error**. So deleting the key from that allowlist
does not ignore it, it makes every config that still carries it fail validation
outright, before `xi` does any work at all.

That turns one outage into two for the operator who filed `xi-6jes`, whose
config carries exactly that key today.

So the removed keys **stay in their allowlists** and become deprecated rather
than unknown: parsed, ignored, and warned about by name. A warning is correct
rather than lenient here, because nothing the operator can write in that key
changes behaviour any more. There is no decision left for them to make and
therefore no reason to stop their build.

The same applies to `--backend` and `XI_CI_BACKEND`, with a difference worth
noting: clap rejects an unknown long flag itself, and no allowlist of ours
controls that. So `--backend` has to be retained as a hidden, accepted, ignored
argument for one release rather than deleted outright, or any script passing it
breaks. `crates/xi-deploy/src/unified_args.rs:391` already shows this
repository's other pattern, a test asserting a removed flag IS rejected, and the
`--no-nom` breakage in `xi-8igc` is what that pattern costs when a caller was
not updated. Deprecate first here, reject later.
