# Capability: xi-git-via-gix

## ADDED Requirements

### Requirement: [GX-001] One crate performs git operations

All git operations MUST be performed by `crates/xi-git`. No other crate may
invoke the `git` binary or link a git library.

A second implementation is a second set of behaviours under load, and the
operations at stake destroy local state. One seam is also what makes the rule
checkable: the gate below is a search for a command name, which only works if
there is exactly one legitimate place for it to appear.

#### Scenario: A consumer cannot reach git directly

- **GIVEN** any crate other than `crates/xi-git`
- **WHEN** its sources are searched for an invocation of the `git` binary
- **THEN** none is found
- **AND** the architecture gate fails if one is introduced

#### Scenario: No git library is linked outside the seam

- **GIVEN** the workspace manifests
- **WHEN** they are read for a git library dependency
- **THEN** only `crates/xi-git` declares one

### Requirement: [GX-002] The seam names intentions, not subcommands

`crates/xi-git`'s public API MUST expose operations named for what the caller
wants, and MUST NOT expose a general argument-passthrough.

A passthrough moves the strings without moving the decisions: callers keep
spelling git, and the gate in GX-001 cannot distinguish a real invocation from
an unrelated mention. It also forces every caller to re-parse git's output,
which is how the current code ended up formatting porcelain into prose in
several places.

#### Scenario: No caller spells a git subcommand

- **GIVEN** a call site that needs the tip of a branch
- **WHEN** it is written
- **THEN** it names an operation such as reading a tip
- **AND** the strings `rev-parse` and `FETCH_HEAD` appear only inside
  `crates/xi-git`

#### Scenario: Results come back in xi's vocabulary

- **GIVEN** an operation that reports whether a worktree is dirty
- **WHEN** it answers
- **THEN** it returns a structured verdict carrying the affected paths
- **AND** no caller parses porcelain text

### Requirement: [GX-003] No C library enters the closure for git

The git implementation MUST be pure Rust. A C library defeats the purpose,
because the binary has to run on a host where nothing is installed.

`git2`, the workspace's current Rust git dependency, is libgit2 and therefore
does not satisfy this. It MUST be removed rather than kept alongside.

#### Scenario: The closure carries no git C library

- **GIVEN** a built xi
- **WHEN** its dependency closure is inspected
- **THEN** it contains no libgit2 and no `git` package

#### Scenario: Only one git implementation exists

- **GIVEN** the workspace manifests
- **WHEN** they are read
- **THEN** `git2` appears in none of them

### Requirement: [GX-004] A clone needs no nix and no host git

Cloning the config repo MUST succeed on a host that has neither nix nor a
`git` binary.

This is the requirement the whole change exists for. The `xi-sources-bootstrap`
flow documents a `curl | sh` that clones a repo as its third step, and measured
against a Debian 13 guest with nothing installed, there is no git to run.

#### Scenario: Bootstrap clone on a bare host

- **GIVEN** a host with no `git` on `PATH` and no nix installed
- **WHEN** xi is asked to adopt a config repo from a remote URL
- **THEN** the repo is cloned
- **AND** no host binary other than xi is invoked to do it

### Requirement: [GX-005] The repo decides the installer, so it is read first

The config repo MUST be cloned before nix is installed, so that the repo's own
declarations can select the installer backend.

`declares_lix_cache` chooses `Installer::Lix` by scanning the cloned repo for
the Lix substituter, but the action order installs nix first, so the scan runs
against a directory that does not exist yet. Reordering is only possible once a
clone needs no nix, which is why this requirement belongs to this change rather
than to the bootstrap one.

#### Scenario: A repo declaring the Lix cache gets Lix

- **GIVEN** a config repo that declares the Lix substituter
- **AND** a host with no nix installed
- **WHEN** bootstrap runs
- **THEN** the repo is cloned first
- **AND** the Lix installer is selected because the clone made the declaration
  readable

#### Scenario: Reversal still unwinds in order

- **GIVEN** a bootstrap that cloned and then installed nix
- **WHEN** it is reversed
- **THEN** the actions are undone in the inverse of the order applied

### Requirement: [GX-006] Installing nix is idempotent, including without a receipt

An install action MUST NOT install nix when nix is already present, whether or
not xi installed it, and MUST record which of the two it found.

A receipt answers only for hosts xi provisioned. The case that silently
reinstalls today is a host where nix exists and no receipt does. Recording
that xi did not install it is what makes a later reversal safe: uninstalling a
nix xi never installed is the destructive mistake.

Detection MUST reuse the existing resolver rather than a fresh `PATH` walk,
because xi's own nix wrapper is a shell script and a naive search finds the
wrapper and concludes nix is present when what it found was xi.

#### Scenario: A host that already has nix is left alone

- **GIVEN** a host with nix installed and no xi receipt
- **WHEN** bootstrap runs with installation requested
- **THEN** no installer runs
- **AND** the receipt records that nix was pre-existing

#### Scenario: Running bootstrap twice changes nothing the second time

- **GIVEN** a host xi has already bootstrapped
- **WHEN** the same invocation runs again
- **THEN** no installer runs and no clone is repeated

#### Scenario: The resolver is not fooled by xi's own wrapper

- **GIVEN** a host where xi's nix wrapper is on `PATH` and no real nix is
- **WHEN** presence is detected
- **THEN** nix is reported absent

### Requirement: [GX-007] A destructive operation is proved equivalent before it moves

A git operation that discards local state MUST NOT move to the new
implementation until it is shown to produce the same result as git on a dirty
worktree. Where equivalence is not shown, the operation MUST keep using a git
binary resolved to an explicit path.

Two operations qualify: a forced branch checkout from a fetched tip, and a hard
reset. Both destroy uncommitted work by design, both run in the gitops daemon
with nobody watching, and a near-miss translation loses an operator's data
rather than failing a test. These run after bootstrap, where nix exists, so
keeping a resolved binary for them costs nothing that this change is for.

#### Scenario: Equivalence is demonstrated on a dirty tree

- **GIVEN** a repository fixture with an untracked file, a modified tracked
  file, a staged change, a deleted tracked file, a mode change, and a symlink
- **WHEN** the operation is applied by git and by the new implementation to
  separate copies
- **THEN** HEAD, every ref, the index, and the worktree file set with modes are
  identical

#### Scenario: An unproved operation does not move

- **GIVEN** an operation whose equivalence has not been demonstrated
- **WHEN** it runs
- **THEN** it invokes a git binary resolved to an explicit path
- **AND** it does not resolve that binary from an ambient search path

### Requirement: [GX-008] Signature verification is not reimplemented silently

Verification of the config repo's commit signature MUST NOT be reimplemented
as part of this change. Until a decision is recorded, it MUST continue to
delegate, and the delegation MUST be the one documented exception to GX-001.

Verification today delegates entirely to git for two formats, SSH against an
allowed-signers file and OpenPGP against configured keys, and the exit code is
the only signal consulted. A pure-Rust git cannot verify signatures in any
format. Being wrong here is a security bug, not a bug, so the carve-out is
explicit rather than absorbed.

#### Scenario: The exception is visible rather than implicit

- **GIVEN** the architecture gate for GX-001
- **WHEN** it encounters the verification call site
- **THEN** it passes only because that site is named as the single allowed
  exception
- **AND** adding a second exception fails the gate

#### Scenario: Verification behaviour is unchanged by this change

- **GIVEN** a repo tip signed in a format verification accepted before
- **WHEN** it is verified after this change
- **THEN** the verdict is the same
