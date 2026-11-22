{
  ...
}:
{
  perSystem =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      inherit (config._xi)
        craneLib
        commonArgs
        cargoArtifactsCheck
        ;

      # Just the documentation tree. Deliberately narrow: this check has
      # no Rust and no mdBook dependency, so it must not pull the whole
      # source into its closure and must not be rebuilt by a code change.
      docsOnlySrc = lib.fileset.toSource {
        root = ../.;
        fileset = ../docs;
      };
    in
    {
      checks = {
        xi = config.packages.xi;

        # The navigation and the documentation tree must agree, in both
        # directions.
        #
        # `docs/SUMMARY.md` is authored by hand. It used to be synthesised
        # by `nix/docs.nix` from a hardcoded list of four section names,
        # which is why `docs/adr/` sat in the repository, cited from nine
        # places in `crates/nix-facts`, and absent from the published book:
        # a loop over four names cannot report the fifth it was never told
        # about.
        #
        # mdBook catches only one half of the replacement's failure mode.
        # It errors on a nav entry pointing at a missing file, and
        # SILENTLY DROPS a file that nothing links. The silent half is the
        # one that cost this repository a page, so it is the half this
        # check exists for. Both are asserted anyway, because an 18-file
        # move's most likely residue is a nav entry nobody retargeted.
        #
        # This check lives here and not in `nix/docs.nix` because that
        # file is inside the `docs` flake partition and only
        # `legacyPackages` is partitioned there, so a check declared
        # beside the book build is never exposed and never runs. Measured:
        # `nix eval .#checks.x86_64-linux` did not list it.
        #
        # Scope is `docs/` and its navigation, nothing wider. This is NOT
        # a general "every path mentioned anywhere exists" check:
        # `openspec/changes/ci-nix-publish` legitimately cites
        # `docs/guides/ci-publishing.md`, a page it plans to write, and a
        # forward reference in a proposal is not a defect in the book.
        #
        # Task 1.3 of openspec/changes/xi-docs-feature-index.
        docs-nav = pkgs.runCommandLocal "xi-docs-nav-complete" { } ''
          cd ${docsOnlySrc}/docs

          # `SUMMARY.md` is excluded from the on-disk set: it is the
          # navigation itself, not a page, and mdBook does not render it
          # as one.
          find . -name '*.md' -type f \
            | sed 's|^\./||' \
            | grep -v '^SUMMARY\.md$' \
            | LC_ALL=C sort > "$TMPDIR/on-disk"

          grep -o ']([^)]*\.md[^)]*)' SUMMARY.md \
            | sed -e 's|^](||' -e 's|)$||' -e 's|#.*$||' -e 's|^\./||' \
            | LC_ALL=C sort -u > "$TMPDIR/in-nav"

          missing=$(LC_ALL=C comm -23 "$TMPDIR/on-disk" "$TMPDIR/in-nav")
          dangling=$(LC_ALL=C comm -13 "$TMPDIR/on-disk" "$TMPDIR/in-nav")
          status=0

          if [ -n "$missing" ]; then
            echo "" >&2
            echo "These pages exist under docs/ and are not linked from docs/SUMMARY.md." >&2
            echo "mdBook would drop them from the book without reporting anything:" >&2
            echo "$missing" | sed 's|^|    docs/|' >&2
            status=1
          fi

          if [ -n "$dangling" ]; then
            echo "" >&2
            echo "These entries in docs/SUMMARY.md point at paths that do not exist." >&2
            echo "A move or rename updated the tree and not the navigation:" >&2
            echo "$dangling" | sed 's|^|    docs/|' >&2
            status=1
          fi

          if [ "$status" -ne 0 ]; then
            echo "" >&2
            echo "docs/SUMMARY.md is authored by hand on purpose; see" >&2
            echo "openspec/changes/xi-docs-feature-index/design.md for why." >&2
            exit 1
          fi

          pages=$(wc -l < "$TMPDIR/on-disk")
          echo "docs/SUMMARY.md links all $pages page(s) under docs/, and nothing else."
          touch $out
        '';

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
