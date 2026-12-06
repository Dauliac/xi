# Proposal: xi-subflake-orchestration

One registry for the flakes nested inside a repository, consumed by the CLI
verbs only - never by eval-time semantics, which flake-parts partitions already
own. Splits "flake tests" from "VM tests" at the orchestration layer while both
stay plain flake outputs underneath.

## Why

Every gap below is measured; the probe or file is cited next to each claim.

1. **Two test worlds, no shared orchestration.** `xi test` drives five backends
   (`crates/xi-flake/src/args.rs:635-647`) against one flake. VM tests are flake
   outputs under a naming convention (`xi-vm-<name>-test`,
   `crates/xi-vm/src/attrs.rs:40-44`) built by `modules/flake-parts/vm.nix`.
   Neither surface knows the other exists.

2. **Nested flakes are undeclared.** They are found by a directory walk with a
   hardcoded exclusion blacklist (`discover_subflakes`,
   `crates/xi-flake/src/lib.rs:1553-1578`). No purpose, no ordering, no
   metadata. The repo has four of them today (`tests/flake-module/`, `docs/`,
   `lab/nix-error-dx/flake/`, plus the planned `tests/vm-lab/`), each wired by a
   different ad-hoc mechanism.

3. **The recursion fetches the whole repository per subflake.** `run_recursive`
   builds subflake refs as `path:{root}?dir={rel}`
   (`crates/xi-flake/src/ci.rs:955`). The `path:` fetcher NARs the entire tree;
   this working tree carries a 6.5 GB `target/` (measured with `du`), which that
   ref shape hashes/copies on every recursive CI run.

4. **The override-input cascade is not applied per subflake.** The cascade
   (`crates/xi-core/src/override_input/mod.rs`) is resolved once, at the
   top-level verb, with the top-level flake dir
   (`crates/xi/src/interface.rs:532-548`). `run_recursive` re-enters `run()`
   inside `xi-flake` with `passthrough: default()` (`ci.rs:959-976`), so a
   subflake's own committed `.xi.toml` `override_input` entries are silently
   ignored during recursion.

5. **No input-version sync.** The parent lock holds 11 nodes; the docs donor
   lock holds ~200 (measured with `jq` on both locks). Nothing detects when a
   subflake's `nixpkgs` drifts from the parent's, and nothing re-pins it.

6. **Test-only inputs have a proven quarantine that tests don't use yet.** The
   docs partition (`nix/default.nix:17,36-49`) keeps `flake-parts-website` and
   `github-actions-nix` out of consumers' locks (verified: none of the ~200
   donor nodes appear in the parent lock). Test-only inputs such as
   `nix-vm-test` still require a whole separate fixture flake to stay
   quarantined (`tests/flake-module/flake.nix:10-15`).

## What Changes

1. **Registry.** A flake-parts option `flakes.<name>`, named to mirror
   flake-parts' core `flake` option (singular: outputs; plural: related flakes -
   trade-offs recorded in `design.md`). No `purpose` taxonomy and no
   `description` field: every declared field is a behavior a verb acts on (both
   withdrawals recorded in `design.md`):
   - `dir` (path, required - the typo guard against `flake.`)
   - `importsParent` (bool, default false - child reads the parent via
     `importFlake`; `--all` orders it after root and a parent edit re-runs it)
   - `ci` (bool, default true - included in `xi ci --all` / `xi build --all`)
   - `tests` (bool, default true - included in `xi test --all`)
   - `syncInputs` (bool, default true - in scope for lock-sync)
   - `outputs` (computed, read-only - the entry's flake imported lazily via the
     vendored flake-compat; see item 8)
   - `flakes` (computed, read-only - the entry's own registry, read lazily from
     its passive data output, so `config.flakes.a.flakes.b` addresses a
     grandchild and `….b.outputs` imports it, dirs composed through `a.dir`)

   The description shown in listings is the flake's own: a flake.nix is an
   attrset literal by construction, so the module reads
   `(import (dir + "/flake.nix")).description or ""` purely at render time - no
   duplication, no drift. Rendered to a passive `xi-subflake-manifest.json`
   exactly as `modules/flake-parts/vm.nix` renders `xi-vm-manifest.json`
   (declared fields and the read description only - never `outputs`). Pure data;
   evaluating it needs no xi binary.

   Entries whose `dir` escapes the flake root (e.g.
   `parent = { dir =
   ../..; }`) are import-only references: listed,
   importable, but never a unit of work for `--all`.

2. **Tests partition.** A `tests` partition
   (`partitions.tests.extraInputsFlake = ./tests/deps`) quarantines test-only
   inputs; `partitionedAttrs.checks = "tests"` surfaces its checks as the
   parent's. In-eval test code gets the parent's inputs and flake-parts modules
   natively (partition `inputs` arg is `inputs // extraInputs`, flake-parts
   `extras/partitions.nix` at the locked rev `17c9d6c`).

3. **Verbs.** `xi ci --all` and `xi test --all` iterate the manifest; no flag
   keeps today's current-flake behavior. `discover_subflakes` is demoted to a
   doctor/drift probe: a `flake.nix` on disk that is not in the registry is a
   warning, not a unit of work.

