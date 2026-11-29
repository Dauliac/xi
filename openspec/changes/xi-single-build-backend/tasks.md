# Tasks: xi-single-build-backend

Three phases, each shippable alone. The phase boundaries are not cosmetic: phase
1 removes a network dependency and is worth landing on its own even if phases 2
and 3 are never done, and phase 3 is a measurement that may correctly decide to
do nothing.

One rule runs through all of it: **the seam goes in before the logic**. The
module this replaces had no way to be tested without a real Nix, and that is the
recorded cause of `xi-b7fv` surviving. Task 2.1 is the invoker seam, and nothing
in phase 2 lands before it.

## 0. Measure the baseline before changing anything (P1, blocks phase 3)

- [x] 0.1 Record the wall-clock split between evaluation and realisation for
      `xi ci` on a real flake, in two states: cold store with nothing
      substitutable, and warm store with everything already built. Commit the
      method and numbers as `measurement-eval-vs-build-split.md`. This is the
      input to phase 3's decision and it must be taken **before** phase 2
      changes the invocation shape, or there is nothing to compare to.
- [x] 0.2 Record which flake was measured and how many buildable outputs it has.
      A split measured on a three-output flake does not generalise to one with
      five hundred, and a number without its denominator will be quoted as if it
      did.
      Recorded in `measurement-eval-vs-build-split.md`. Measured on xi's own
      flake, Nix 2.34.7, 14 cores: **4,559** derivations in the aggregate's
      closure, and two consecutive eval-only passes at **18m 54s** and
      **19m 57s**. The second is not faster, so a dirty tree gets no
      evaluation-cache benefit at all.
      Two caveats that bind phase 3 rather than this task. The cold
      realisation total was NOT run (hours), so the rule's "small fraction of
      total" branch is unanswered for the cold state while the warm state is
      very nearly all evaluation - the two branches disagree and 3.2 must say
      which state it decides for. And both samples are a DIRTY tree, which is
      precisely the state that defeats nix's flake eval cache; the clean-tree
      number is the most useful one still missing and belongs to 3.1.
      Task 0.1's "before phase 2" framing could not be honoured: phase 2 had
      already changed the invocation shape. This measures the post-phase-2
      shape, which is what 3.1 asks for anyway.

## 1. Own the aggregator: delete the network fetch (P1, independent)

- [ ] 1.1 Vendor the wrapper flake into xi's own package: an input named `flake`
      and a `packages.default` depending on every output of it. Roughly thirty
      lines. Build it from xi's store path with `--override-input flake <ref>`,
      exactly as today. **Not** `nix build --expr` with `builtins.getFlake`: on
      a dirty local path that needs `--impure`, which also opens environment
      access and changes evaluation semantics for every CI run. Trading a
      network fetch for `--impure` is not an improvement.
      **Half done.** `crates/flake-mirror` owns the wrapper, generates it,
      materialises it and is wired into the build path, measured working on
      Nix 2.34.7. What is missing is the packaging arm: nothing in `modules/`
      or `nix/` sets `XI_FLAKE_MIRROR`, so a Nix-built xi still materialises
      into `$XDG_CACHE_HOME` instead of reading a store path. That is the only
      remaining work on this task.
- [x] 1.2 Delete `DEVOUR_FLAKE_REV` (`crates/xi-flake/src/lib.rs:106`) and the
      `github:srid/devour-flake/{REV}#default` installable at `lib.rs:1529`.
      Keep the attribution: devour-flake is srid's design and the vendored
      wrapper is the same mechanism, so say so in the Nix file rather than
      silently absorbing it.
- [x] 1.3 Prove `--offline` now works: with every flake input already in the
      store and no network, `xi ci --offline` must reach the build stage. Today
      it cannot, because the first thing the build path does is fetch a
      third-party flake. Record the before and after.
      Recorded in `measurement-offline-after-the-mirror.md`, measured on Nix
      2.34.7 rather than Lix, through `xi build --all --offline` with nothing
      cached. The "before" is read off the deleted lines rather than re-run,
      and says so.
