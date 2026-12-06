# Design: xi-subflake-orchestration

## The finding that shapes everything else

The two mechanisms this change was expected to invent already exist in the repo,
measured and working:

1. **Eval-time composition with input quarantine is flake-parts partitions**,
   already imported and used (`nix/default.nix:17,36-49`). The docs donor flake
   (`docs/flake.nix`, `outputs = _: {}`) carries ~200 lock nodes; zero of them
   appear in the parent's 11-node lock (verified with `jq` on both locks). The
   partition implementation (flake-parts `extras/partitions.nix`, locked rev
   `17c9d6c`) shows why it is safe to lean on:
   - `partitionedAttrs.<attr> = "<p>"` is literally
     `flake.<attr> = lib.mkForce config.partitions.<p>.module.flake.<attr>`
     - a lazy attr thunk, so the donor inputs are fetched only when that
       attribute is demanded;
   - the partition module's `inputs` arg is
     `inputs // config.extraInputs // { self = self2 }` - parent inputs flow in,
     donor inputs win on collision;
   - `extraInputsFlake` is loaded with a **vendored flake-compat**
     (`vendor/flake-compat`), i.e. partitions internally are `get-flake`.

2. **Local-checkout override of a locked input is xi's override-input cascade**
   (`crates/xi-core/src/override_input/mod.rs`, archived change
   `xi-override-input-config`): global config → committed `.xi.toml` →
   `.xi.local.toml` → `XI_OVERRIDE_INPUT` → CLI, with path-vs-git locking,
   base-dir resolution and percent-encoding already handled.

So the seam is small: a registry option + manifest (the `vm.nix` pattern, third
use), verb flags that read it, one recursion bugfix, one cascade wiring fix, and
a lock-sync pair. No new eval semantics anywhere.

## The seam

```
flake.nix (consumer or xi itself)
  └─ flakes.<name> = { dir = ./tests/vm-lab; importsParent = true; }
       │ rendered by modules/flake-parts/subflakes.nix (mirror of vm.nix)
       ▼
  xiSubflakes          (top-level plain-data output, nix eval --json)
       │ fetched by the CLI per node, as crates/xi-vm/src/manifest.rs does
       ▼
  xi ci|test|build [--child a.b] [--all] / xi flake list|sync|doctor
```

The manifest is display/orchestration metadata only. Anything heavy stays a
flake output reachable by plain `nix`, as `crates/xi-vm/src/attrs.rs` already
does for VMs.

## Alternatives considered, and what each lost on

