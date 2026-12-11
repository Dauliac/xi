{ config, lib, ... }:
let
  inherit (config._xi.testDoubles) shapes renderers;

  homeManagerAt = home: {
    options = {
      assertions = shapes.unspecifiedList;
      lib = shapes.unspecifiedAttrs;
      programs.xi.enable = lib.mkEnableOption "xi";
      # See the matching comment in `stub-nixos.nix`.
      programs.xi.package = lib.mkOption { type = lib.types.package; };
      xdg.dataHome = lib.mkOption { type = lib.types.str; };
      xdg.stateHome = lib.mkOption { type = lib.types.str; };
      xdg.configFile = shapes.fileAttrs;
      home.activation = shapes.unspecifiedAttrs;
      systemd.user.services = shapes.unspecifiedAttrs;
    };
    config = {
      lib = { inherit (renderers) mkSourcesFile; };
      xdg.dataHome = "${home}/.local/share";
      xdg.stateHome = "${home}/.local/state";
    };
  };
in
{
  options._xi.testDoubles = {
    stubs.homeManagerAt = lib.mkOption {
      type = lib.types.raw;
      internal = true;
      description = ''
        The home-manager host surface, parameterized by the user's home.

        Taking the home as an argument is what retires
        `homeManagerStubForActivation`, which was a `//`-override of the
        default stub that swapped nothing but the two XDG roots. An
        override that only re-states a parameter is a parameter.
      '';
    };

    stubs.homeManager = lib.mkOption {
      type = lib.types.raw;
      internal = true;
      description = "`stubs.homeManagerAt` at the default fixture home.";
    };

    userHome = lib.mkOption {
      type = lib.types.str;
      internal = true;
      description = ''
        The fixture user's home, named once so the activation
        expectations in the checks and the XDG roots the stub answers
        with cannot drift apart.
      '';
    };

    hmLib = lib.mkOption {
      type = lib.types.raw;
      internal = true;
      description = ''
        `lib` plus the one home-manager extension the head touches.

        home-manager's `lib.hm.dag` is not part of nixpkgs lib, so the
        double supplies it. Passed to `evalHead` as a `specialArg`, for
        the reason `eval-head.nix` records.
      '';
    };
  };

  config._xi.testDoubles = {
    stubs = {
      inherit homeManagerAt;
      homeManager = homeManagerAt config._xi.testDoubles.userHome;
    };

    userHome = "/home/anon";

    hmLib = lib // {
      hm.dag.entryAfter = after: data: { inherit after data; };
    };
  };
}
