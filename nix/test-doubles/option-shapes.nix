{ lib, ... }:
{
  # The `mkOption` shapes that recur across every stub in
  # `nix/test-doubles/`. Named once here rather than spelled out at each
  # use site, because `nix/cache-checks.nix`'s `surfaceStub` hand-inlined
  # three of them and `nix/sources-checks.nix` named the same three - two
  # spellings of one shape is how two stubs drift into describing
  # different host surfaces while looking like they agree.
  options._xi.testDoubles.shapes = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = ''
      Reusable `mkOption` shapes for the host-surface stubs. See
      `openspec/changes/xi-test-doubles-dendritic/design.md`.
    '';
  };

  config._xi.testDoubles.shapes = {
    unspecifiedAttrs = lib.mkOption {
      type = lib.types.attrsOf lib.types.unspecified;
      default = { };
    };

    fileAttrs = lib.mkOption {
      type = lib.types.attrsOf (lib.types.attrsOf lib.types.unspecified);
      default = { };
    };

    unspecifiedList = lib.mkOption {
      type = lib.types.listOf lib.types.unspecified;
      default = [ ];
    };

    strList = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
    };
  };
}
