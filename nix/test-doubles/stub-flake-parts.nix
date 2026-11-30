{ config, lib, ... }:
let
  inherit (config._xi.testDoubles) shapes;
in
{
  options._xi.testDoubles.stubs.flakeParts = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      Minimal stand-in for the flake-parts surface the sources head
      writes into. The two `xi.*` options are the whole surface that
      head touches, which is why this stub is three lines and the NixOS
      one is not.
    '';
  };

  config._xi.testDoubles.stubs.flakeParts = {
    options = {
      xi.enable = lib.mkEnableOption "xi";
      xi.settings = shapes.unspecifiedAttrs;
    };
  };
}