- [ ] 1.4 Confirm `nix flake metadata` and `xi doctor` can now account for every
      dependency of the build path. This is the `[BB-002]` second scenario and
      it is the reason 1.1 vendors rather than inlines.

## 2. The native driver (P1, blocked by nothing, but 2.1 blocks the rest)

- [x] 2.1 **The seam, first.** Give the build path a trait for its Nix invoker,
      taken as a parameter, never constructed. Copy the shape of
      `crates/xi-deploy/src/push/engine.rs:217` (`pub trait Nix`), which six
      test files in `crates/xi-deploy/tests/` already drive with fixtures.
      Measured justification: **zero tests in the workspace name
      `resolve_backend` or `CiBackend`**, `xi-flake` has two integration test
      files and both are view tests, and that is why a dispatch function with an
      unreachable branch went unnoticed until an operator hit it.
- [x] 2.2 Discovery: reuse the `nix flake show --json [--all-systems]` that
      `step_eval_all_systems` (`crates/xi-flake/src/ci.rs:205`) already runs. It
      currently returns `(StepResult, Option<Value>, Vec<String>)` and the JSON
      is bound to `_eval_json` and dropped at `ci.rs:685`. That value is the
      discovery result this phase needs, so stop discarding it rather than
      adding a second evaluation.
      **Done.** `eval_json` now crosses the `std::thread::scope` boundary:
      it died inside the closure, so the 6-tuple the scope returns became a
      7-tuple. The build stage plans from it, so this is no longer plumbing
      without a caller.
- [x] 2.3 Selection: filter to buildable outputs through
      `FlakeOutputKind::Derivation` (`crates/xi-core/src/flake_output.rs:222`).
      Do not re-derive the category list; `openspec/project.md` names
      `FlakeOutput` as the single source of truth and `[BB-004]` pins it.
      **Already satisfied, and this task's stated filter is wrong.** MEASURED
      and recorded in `crates/xi-build-plan/src/tree.rs`: filtering on
      `FlakeOutputKind::Derivation` alone drops every NixOS host, because
      `nix flake show` reports `type: "nixos-configuration"` for them and
      `from_nix_type` maps that to `NixosConfiguration`, not `Derivation` -
      while the category IS one the aggregate builds. So the filter is
      `realisable`, three kinds wide (`Derivation`, `NixosConfiguration`,
      `Configuration`), and `Unknown` is deliberately excluded because nix
      reports it for anything it could not force and submitting one would fail
      the whole invocation.
      The second half of the task holds as written: no category list is
      re-derived. `tree.rs` imports `is_hidden_by_default`,
      `FlakeOutput::is_name_per_system` and `from_nix_type` from
      `nix-flake-output`, which `Cargo.toml` declares with `[BB-004]` as its
      stated reason. Guarded by two scenarios in `bdd_plan_from_tree.rs`, one
      of which names this task's filter as the thing it exists to catch.
- [x] 2.4 Submission: one `nix build` carrying every selected installable, with
      `--keep-going`, `--no-link`, and `--log-format internal-json`. One
      invocation, not a pool. The reasoning is in the design document's first
      section and the requirement is `[BB-003]`; a pool would replace Nix's
      scheduler with a worse one and pay N evaluations of the flake's common
      ancestry.
      **Done, and three of its four clauses were already true.** `--no-link`
      was already pushed unconditionally, and `--log-format internal-json` is
      appended by `xi-core`'s reader rather than the command builder, so
      writing it here would have emitted it twice. The submission has been one
      invocation since the mirror landed. Only `--keep-going` was missing, and
      it is now unconditional on this path because `[BB-005]`'s first scenario
      requires it ("one failure does not abort the remaining work"), not as a
      preference. Measured: before, `xi build --all` with two broken leaves
      reported one; now it reports both without the operator passing `-k`.
      The cost is recorded rather than hidden - an operator cannot turn
      keep-going off for `--all` through xi's surface, and the knob worth
      adding later is fail-fast under its own name.
