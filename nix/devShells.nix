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
        binPath = "./target/debug/xi";
        nixFastBuild.enable = true;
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

          # `craneLib.devShell` puts its own toolchain - including the
          # STABLE `pkgs.rustfmt` - ahead of `packages` on PATH, so a bare
          # `rustfmt` resolved to the stable binary, which drops all 18
          # unstable options in `.rustfmt.toml` with a warning each and
          # reformats 2376 files. `RUSTFMT` above only covers `cargo fmt`;
          # this covers everything that spawns the binary by name (an
          # editor's format-on-save, a hand invocation). Bead xi-r030.
          shellHook = ''
            PATH="${rustfmtNightly}/bin:$PATH"
            ${config.xi.shellHookScript}
          '';
        };
    };
}
