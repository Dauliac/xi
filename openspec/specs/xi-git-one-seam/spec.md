# xi-git-one-seam Specification

## Purpose

TBD - created by archiving change xi-git-one-seam. Update Purpose after archive.

## Requirements

### Requirement: [GS-001] One crate performs git operations

All git operations MUST be performed by `crates/xi-git`. No other crate may
invoke the `git` binary or link a git library.

One seam is what makes the rule checkable: the gate is a search for a command
name, which only works if there is exactly one legitimate place for it to
appear.

#### Scenario: A consumer cannot reach git directly

- **GIVEN** any crate other than `crates/xi-git`
- **WHEN** its sources are searched for an invocation of the git binary
- **THEN** none is found
- **AND** the architecture gate fails if one is introduced

#### Scenario: No git library is linked

- **GIVEN** the workspace manifests
- **WHEN** they are read for a git library dependency
- **THEN** none declares one

### Requirement: [GS-002] The seam names intentions, not subcommands

`crates/xi-git`'s public API MUST expose operations named for what the caller
wants, and MUST NOT expose a general argument passthrough.

A passthrough moves the strings without moving the decisions, and the gate in
GS-001 then cannot distinguish an invocation from a mention.

#### Scenario: No caller spells a git subcommand

- **GIVEN** a call site that needs the tip of a branch
- **WHEN** it is written
- **THEN** it names an operation such as reading a tip
- **AND** the strings `rev-parse` and `FETCH_HEAD` appear only inside the seam

#### Scenario: Results come back in xi's vocabulary

- **GIVEN** an operation reporting whether a worktree is dirty
- **WHEN** it answers
- **THEN** it returns a structured verdict carrying the affected paths
- **AND** no caller parses porcelain text

### Requirement: [GS-003] The git binary is resolved, never sampled

The seam MUST resolve the git binary by an explicit order: an override variable,
then the paths xi's own packaging declares, then an ambient search as a last
resort. When the ambient search is what answered, xi MUST be able to report it.

This mirrors how nix is already resolved, and the reason is recorded in
`crates/nix-facts/src/env.rs`: sampling the process found three nix binaries
reachable from one devshell and named the wrong runtime. An ambient git is the
unreproducible case the policy exists against, so it is permitted for xi invoked
outside its wrapper but never silent.

#### Scenario: The override wins

- **GIVEN** an override variable naming an existing git binary
- **WHEN** the seam resolves git
- **THEN** that binary is used, whatever is on the search path

#### Scenario: Packaging supplies git without an ambient search

- **GIVEN** an xi installed through its nix packaging
- **WHEN** the seam resolves git
- **THEN** it finds the one the packaging declared
- **AND** no ambient search is consulted

#### Scenario: An ambient git is usable and reported

- **GIVEN** an xi invoked outside its wrapper, with git only on `PATH`
- **WHEN** the seam resolves git
- **THEN** the operation proceeds
- **AND** a diagnostic can report that resolution fell through to the search
  path

### Requirement: [GS-004] xi's packaging declares git

xi's nix packaging MUST declare git as a tool it provides, so that a normally
installed xi never searches for one.

`modules/shared/lib/wrapper.nix` already accepts `toolPackages` and prepends it
to PATH, and nothing passes it today. The hook exists and is unused.

#### Scenario: git is in the declared tool set

- **GIVEN** a packaged xi
- **WHEN** its wrapper is inspected
- **THEN** git is among the tools it puts on the path
- **AND** the path is a store path

### Requirement: [GS-005] Bootstrap obtains git after nix and before the clone

On a host with no usable git, bootstrap MUST obtain one from the nix store after
nix is available and before the clone that needs it.

The clone cannot precede this, and nothing earlier can supply git, because
obtaining it from the store is what nix is for. The order is therefore
preflight, install-or-detect nix, obtain-or-use git, clone, prestage, switch.

#### Scenario: A bare host gains git from the store

- **GIVEN** a host with neither nix nor git
- **WHEN** bootstrap runs
- **THEN** nix is installed
- **AND** git is obtained from the nix store
- **AND** the config repo is cloned using it
- **AND** no git from an ambient search path is used

#### Scenario: A host that already has git does not obtain another

- **GIVEN** a host where resolution already finds a git
- **WHEN** bootstrap runs
- **THEN** no git is obtained
- **AND** the existing one is used

