# Regression guard for xi-vm-boot-latency section 6: the manifest's
# cores/memorySize/diskSize were once declared and never read, so this
# check evaluates a fixture manifest through the real vm head and reads
# the *rendered* configuration back on both threading paths. Also guards
# the boot-latency wiring itself (xi-3hdl): the 9p store-mount msize
# must stay above the nixpkgs default, and `display` must keep deciding
# `graphics` at eval time. Eval-level only - nothing here builds or
# boots a VM.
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

      # The manifest defaults, read off the shipped type at eval time
      # rather than copied here: a legitimate default change in
      # modules/shared/types/vm.nix moves the expectation with it, so
      # only a default that fails to *arrive* can trip this guard.
      vmSubOptions =
        (lib.evalModules {
          modules = [ ../modules/shared/types/vm.nix ];
        }).config._xi.types.vm.getSubOptions
          [ ];
      typeDefault = option: vmSubOptions.${option}.default;

      # The spec (xi-vm-boot-latency, "The nix store mount is configured
      # for throughput") pins a floor, not a value: rendered msize must
      # exceed the nixpkgs default, whatever literal vm.nix carries.
      nixpkgsMsizeDefault = 16384;

      # Whichever display default the type ships, the explicit entry
      # takes the other one, so the graphics guard stays two-sided.
      offDefaultDisplay = if typeDefault "display" == "graphical" then "headless" else "graphical";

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
          cores = typeDefault "cores";
          memorySize = typeDefault "memorySize";
          diskSize = typeDefault "diskSize";
          graphics = typeDefault "display" == "graphical";
        };
        guard-explicit = {
          cores = 3;
          memorySize = 1536;
          diskSize = 5120;
          graphics = offDefaultDisplay == "graphical";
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
          display = offDefaultDisplay;
          inherit (expected.guard-explicit) cores memorySize diskSize;
        };
      };

      # Both spellings of the same values, because the two consumers read
      # different trees (see mkNixosOutputs' comment): the VM build
      # renders from `virtualisation.vmVariant.*` and the runNixOSTest
      # node takes the un-nested `virtualisation.*`. Each side carries
      # only what its tree exposes: `resources` has graphics but no
      # msize, the node has msize but no graphics threading.
      sidesOf = name: {
        "virtualisation.vmVariant.virtualisation" = rendered.${name}.resources;
        "nodes.machine.virtualisation" = {
          inherit (rendered.${name}.checks."xi-vm-${name}-test".nodes.machine.virtualisation)
            cores
            memorySize
            diskSize
            msize
            ;
        };
      };

      # `toString false` is "", so values render as JSON in messages.
      show = builtins.toJSON;

      # Which failure this is: `guard-explicit` carries literals, so a
      # miss there is the threading not delivering what the manifest
      # says; `guard-defaults`' expectations are read from the type
      # module above, so a changed default cannot be the cause - only a
      # default that no longer reaches the rendered config.
      hintFor =
        name:
        if name == "guard-explicit" then
          "threading module dead: an explicit manifest value did not arrive"
        else
          "threading module dead (a changed default cannot trip this: the expectation is read from modules/shared/types/vm.nix at eval time)";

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
              if option == "msize" then
                lib.optional (sides.${side}.msize <= nixpkgsMsizeDefault)
                  "${name}: ${side}.msize rendered ${toString sides.${side}.msize}, spec requires above the nixpkgs default of ${toString nixpkgsMsizeDefault} - the 9p store-mount literal in modules/flake-parts/vm.nix was reverted or stopped being threaded"
              else
                lib.optional (sides.${side}.${option} != expected.${name}.${option})
                  "${name}: ${side}.${option} rendered ${show sides.${side}.${option}}, manifest says ${
                    show expected.${name}.${option}
                  } - ${hintFor name}"
            ) (lib.attrNames sides.${side})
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
