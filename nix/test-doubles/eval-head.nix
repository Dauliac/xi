{ config, lib, ... }:
{
  options._xi.testDoubles.evalHead = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      Evaluate one module head against a stub host surface.

      `nix/sources-checks.nix` and `nix/cache-checks.nix` each had their
      own version of this. The cache one hardcoded its stub and
      prepended a second type module, so a reader of `evalHead { head =
      nixosHead; }` could not tell which surface the head was being
      evaluated against. This signature makes `stub` explicit for both
      callers and takes `typeModules` as an argument instead.

      Arguments: `head` (the module under test), `stub` (the host
      surface to evaluate it against), `typeModules` (defaults to the
      shared sources type, which both callers need), `modules` (the
      case's own config) and `specialArgs`.
    '';
  };

  config._xi.testDoubles.evalHead =
    {
      head,
      stub,
      typeModules ? [ config._xi.testDoubles.heads.sourcesType ],
      modules ? [ ],
      specialArgs ? { },
    }:
    lib.evalModules {
      # `lib` reaches a module through `specialArgs`, not through
      # `_module.args`: the module system resolves an argument from its
      # own `args` set first, so only a specialArg can shadow `lib`.
      inherit specialArgs;
      modules =
        typeModules
        ++ [
          head
          stub
        ]
        ++ modules;
    };
}
