# Capability: xi-vm-e2e-tests

## ADDED Requirements

### Requirement: NixOS VM exercises real `xi os` and `xi home` activation

A `nixosTest`-based check MUST boot a NixOS VM and run `xi os switch` (non-dry)
against a target NixOS configuration distinct from the VM's own boot
configuration, then run `xi home switch` (standalone home-manager, not the NixOS
HM module) against a target home-manager configuration.

#### Scenario: NixOS switch produces a real, observable generation

- **WHEN** `xi os switch --file <nixos-target> --hostname vm-target` runs inside
  the booted VM
- **THEN** the target config's marker systemd unit reports `active`, and exactly
  one generation exists under `/nix/var/nix/profiles`

#### Scenario: Re-switching the same config still succeeds

- **WHEN** the same `xi os switch` invocation runs a second time with no config
  change
- **THEN** it exits 0, the marker unit is still `active`, and a second
  generation is allocated (NixOS profiles don't dedup identical switches - this
  matches real `nixos-rebuild` semantics, not a regression)

#### Scenario: home-manager activates on NixOS via the standalone path

- **WHEN** `xi home switch --file <home-target>` runs inside the VM
- **THEN** the home-manager marker file exists with the expected content

### Requirement: Debian VM exercises real `xi system` and `xi home` activation

A `nix-vm-test`-based check (`sandboxed` target, real Debian 12 cloud image)
MUST boot a Debian VM and run `xi system switch` (system-manager, non-dry)
against a target system-manager configuration, then run `xi home switch` against
the same home-manager target config used by the NixOS check.

#### Scenario: system-manager switch produces a real, observable unit

- **WHEN** `xi system switch --file <system-target> --hostname vm-target` runs
  inside the booted Debian VM
- **THEN** the target config's marker systemd unit reports `active`

#### Scenario: Re-switching the same config is a no-op

- **WHEN** the same `xi system switch` invocation runs a second time with no
  config change
- **THEN** it exits 0 and does not fail or duplicate the marker unit

#### Scenario: home-manager activates on Debian via the standalone path

- **WHEN** `xi home switch --file <home-target>` runs inside the Debian VM
- **THEN** the home-manager marker file exists with the expected content,
  proving the same `xi home switch` path works independent of the host distro

### Requirement: Both VM checks are network-hermetic at build time

Neither check MUST perform any network I/O from inside the guest during
`nix
build`. All inputs the guest needs (the `xi` binary, `nix` itself, the
`home-manager`/`system-manager` flake sources, the target config fixtures) MUST
be pre-realized on the host and made reachable via the existing
shared-`/nix/store`-over-9p mechanism each framework already provides.

#### Scenario: No `__noChroot`, no fixed-output escape hatch

- **WHEN** either check's derivation is inspected
- **THEN** it uses the standard Nix build sandbox (network-isolated) with no
  override that would grant it network access

### Requirement: Both checks are wired into `nix flake check` and CI

`nix/checks.nix` (or an equivalent new file auto-discovered by the existing
`import-tree` wiring) MUST expose `checks.<system>.xi-vm-nixos` and
`checks.<system>.xi-vm-debian` on `x86_64-linux` (minimum). CI MUST run both on
PRs touching `crates/**`, `modules/**`, `nix/**`, or `tests/vm/**`.

#### Scenario: A regression in activation logic fails CI

- **WHEN** a code change breaks `xi os switch`'s activation path
- **THEN** `checks.x86_64-linux.xi-vm-nixos` fails and the CI job reports it