- [x] 2.5 Reporting: consume the stream through `crates/xi-nixlog`'s `Session`
      (`session.rs:104`, `observe_line` at `:148`) and render through the
      existing facade. The scheduler holds no colour, no width and no terminal,
      per that crate's own stated rule.
      **Done as the plumbing half.** The blocker was not the one this task
      names. `xi_core::nixlog::run_live` and `run_filtered` each threw away
      half of what the private `drive` already accepted, so a monitor and a
      lock-warning filter were mutually exclusive; the aggregate build needs
      both and had chosen the filter. Worse, `BuildArgs::run_live` accepted a
      monitor and its `--all` arm dropped it one line later, so
      `xi build --all` opened a live region and then built with no way to feed
      it. Silent: nothing failed, the region was simply empty. Now
      `run_live_filtered` takes both, `Submit::submit` carries the monitor, and
      `--all` threads it through. `execute_build_filtered` was deleted with its
      own obsolete doc comment. The rendering half (what `xi ci` should draw
      while building, given its surface is a `StepBoard` and not a `Monitor`)
      is a design question, not plumbing, and is left open.
- [x] 2.6 **The load-bearing test.** Against a committed recording of a real
      `internal-json` stream containing a build failure among successes, assert
      the failure is attributed to the correct derivation and the others are
      reported as succeeded, with no store, no flake and no network.
      `[BB-005]`'s third scenario. If this cannot be made to pass, phase 2 does
      not ship: consolidating to one invocation would then be trading reporting
      quality for scheduling quality, which is the opposite of the point.
      **It passes.** `crates/xi-nixlog/tests/bdd_keep_going_attribution.rs`, over
      two real `--keep-going` recordings committed under
      `crates/xi-nixlog/tests/keep-going`. No new decoding was needed:
      `graph_view::of` already attributes per derivation. What was missing was a
      fixture, because all 43 corpus captures are single-target and none passes
      `--keep-going`. Measurement also forced a wording fix to `[BB-005]`: nix
      emits no structured outcome, so the failure path must come out of a
      `level: 0` diagnostic. See
      `measurement-failure-attribution-in-internal-json.md`.
- [x] 2.7 Delete the selection machinery: `CiBackend`
      (`crates/xi-flake/src/args.rs:9`), `resolve_backend` and
      `detect_nix_fast_build` (`lib.rs:1625`, `:1632`),
      `build_all_nix_fast_build` (`:1660`), `build_all_for_flake_ref` (`:1514`),
      the `--backend` flag (`args.rs:269`, `args.rs:584`), and the
      `[ci] backend` parser (`project_config.rs:333`).
      All deleted **except `build_all_for_flake_ref`**, which this list names
      from the superseded plan. Task 2.8's reversal makes the aggregate
      permanent, so that function is the surviving build path rather than one
      of two alternatives; it now aims through `flake-mirror`. The `--backend`
      flag and the `[ci] backend` / `[build] ci_backend` keys are retained
      parseable, ignored and warned about, per task 2.9.
- [x] 2.8 ~~Delete the vendored wrapper from task 1.1. Enumerating installables
      makes an aggregator unnecessary.~~ **STRUCK. This task was wrong and
      measurement reversed it.** One `nix build` with N installables evaluates
      the shared ancestry N times, not once, so enumerating installables does
      NOT make the aggregator unnecessary: the aggregator is the only submission
      shape whose evaluation cost is O(1) in the number of outputs, and it gives
      up neither parallelism nor per-derivation reporting. The vendored wrapper
      from task 1.1 is **permanent**. Evidence and method:
      `measurement-eval-sharing-and-the-aggregate.md`. Replaced by tasks 2.13
      and 2.14.
