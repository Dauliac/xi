# Capability: xi-subflake-orchestration

## ADDED Requirements

### Requirement: Subflakes are declared, and the declaration is inert data

A repository MUST be able to declare its related flakes as `flakes.<name>` in
the flake-parts module (top level, mirroring flake-parts' core `flake` option).
Every declared field beyond `dir` MUST be a behavior a verb acts on, not a
classification label. The declaration MUST render to a passive JSON manifest,
and evaluating or building any output of a flake that uses the option MUST NOT
require the xi binary.

#### Scenario: A minimal entry is one required field, the rest defaulted

- **GIVEN** a flake declaring `flakes.dx-lab = { dir = ./lab/dx; }`
- **WHEN** the option is evaluated
- **THEN** the entry defaults to `importsParent = false`, `ci = true`,
  `tests = true`, `syncInputs = true`
- **AND** omitting `dir` is an eval error, so a mistyped `flake.`/`flakes.`
  fails loudly

#### Scenario: A declared subflake appears in the manifest

- **GIVEN** a flake declaring
  `flakes.vm-lab = { dir = ./tests/vm-lab;
  importsParent = true; }` where
  `tests/vm-lab/flake.nix` carries `description = "lab"`
- **WHEN** the manifest output is evaluated with plain `nix eval`
- **THEN** the JSON contains an entry `vm-lab` with its directory,
  `importsParent: true`, the defaulted behavior fields, and `description: "lab"`
  read from the entry's own flake.nix
- **AND** no step of the evaluation invokes xi or calls the entry's outputs

#### Scenario: The flake stays vanilla without xi on PATH

- **GIVEN** the same flake on a machine with only `nix` installed
- **WHEN** `nix flake check` runs
- **THEN** it succeeds or fails on the checks' own merits
- **AND** nothing errors for want of an xi binary or an xi config file

### Requirement: Test-only inputs are quarantined in a partition

Test-only inputs (e.g. `nix-vm-test`) MUST live in a partition donor flake
(`partitions.tests.extraInputsFlake`), and the partition's checks MUST surface
as the parent's `checks` via `partitionedAttrs`. A consumer of the parent flake
MUST NOT lock the donor's inputs.

#### Scenario: Donor inputs do not leak into a consumer's lock

- **GIVEN** xi's flake with a `tests` partition whose donor declares
  `nix-vm-test`
- **WHEN** a consumer flake takes xi as an input and runs `nix flake lock`
- **THEN** the consumer's `flake.lock` contains no `nix-vm-test` node

#### Scenario: Partition checks run under vanilla `nix flake check`

- **GIVEN** the `tests` partition defines a check
- **WHEN** `nix flake check` runs at the repository root without xi
- **THEN** the partition's check is built like any other check

### Requirement: The verbs walk the registry tree, not the filesystem

The verbs MUST operate on the registry tree: with no flag, the current node
only - the nearest enclosing flake of the cwd; with `--all`, the current node
plus all its descendants, transitively (a child's own `flakes.*` entries are its
children). A `flake.nix` present on disk but absent from its node's registry
MUST be a doctor warning, never a silently-included unit of work.

#### Scenario: --all runs the node and its descendants, registered only

- **GIVEN** a root with two entries, one of which declares its own child, and a
  third undeclared `flake.nix` on disk
- **WHEN** `xi ci --all` runs at the root
- **THEN** the root, both entries, and the grandchild are run
- **AND** the undeclared flake is not run

#### Scenario: The undeclared flake surfaces in doctor

- **GIVEN** the same tree
- **WHEN** `xi flake doctor` runs
- **THEN** it reports the undeclared `flake.nix` path and names the registry
  option as the remedy

#### Scenario: No flag means the current node only

- **GIVEN** a registry with entries
- **WHEN** `xi ci` runs without flags
- **THEN** only the current node's pipeline runs

#### Scenario: The current node follows the cwd

- **GIVEN** a cwd inside `tests/vm-lab/nested/dir`
- **WHEN** `xi ci` runs without flags
- **THEN** the current node is `tests/vm-lab` (nearest enclosing flake, walk-up
  as `find_flake_root`)
- **AND** the root's registry plays no part in the run

#### Scenario: Behavior fields gate verb membership

- **GIVEN** an entry with `tests = false` and another with `ci = false`
- **WHEN** `xi test --all` and `xi ci --all` run
- **THEN** `xi test --all` skips the first and `xi ci --all` skips the second
- **AND** each skip is reported with the field that caused it

#### Scenario: A parent-importing child runs after the root

- **GIVEN** an entry with `importsParent = true`
- **WHEN** `xi ci --all` runs
- **THEN** that subflake runs after the root flake's pipeline
- **AND** it is included even when only parent files changed, because its
  evaluation reads the parent's working tree

### Requirement: A subflake run resolves the subflake's own overrides

When a verb runs against a registered subflake, the override-input cascade MUST
be resolved against that subflake's directory, so a committed `.xi.toml` next to
the subflake's `flake.nix` applies to that run.

#### Scenario: A fixture's committed override reaches the nix invocation

- **GIVEN** a registered subflake whose `.xi.toml` carries
  `override_input = { dep = "../.." }`
- **WHEN** `xi ci --all` reaches that subflake
- **THEN** the nix invocation for that subflake carries
  `--override-input dep path:<resolved absolute dir>`
- **AND** the root flake's run carries no such override

### Requirement: A subflake run never fetches the repository root

The flake reference a subflake run is given MUST resolve to the subflake's own
directory, not to a `path:` reference of the repository root with a `dir`
parameter.

#### Scenario: Recursive CI does not hash the parent tree

- **GIVEN** a repository whose root carries a multi-gigabyte ignored build
  directory
- **WHEN** `xi ci --all` runs a registered subflake
- **THEN** the nix invocation references the subflake directory itself
- **AND** no `path:<root>?dir=` reference appears in the invocation

### Requirement: A registry build is one submission

`xi build --all` over a registry MUST realise the root flake and every
registered subflake through a single nix invocation whose installables span all
of them: outputs discovered per flake, filtered to derivations, unioned, and
submitted with `--keep-going`. The submission MUST NOT fetch a network-pinned
aggregator (this composes with `xi-single-build-backend`, which deletes
devour-flake), and the assembled invocation MUST be printable so a user can
re-run it with plain `nix`.

#### Scenario: Subflake derivations share one scheduler

- **GIVEN** a registry with two subflakes whose derivations are unrelated
- **WHEN** `xi build --all` runs
- **THEN** exactly one `nix build` invocation realises root and both subflakes
- **AND** derivations from different subflakes may build concurrently under the
  invocation's `max-jobs`

#### Scenario: A failure names its subflake

- **GIVEN** one subflake whose outputs fail to build
- **WHEN** `xi build --all` runs
- **THEN** the failure is attributed to the installable, and so the subflake,
  that named it
- **AND** the other subflakes' outcomes are reported independently

#### Scenario: The submission is plain nix

- **GIVEN** the invocation a run assembled and printed
- **WHEN** a user re-runs that `nix build …` command by hand
- **THEN** it builds the same outputs with no xi binary involved

### Requirement: Shared-input drift is detected and repairable

A pure check derivation MUST compare each registered subflake's `flake.lock`
against the parent's for inputs they share by name, failing with the drifted
input, both pins, and the remedy. `xi flake sync` MUST rewrite a drifted
subflake lock to the parent's pin using `nix flake lock --override-input`.

#### Scenario: Drift fails the check with a remedy

- **GIVEN** a registered subflake whose `nixpkgs` pin differs from the parent's
- **WHEN** `nix flake check` runs
- **THEN** the lock-sync check fails naming `nixpkgs`, both revs, and both the
  manual `nix flake lock --override-input` command and `xi flake sync`

#### Scenario: Sync rewrites the lock through nix

- **GIVEN** the same drift
- **WHEN** `xi flake sync` runs
- **THEN** the subflake's `flake.lock` pins the parent's rev for `nixpkgs`
- **AND** the lock was written by `nix flake lock --override-input`, so a
  subsequent plain `nix` build uses it unchanged

#### Scenario: Inputs the parent does not have are ignored

- **GIVEN** a subflake input (e.g. `nix-vm-test`) absent from the parent lock
- **WHEN** the check and `xi flake sync` run
- **THEN** neither flags nor rewrites that input

#### Scenario: syncInputs opts a subflake out

- **GIVEN** an entry with `syncInputs = false` whose `nixpkgs` pin drifted
- **WHEN** the check and `xi flake sync` run
- **THEN** neither flags nor rewrites that subflake

### Requirement: A child imports its parent without third-party inputs

xi MUST vendor flake-compat and expose it as `flake.lib.importFlake`, so a
nested flake imports its parent from the live working tree (dirty changes
visible, no upfront store copy) without declaring `get-flake` or any other
third-party input for the purpose. Children inside xi's own repository MUST be
able to reach the same functor by plain relative file import, with no inputs at
all.

#### Scenario: A consumer's child imports its parent through xi's lib

- **GIVEN** a child flake declaring only `inputs.xi` (the published xi) and
  calling `inputs.xi.lib.importFlake ../..`
- **WHEN** the child is evaluated with uncommitted changes in the parent tree
- **THEN** the parent's outputs reflect the uncommitted changes
- **AND** the child's `flake.lock` contains no `get-flake` node

#### Scenario: An in-repo child needs no input for the import

- **GIVEN** a child inside xi's repository importing the vendored functor by
  relative path
- **WHEN** the child is evaluated
- **THEN** the parent is imported identically
- **AND** the child declares no input whose only job is the import

#### Scenario: Modules mode imports through the registry entry

- **GIVEN** a child declaring `flakes.parent = { dir = ../..; }` and a module
  reading `config.flakes.parent.outputs.nixosModules.base`
- **WHEN** the child is evaluated
- **THEN** the module receives the parent's live outputs with no let-binding and
  no extra input
- **AND** an entry whose `outputs` is never read imports nothing

#### Scenario: An outward reference is never a unit of work

- **GIVEN** the same `flakes.parent` entry, whose `dir` escapes the flake root
- **WHEN** `xi ci --all` and the lock-sync check run
- **THEN** neither treats `parent` as a subflake to run or to sync
- **AND** `xi flake list` still shows it, marked as an outward reference

### Requirement: The CLI lists the tree and targets nodes by child path

`xi flake list` MUST print the registry tree (name, direction, dir, each flake's
own description, behavior fields), descendants indented under their parents,
unregistered `flake.nix` dirs flagged per node, with `--json`.
`xi ci|test|build` MUST accept `--child <name[.name…]>` (repeatable, dotted path
mirroring `config.flakes.a.flakes.b`; entry names reject `.`), and
`--child x --all` MUST mean x plus all of x's descendants.

#### Scenario: List shows the tree, unregistered flagged

- **GIVEN** a root entry that itself declares a child, and one undeclared
  `flake.nix` on disk
- **WHEN** `xi flake list` runs
- **THEN** the grandchild prints indented under its parent as `a.b`
- **AND** the undeclared flake prints flagged as unregistered

#### Scenario: Each node shows its input weight from its lock

- **GIVEN** a node whose `flake.lock` has 3 direct inputs and 12 nodes, and a
  sibling with no `flake.lock`
- **WHEN** `xi flake list` runs
- **THEN** the first prints `3/12` and the second prints `-`
- **AND** the numbers come from plain JSON reads of in-tree locks, no nix
  evaluation

#### Scenario: --inputs expands pins and marks drift

- **GIVEN** a node sharing `nixpkgs` with the parent at a drifted rev and
  carrying one input the parent lacks
- **WHEN** `xi flake list --inputs` runs
- **THEN** the node's direct inputs print with their pins
- **AND** the drifted shared input is marked as drifted, the unshared one is not

#### Scenario: The tree draws through the design system

- **GIVEN** `xi flake list` on a capable terminal and on the plain tier
- **WHEN** the tree renders
- **THEN** branch glyphs and indentation come from the design-system tree
  component and drift marks are semantic inks, not hardcoded escape codes
- **AND** the plain tier renders the same information without color, losing
  nothing but decoration

#### Scenario: --child targets one node with its own context

- **GIVEN** a registry entry `vm-lab` carrying a committed `.xi.toml`
- **WHEN** `xi ci --child vm-lab` runs
- **THEN** only `vm-lab`'s pipeline runs, with its own override cascade applied
- **AND** `xi ci --child nope` fails naming the known entries

#### Scenario: A dotted path reaches a grandchild

- **GIVEN** entry `a` whose own registry declares `b`
- **WHEN** `xi ci --child a.b` runs
- **THEN** only `b`'s pipeline runs

#### Scenario: --child and --all compose as a scope

- **GIVEN** entry `a` with descendants `a.b` and `a.b.c`
- **WHEN** `xi ci --child a --all` runs
- **THEN** `a`, `a.b`, and `a.b.c` run
- **AND** nothing outside `a`'s subtree runs
