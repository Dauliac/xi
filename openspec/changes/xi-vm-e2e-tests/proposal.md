# Change: xi-vm-e2e-tests

## Why

`xi` has three activation subsystems - `xi os` (NixOS, via nixos-rebuild-style
activation), `xi system` (system-manager, for non-NixOS Linux), and `xi home`
(home-manager) - plus a `xi os build-vm` escape hatch. None of them are
exercised against a real, booted target today. The only existing coverage is
`.github/workflows/test.yaml`'s `xi os switch --dry --file ./test/nixos.nix`,
which never builds or activates anything; it only proves the CLI parses and
evaluates. `xi system` and `xi home` have zero VM-level coverage, and
`xi system switch` has no `--target-host`, so it has never been proven to work
against a real non-NixOS distro at all.

Without this, every change to activation logic (specialisations, rollback,
validate-before-activate, remote elevation probing) ships on faith that the
dry-run/unit-test surface generalizes to a real boot + real systemd + real
generation history. It doesn't always: `xi-q8ba` (open bug: `xi system switch`
has no bootstrap path for `/var/lib/xi` on first run) is exactly the class of
bug only a real activation catches.

## What Changes

- Two VM-backed e2e checks, built hermetically (no network at test-build time -
  everything is pre-realized on the host and shared into the guest read-only
  over 9p, same mechanism both frameworks already use):
  - **NixOS VM** (`pkgs.testers.runNixOSTest` / `nixosTest`): exercises
    `xi os switch` against a second NixOS configuration (not the one the VM
    booted from) and `xi home switch` (standalone home-manager, not the HM NixOS
    module - see design.md for why).
  - **Debian VM** (`nix-vm-test.lib.debian."12"`, `sandboxed` target): exercises
    `xi system switch` (system-manager) and `xi home switch` (standalone
    home-manager) against a genuine Debian 12 cloud image - not a NixOS VM
    pretending to be foreign.
- New flake inputs: `nix-vm-test`, `home-manager`, `system-manager` (all
  `follows = "nixpkgs"`).
- New fixture configs under `tests/vm/` (NixOS target config, system-manager
  target config, home-manager target config) - each with an observable marker (a
  systemd unit or a file) so the test script can assert activation actually
  happened, not just that the command exited 0.
- Gherkin scenario files under `tests/features/` (this repo's existing
  spec-of-truth convention) documenting the three activation journeys, each
  referenced by a `// BDD:` comment from the corresponding `testScript`.
- Both checks wired into `nix/checks.nix` (so `nix flake check` / CI covers
  them) and into CI (GitHub-hosted `ubuntu-latest` runners have KVM).

## Impact

- **Affected specs**: new capability `xi-vm-e2e-tests`.
- **Affected code**: `flake.nix` (new inputs); new `nix/vm-tests.nix`; new
  `tests/vm/*.nix` fixtures; new `tests/features/2{1,2,3}_*.feature`; CI
  workflow wiring.
- **Not touched**: no production `crates/*` code changes are anticipated by this
  change itself - it is a test harness. Any bug it uncovers (e.g. `xi-q8ba`)
  becomes its own follow-up bead, not scope creep here.
- **Breaking?**: No.
- **Runtime cost**: Debian cloud image fetch is a one-time, content-addressed
  `fetchurl` (cached like any other fixed-output derivation). Both VM checks run
  in CI on every PR touching `crates/**`, `modules/**`, `nix/**`, or
  `tests/vm/**`.

## Success Criteria

- **SC-001**: `nix build .#checks.x86_64-linux.xi-vm-nixos` boots a NixOS VM,
  runs `xi os switch --file <target-config>` for real (not `--dry`), and the
  test script asserts the target config's marker systemd unit is active and
  `xi os info` lists two generations.
- **SC-002**: The same NixOS VM also runs
  `xi home switch --file
  <home-target>` and the test script asserts the
  home-manager marker file exists with the expected content/owner.
- **SC-003**: `nix build .#checks.x86_64-linux.xi-vm-debian` boots a real Debian
  12 VM (via nix-vm-test), runs `xi system switch --file
  <system-target>` for
  real, and the test script asserts the system-manager marker systemd unit is
  active.
- **SC-004**: The same Debian VM also runs
  `xi home switch --file
  <home-target>` and asserts the marker file, proving
  home-manager activation is distro-independent.
- **SC-005**: Re-running `switch` a second time in both VMs (re-apply check)
  exits 0, the marker unit stays active (no duplicate/corrupted unit), and on
  the NixOS VM a fresh generation is allocated (matching real nixos-rebuild
  semantics: profiles don't dedup identical switches).
- **SC-006**: Both checks run with zero network access during the Nix build
  (verified by the `sandboxed`/default `nixosTest` sandbox already denying it -
  no `__noChroot`, no fixed-output escape hatch introduced to route around
  this).
- **SC-007**: CI (`.github/workflows/test.yaml` or a new workflow) runs both
  checks on `ubuntu-latest` and fails the PR on regression.
