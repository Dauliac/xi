{ lib, ... }:
let
  repoRoot = ../..;
in
{
  options._xi.testDoubles.heads = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      The module files the checks evaluate as units, named once.

      These are paths, not imports: a check hands one to
      `_xi.testDoubles.evalHead` so the head is evaluated against a stub
      surface rather than against a real host. Both check files used to
      compute their own `repoRoot` and their own subset of these paths.
    '';
  };

  config._xi.testDoubles.heads = {
    sourcesType = repoRoot + "/modules/shared/types/sources.nix";
    cacheType = repoRoot + "/modules/shared/types/cache.nix";

    nixosSources = repoRoot + "/modules/nixos/sources.nix";
    homeManagerSources = repoRoot + "/modules/home-manager/sources.nix";
    flakePartsSources = repoRoot + "/modules/flake-parts/sources.nix";

    nixosCache = repoRoot + "/modules/nixos/cache.nix";
    homeManagerCache = repoRoot + "/modules/home-manager/cache.nix";
  };
}
