# Tasks

Section 1 (nix module + manifest) is the prerequisite for section 2. **Sections
3 and 4 are independent of section 2 and of each other**: section 3 is nix-only,
section 4 touches the recursion/override code paths that exist today. Section 5
depends on everything before it.

Read `design.md`'s "Gates the implementation must not trip" before starting any
task.

## 1. The registry module and manifest

- [ ] 1.1 `modules/flake-parts/subflakes.nix`: top-level `flakes.<name>` option
      rendered to `xi-subflake-manifest.json`
  - Fields are behaviors, not labels (`design.md`, "Naming" withdrawals): `dir`
    (required), `importsParent` (default false), `ci` (default true), `tests`
    (default true), `syncInputs` (default true), plus the computed read-only
    `outputs` (lazy `importFlake dir`, never serialized).
  - No `description` field: the manifest's description per entry is
    `(import (dir + "/flake.nix")).description or ""` - pure in-tree read.
  - Gates: the renderer never forces `outputs`; `dir` never reaches a
    string-with-context coercion (the store-copy trap, `design.md` gates).
  - Name decided by the operator to mirror flake-parts' core `flake` option;
    risks and mitigation recorded in `design.md` ("Naming"). `dir` is required
    so a `flake.`/`flakes.` typo fails loudly.
  - Mirror `modules/flake-parts/vm.nix` → `xi-vm-manifest.json`, except
    placement: a top-level plain-data output (`nix eval --json`-able,
    system-free), because the nested `flakes` view must read it mid-eval without
    a build (`design.md`, "The tree").
  - Entry names reject `.` (eval assertion) - the dotted `--child a.b` path and
    `config.flakes.a.flakes.b` must stay unambiguous.
  - Computed `flakes` sub-attr per entry: the child's registry read lazily
    through `outputs`, dirs composed through the entry's `dir`.
- [ ] 1.2 Register xi's own subflakes in the registry
  - `tests/flake-module` (`importsParent = true`), `docs` (`tests = false`),
    `lab/nix-error-dx/flake` (`syncInputs = false`). Descriptions come from each
    child's own flake.nix; make sure all three have one.
- [ ] 1.3 `crates/xi-flake`: parse the manifest
  - A `subflake_manifest` module shaped like `crates/xi-vm/src/manifest.rs`
    (`parse` split from `fetch`, no-such-attr tolerated as empty).
- [ ] 1.4 Vendor flake-compat; expose `flake.lib.importFlake`; delete the
      `get-flake` input
  - Vendor under `nix/compat/` with upstream attribution (flake-parts'
    `vendor/flake-compat` is the precedent); expose next to `flake.flakeModule`
    (`nix/modules.nix:84`).
  - Swap `tests/flake-module/flake.nix:5,22` from `get-flake` to the relative
    file import; `nix flake lock` the fixture and confirm the `get-flake` node
    is gone.
  - Modules mode: wire the same functor as each entry's computed `outputs`
    option (lazy; a never-read `outputs` imports nothing). Outward entries
    (`dir` escaping the flake root) are import-only: excluded from `--all` and
    from lock-sync.
  - Tell `xi-vm-dogfood-lab` task 1.1 to spell its import `importFlake ../..`.

## 2. The verbs read the registry

- [ ] 2.1 `xi ci --all`: iterate root + registered subflakes
  - Reuses the per-subflake loop of `run_recursive`
    (`crates/xi-flake/src/ci.rs:926`), driven by the manifest instead of
    `discover_subflakes`. Honors `ci = false` (skip, reported with the field);
    orders `importsParent = true` entries after the root run.
- [ ] 2.2 `xi test --all`: same iteration for the test pipeline
  - `TestArgs::run` (`crates/xi-flake/src/test.rs:668`) gains the loop, honoring
    `tests = false`; VM test derivations (`xi-vm-<name>-test`) keep coming from
    the VM manifest, the existing backends contribute the rest.
- [ ] 2.3 Demote the directory walk to doctor
  - `discover_subflakes` output minus registry entries becomes a
    `xi flake doctor` warning (`crates/xi-flake/src/doctor.rs`); `--recursive`
    becomes an alias for `--all` with a deprecation note.
