# Regression guard for xi-vm-boot-latency section 6: the manifest's
# cores/memorySize/diskSize were once declared and never read, so this
# check evaluates a fixture manifest through the real vm head and reads
# the *rendered* configuration back on both threading paths. Eval-level
# only - nothing here builds or boots a VM.
{ ... }:
{
  perSystem =
    {
      pkgs,
      lib,
      system,
      ...
    }:
    let
      # The same modules/flake-parts/vm.nix the fixture flake imports,
      # evaluated against its own type module, so the guard watches the
      # shipped threading code rather than a copy of it.
      renderedFor =
        entries:
        (lib.evalModules {
          modules = [
            ../modules/shared/types/vm.nix
            ../modules/flake-parts/vm.nix
            {
              _module.args = { inherit pkgs system; };
              xi.vm = entries;
            }
          ];
        }).config._xi.vm.rendered;

      # Non-empty so mkNixosOutputs renders a test node; `builtins.toFile`
      # so the fixture needs no repo file import-tree would try to load
      # as a flake-parts module.
      guestModule = builtins.toFile "xi-vm-guard-guest.nix" ''
        { system.stateVersion = "25.05"; }
      '';

      # Two entries on purpose: `guard-defaults` proves the manifest
      # defaults arrive, and would still pass if the threading were
      # replaced by exactly those constants - which is what
      # `guard-explicit`'s off-default values are there to catch.
      expected = {
        guard-defaults = {
          cores = 2;
          memorySize = 2048;
          diskSize = 4096;
        };
        guard-explicit = {
          cores = 3;
          memorySize = 1536;
          diskSize = 5120;
        };
      };

      rendered = renderedFor {
        guard-defaults = {
          kind = "nixos";
          modules = [ guestModule ];
        };
        guard-explicit = {
          kind = "nixos";
          modules = [ guestModule ];
        }
        // expected.guard-explicit;
      };

      # Both spellings of the same values, because the two consumers read
      # different trees (see mkNixosOutputs' comment): the VM build
      # renders from `virtualisation.vmVariant.*` and the runNixOSTest
      # node takes the un-nested `virtualisation.*`.
      sidesOf = name: {
        "virtualisation.vmVariant.virtualisation" = rendered.${name}.resources;
        "nodes.machine.virtualisation" = {
          inherit (rendered.${name}.checks."xi-vm-${name}-test".nodes.machine.virtualisation)
            cores
            memorySize
            diskSize
            ;
        };
      };

      divergence = lib.concatStringsSep "\n" (
        lib.concatMap (
          name:
          let
            sides = sidesOf name;
          in
          lib.concatMap (
            side:
            lib.concatMap (
              option:
              lib.optional (sides.${side}.${option} != expected.${name}.${option})
                "${name}: ${side}.${option} rendered ${toString sides.${side}.${option}}, manifest says ${
                  toString expected.${name}.${option}
                }"
            ) (lib.attrNames expected.${name})
          ) (lib.attrNames sides)
        ) (lib.attrNames expected)
      );
    in
    {
      checks.xi-vm-manifest-resources =
        pkgs.runCommandLocal "xi-vm-manifest-resources"
          {
            inherit divergence;
            report = builtins.toJSON (lib.mapAttrs (name: _: sidesOf name) expected);
          }
          ''
            if [ -n "$divergence" ]; then
              echo "manifest resource options went dead again (xi-vm-boot-latency section 6):" >&2
              printf '%s\n' "$divergence" >&2
              exit 1
            fi
            printf '%s\n' "$report" > "$out"
          '';
    };
}