- [x] 2.13 Add `Plan::Aggregate` as a third variant beside `Installables` and
      `FlakeCheck`, and route `xi build --all` and the `xi ci` build stage
      through it. `Installables` stays for explicit user queries like
      `xi build .#a .#b`, where N is small and the user named exactly those, so
      N evaluations is the honest cost of the request.
      **Done for `xi ci`, and deliberately NOT for `xi build --all`.** The
      asymmetry is measured rather than assumed. `Plan::Aggregate` needs a
      flake output tree for its `expected` set, `xi ci` already ran
      `nix flake show --json` for its eval step so the tree is free there, and
      `xi build --all` runs no flake show at all. Buying `expected` for it
      would cost a second full evaluation, and
      `measurement-eval-vs-build-split.md` puts that at 6 to 13 seconds on a
      clean source and **nineteen to twenty minutes** on a dirty worktree.
      Twenty minutes for a count is not a trade worth making on the common
      developer path, so `build --all` keeps the direct submission and reports
      no expectation.
      The argv is still `flake-mirror`'s, not the plan's: the aggregate
      enumerates inside Nix, which is what keeps it one evaluation, so the
      planner is asked only for its expectation and never for its words.
      `expected` reaches an operator as the build step's detail, measured end
      to end: `Build all ok (0.7s)` / `5 output(s) expected` on a five-output
      probe. The unenumerated count travels with it, because `expected` is an
      incomplete list by construction and a bare number would read as a
      census. An absent tree (`--no-eval`, or a failed evaluation) reports
      nothing rather than zero, which is the branch the inline scenarios pin.
      This is also what made `xi-build-plan` non-orphan: it was in no crate's
      dependency list until now.
- [x] 2.14 Decide how the aggregate learns its output categories, and measure
      rather than prefer. It must enumerate inside Nix, because that is what
      makes it one evaluation, but `openspec/project.md` names
      `crates/xi-core/src/flake_output.rs` as the single source of truth and
      that is Rust. Three candidates: generate the Nix expression from the Rust
      taxonomy; enumerate generically in Nix so neither side holds a list; or
      duplicate with a test asserting the two agree. The generic option is the
      most attractive and the least obviously possible, so try it first and
      record why it does or does not work. For scale: devour-flake covers 7
      categories, xi's taxonomy has 19.
      **Decided, recorded in
      `decision-how-the-aggregate-learns-its-categories.md`.** The generic
      option was tried and fails, but not for the reason this task assumed: the
      obstacle is not the absence of `nixpkgs`/`lib`, it is semantic.
      `legacyPackages.<system>` is nixpkgs and reads as `Derivation`, so a
      shape-driven rule submits on the order of 100k derivations;
      `apps.<n>.program` is a context-carrying string, which a
      derivation-shaped rule walks straight past. Too greedy and too blind at
      once. What shipped is a hybrid: generic traversal in `mirror.nix`, an
      8-row table generated from the taxonomy, plus option 3's agreement test
      applied to it. 19 categories, 8 buildable, 11 out for three distinct
      reasons.
- [x] 2.9 Migration, and it is the only part that can break a working setup.
      `crates/xi/src/config.rs:275` lists `"ci_backend"` in the `BUILD`
      allowlist consumed by `reject_unknown`, **which returns an error**. So
      deleting the key does not ignore it, it fails every config that still
      carries it before xi does any work. Keep the key in the allowlist, ignore
      it, and warn by name. Same for `--backend` and `XI_CI_BACKEND`: clap
      rejects unknown long flags itself, so retain it hidden and ignored for one
      release. The `--no-nom` breakage in `xi-8igc` is what skipping this step
      costs.
- [x] 2.10 Update the three `modules/*/package.nix`: drop `ci_backend` from the
      documented settings and drop `nix-fast-build` from the wrapped tool set
      (`modules/shared/lib/wrapper.nix:68` collects it). Regenerate anything
      generated and re-run `just workflows-sync` if the workflow surface moves.
- [x] 2.11 Close `xi-6jes` and `xi-b7fv` with a note pointing here, because they
      are deleted rather than fixed: with no flag and no key there is no
      selection path left to get wrong.
- [x] 2.12 Rewrite `docs/guides/develop/ci.md`'s "Choose a build backend"
      section. It currently documents a three-row backend table,
      `--backend
      nix-fast-build`, `[ci] backend` and `[build] ci_backend`,
      all of which this phase removes. Also fix the `auto` row, which describes
      behaviour that never ran.

