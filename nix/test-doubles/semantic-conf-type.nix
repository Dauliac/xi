{ lib, ... }:
{
  options._xi.testDoubles.semanticConfType = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      The real type of `nix.settings`, for the stubs that declare it.

      Copied from nixpkgs' `nixos/modules/config/nix.nix`, the file both
      NixOS and system-manager get `nix.settings` from. Copied rather
      than referenced because a stub that reached into the real module
      would drag the whole NixOS option tree in, and the only property
      under test is the merge: `either atom (listOf atom)` delegates to
      `listOf`'s merge as soon as the first definition is a list, which
      is what makes two modules both contributing to
      `extra-substituters` concatenate rather than clash.

      Copied *once*. `nix/sources-checks.nix` and `nix/cache-checks.nix`
      each used to carry their own copy and their own paraphrase of this
      note, which is two chances to get a type wrong in a way that makes
      a merge check pass against a merge no real host performs.
    '';
  };

  config._xi.testDoubles.semanticConfType =
    let
      confAtom = lib.types.nullOr (
        lib.types.oneOf [
          lib.types.bool
          lib.types.int
          lib.types.float
          lib.types.str
          lib.types.path
          lib.types.package
        ]
      );
    in
    lib.types.attrsOf (lib.types.either confAtom (lib.types.listOf confAtom));
}