| Alternative                                                                                    | Killed by                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Replace `get-flake` with a real `inputs.xi` + override cascade (this design's own first draft) | Measured: `--override-input xi path:<repo>` NAR-copies the working tree - 6.5 GB of `target/` here (`du`). A bare-path/`git+file` override locks `type:"git"` pinned to **committed HEAD** (probe: lock showed `rev=bb2bf84` while `untracked.txt` existed), so dirty work is silently invisible to the fixture. flake-compat instead reads `src + "/flake.lock"` and uses `src` as a raw path (vendored `default.nix:16-18`): live dirty tree, no upfront copy. The flake-compat mechanism survives - vendored and owned as `lib.importFlake` (change item 8); the third-party `get-flake` input is deleted. |
| Parent↔child as mutual flake inputs ("bidirectional injection")                                | Cyclic flake inputs are unsupported by Nix; even one direction (child→parent `path:../..`) NAR-copies the monorepo per lock and churns the child lock on every parent edit. Partitions give the same two arrows (parent modules into the test eval, test checks into parent outputs) inside one evaluation.                                                                                                                                                                                                                                                                                                   |
| Relative path inputs (`path:./sub`, Nix ≥ 2.26) for parent→child composition                   | Not needed by any surviving layer, and unverified on Lix (floor 2.93.3, `crates/xi-core/src/checks.rs:26`). The design must hold on both variants.                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Keep the directory walk as the unit of work (status quo, `--recursive`)                        | The blacklist (`lib.rs:1560-1565`) is a drift magnet, the walk carries no metadata, and its ref shape `path:{root}?dir={rel}` (`ci.rs:955`) is the 6.5 GB path fetch. The walk survives only as a doctor probe: "found a flake.nix not in the registry".                                                                                                                                                                                                                                                                                                                                                      |
| A general eval-time subflake concept owned by xi (first-draft Model B)                         | Partitions already are that mechanism, upstream-maintained, vanilla, and in-tree. Owning duplicate semantics buys nothing and costs compatibility.                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

## Gate verdicts from the measurement pass

1. **Partition quarantine/laziness: confirmed** - lock-level evidence plus the
   `mkForce` thunk implementation above.
2. **Partition input precedence: confirmed** - donor wins
   (`inputs // config.extraInputs`).
3. **Per-subflake `.xi.toml` overrides on recursion: disproved** - resolved once
   at `interface.rs:532-548`; `run_recursive` sub-runs never re-resolve. This is
   now change item 5.
4. **`nix flake lock --override-input` persists into the lock: confirmed** on
   Nix 2.34.7 (scratch probe: `nodes.dep.locked.path` rewritten, eval followed
   it). **Residual: unverified on Lix 2.93** - task 3.4.
5. **Fixture parity through a real input: disproved** (row one of the table).
   The `tests/vm-lab` plan
   (`openspec/changes/xi-vm-dogfood-lab/
   tasks.md:34`) keeps the flake-compat
   import; once task 1.4 vendors it, that plan's `get-flake ../..` spelling
   becomes `importFlake ../..` with identical semantics.

## Builds fan in to one submission

Today's `--all --recursive` build is a serial drain: one devour-flake invocation
per discovered dir, each nix process finishing before the next starts
(`run_build_all_recursive`, `crates/xi-flake/src/lib.rs:337-380`). Two
subflakes' derivations never share a scheduler even though nothing links them.

How a single submission is materialised is owned by `xi-single-build-backend`
(4/4 planning artifacts complete, pre-execution), and this change composes with
it instead of with the devour-flake pin it deletes. That change's measured
findings this section leans on:

- devour-flake today is a network fetch at a Rust-pinned rev (`lib.rs:106-110`):
  `--offline` cannot work, the pin is invisible to nix, and it is a supply-chain
  dependency for an expression xi can emit itself (its proposal, finding 2).
- Its phase 1 vendors the wrapper flake into xi's own package and builds it from
  a store path with `--override-input flake <ref>`; measured on Lix 2.95.2: no
  generated lock, no writable temp dir, no staleness tracking - content
  addressing answers all three.
- Its phase 2 replaces the aggregate entirely: discover outputs via the
  `nix flake show --json` xi already runs (`ci.rs:205`), filter through
  `FlakeOutputKind::Derivation`, submit ONE `nix build` carrying every
  installable with `--keep-going --log-format internal-json`, consumed through
  `xi-nixlog`.

The registry fan-in is phase 2 applied across flakes. `xi build --all` runs
discovery per registered subflake (concurrent, cheap), unions the installable
lists, and submits a single `nix build` whose installables span root and all
subflakes - nix accepts installables from different flakes in one invocation, so
the derivation graph is shared, `max-jobs` is global, and attribution is free: a
failing derivation is reported under the installable, and so the subflake, that
named it. Nothing is generated, nothing fetched, and the exact invocation is
printable, so a user can re-run it with plain `nix`.

**Withdrawn: the multi-mirror flake.** The first draft of this section generated
a mirror flake with one `github:srid/devour-flake` instance per subflake wired
by `follows`. Killed twice over: it re-imports the exact network pin
`xi-single-build-backend` exists to delete, and phase 2's union-of-installables
reaches the same single graph with no materialised file at all. Until phase 2
lands, the serial loop stays - temporarily slow beats re-adding the dependency;
task 2.4 carries the ordering.

Rejected shapes for the fan-in:

- **N background `nix build` processes**: N evaluators, N store-lock contenders,
  no shared `max-jobs` cap, interleaved logs with no attribution. The single
  scheduler is the point.
- **A generated aggregate derivation** (`symlinkJoin` or devour-style wrapper
  spanning subflakes): welds all subflakes into one derivation, losing
  per-subflake failure attribution, and needs a materialised flake to live in.
  Separate installables in one invocation get the same graph without either
  cost.
- **nix-fast-build across subflakes**: it parallelises within one flake; across
  flakes it is the serial loop again - and `xi-single-build-backend` deletes the
  backend flag entirely.

## Naming: the registry is `flakes.<name>`, top level

Operator decision: the option is `config.flakes.<name>`, not
`config.xi.subflakes.<name>`, mirroring flake-parts' own core `config.flake`
(singular: the output attrset; plural: the nested flakes). Recorded risks,
accepted with eyes open:

- `xi.flakeModule` is imported by consumers, so it exports this generic
  top-level name into every consumer's flake-parts option tree. A future
  flake-parts core `flakes` option, or any other imported module claiming the
  name, is a collision xi owns. The repo's own `xi.vm.*` convention would have
  been collision-proof.
- `flakes.` sits one letter from `flake.`, whose semantics differ; a typo lands
  in the other universe. Mitigation: the option is
  `attrsOf (submodule { dir; purpose; })` with `dir` required, so a stray
  `flakes.packages = { … }` fails loudly on the missing `dir` instead of
  registering junk.

A rename before implementation is one commit; after, it is a breaking change for
every consumer. Task 1.1 carries the name.

**Withdrawn: the `purpose` taxonomy.** The first draft classified entries as
`purpose = "fixture" | "lab" | "docs"`. The operator's review killed it: the
values were labels pretending to be behavior - nothing in the spec branched on
them except display, and every real semantic difference between the three kinds
reduced to independent booleans. The replacement is behavior fields, each
consumed by exactly one verb decision: `importsParent` (ordering and re-run in
`--all`, lock-sync expectations), `ci` / `tests` (verb membership), `syncInputs`
(lock-sync scope), and a free-text `description` for the human classification
the enum was trying to be. A new kind of subflake is a combination of fields,
not a new enum value to teach the CLI.

**Withdrawn: the `description` field.** It duplicated a field flakes already
have: every flake.nix carries its own `description`
(`lab/nix-error-dx/flake/flake.nix:2` is the in-tree example). A flake.nix is an
attrset literal by construction, so the module reads
`(import (dir + "/flake.nix")).description or ""` at render time - a pure
in-tree file read, no fetch, no outputs call. One source of truth; the registry
copy would only ever drift from it.

## importFlake: the child→parent import, owned

The one thing a nested flake cannot get from the input graph is its own parent
(measured: 6.5 GB `path:` NAR or stale git HEAD, alternatives table row 1).
flake-compat's raw-path read is the mechanism that works, and today it reaches
children through the third-party `get-flake` input - 3 lines of functor around
flake-compat, fetched from the network per child.

Change item 8 vendors flake-compat into xi (flake-parts sets the precedent:
`extras/partitions.nix` vendors it for `extraInputsFlake`) and exposes it:

- **`flake.lib.importFlake`**, declared next to the existing `flake.flakeModule`
  (`nix/modules.nix:84`). A consumer's child declares one cheap remote input
  (`inputs.xi` - the published xi, small and locked, NOT the parent) and writes
  `xi.lib.importFlake ../..`. The stale-pin concern does not apply: the pin only
  ages the functor, never the parent being imported - that is always the live
  tree.
- **A plain file import** for children inside xi's own repo, where `inputs.xi`
  would be circular: `importFlake = import ../../nix/compat;`. A flake.nix may
  import any relative file; no input at all.

Both spellings are vanilla nix. `get-flake` is deleted from
`tests/flake-module/flake.nix:5` and never enters `tests/vm-lab`.

**Modules mode.** The same functor backs a computed, read-only `outputs` option
on every `flakes.<name>` entry: `flakes.parent = { dir = ../..; }` makes
`config.flakes.parent.outputs` the parent's outputs, lazily - the module system
never forces the import unless something reads it. This turns the registry into
the import helper: declaring a related flake and importing it are the same line.
Direction falls out of `dir`: a dir inside the flake root is a subflake (a unit
of work for `--all`); a dir escaping the root is an import-only reference -
listed by `xi flake list`, importable, never run. Outward references also stay
out of the parent-driven lock-sync in v1; a child-side sync is a follow-up if
wanted.

## The tree: recursion and targeting

A child that uses xi's flakeModule has its own `flakes.*`, so the registry is a
tree. Two consumers, two mechanisms, deliberately separate:

- **CLI**: walks per-node manifests (evaluate the node's passive data output,
  recurse into inward entries). Finite by construction - only strictly
  descending directories recurse; outward references never do. No new eval
  semantics, and the "registry never reaches eval" gate holds.
- **Nix**: each entry's computed `flakes` sub-attr reads the child's passive
  data output through the same lazy import, so
  `config.flakes.a.flakes.b.outputs` imports a grandchild, dirs composed through
  `a.dir`. For this to be eval-cheap the manifest is a top-level plain-data
  output (`nix eval --json`-able, system-free), not a per-system
  `legacyPackages` derivation - the one deviation from the `vm.nix` pattern,
  taken because data that must be readable mid-eval cannot cost a build.

Targeting grammar (operator-decided, replaces the draft's `--only`):

| Invocation        | Scope                                                                                                                       |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------- |
| (no flag)         | current node: nearest enclosing flake of the cwd (walk-up as `find_flake_root`, `crates/xi-develop/src/flake_detect.rs:25`) |
| `--child a`       | that child only                                                                                                             |
| `--child a.b`     | that grandchild only (dotted path = option path)                                                                            |
| `--all`           | current node + all descendants, transitively                                                                                |
| `--child a --all` | `a` + all of `a`'s descendants - a scope, not an error                                                                      |

Entry names reject `.` (eval assertion) so the dotted path stays unambiguous.
`--child` resolves against the current node's registry: to reach a sibling, move
up or name the path from where you stand.

**Rendering is the design system's, by rule.** The components already exist and
are tested: `Tree`/`write_tree`
(`design-system/component/src/primitives.rs:557`) draws branch glyphs through
`glyph → roled → ink` (`surface.rs:381`, `semantic/src/intention.rs:206`), and
`DependencyGraph` (`crates/xi-view/src/primitives.rs:868`,
`bdd_dependency_graph.rs`) already encodes the tree semantics a flake listing
wants - aligned siblings, collapsed subtrees as counts, child failure bubbling.
`xi flake list` is a view model in the `crates/xi-vm/src/list_view.rs` shape
feeding those components; it never hand-rolls box-drawing characters or SGR
codes, and the repo's own rule applies ("the block draws through the design
system", `crates/xi/src/live.rs:1112`). Color for drift is whatever ink the
failure/warn intention maps to; the plain tier degrades for free.

Component fit, measured against the existing vocabulary:

- **Covered, reuse as-is.** `--inputs` rows are `StatusRow`
  (`crates/xi-view/src/primitives.rs:450`: name, `RowState`, note - pin and
  drift text in the note, drift as a warn state); skips-with-cause are
  `RowState::Skipped` carrying a `SkipCause` with no empty variant (`:400-401`),
  which is exactly the "skip reported with the field" spec scenario; the
  `--inputs` reveal is `Inventory.hidden`'s pattern ("groups withheld, naming
  the flag that reveals them", `components.rs:512`); the `3/12` weight is the
  semantic count-with-unit molecule (`semantic/src/molecules.rs:176`); elision,
  branch glyphs, inks, tiers all exist.
- **The one gap: a recursive inventory.** `TreeNode` (`primitives.rs:349`)
  models _work_ (state, origin, timing) with no slot for facts; `Inventory`
  (`components.rs:509`) models _facts_ but is flat. The flake tree is facts in
  tree shape, so the change adds exactly one block: a view model in the
  `TreeNode` mold whose rows carry inventory-style facts (label, direction,
  weight, description, `children: Listing<Self>`), rendered by borrowing
  `write_tree_node`'s branch drawing and the inventory facts row. New
  composition, zero new primitives; the `Listing` children give
  collapsed-subtree-as-count for free.

**Deferred: `aggregateChecks`.** An opt-in field making the parent re-export a
child's checks (via the same vendored flake-compat, in-eval) was considered for
the "bidirectional" story and deferred: it duplicates the job partitions already
own, with worse eval cost (each child's own nixpkgs evaluated inside the
parent's eval), and it would breach the spirit of the "registry never reaches
eval" gate. If a real consumer needs parent-surfaced checks from a standalone
child, revisit with a measurement; until then partitions are the answer for
in-repo aggregation.

## Gates the implementation must not trip

- **Vanilla first.** Every flake output this change adds must evaluate and build
  under plain `nix` with no xi binary on PATH. The manifest is data; the
  lock-sync check is a normal derivation whose failure message names both the
  manual `nix flake lock --override-input` remedy and `xi flake sync`.
- **The manifest never forces `outputs`.** The renderer serializes declared
  fields plus the child's flake.nix `description` - touching an entry's computed
  `outputs` would import every related flake on every eval.
- **A registry `dir` never reaches a string-with-context coercion.** A path
  option interpolated into a derivation string copies the tree to the store -
  the 6.5 GB trap through a different door. Dirs are used only for pure file
  reads (`import`, `readFile`) and for rendering plain relative strings into the
  manifest.
- **The registry never reaches eval.** No nix code may read the manifest to
  decide outputs; direction is one-way, flake → manifest → CLI.
- **Recursion refs must not regress remote support.** `run_recursive` bails on
  remote refs today (`ci.rs:928-933`); the dir-ref fix keeps that bail rather
  than inventing remote recursion.
- **Override resolution reuses `oi::ResolveContext`.** No second resolution
  path; the subflake run constructs the same context with the subflake's dir,
  exactly as `interface.rs:532-548` does at top level.
- **The nix binary is resolved via the `XI_NIX_BIN` convention** (operator
  policy; the shim at the aliased `nix` exports it). No new host-binary lookups.
- **`.xi.toml` schema additions go through `project_config`**
  (`crates/xi-flake/src/lib.rs:29-35` reads `[build].override_input` from it
  today); no second TOML reader.

## What was withdrawn, and the test that killed it

The first draft of this design (conversation stage, before this file)
recommended deleting `get-flake` in favor of a declared `inputs.xi` plus the
override cascade, claiming "strictly better fidelity". The probe killed it in
both directions at once: `path:` fidelity is real but costs a 6.5 GB NAR per
eval; `git` cost is fine but fidelity is a lie (committed HEAD, probe showed the
untracked file silently absent). The claim "flake-compat fakes sourceInfo"
stands, but it is the cheapest honest option for an in-monorepo consumer
fixture, and flake-parts itself vendors flake-compat for the identical job. A
later Nix with lazy trees may reopen this; the registry's `importsParent = true`
marks exactly the entries to revisit.