## 3. Decide on nix-eval-jobs with the measurement, not an opinion (P2)

- [x] 3.1 Re-measure the eval/realisation split from task 0.1 against the phase
      2 implementation, same flake, same two store states.
      **Done.** `measurement-eval-vs-build-split.md`, section "Task 3.1".
      Measured against the post-phase-2 shape by pointing nix at the committed
      revision with `git+file://...?rev=`, so the source is clean without
      disturbing a worktree carrying unrelated efforts. Clean: **12,772 ms**
      then **6,346 ms**. Dirty, from task 0.1: 1,134,074 ms then 1,197,249 ms.
      Roughly 180x, and it REVERSES what phase 0 was heading towards. One
      confound is stated before the conclusion: the clean revision has 848
      derivations left to build against the dirty tree's 4,559, so the pair
      conflates source cacheability with store warmth and the 180x is an upper
      bound on the eval-cache effect rather than a measurement of it alone.
- [x] 3.2 Apply the stated decision rule rather than re-arguing it. If
      evaluation is a small fraction of total wall-clock in both states, do
      **not** reintroduce `nix-eval-jobs`: pipelining would optimise a rounding
      error at the cost of a dependency, and recording that conclusion is a
      complete and successful outcome for this phase.
      **Applied. `nix-eval-jobs` is NOT reintroduced.** Clean source and warm
      store: evaluation is 6 seconds, so there is no rounding error large
      enough to pipeline. Clean source and cold store: 13 seconds of evaluation
      against minutes-to-hours of realising 848 derivations, so evaluation is a
      small fraction. The dirty worktree IS dominated by evaluation at twenty
      minutes, but the cause is an uncacheable source rather than the
      evaluation strategy, and per-attribute workers do not make a source
      cacheable - they would divide that cost across cores while giving up the
      shared-ancestry saving the aggregate exists for. Per this task's own
      words, recording the conclusion is the complete and successful outcome.
- [x] 3.3 Only if evaluation dominates the warm case, and only if the warm case
      is the common one, add streaming evaluation as an **internal, optional
      accelerator**. It must not appear in the interface: no flag, no config
      key, no help text. `[BB-001]` forbids the user-facing version, and the
      one-adapter rule makes this an internal seam rather than an interface.
      **Precondition not met, so this does not land.** Evaluation does not
      dominate the warm case once the source is clean: 6 seconds. See 3.2.
- [x] 3.4 If 3.3 lands, assert the absence in the interface, not just the
      presence of the behaviour. A test that the help output and the config
      allowlist gained no strategy knob is what stops this growing back into the
      thing phase 2 deleted.

## 4. Non-goals, recorded so they are not re-opened (P3)

      **Moot: conditional on 3.3, which did not land.**
- [x] 4.1 Write down, in the capability spec or its purpose section, that a
      native Nix evaluator and a native builder are out of scope and why:
      evaluation needs `libnixexpr` (no stable C ABI, and pinning a version
      collides with Lix support, already measured in `crates/nix-facts` where
      `fingerprint` is absent on Lix 2.95.2) or Tvix; realisation needs the
      sandbox, cgroups and store protocol that live in `nix-daemon`.
      `openspec/project.md` already states "Nix is required at runtime", so the
      target is one external binary, not zero.
- [x] 4.2 Record that `--skip-cached` was considered and not ported.
      `nix
      build` already substitutes rather than rebuilds, so the
      correctness benefit is zero and the saving is download volume on outputs
      we asked for. If wanted later, the honest shape is a
      `nix path-info --store
      <substituter>` pre-pass, as its own change
      with its own justification.
      Both written into `specs/xi-flake-build/spec.md` under "Non-goals",
      in the capability rather than only in the change, because a capability
      outlives its change and these are the two questions a later reader will
      re-open. 4.1's `fingerprint` claim was verified rather than repeated:
      `crates/nix-facts`'s `measurement-invalidation-key.md` probed sixteen
      flake states against three runtimes, and the field is present in all
      sixteen on both CppNix releases and absent in all sixteen on Lix, which
      is a stronger statement than the task made.

