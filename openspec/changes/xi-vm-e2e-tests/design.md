# Design: xi-vm-e2e-tests

## Why standalone home-manager, not the NixOS HM module

The NixOS VM could test home-manager via `programs.home-manager` (the NixOS
module). We don't, on purpose: the Debian VM has no NixOS module system at all,
so the only activation path common to both guests is `xi home switch` driving
home-manager's standalone (non-NixOS-integrated) activation script. Testing that
exact path on both VMs is what proves "home-manager integration" is
distro-independent, which is the actual thing worth proving. Testing the HM
NixOS module instead would prove something NixOS-specific and _skip_ the one
thing both VMs have in common.

## Hermetic-by-construction: why no network is needed inside either guest

Both `nixosTest` and `nix-vm-test`'s `sandboxed` target build their VM driver as
a plain derivation (`requiredSystemFeatures = [ "kvm" ... ]`,
`stdenv.mkDerivation { buildCommand = ...; }`). A plain derivation realized by
`nix build` runs inside Nix's build sandbox, which puts the process in a private
network namespace with no route out - QEMU's `-netdev user,id=net0` (SLIRP)
still attaches a virtual NIC to the guest, but there is nothing on the other end
to route through. So: no `apt-get update`, no `curl | sh` installer, no flake
registry lookups, inside the guest, ever, under the `sandboxed` target. This is
deliberate and we lean into it rather than fight it:

- Both frameworks already bind-mount the **host's `/nix/store`** into the guest
  read-only over 9p, with a tmpfs overlay for guest-local writes
  (`nix-vm-test`'s `generic/module.nix` mount-store.service; `nixosTest`'s
  built-in equivalent). Any store path that exists on the host before the VM
  boots is transparently visible inside the guest at the same path.
- Any Nix value referenced via string antiquotation (`${drv}`) inside a
  `testScript`/fixture Nix expression becomes a build input of the outer test
  derivation, which forces Nix to realize it on the **host** first. Combined
  with the point above, this means: pre-build everything we need on the host,
  reference it by antiquotation, and it is simply _already there_ inside the
  guest - no install step, no download, no eval-from-scratch inside the VM.
- Nix evaluation of the _target_ configs still happens inside the guest (that IS
  the thing under test - `xi os switch`/`xi system switch`/`xi home
  switch`
  all shell out to real `nix build`), but since nixpkgs, the
  `home-manager`/`system-manager` flake sources, and the already-built `xi`
  binary are all pre-populated store paths, that evaluation is a 100% local,
  substitution-free build. No network required for it to succeed.

Consequence: the Debian guest needs **no Nix installed as a package manager** in
the conventional sense - it needs the `nix` CLI binary itself present in
`/nix/store` (so `xi system switch` has something to shell out to) and PATH set
to find it. We get that for free from the shared store; we do not run any Nix
installer inside the guest.

## Layout

```
tests/vm/
  fixtures.nix        # perSystem-parameterized: given pkgs + inputs, returns
                       # { nixosTarget, systemManagerTarget, homeManagerTarget }
                       # as .nix *files on disk* (pkgs.writeTextFile), each
                       # importing home-manager/system-manager by store path
                       # antiquotation  -  never builtins.getFlake, never a URL.
nix/
  vm-tests.nix         # perSystem: checks.xi-vm-nixos, checks.xi-vm-debian
tests/features/
  21_vm_nixos_switch.feature
  22_vm_system_manager_switch.feature
  23_vm_home_manager_switch.feature
```

`tests/vm/fixtures.nix` replaces `test/home.nix`'s `builtins.getFlake`
(network-dependent, non-hermetic) with a generated file that closes over
`${inputs.home-manager}` directly - same pattern `test/home.nix` _should_ have
used, now fixed for real use inside a sandboxed VM test.

## `tests/vm/fixtures.nix` sketch

```nix
{ pkgs, inputs, xiPackage }:
let
  markerPkg = pkgs.writeShellScriptBin "vm-e2e-marker" "true";
in {
  # xi os switch --file <this> --hostname vm-target
  nixosTarget = pkgs.writeText "nixos-target.nix" ''
    { pkgs, ... }: {
      boot.isContainer = false; # real activation, not the container fast-path
      system.stateVersion = "${pkgs.lib.trivial.release}";
      environment.systemPackages = [ ${markerPkg} ];
      systemd.services.vm-e2e-marker = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${markerPkg}/bin/vm-e2e-marker";
        serviceConfig.RemainAfterExit = true;
      };
    }
  '';

  # xi system switch --file <this>  (File-mode, build_path = [] for
  # SystemConfigs  -  the file must evaluate directly to the toplevel
  # derivation system-manager produces)
  systemManagerTarget = pkgs.writeText "system-target.nix" ''
    (import ${pkgs.path} {}).lib.id (
    ${builtins.toJSON "unused"}; # placeholder removed below
    inputs_system_manager.lib.makeSystemConfig {
      modules = [{
        nixpkgs.hostPlatform = "${pkgs.system}";
        systemd.services.vm-e2e-marker = {
          wantedBy = [ "multi-user.target" ];
          serviceConfig = {
            ExecStart = "${markerPkg}/bin/vm-e2e-marker";
            RemainAfterExit = true;
          };
        };
      }];
    })
  '';

  # xi home switch --file <this>  (build_path = ["config","home","activationPackage"])
  homeManagerTarget = pkgs.writeText "home-target.nix" ''
    import "${inputs.home-manager}/modules" {
      pkgs = import ${pkgs.path} { system = "${pkgs.system}"; };
      configuration = {
        home.stateVersion = "24.05";
        home.username = "root";
        home.homeDirectory = "/root";
        home.file.".vm-e2e-marker".text = "ok";
      };
    }
  '';
}
```