4. **Recursion ref fix.** Subflake runs reference the subflake directory itself
   (local dir ref, git-fetcher semantics) instead of `path:{root}?dir={rel}`, so
   a recursive run never NARs the repository root.

5. **Per-subflake overrides.** Recursion resolves the override-input cascade per
   subflake directory, reusing `oi::ResolveContext` with the subflake's
   `.xi.toml`/`.xi.local.toml`.

6. **Lock sync.** (a) A pure check derivation reads each registered subflake's
   `flake.lock` (in-tree files, pure `builtins.readFile`) and fails on
   shared-input drift against the parent lock, naming the remedy. (b)
   `xi flake sync` rewrites a drifted subflake lock via
   `nix flake lock <dir> --override-input <name> <parent locked ref>` -
   persistence of that rewrite measured on Nix 2.34.7.

7. **Parallel build fan-in.** `xi build --all` over the registry submits ONE nix
   invocation: outputs are discovered per subflake (the `nix flake show --json`
   xi already runs, `ci.rs:205`), filtered to derivations, and unioned into a
   single `nix build` whose installables span root and every registered
   subflake, under `--keep-going --log-format internal-json`. One derivation
   graph, one scheduler, parallelism across subflakes that today drain serially
   (`run_build_all_recursive` loops one devour invocation per dir,
   `crates/xi-flake/src/lib.rs:337-380`). This composes with
   `xi-single-build-backend`, which deletes the network-pinned devour-flake and
   owns the native scheduler - the fan-in is that change's phase 2 applied
   across the registry, and it must not re-import the aggregator being removed.

8. **`importFlake`: the child→parent import, owned.** xi vendors flake-compat
   (exactly as flake-parts vendors it for partitions) and exposes it three ways:
   `flake.lib.importFlake` next to the existing `flake.flakeModule`
   (`nix/modules.nix:84`) for plain outputs functions; a relative file import
   for xi's own children; and **modules mode** - every `flakes.<name>` entry's
   computed `outputs` option, so a module writes
   `config.flakes.parent.outputs.nixosModules.base` with no let-binding. All
   three read the live working tree (dirty changes visible, no upfront store
   copy), and the third-party `get-flake` input
   (`tests/flake-module/flake.nix:5`) is deleted.

9. **The tree, listing, and targeting.** Nesting recurses: a child using xi's
   flakeModule carries its own `flakes.*`, so the registry is a tree of per-node
   manifests the CLI walks (finite: only inward dirs recurse). Deep entries are
   addressed by dotted path, `a.b`, mirroring `config.flakes.a.flakes.b` (entry
   names therefore forbid `.`). Targeting semantics on `xi ci|test|build`:
   - no flag: the **current node** only - the nearest enclosing flake of the cwd
     (walk-up as `find_flake_root`, `crates/xi-develop/src/flake_detect.rs:25`),
     so running inside `tests/vm-lab` targets vm-lab;
   - `--child <name[.name…]>` (repeatable): exactly those nodes, each with its
     own override cascade and ordering;
   - `--all`: the current node plus all its descendants, transitively;
   - `--child x --all`: x plus all of x's descendants - mixing scopes rather
     than failing;
   - an unknown child name errors listing the known ones.

   `xi flake list` prints the tree (name, direction, dir, each flake's own
   description, behavior fields), descendants indented under their parents,
   unregistered `flake.nix` dirs flagged per node; `--json`. Each node also
   shows its input weight - direct inputs / total lock nodes - read from its
   in-tree `flake.lock` as plain JSON (the parsers exist: `parse_flake_lock`,
   `crates/xi-flake/src/doctor.rs:106`, and `flake_input_names`,
   `crates/xi-core/src/override_input.rs:418`); a node without a lock shows `-`.
   `--inputs` expands each node's direct inputs with their pins, marking the
   ones shared with the parent and the ones drifted from it - the read-only view
   of what `xi flake sync` would rewrite.

## Non-Goals

- **No eval-time subflake semantics in xi.** Partitions are the eval-time
  composition mechanism; they are upstream, vanilla, and already in this repo.
  The registry drives CLI orchestration and bookkeeping only. (A
  `aggregateChecks`-style option that re-exports a child's checks is named and
  deferred in `design.md` for this reason.)
- **No flake-input route for child→parent imports.** Measured and killed in
  `design.md`: a real input to the parent is either a 6.5 GB NAR copy (`path:`)
  or a silent stale-HEAD pin (`git`). The import stays flake-compat's raw-path
  read - change item 8 merely moves it from a third-party input to vendored,
  owned code.
- **No parent↔child cyclic flake inputs.** Unsupported by Nix; the override
  cascade does the job without entering the input graph.
- **No relative-path-input (`path:./…`) dependence.** Not needed by any
  surviving mechanism, and Lix (floor 2.93.3, `crates/xi-core/src/checks.rs:26`)
  support is unverified.
- **No change to the devshell flake stack.** `find_flake_stack`
  (`crates/xi-develop/src/flake_detect.rs:7`) walks up for devshells and is
  untouched.
- **Nothing may require the xi CLI.** Every flake, including ones using xi's
  flake-parts modules, must keep evaluating and checking under plain `nix` - the
  manifest is inert JSON, the checks are plain derivations, and `xi flake sync`
  only automates what `nix flake lock
  --override-input` does by hand.