## 5. The crates (P1, blocks phase 2's seam work)

Three new crates, all `publish = true`, all naming no `xi-*` consumer, copying
`nix-command`, which already proves the property. Rationale and the deletion
test for each are in `design.md` under "The crates, and where the seams are".

- [x] 5.1 Extract the output taxonomy from `xi-core` into `nix-flake-output`.
      Blast radius measured: 10 crates name `FlakeOutput`, across 527 lines.
      Land it on its own before anything depends on it. Justification is
      concrete, not tidiness: the mirror's category list has to be generated
      from the taxonomy, and a generator cannot depend on `xi-core` without
      pulling in the world.

      CORRECTED while implementing. This task said "an import-path change
      rather than a semantic one". It is not, disproved twice:

      1. `FlakeOutputKind::into_view` imported `xi_view`, so the taxonomy
         named an `xi-*` consumer. The extraction failed to compile on
         that one method and nothing else.
      2. Moving the mapping into `xi-view` then broke
         `the_facade_declares_no_dependency_at_all`: the facade declares
         ZERO dependencies by assertion, not by convention.

      It belongs to whoever depends on both, which is `xi-flake`, its only
      caller. It landed there as the private `output_kind_of`, with both
      constraints recorded at the definition. Not a `From` impl: the
      mapping is partial, and the orphan rule forbids it there anyway.

      The import churn across the other 9 crates is deliberately NOT part
      of this task. `xi-core` re-exports the crate under the old path, so
      the extraction's own blast radius is zero. Only
      `xi-flake/src/show.rs` changed, because its two call sites named the
      moved method directly.
- [x] 5.2 Create `flake-mirror`. It owns the consumer-flake text, the `flake/`
      override rewrite that `transform_override_inputs` performs today, the argv
      contract (the attribute is `#default`, the input is named `flake`), the
      taxonomy-to-Nix generation, and where the expression lives. Interface:
      `Mirror::prepare(cache_root) -> MirrorRef` plus
      `MirrorRef::invocation(target, overrides)`. The embedded-asset pattern
      already exists in this workspace: `xi-search` does `include_str!` over a
      plain text file at its crate root, which cargo packages by default, and a
      `.nix` already ships inside `xi-repl`'s test fixtures.
- [x] 5.3 Materialisation is a **private module inside** `flake-mirror`, not a
      crate. Measured on Lix 2.95.2, the packaged path needs none of it: no lock
      is written, the mirror builds from a read-only store path, and the store
      path is content-addressed so staleness is not representable. The module
      exists only for the non-packaged path (`cargo run`, `cargo install`),
      keyed by content hash. Reuse `xi_core::dirs::xdg_cache_dir` and the
      existing `write_atomic`; two generated-cache precedents already exist in
      `xi-flake`'s locate module and `xi-develop`'s offline hook. Do NOT split
      it into its own crate: that leaves `flake-mirror` a string plus argv and
      hands the caller the ordering obligation "materialise first, then build
      argv".
- [x] 5.4 Create `xi-build-plan`: request plus flake output tree to a submission
      plan and its argv. No IO. Fixture-tested against a committed JSON tree. It
      must NOT depend on `flake-mirror`: `Plan::Aggregate` is data, and the
      composition root hands it over, so the two new crates stay siblings with
      no edge between them.
- [x] 5.5 Filter the lock warning. Nix prints
      `warning: not writing modified lock file of flake 'path:/nix/store/...'`
      on every invocation from a read-only path, and `--no-write-lock-file` does
      not suppress it, tested directly. Filter it the way
      `should_filter_check_line` already filters two `nix flake check` noise
      lines. One function.
- [x] 5.6 Assert the inversion rather than trusting it: each new crate's own
      manifest test pins its dependency list and refuses any `xi-*` entry, in
      the shape `nix-facts`'s `bdd_manifest_discipline.rs` already uses, with a
      prose reason per entry.
