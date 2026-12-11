{ config, lib, ... }:
let
  inherit (config._xi.testDoubles) shapes semanticConfType;
in
{
  options._xi.testDoubles.stubs.systemManagerSurface = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      system-manager's *reduced* NixOS option surface.

      This double is interesting for what it omits, not for what it
      declares. The checks that use it exist to catch a head assigning
      into an option path system-manager does not have - a hard
      module-merge error in a consumer's evaluation, which `lib.mkIf`
      does not excuse, because `mkIf` gates the value a config block
      contributes and not whether the path it assigns into exists.

      So adding an option here on a whim silently weakens exactly the
      check this surface exists to serve. Add one only when
      system-manager really declares it, and say where.

      `nix.settings` and `warnings` are the real paths with the real
      types: system-manager imports nixpkgs' `config/nix.nix` for the
      first and declares the second itself, right beside `assertions`.
      `inputs.nix-lib.systemManagerModules.default`, which the checks
      evaluate this alongside, declares neither.

      It deliberately does **not** stub `programs.xi.*`. Those come
      from the real `enable.nix`/`package.nix` that the heads under test
      import, and leaving them unstubbed is exactly what both callers
      need to exercise. Adding them here would make
      `xi-sources-nixos-module-system-manager-clash` stop reproducing
      xi-9m39, which that check asserts it still does.

      `nix.package` is a cheap stand-in rather than a real derivation:
      `package.nix` assigns it unconditionally but no caller forces its
      value (they force option *paths*), so a real `nix` would be pulled
      through evaluation for nothing.

      A real system-manager host configuration is not an input of this
      flake, which is why the surface is reproduced from the module
      classes that are. `openspec/changes/xi-vm-dogfood-lab` is the
      change that boots a real one; this stays the fast eval-time gate
      either way.
    '';
  };

  config._xi.testDoubles.stubs.systemManagerSurface = {
    options = {
      assertions = shapes.unspecifiedList;
      warnings = shapes.strList;
      nix.settings = lib.mkOption {
        type = semanticConfType;
        default = { };
      };
      nix.package = lib.mkOption {
        type = lib.types.unspecified;
        default = null;
      };
      environment.etc = shapes.fileAttrs;
      environment.systemPackages = shapes.unspecifiedList;
      systemd.tmpfiles.rules = shapes.strList;
      systemd.services = shapes.unspecifiedAttrs;
      users.groups = shapes.fileAttrs;
    };
  };
}
