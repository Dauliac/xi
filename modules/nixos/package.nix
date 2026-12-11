{
  config,
  lib,
  pkgs,
  xiFlake,
  ...
}:
let
  cfg = config.programs.xi;
in
{
  options.programs.xi = {
    package = lib.mkOption {
      type = lib.types.package;
      default = xiFlake.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "inputs.xi.packages.\${system}.default";
      description = "The xi package to use.";
    };

    nix = {
      package = lib.mkOption {
        type = lib.types.package;
        default = pkgs.nixUnwrapped or pkgs.nix;
        defaultText = lib.literalExpression "pkgs.nixUnwrapped or pkgs.nix";
        description = ''
          The nix-compatible package whose binary xi will invoke internally.
          Defaults to `pkgs.nixUnwrapped` (set by the xi nixWrapper overlay)
          or `pkgs.nix`. Set to `pkgs.lix` to use Lix as the backend.
        '';
      };

      wrapAlias = lib.mkEnableOption ''
        replacing the system nix package with an xi-wrapped version.

        When enabled, `nix.package` is set to a symlinkJoin where only
        `bin/nix` is replaced by the xi proxy. All other binaries
        (nix-build, nix-env, nix-daemon, …) are preserved.

        This makes every `nix` invocation — not just interactive shells —
        go throughxi. No separate overlay needed.
      '';
    };

    nixFastBuild = lib.mkOption {
      type = config._xi.types.tool;
      default = {
        enable = false;
        package = null;
      };
      description = ''
        REMOVED, and accepted only so a configuration that sets it still
        evaluates. xi builds every flake output through its own aggregate
        now, so there is one build path and no backend to select; this
        option writes no setting and wraps no package.

        It is kept rather than deleted for the same reason the
        `[build] ci_backend` key is still accepted: removing a module
        option makes every configuration that sets it fail to evaluate,
        which would turn a setting that no longer matters into a build
        failure. Remove it from your configuration; it will be deleted in
        a future release.
      '';
    };

    binPath = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "./target/debug/xi";
      description = ''
        Override the xi binary path. When set, the wrapper and shell hooks
        will try this path first and fall back to the store binary if it
        does not exist or is not executable.
      '';
    };

    finalPackage = lib.mkOption {
      type = lib.types.package;
      internal = true;
      description = "The xi package after applying wrapper and configuration.";
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      {
        programs.xi.finalPackage = config.lib.mkFinalPackage { inherit pkgs cfg; };
        environment.systemPackages = [ cfg.finalPackage ];
      }

      # Auto-set settings from tool enable flags

      (lib.mkIf cfg.nix.wrapAlias {
        nix.package = config.lib.mkWrappedNixPackage {
          inherit pkgs;
          inherit (cfg) package binPath;
          nixPackage = cfg.nix.package;
        };
      })
    ]
  );
}
