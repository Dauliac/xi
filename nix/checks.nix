{
  ...
}:
{
  perSystem =
    { config, ... }:
    let
      inherit (config._xi)
        craneLib
        commonArgs
        cargoArtifactsCheck
        ;
    in
    {
      checks = {
        xi = config.packages.xi;

        xi-clippy = craneLib.cargoClippy (
          commonArgs
          // {
            cargoArtifacts = cargoArtifactsCheck;
            cargoClippyExtraArgs = "--workspace -- --deny warnings";
          }
        );

        # The ad-hoc-presentation gate of
        # openspec/changes/xi-output-design-system task 14.1. Counts the six
        # classes of tasks.md section 14 and fails on an increase over
        # crates/xtask/inventory-baseline.json.
        #
        # It lives here rather than riding on `cargo nextest` because
        # `xtask` is in `_xi.workspace.excludeCrates`, so `memberTests`
        # never reaches it: without this attribute the gate would run only
        # under `just check`.
        xi-inventory = craneLib.mkCargoDerivation (
          commonArgs
          // {
            cargoArtifacts = cargoArtifactsCheck;
            pnameSuffix = "-inventory";
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = "cargo run --release --locked -p xtask -- inventory";
            installPhaseCommand = "mkdir -p $out";
          }
        );

        # The architecture gate. Five classes now, in two groups.
        #
        # The edge rule of openspec/changes/xi-output-design-system task
        # 15.2, and the scenario "The dependency graph is inverted at the
        # facade": `xi-view` is the only UI crate a consumer may name.
        # Reads every crate manifest and fails when an edge runs from a
        # consumer to a renderer (xi-design-component, xi-design-semantic,
        # xi-design-primitive, xi-live) or back.
        #
        # Plus the two classes of openspec/changes/xi-ui-design-system-layers
        # tasks 2.1 and 2.2, which need no attribute of their own because
        # `xtask arch` runs every class it knows:
        #
        #   layer-reexport-leak        the value tier is not re-exported
        #   formatting-outside-layers  no presentation byte outside the
        #                              design system
        #
        # The second is why this attribute matters more than it used to.
        # It is a SOURCE SCAN, and the thing it catches - a delimiter
        # written into a format string in a domain crate - is invisible to
        # the three manifest-and-stream classes that came before it. A
        # demolition measured only by those reported done while
        # `xi-core`'s ` [default]` was still there.
        #
        # Here for the same reason as `xi-inventory`: `xtask` is in
        # `_xi.workspace.excludeCrates`, so `memberTests` never reaches it,
        # and without this attribute the rule would run only under
        # `just check`. `xi-xtask-tests` below *tests* the rule against
        # synthetic workspaces; this *applies* it to this one.
        xi-arch = craneLib.mkCargoDerivation (
          commonArgs
          // {
            cargoArtifacts = cargoArtifactsCheck;
            pnameSuffix = "-arch";
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = "cargo run --release --locked -p xtask -- arch";
            installPhaseCommand = "mkdir -p $out";
          }
        );

        # The gate's own tests. `xi-inventory` above *runs* the gate; it
        # does not test it. The lexer, the `#[cfg(test)]` mask, the
        # counting rules and the BDD suite that drives the real binary
        # against a synthetic workspace all live in `xtask`, which is in
        # `_xi.workspace.excludeCrates` and so is never reached by
        # `memberTests`. Without this attribute a regression in the lexer
        # would move every number the gate prints with nothing to catch
        # it: the gate would still exit 0 against a freshly-blessed
        # baseline.
        xi-xtask-tests = craneLib.mkCargoDerivation (
          commonArgs
          // {
            cargoArtifacts = cargoArtifactsCheck;
            pnameSuffix = "-xtask-tests";
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = "cargo test --release --locked -p xtask";
            installPhaseCommand = "mkdir -p $out";
          }
        );

        xi-doc = craneLib.cargoDoc (
          commonArgs
          // {
            cargoArtifacts = cargoArtifactsCheck;
            RUSTDOCFLAGS = "-D warnings";
          }
        );
      };
    };
}