- [ ] 2.4 `xi build --all`: replace the serial per-subflake loop with one
      submission
  - `run_build_all_recursive` (`crates/xi-flake/src/lib.rs:337-380`) stops
    looping devour invocations; discovery runs per registered subflake
    (`nix flake show --json`, as `ci.rs:205` does), the installable lists union,
    and one `nix build … --keep-going --log-format internal-json` realises
    everything. Shape and withdrawal trail in `design.md` ("Builds fan in to one
    submission").
  - **Depends on `xi-single-build-backend` phase 2** (native scheduler,
    devour-flake deleted) and coordinates with `xi-build-submission`'s `Plan`
    shapes - the union is a `Plan::Installables` spanning flakes. Until those
    land the serial loop stays; do not re-import the network-pinned aggregator
    they remove.
  - Concretely: that change is implemented but unmerged on
    `impl/xi-single-build-backend` (193 ahead / 195 behind / 36 conflicts,
    measured 2026-11-30); bead `xi-89iw` tracks the landing and is this task's
    blocker. When this change is decomposed with `beads-plan`, link 2.4's bead
    to `xi-89iw`.

- [ ] 2.5 `xi flake list` (tree) and `--child <path>` targeting
  - List: the registry tree, descendants indented, dotted paths (`a.b`),
    direction, dir, description from each node's manifest, behavior fields, and
    input weight (direct/total from each node's in-tree `flake.lock`, plain
    JSON; `-` when unlocked); unregistered `flake.nix` dirs flagged per node;
    `--json`. Lives beside doctor (`crates/xi-flake/src/doctor.rs` precedent).
  - `--inputs`: expand each node's direct inputs with pins, marking
    shared-with-parent and drifted ones. Reuse `parse_flake_lock`
    (`doctor.rs:106`) and `flake_input_names` (`override_input.rs:418`); do not
    write a third lock parser.
  - Render through the design system, not hand-rolled unicode. Component fit
    measured in `design.md` ("The tree"): one new block only - a
    recursive-inventory view model (`TreeNode` mold, inventory-style fact rows,
    `children: Listing<Self>`) rendered by borrowing `write_tree_node`'s branch
    drawing. Everything else reuses: `StatusRow` for `--inputs` rows (pin in the
    note, drift as warn state), `SkipCause` for field-caused skips,
    `Inventory.hidden`'s flag-naming elision for the `--inputs` reveal, the
    count-with-unit molecule for `3/12`. Zero new primitives; no hardcoded SGR
    or box chars.
  - Targeting grammar per `design.md` ("The tree"): no flag = current node
    (nearest enclosing flake via walk-up, `flake_detect.rs:25`); `--child`
    repeatable, dotted paths; `--all` = node + descendants transitively;
    `--child x --all` = x's subtree. Unknown name errors listing known entries.
    Name-as-installable-ref is deferred (ambiguity with paths and URLs).
  - The CLI resolves the tree by walking per-node manifests; recursion is
    bounded by inward-only dirs.

## 3. The tests partition

- [ ] 3.1 `tests/deps/flake.nix`: the donor (inputs-only, `outputs = _: {}`)
  - Shape of `docs/flake.nix`. First tenant: nothing yet; `nix-vm-test` moves
    here when `xi-vm-dogfood-lab` lands its lab.
- [ ] 3.2 `nix/default.nix`: `partitions.tests` + `partitionedAttrs.checks`
  - Keep the existing `docs` partition untouched; filter the new
    tests-partition-only modules out of consumer imports exactly as
    `default.nix:21-29` does for docs.
- [ ] 3.3 Lock-sync check derivation
  - Pure: `builtins.readFile` each registered subflake's `flake.lock` (paths
    come from the same nix values the manifest is rendered from, not from the
    manifest), compare shared-name inputs to the parent lock, fail naming input,
    both revs, both remedies. Entries with `syncInputs = false` are out of scope
    for both the check and `xi flake sync`.
- [ ] 3.4 Verify `nix flake lock --override-input` persistence on Lix
  - Confirmed on Nix 2.34.7 (design.md gate 4). Run the same scratch probe on
    Lix ≥ 2.93.3 before `xi flake sync` advertises itself in the check's remedy
    text on Lix hosts.

## 4. Recursion correctness (independent of the registry)

- [ ] 4.1 Subflake refs: use the subflake directory, not `path:{root}?dir={rel}`
  - `crates/xi-flake/src/ci.rs:949-956`. Keep the remote-ref bail at
    `ci.rs:928-933`.
- [ ] 4.2 Resolve the override cascade per subflake run
  - Construct `oi::ResolveContext` with the subflake dir, as
    `crates/xi/src/interface.rs:532-548` does at top level; entries flow into
    the sub-run's nix args. No second resolution path.

## 5. Sync verb and docs

- [ ] 5.1 `xi flake sync`: rewrite drifted subflake locks
  - For each registered subflake, for each shared drifted input:
    `nix flake lock <dir> --override-input <name> <parent locked ref>`, nix
    resolved via the `XI_NIX_BIN` convention.
- [ ] 5.2 Document the three subflake patterns in one guide page
  - Partition (in-repo tests/docs), parent-importing child (`importFlake ../..`
    in both spellings, and why the input-based alternatives lost - link
    design.md), registry entry (behavior fields, CLI orchestration). State
    plainly that none of them require the xi CLI.
