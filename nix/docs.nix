{
  perSystem =
    {
      pkgs,
      lib,
      ...
    }:
    let
      repoRoot = ../.;

      # Source tree: README + Diataxis sections + assets.
      docsSrc = lib.fileset.toSource {
        root = repoRoot;
        fileset = lib.fileset.unions [
          (lib.fileset.maybeMissing (repoRoot + "/README.md"))
          (repoRoot + "/docs")
        ];
      };

      # mdBook input: assemble `src/` (markdown + the committed SUMMARY) +
      # `book.toml`.
      #
      # The navigation is NOT generated here. It used to be: this
      # derivation enumerated four hardcoded section names
      # (`tutorials guides reference explanation`) and ran `find | sort`
      # over each. That is why `docs/adr/` was absent from the published
      # book for as long as it existed, and why `guides/` was presented as
      # eighteen unrelated tasks in filename order. A loop over four names
      # cannot report the fifth it was never told about, so the omission
      # had no way to surface.
      #
      # `docs/SUMMARY.md` is now authored and committed. The
      # `docs-nav` check in `nix/checks.nix` fails the build when it and
      # the tree disagree, in either direction. That check is NOT in this
      # file on purpose: `nix/docs.nix` lives in the `docs` flake
      # partition, and only `legacyPackages` is partitioned, so a check
      # declared here would never be exposed and would never run.
      #
      # The cost of authoring is two edits per new page instead of one.
      # See `openspec/changes/xi-docs-feature-index/design.md`.
      mdbookInput = pkgs.runCommand "xi-docs-mdbook-input" { } ''
        mkdir -p $out/src
        cp -r ${docsSrc}/docs/. $out/src/
        if [ -f ${docsSrc}/README.md ]; then
          cp ${docsSrc}/README.md $out/src/README.md
        fi

        if [ ! -f $out/src/SUMMARY.md ]; then
          echo "docs/SUMMARY.md is missing; the navigation is authored, not generated" >&2
          exit 1
        fi

        cat > $out/book.toml <<'TOML'
        [book]
        title = "xi"
        description = "Documentation for xi, a nix CLI helper"
        authors = ["Dauliac"]
        language = "en"
        src = "src"

        [output.html]
        default-theme = "ayu"
        preferred-dark-theme = "ayu"
        git-repository-url = "https://github.com/Dauliac/xi"
        edit-url-template = "https://github.com/Dauliac/xi/edit/main/docs/{path}"
        TOML
        sed -i 's/^        //' $out/book.toml
      '';
    in
    {
      legacyPackages.docs =
        pkgs.runCommandLocal "xi-docs"
          {
            nativeBuildInputs = [ pkgs.mdbook ];
          }
          ''
            cp -r ${mdbookInput}/. build/
            chmod -R u+w build/
            cd build
            mdbook build
            mv book $out
          '';
    };
}