### Requirement: [GS-006] An obtained git survives until something else roots it

A git obtained during bootstrap MUST be protected from garbage collection for as
long as xi depends on it, and the receipt MUST record whether that protection is
xi's to remove.

An unrooted store path is collectable. Without this, a machine that bootstrapped
successfully loses its git to a later `nix-collect-garbage` and the gitops
daemon begins failing on a host that was working.

#### Scenario: The obtained path is rooted

- **GIVEN** a bootstrap that obtained git from the store
- **WHEN** garbage collection runs afterwards
- **THEN** the obtained git is still present

#### Scenario: An activated configuration takes over the rooting

- **GIVEN** a configuration that declares xi's own module
- **WHEN** it is activated
- **THEN** git is rooted as part of the system closure
- **AND** diagnostics report xi's transient root as redundant, with the removal
  left to the operator (the bootstrap receipt already records that the root is
  xi's, so reversal stays scoped either way; the handover is observed live - a
  wrapper that resolves a declared git - rather than written into the receipt at
  activation time, because the receipt is a record of what bootstrap did, not of
  what later activations changed)

#### Scenario: Reversal removes only what xi rooted

- **GIVEN** a bootstrap being reversed
- **WHEN** the receipt says xi created the root
- **THEN** it is removed
- **AND** when the receipt says otherwise, it is left alone

### Requirement: [GS-007] The installer backend is chosen by policy

The nix installer backend MUST be selected by configuration and default, not by
inspecting the configuration repository.

Selecting it by inspection was never reachable: the scan reads the cloned repo
while the install precedes the clone. A dead code path that implies xi honours a
repository's declaration is worse than its absence, because a reader will
believe it.

#### Scenario: The default backend is used with no configuration

- **GIVEN** a bare host and no installer preference
- **WHEN** bootstrap installs nix
- **THEN** the default backend is used

#### Scenario: An explicit preference overrides the default

- **GIVEN** an explicit installer preference
- **WHEN** bootstrap installs nix
- **THEN** that backend is used

#### Scenario: Repository inspection no longer decides

- **GIVEN** the sources
- **WHEN** they are searched for a function selecting the backend by scanning a
  repository
- **THEN** none exists

### Requirement: [GS-008] Installing nix is idempotent, including without a receipt

An install action MUST NOT install nix when a usable nix is already present,
whether or not xi installed it, and MUST record which case it found.

#### Scenario: A host that already has nix is left alone

- **GIVEN** a host with nix installed and no xi receipt
- **WHEN** bootstrap runs with installation requested
- **THEN** no installer runs
- **AND** the receipt records that nix was pre-existing

#### Scenario: Running bootstrap twice changes nothing the second time

- **GIVEN** a host xi has already bootstrapped
- **WHEN** the same invocation runs again
- **THEN** no installer runs, no git is obtained, and no clone is repeated

#### Scenario: Detection is not fooled by xi's own wrapper

- **GIVEN** a host where xi's nix wrapper is on the search path and no real nix
  is
- **WHEN** presence is detected
- **THEN** nix is reported absent

### Requirement: [GS-009] Signature verification keeps working and moves into the seam

Verification of a commit signature MUST continue to delegate to git, and MUST be
reachable from the seam rather than only from the gitops daemon.

Verification is the reason this change uses real git rather than a Rust
implementation: for SSH signatures, only `verify-commit`'s exit code enforces
that the signer is a principal in the configured allowed-signers file. A check
that validates the cryptography alone accepts a commit signed by any key.

It lives in the daemon today, which is why nothing else can call it. Moving it
is a precondition for verifying an adopt, and does not by itself change when
verification happens.

#### Scenario: Verdicts are unchanged

- **GIVEN** a repository tip signed in a format verification accepted before
- **WHEN** it is verified after this change
- **THEN** the verdict is the same

#### Scenario: A signature from an unlisted key is still refused

- **GIVEN** a tip signed by a key absent from the configured allowed signers
- **WHEN** it is verified
- **THEN** it is refused as invalid rather than accepted as well-formed

#### Scenario: Verification is callable outside the daemon

- **GIVEN** a caller that is not the gitops daemon
- **WHEN** it asks the seam to verify a tip against trust roots
- **THEN** it can
