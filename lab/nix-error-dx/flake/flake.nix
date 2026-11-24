{
  description = "nix-error-dx lab  -  a flake engineered to fail in every way nix can fail";

  # Pinned to the exact nixpkgs the parent xi repo already has realised, so
  # the lab costs no extra fetch. See flake.lock.
  inputs.nixpkgs.url = "https://releases.nixos.org/nixos/unstable/nixos-26.11pre1027867.d407951447dc/nixexprs.tar.xz";

  # Deliberately empty. The parent repo sets log-lines = 50 and
  # warn-dirty = false in its own nixConfig; the lab wants nix's STOCK
  # behaviour so the captured corpus matches what an unconfigured user sees.
  nixConfig = { };

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      lib = nixpkgs.lib;
      pkgs = import nixpkgs {
        inherit system;
        config = { };
      };

      # Context handed to every case file.
      ctx = {
        inherit
          pkgs
          lib
          system
          nixpkgs
          self
          ;
      };

      # Auto-discover cases: one file per failure mode, imported lazily so a
      # parse error in one case cannot poison the others. Adding a case is
      # adding a file.
      discover =
        dir:
        let
          isCase = n: t: t == "regular" && lib.hasSuffix ".nix" n;
          load = name: import (dir + ("/" + name)) ctx;
        in
        lib.mapAttrs' (name: _: lib.nameValuePair (lib.removeSuffix ".nix" name) (load name)) (
          lib.filterAttrs isCase (builtins.readDir dir)
        );
    in
    {
      # Pure-evaluation failures.  Probe with: nix eval .#eval.<id>
      eval = discover ./cases/eval;

      # Module-system failures.    Probe with: nix eval .#modules.<id>
      modules = discover ./cases/module;

      # Realisable (and un-realisable) derivations. Probe with: nix build .#<id>
      #
      # NOTE: this attrset deliberately contains a NON-derivation
      # (f02-not-a-derivation) and a wrong-system derivation. Those are cases
      # in their own right  -  they are what break `nix flake show` and
      # `nix flake check` for the whole flake.
      packages.${system} = (discover ./cases/build) // (discover ./cases/policy);
    };
}
