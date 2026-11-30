{ config, lib, ... }:
let
  inherit (config._xi.testDoubles) shapes renderers;
in
{
  options._xi.testDoubles.stubs.nixos = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      Minimal stand-in for the NixOS host options the sources head
      writes into.

      A head is a unit under test here: the real NixOS module system is
      exercised by the `runNixOSTest` checks, and stubbing lets the
      assertion fixtures read `config.assertions` instead of having to
      make an evaluation throw.
    '';
  };

  config._xi.testDoubles.stubs.nixos = {
    options = {
      assertions = shapes.unspecifiedList;
      lib = shapes.unspecifiedAttrs;
      programs.xi.enable = lib.mkEnableOption "xi";
      # No default: the real default lives in `modules/nixos/package.nix`,
      # which this stub does not import. Unforced unless a case actually
      # enables gitops (laziness under `lib.mkIf`), so the happy-path
      # fixtures never need to supply one.
      programs.xi.package = lib.mkOption { type = lib.types.package; };
      environment.etc = shapes.fileAttrs;
      systemd.tmpfiles.rules = shapes.strList;
      systemd.services = shapes.unspecifiedAttrs;
      home-manager.users = shapes.unspecifiedAttrs;
      users.groups = shapes.fileAttrs;
    };
    config.lib = { inherit (renderers) mkSourcesFile; };
  };
}
