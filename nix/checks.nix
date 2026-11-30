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

      # `deno` is the one formatter this repository configures TWICE.
      # treefmt hands it an explicit file list and so obeys
      # `nix/treefmt.nix`, but `just check` (`deno fmt --check`) and
      # `just fix` (`deno fmt .`) traverse the tree themselves and read
      # only `deno.json`. Round one of bead `xi-yex5` extended the treefmt
      # side alone: the treefmt check went green while `just fix` still
      # reflowed `lab/nix-error-dx/design/xi-design-system.html` from 4924
      # lines to 10520, which is the file that commit existed to protect.
      #
      # Neither side is a literal list, for the reason spelled out on
      # `member-roots` below: the required set IS the treefmt module
      # option, and the declared set is a parse of the file `deno fmt`
      # actually reads.
      #
      # Only one direction is asserted. `deno.json` legitimately excludes
      # paths treefmt handles by other means (`Cargo.lock`, `target/`),
      # so extras there are not drift.
      denoExcludeParityScript = pkgs.writeText "xi-deno-exclude-parity.py" ''
        import json, pathlib, re, sys

        # `deno.json` is JSONC and carries comments; `json.loads` does not.
        # shortcut: strips whole-line `//` comments, which is all that
        # file has. Upgrade to a real JSONC parser if a trailing or block
        # comment ever lands in it.
        text = re.sub(r"(?m)^\s*//.*$", "", pathlib.Path(sys.argv[1]).read_text())
        declared = set(json.loads(text)["fmt"]["exclude"])
        # treefmt-nix merges eleven defaults of its own into
        # `settings.global.excludes` (`*.lock`, `LICENSE`, `go.mod`,
        # `package-lock.json`, the VCS ignore files...), and those are
        # about file KINDS, not about this tree. Every one of them is a
        # bare filename pattern, and every exclude this repository writes
        # names a directory, so the slash separates the two sets without a
        # literal list of either.
        #
        # shortcut: a bare-filename exclude added to nix/treefmt.nix on
        # purpose would not be required of deno.json. Match on the
        # declaration site instead if that ever matters.
        required = {
            line
            for line in pathlib.Path(sys.argv[2]).read_text().split("\n")
            if "/" in line
        }

        missing = sorted(required - declared)
        if missing:
            print("", file=sys.stderr)
            print(
                "deno.json's fmt.exclude is missing globs nix/treefmt.nix excludes globally.",
                file=sys.stderr,
            )
            print(
                "`nix fmt` leaves these files alone and `just fix` rewrites them:",
                file=sys.stderr,
            )
            for glob in missing:
                print("    " + glob, file=sys.stderr)
            sys.exit(1)

        print(
            "deno.json's fmt.exclude covers all "
            + str(len(required))
            + " of treefmt's global excludes."
        )
      '';

      # Just the documentation tree. Deliberately narrow: this check has
      # no Rust and no mdBook dependency, so it must not pull the whole
      # source into its closure and must not be rebuilt by a code change.
      docsOnlySrc = lib.fileset.toSource {
        root = ../.;
        fileset = ../docs;
      };

      # The comparison the `member-roots` check below runs. It is a
      # `writeText` rather than a heredoc inside the derivation's script
      # because Nix's indented-string stripping is relative to the least
      # indented line, which would carry leading whitespace into the
      # Python module body and make it a syntax error.
      memberRootsParityScript = pkgs.writeText "xi-member-roots-parity.py" ''
        """Compare the workspace members Cargo declares with the ones Nix staged.

        argv[1]  the staged build source (a store path)
        argv[2]  a file of workspace-relative member paths, one per line,
                 as `nix/crane.nix` derived them from `workspace.members`
        """

        import pathlib
        import sys
        import tomllib

        src = pathlib.Path(sys.argv[1])
        staged = {line for line in pathlib.Path(sys.argv[2]).read_text().split("\n") if line}

        manifest = src / "Cargo.toml"
        if not manifest.is_file():
            sys.exit("the staged source has no Cargo.toml at its root")

        workspace = tomllib.loads(manifest.read_text()).get("workspace", {})
        excludes = workspace.get("exclude", [])


        def excluded(rel: str) -> bool:
            """Cargo's `exclude` is prefix-based: a parent excludes its children."""
            return any(rel == ex or rel.startswith(ex + "/") for ex in excludes)


        declared: set[str] = set()
        unstaged_roots: list[str] = []
        glob_roots: set[str] = set()

        for entry in workspace.get("members", []):
            if entry.endswith("/*"):
                root = entry[: -len("/*")]
                if not (src / root).is_dir():
                    unstaged_roots.append(root)
                    continue
                glob_roots.add(root)
                candidates = [f"{root}/{d.name}" for d in (src / root).iterdir() if d.is_dir()]
            else:
                candidates = [entry]
            declared.update(
                c for c in candidates if not excluded(c) and (src / c / "Cargo.toml").is_file()
            )

        # What the build source ACTUALLY holds, read off the staged tree
        # rather than off the manifest. This is the only set here that is
        # not a function of `workspace.members`, and it is what makes the
        # reverse direction below assertable at all: `declared` and
        # `staged` both descend from the manifest under the same `exclude`
        # predicate, so `declared - staged` can never name a directory the
        # manifest does not mention.
        #
        # Scope is the immediate children of each GLOB root, because those
        # are exactly what `<root>/*` matches and exactly what
        # `nix/crane.nix`'s `fullSrc` unions - whole, not member by member.
        # Deeper manifests (a `[[example]]` crate, a fixture workspace) are
        # not members and not candidates, so recursing would manufacture
        # false positives. A literal (non-glob) `members` entry is staged
        # by itself, so it cannot be dead weight.
        staged_on_disk: set[str] = set()
        for root in sorted(glob_roots):
            for child in sorted((src / root).iterdir()):
                if child.is_dir() and (child / "Cargo.toml").is_file():
                    staged_on_disk.add(f"{root}/{child.name}")

        missing = sorted(staged - declared)
        undiscovered = sorted(declared - staged)
        dead_weight = sorted(staged_on_disk - declared)
        status = 0

        if unstaged_roots:
            print(
                "\nThese member roots are declared in Cargo.toml's workspace.members and are"
                "\nabsent from the staged build source. Cargo fails to load the workspace"
                "\nmanifest inside the sandbox, before compiling anything:",
                file=sys.stderr,
            )
            for root in sorted(unstaged_roots):
                print(f"    {root}/", file=sys.stderr)
            status = 1

        if missing:
            print(
                "\nThese workspace members are declared in Cargo.toml and their manifests"
                "\nare not in the staged build source:",
                file=sys.stderr,
            )
            for rel in missing:
                print(f"    {rel}", file=sys.stderr)
            status = 1

        if undiscovered:
            print(
                "\nThe staged Cargo.toml claims these workspace members and nix/crane.nix's"
                "\nmember set does not list them. The two sides read the same manifest, so"
                "\nthey disagree only when evaluation saw a different tree than the sandbox:",
                file=sys.stderr,
            )
            for rel in undiscovered:
                print(f"    {rel}", file=sys.stderr)
            status = 1

        if dead_weight:
            print(
                "\nThese directories are staged under a member root, hold a Cargo.toml, and"
                "\nare not claimed by Cargo's workspace.members - workspace.exclude drops"
                "\nthem and the fileset stages their root whole anyway. Cargo will not build"
                "\nthem and every derivation carries them in its source closure:",
                file=sys.stderr,
            )
            for rel in dead_weight:
                print(f"    {rel}", file=sys.stderr)
            status = 1

        if status:
            print(
                "\nnix/crane.nix derives its member set from workspace.members on purpose;"
                "\nsee openspec/changes/nix-workspace-member-roots/proposal.md. Fix the"
                "\nderivation, not this check: a literal list of directory names here is"
                "\nthe defect this check exists to catch, wearing a check's name.",
                file=sys.stderr,
            )
            sys.exit(1)

        roots = sorted({rel.rsplit("/", 1)[0] for rel in declared})
        print(
            f"Cargo.toml declares {len(declared)} workspace member(s) under "
            f"{', '.join(roots)}; the build source stages all of them, and the "
            f"{len(staged_on_disk)} manifest-bearing director(ies) it holds under those "
            f"roots are all claimed."
        )
      '';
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

        deno-fmt-excludes =
          pkgs.runCommandLocal "xi-deno-fmt-excludes-match-treefmt"
            {
              nativeBuildInputs = [ pkgs.python3 ];
              treefmtExcludes = lib.concatStringsSep "\n" config.treefmt.settings.global.excludes;
              passAsFile = [ "treefmtExcludes" ];
            }
            ''
              python3 ${denoExcludeParityScript} ${../deno.json} "$treefmtExcludesPath"
              touch $out
            '';

        # The member roots Cargo declares and the member roots the build
        # source stages must be the same set.
        #
        # The failure this exists to catch is the one that made every
        # commit after `18196fc` fail to build: `Cargo.toml` gained a
        # second member root (`design-system/*` beside `crates/*`) and
        # `nix/crane.nix`'s fileset was never told. Cargo then failed at
        # MANIFEST-LOAD time inside the sandbox - "failed to read
        # `design-system/primitive/Cargo.toml`" - before a single crate
        # compiled, so every derivation downstream of `xi-deps` failed
        # with a message about a file the developer could see sitting in
        # their working tree.
        #
        # Following `docs-nav`'s precedent of naming the half that
        # actually cost something: that half is a DECLARED-BUT-UNSTAGED
        # root.
        #
        # NEITHER OF THE MANIFEST-DERIVED SIDES IS A LITERAL LIST, and
        # introducing one defeats the check entirely - a hand-maintained
        # list of directory names is precisely the defect under audit,
        # wearing a check's name:
        #
        #   declared  `workspace.members` of the STAGED `Cargo.toml`,
        #             parsed with a real TOML parser, globs expanded
        #             against the staged tree, `workspace.exclude`
        #             honoured by prefix the way Cargo honours it.
        #   staged    `_xi.memberRelPaths`, which `nix/crane.nix` derives
        #             by `readDir`-ing the roots of the same manifest in
        #             the working tree at evaluation time.
        #
        # The two sides read one declaration through two different
        # machines - one the Nix fileset, one a parse of what actually
        # landed in the sandbox - and disagree exactly when the fileset
        # stops following the manifest.
        #
        # THE REVERSE DIRECTION NEEDS A THIRD SET, and the first cut of
        # this check did not have one. It reported `declared - staged`
        # under a message about "directories staged that
        # `workspace.members` does not claim", which that difference
        # cannot name: both sides descend from the same manifest under the
        # same `exclude` predicate, so `declared` is a subset of `staged`
        # by construction and the branch was unreachable. A comment that
        # overclaims is worse than an absent feature, so the set is now
        # real - `staged_on_disk`, the immediate children of each glob
        # root in the STAGED TREE that hold a `Cargo.toml`, walked rather
        # than derived. `declared - staged` is kept and described for what
        # it is: the two manifest readings disagreeing.
        #
        # The dead weight it catches is reachable today. `fullSrc`
        # (`nix/crane.nix`) unions each member root WHOLE, while
        # `memberRelPaths` honours `workspace.exclude` member by member,
        # so an `exclude` entry drops a crate from the build and leaves it
        # in every derivation's source closure. `Cargo.toml` has no
        # `exclude` as this lands, which is why the branch is quiet and
        # not why it is unreachable.
        #
        # The comparison is per MEMBER PATH, not per root, because a glob
        # that expands to fewer members than the manifest's root contains
        # is silent: cargo does not complain that `crates/*` matched 25
        # directories where the tree has 26. That silent half is
        # unreachable from a roots-only comparison, and it is the half
        # `docs-nav` taught this repository to assert.
        #
        # Task 5.1 of openspec/changes/nix-workspace-member-roots.
        member-roots =
          pkgs.runCommandLocal "xi-workspace-member-roots-staged"
            {
              nativeBuildInputs = [ pkgs.python3 ];
              stagedMembers = lib.concatStringsSep "\n" config._xi.memberRelPaths;
              passAsFile = [ "stagedMembers" ];
            }
            ''
              python3 ${memberRootsParityScript} "${commonArgs.src}" "$stagedMembersPath"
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
