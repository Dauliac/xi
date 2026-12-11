{ lib, ... }:
let
  repoRoot = ../..;
in
{
  options._xi.testDoubles.renderers = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      The pure renderers a head calls, reached directly rather than
      through nix-lib's `nix-lib.lib.*` plumbing.

      Going direct is what lets a fixture evaluate a single head in
      isolation instead of dragging in the whole module tree: a stub
      hands the renderer back to the head through `config.lib`, so the
      head calls the real function without the real module system
      underneath it.
    '';
  };

  config._xi.testDoubles.renderers = {
    mkSourcesFile =
      (import (repoRoot + "/modules/shared/lib/sources.nix") { inherit lib; })
      .nix-lib.lib.mkSourcesFile.fn;

    mkCacheNixSettings =
      (import (repoRoot + "/modules/shared/lib/cache-settings.nix") { inherit lib; })
      .nix-lib.lib.mkCacheNixSettings.fn;
  };
}
