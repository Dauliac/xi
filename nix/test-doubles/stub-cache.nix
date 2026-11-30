{ config, lib, ... }:
let
  inherit (config._xi.testDoubles) shapes renderers semanticConfType;
in
{
  options._xi.testDoubles.stubs.cache = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      Minimal stand-in for the host options the cache head writes into,
      plus the `programs.xi.*` siblings it reads.

      Spelled as a module *function* rather than a bare attrset because
      `programs.xi.sources` has to be declared with the shared type,
      which only exists once `modules/shared/types/sources.nix` has
      contributed it to the evaluated config. Flattening this back to an
      attrset looks like a simplification and breaks that.
    '';
  };

  # Takes the whole module-argument set rather than destructuring
  # `config`: the `config` the module system passes in here is the *stub
  # evaluation's*, which is where the shared sources type lands, and
  # destructuring it would shadow this file's own flake-parts `config`
  # and read as if the two were the same thing.
  config._xi.testDoubles.stubs.cache = hostArgs: {
    options = {
      warnings = shapes.strList;
      nix.settings = lib.mkOption {
        type = semanticConfType;
        default = { };
      };
      lib = shapes.unspecifiedAttrs;
      programs.xi.enable = lib.mkEnableOption "xi";
      # Freeform on the real heads (`pkgs.formats.toml`'s type); an
      # untyped attrs is enough here, because the only thing either head
      # does with it is look for a `cache` attribute.
      programs.xi.settings = shapes.unspecifiedAttrs;
      programs.xi.sources = lib.mkOption {
        type = hostArgs.config._xi.types.sources;
        default = { };
      };
    };
    config.lib = { inherit (renderers) mkCacheNixSettings; };
  };
}
