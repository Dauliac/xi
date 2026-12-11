# Tasks: xi-vm-e2e-tests

Live state in beads under `change:xi-vm-e2e-tests`.

## 1. Specification (P1)

- [ ] 1.1 Land `specs/xi-vm-e2e-tests/spec.md` and `design.md` (this change).

## 2. Flake inputs (P1)

- [ ] 2.1 Add `inputs.nix-vm-test` (`github:numtide/nix-vm-test`,
      `inputs.nixpkgs.follows = "nixpkgs"`) to `flake.nix`.
- [ ] 2.2 Add `inputs.home-manager` (`github:nix-community/home-manager`,
      `inputs.nixpkgs.follows = "nixpkgs"`) to `flake.nix`.
- [ ] 2.3 Add `inputs.system-manager` (`github:numtide/system-manager`,
      `inputs.nixpkgs.follows = "nixpkgs"`) to `flake.nix`.
- [ ] 2.4 `nix flake lock` and confirm `flake.lock` resolves cleanly.

## 3. Fixtures (P1)

- [ ] 3.1 `tests/vm/fixtures.nix`: function taking `{ pkgs, inputs }`, returning
      `{ nixosTarget, systemManagerTarget, homeManagerTarget }` as
      `pkgs.writeText`-generated `.nix` files (no `builtins.getFlake`, no URLs -
      everything closes over store-path antiquotation). Each fixture carries one
      observable marker (systemd unit for os/system, a dotfile for home).
- [ ] 3.2 Pin the exact `system-manager` flake API call for a File-mode
      (non-flake) target - confirm whether it's
      `(import system-manager/nix {}).lib.makeSystemConfig` or a different entry
      point by reading the actual `numtide/system-manager` flake outputs; adjust
      `systemManagerTarget` accordingly.
- [ ] 3.3 Verify `homeManagerTarget`'s shape matches what
      `xi home switch
      --file` expects: `.config.home.activationPackage`
      (see `crates/xi-home/src/home.rs::toplevel_for`).
- [ ] 3.4 Verify `nixosTarget`'s shape matches `xi os switch --file`'s
      expectation: `.config.system.build.toplevel` (plain NixOS eval result,
      same shape as the existing `test/nixos.nix`).

## 4. NixOS VM check (P1)

- [ ] 4.1 `nix/vm-tests.nix`: `checks.xi-vm-nixos` via
      `pkgs.testers.runNixOSTest`, one node (`machine`) with `xi` in
      `environment.systemPackages`, `NIX_PATH` pointed at `pkgs.path`,
      `virtualisation.memorySize` bumped (eval headroom).
- [ ] 4.2 `testScript`: boot,
      `xi os switch --file ${fixtures.nixosTarget}
      --hostname vm-target`,
      assert marker unit active, assert generation count incremented by exactly
      one.
- [ ] 4.3 Idempotency assertion: re-run the same switch, assert no new
      generation, exit 0.
- [ ] 4.4 `xi home switch --file ${fixtures.homeManagerTarget}`, assert marker
      file present with expected content.
- [ ] 4.5 `nix build .#checks.x86_64-linux.xi-vm-nixos` - iterate until green.
      First thing to debug if it isn't: eval memory/time inside the guest: if
      nixpkgs eval alone starves the VM, raise `virtualisation.memorySize`.

## 5. Debian VM check (P1)

- [ ] 5.1 `nix/vm-tests.nix`: `checks.xi-vm-debian` via
      `inputs.nix-vm-test.lib.<system>.debian."12"`, `extraPathsToRegister`
      covering `xi`, `pkgs.nix`, `pkgs.path`, `inputs.system-manager`,
      `inputs.home-manager`, both target fixtures. Use the `.sandboxed` output.
- [ ] 5.2 `testScript`: boot, confirm `${pkgs.nix}/bin/nix --version` runs
      inside the guest with no network (sanity check the shared-store mechanism
      before testing `xi` itself).
- [ ] 5.3
      `xi system switch --file ${fixtures.systemManagerTarget}
      --hostname vm-target`
      via the shared-store `xi` binary path, assert marker unit active.
- [ ] 5.4 Idempotency assertion: re-run, assert exit 0, no duplicate unit.
- [ ] 5.5 `xi home switch --file ${fixtures.homeManagerTarget}`, assert marker
      file present - same fixture as the NixOS check, proving
      distro-independence.
- [ ] 5.6 `nix build .#checks.x86_64-linux.xi-vm-debian` - iterate until green.
      First things to debug if it isn't: (a) does the crane-built `xi` binary
      run unmodified against the Debian guest's glibc/dynamic linker (Nix-store
      binaries carry their own rpath/interpreter, so this should just work -
      verify, don't assume); (b) does `nix system switch` without a pre-existing
      `/var/lib/xi` bootstrap path fail the same way `xi-q8ba` describes - if
      so, note it on that bead rather than scope-creeping a fix in here.

## 6. BDD scenario files (P2)

- [ ] 6.1 `tests/features/21_vm_nixos_switch.feature` - Gherkin for the NixOS-VM
      scenarios in `specs/xi-vm-e2e-tests/spec.md`.
- [ ] 6.2 `tests/features/22_vm_system_manager_switch.feature` - same for the
      Debian/system-manager scenarios.
- [ ] 6.3 `tests/features/23_vm_home_manager_switch.feature` - same for the
      shared home-manager scenarios (both VMs reference this one file).
- [ ] 6.4 Add `// BDD: tests/features/2N_*.feature#scenario-name`-style comments
      into the corresponding `testScript` strings in `nix/vm-tests.nix`
      (comments inside the Nix string are fine - they land in the generated
      Python test script).
- [ ] 6.5 Update `tests/features/README.md`'s file index table with the three
      new files (`Testable in Rust?` column →
      `VM integration (nixosTest /
      nix-vm-test)`).

## 7. CI wiring (P2)

- [ ] 7.1 Add explicit `nix build .#checks.x86_64-linux.xi-vm-{nixos,debian}`
      steps to `.github/workflows/test.yaml`'s `test-linux` job, gated on
      KVM-capable runners (`ubuntu-latest` has nested virtualization; add the
      standard "enable KVM group perms" step). Note: only the docs-partition
      workflows (`update-flake-lock`, `deploy-docs`, `lint-docs`) are generated
      from `nix/github-actions.nix` - `test.yaml`/`build.yaml`/`tag.yaml` are
      hand-maintained YAML, edit directly. (Corrects this task's earlier
      assumption.)
- [ ] 7.2 Confirm path filters cover `tests/vm/**` and `nix/vm-tests.nix` so the
      job actually triggers on changes to this surface.
- [ ] 7.3 Run the workflow (or `act`, per this repo's existing act support)
      locally before merge if feasible.

## 8. Follow-ups filed, not fixed here (P3)

- [ ] 8.1 If `xi-q8ba` (no `/var/lib/xi` bootstrap on `xi system switch` first
      run) reproduces inside the Debian VM, add a `bd note` on that bead
      pointing at this change's run, rather than fixing it inline.
- [ ] 8.2 File a follow-up bead for comprehensive-depth coverage (rollback,
      `build-vm`/`build-image`, diff output, specialisations, failure-path
      assertions) once the smoke-level checks in sections 4-5 are green -
      explicitly deferred, not in scope for this change's success criteria.