(Exact attribute path into `system-manager`'s flake - `lib.makeSystemConfig` vs.
a flake-exposed `systemConfigs` builder - gets pinned against the actual
`numtide/system-manager` flake output during implementation; this sketch
captures the shape, not the final API call.)

## NixOS VM check sketch (`nix/vm-tests.nix`, NixOS half)

```nix
checks.xi-vm-nixos = pkgs.testers.runNixOSTest {
  name = "xi-vm-nixos";
  nodes.machine = { pkgs, ... }: {
    environment.systemPackages = [ config.packages.xi ];
    virtualisation.memorySize = 4096;
    environment.variables.NIX_PATH = "nixpkgs=${pkgs.path}";
    nix.settings.experimental-features = [ "nix-command" ];
  };
  testScript = ''
    machine.wait_for_unit("multi-user.target")

    # BDD: tests/features/21_vm_nixos_switch.feature#activate a new NixOS generation
    machine.succeed("xi os switch --diff never --no-nom --file ${fixtures.nixosTarget} --hostname vm-target")
    machine.succeed("systemctl is-active vm-e2e-marker.service")
    assert "2" in machine.succeed("xi os info --fields generation | tail -n1")

    # idempotency
    machine.succeed("xi os switch --diff never --no-nom --file ${fixtures.nixosTarget} --hostname vm-target")
    assert "3" not in machine.succeed("xi os info --fields generation")

    # BDD: tests/features/23_vm_home_manager_switch.feature#activate home-manager on NixOS
    machine.succeed("xi home switch --diff never --no-nom --file ${fixtures.homeManagerTarget}")
    machine.succeed("test -f /root/.vm-e2e-marker")
  '';
};
```

## Debian VM check sketch (`nix/vm-tests.nix`, Debian half)

```nix
checks.xi-vm-debian =
  (vmTestLib.debian."12" {
    extraPathsToRegister = [
      config.packages.xi
      pkgs.nix
      pkgs.path
      inputs.system-manager
      inputs.home-manager
      fixtures.systemManagerTarget
      fixtures.homeManagerTarget
    ];
    testScript = ''
      vm.wait_for_unit("multi-user.target")
      vm.succeed("mkdir -p /root/.nix && echo 'experimental-features = nix-command flakes' > /etc/nix/nix.conf || true")

      # BDD: tests/features/22_vm_system_manager_switch.feature#activate system-manager on Debian
      vm.succeed("PATH=${pkgs.nix}/bin:$PATH ${config.packages.xi}/bin/xi system switch --diff never --no-nom --file ${fixtures.systemManagerTarget} --hostname vm-target")
      vm.succeed("systemctl is-active vm-e2e-marker.service")

      # idempotency
      vm.succeed("PATH=${pkgs.nix}/bin:$PATH ${config.packages.xi}/bin/xi system switch --diff never --no-nom --file ${fixtures.systemManagerTarget} --hostname vm-target")

      # BDD: tests/features/23_vm_home_manager_switch.feature#activate home-manager on Debian
      vm.succeed("PATH=${pkgs.nix}/bin:$PATH ${config.packages.xi}/bin/xi home switch --diff never --no-nom --file ${fixtures.homeManagerTarget}")
      vm.succeed("test -f /root/.vm-e2e-marker")
    '';
  }).sandboxed;
```

Two open questions implementation will have to settle (flagged in tasks.md, not
blocking the design): (1) whether `xi` (built with crane for `x86_64-linux`)
runs unmodified against the Debian guest's glibc, or needs
`patchelf`/`nixpkgs.pkgsStatic` - Nix-store binaries are normally self-contained
via their own rpath, so this should just work, but it's the first thing to
verify once a VM actually boots; (2) the precise `numtide/system-manager` API
call for a File-mode (non-flake) `systemConfigs` target.

## Rejected alternatives

- **"Foreign Linux" trick on `nixosTest` for the second VM** (strip NixOS
  activation, treat a NixOS-booted VM as generic systemd Linux). Rejected:
  doesn't exercise real Debian (apt layout, Debian's systemd patches, non-NixOS
  `/etc` conventions) - the explicit ask was a _real_ Debian VM.
- **Debian OCI container instead of a VM**. Rejected: no real kernel/init boot,
  weaker fit for "system-manager manages my actual system", and the explicit ask
  was two VMs.
- **Real network + live installer inside the guest** (curl-pipe Nix installer,
  apt-get). Rejected: breaks `nix build` hermeticity/CI reproducibility and
  reintroduces a flaky external dependency (image mirrors, installer script
  uptime) for no benefit once the shared-store mechanism is available for free.
