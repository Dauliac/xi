{
  inputs,
  self,
  ...
}:
{
  perSystem =
    {
      config,
      pkgs,
      ...
    }:
    let
      inherit (config._xi) craneLib;
    in
    {
      imports = [
        (inputs.import-tree ../modules/shared)
        (inputs.import-tree ../modules/flake-parts)
      ];

      _module.args.xiFlake = self;

      xi = {
        enable = true;
        # Resolved by `devBinHook` below rather than left relative: the
        # generated shim `exec`s this path from whatever CWD the caller has,
        # and nextest gives every test binary its own crate manifest
        # directory as CWD, so a relative path resolved under the crate and
        # the shim failed naming a path that was never going to exist.
        binPath = "\"$XI_DEV_BIN\"";
        # `nixFastBuild.enable = true` stood here. The option survives as
        # accepted-and-ignored so no user configuration fails to
        # evaluate, but xi's own devshell asking for a tool xi no longer
        # invokes is precisely the stale setting the migration warning
        # exists to flag. Removed rather than left as a demonstration of
        # it.
        shellHook = {
          enable = true;
          nixAlias = true;
          completion = true;
        };
        wrapper.enable = true;
      };

      devShells.default =
        let
          rustfmtNightly = pkgs.rustfmt.override { asNightly = true; };
          # Nix cannot name the dev tree's absolute path at eval time - the
          # flake source is a store copy and the build directory is not in
          # it - so the shell resolves it once at entry, the same way
          # scripts/devshell-test.sh finds the repo root. Exported, so every
          # child process inherits it wherever it is chdir'd to.
          devBinHook = ''
            export XI_DEV_BIN="$(git rev-parse --show-toplevel 2>/dev/null || pwd)/target/debug/xi"
          '';
        in
        craneLib.devShell {
          checks = config.checks;

          packages = [
            rustfmtNightly
            pkgs.rust-analyzer-unwrapped
            pkgs.clippy
            pkgs.taplo
            pkgs.lldb
            pkgs.yaml-language-server
            pkgs.cargo-nextest
            pkgs.cargo-insta
            pkgs.just
            pkgs.deno
            # `just measure-hues` runs scripts/measure_hue_separation.py,
            # which is how every accessibility figure in
            # openspec/changes/xi-ui-design-system-layers is reproduced.
            # Without this the recipe needs a python3 the shell does not
            # supply, so a clean clone cannot check any of those claims -
            # which was most of the point of vendoring the tool in-tree.
            # Standard library only - pathlib, re, sys, math - so no
            # numpy and no colour-science, deliberately, and this one
            # package is the whole requirement. Verified by reading the
            # script's imports rather than assumed.
            pkgs.python3
          ];

          env = {
            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
            # cargo fmt uses `<cargo-sysroot>/bin/rustfmt` by default, which
            # is the stable rustfmt from pkgs.cargo. Point it at the
            # asNightly binary so unstable rustfmt options take effect.
            RUSTFMT = "${rustfmtNightly}/bin/rustfmt";
          };

          shellHook = devBinHook + config.xi.shellHookScript;
        };
    };
}
