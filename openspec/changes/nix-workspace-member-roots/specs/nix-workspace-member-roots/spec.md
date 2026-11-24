# Capability: nix-workspace-member-roots

## ADDED Requirements

### Requirement: Member discovery follows the workspace manifest

The Nix build graph MUST derive its member set from `Cargo.toml`'s
`workspace.members`, expanding each glob entry, rather than from any directory
named in the Nix expression.

#### Scenario: A second member root is staged without a Nix edit

- **GIVEN** `workspace.members` contains both `crates/*` and `design-system/*`
- **WHEN** the build graph is evaluated
- **THEN** the members under both roots appear in the member set
- **AND** the source staged for every derivation contains both roots

#### Scenario: A newly added member root needs no second declaration

- **GIVEN** a new member root is added to `workspace.members`
- **AND** no file under `nix/` is edited
- **WHEN** `nix build` runs
- **THEN** the build succeeds

#### Scenario: A lib member that dev-depends on the binary crate still sorts

- **GIVEN** a workspace member that is not the binary crate and not excluded
- **AND** it declares a dependency on the binary crate or on an excluded crate,
  as a `[dev-dependencies]` entry does when a library is integration-tested
  against the binary
- **WHEN** the lib build order is computed
- **THEN** evaluation terminates and that member appears in the order
- **AND** evaluation does NOT fail with a `max-call-depth` stack overflow

#### Scenario: A dependency cycle among lib members is named, not overflowed

- **GIVEN** two lib members that depend on each other
- **WHEN** the lib build order is computed
- **THEN** evaluation fails with an error naming the members in the cycle

#### Scenario: A grouping directory without a manifest is not a member

- **GIVEN** a directory matched by a `members` glob that contains no
  `Cargo.toml`
- **WHEN** the build graph is evaluated
- **THEN** that directory is not treated as a member
- **AND** evaluation does not fail

#### Scenario: An excluded path is not a member

- **GIVEN** `workspace.exclude` names a path also matched by a `members` glob
- **WHEN** the build graph is evaluated
- **THEN** that path is not treated as a member

### Requirement: A member is identified by its package name, not its directory

The build graph MUST identify each member by the `package.name` declared in that
member's own `Cargo.toml`, and MUST carry the member's path separately, so that
a member whose directory basename differs from its package name is built and
tested correctly.

#### Scenario: A member whose directory name differs from its package name builds

- **GIVEN** a member at `design-system/primitive` declaring
  `package.name = "xi-design-primitive"`
- **WHEN** its per-member derivation is built
- **THEN** cargo is invoked with `-p xi-design-primitive`
- **AND** the source staged for it is `design-system/primitive`

#### Scenario: Workspace dependency edges resolve across member roots

- **GIVEN** a member under `crates/` that depends on `xi-design-primitive`
- **WHEN** the dependency graph is computed
- **THEN** that dependency is recognised as a workspace member
- **AND** the topological order places `xi-design-primitive` before it

#### Scenario: Two members with the same basename under different roots

- **GIVEN** two member directories sharing a basename under different roots
- **WHEN** the build graph is evaluated
- **THEN** each resolves to its own package name and its own path
- **AND** neither shadows the other

### Requirement: Staged member roots and declared member roots agree

A flake check MUST fail when the set of member roots staged into the build
source differs from the set `Cargo.toml` declares. Both sides MUST be derived
from the manifest; neither MUST be a literal list maintained by hand.

The direction asserted is DECLARED-BUT-UNSTAGED: a member root or member
manifest that `workspace.members` claims and the build source does not contain.
The reverse direction - a staged directory holding a manifest that
`workspace.members` does not claim - is NOT asserted, because both of the
check's sets are derived from the same manifest and a set-difference between
them cannot see the staged tree. Asserting it would require enumerating
manifest-bearing directories in the staged source, which is a separate
requirement and is not in this change.

#### Scenario: A member root declared but not staged fails the check

- **GIVEN** `workspace.members` declares a root the fileset does not stage
- **WHEN** the check runs
- **THEN** it fails and names the unstaged root

#### Scenario: A member manifest declared but not staged fails the check

- **GIVEN** `workspace.members` expands to a member whose `Cargo.toml` the build
  source does not contain
- **WHEN** the check runs
- **THEN** it fails and names that member path

#### Scenario: Agreement passes

- **GIVEN** every declared member root is staged
- **WHEN** the check runs
- **THEN** it passes
