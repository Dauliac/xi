# The per-member crane build graph.
#
# The one invariant to keep: a workspace member is identified by its
# `package.name`, read from its own `Cargo.toml`, and its path is carried
# BESIDE that name in `memberPaths`. The two strings are different
# identities. They coincide under `crates/*` by convention and do not
# under `design-system/*`, where `design-system/primitive` holds the
# package `xi-design-primitive`.
#
# Keying this module on the directory basename - as it did until
# openspec/changes/nix-workspace-member-roots - makes `cargoExtraArgs`
# emit `-p primitive`, which is not a package, and makes the member set a
# function of one hardcoded directory rather than of
# `workspace.members`. `nix/checks.nix`'s `member-roots` check is the
# tripwire for the second half.
{
  inputs,
  self,
  lib,
  ...
}:
let
  inherit (lib) mkOption types;
in
{
  perSystem =
    { config, pkgs, ... }:
    let
      cfg = config._xi;
      craneLib = inputs.crane.mkLib pkgs;

      rev = self.shortRev or self.dirtyShortRev or "dirty";
      cargoToml = lib.importTOML cfg.workspace.root;
      version = "${cargoToml.workspace.package.version}-${rev}";

      # ── Auto-discovery from Cargo.toml ─────────────────────────────
      #
      # A member has TWO identities and they are not the same string:
      # its `package.name` (what `cargo -p` wants) and its directory
      # basename (what the fileset wants). They coincide under `crates/*`
      # by convention and do not under `design-system/*`, where
      # `design-system/primitive` holds the package `xi-design-primitive`.
      # So the name is read out of each member's own manifest and the
      # path is carried beside it, in `memberPaths : name -> path`.
      # Keying anything here on the basename reintroduces
      # `cargo build -p primitive`, which is not a package.
      rootDir = builtins.dirOf cfg.workspace.root;

      # `workspace.members` is the only declaration of which directories
      # are members. A `<dir>/*` entry contributes `<dir>` as a root to
      # expand; any other entry is a member path in its own right.
      declaredMembers = cargoToml.workspace.members or [ ];
      memberRootNames = lib.unique (
        map (lib.removeSuffix "/*") (builtins.filter (lib.hasSuffix "/*") declaredMembers)
      );
      literalMemberEntries = builtins.filter (e: !(lib.hasSuffix "/*" e)) declaredMembers;
      memberRoots = map (r: rootDir + "/${r}") memberRootNames;

      # Cargo's `exclude` is prefix-based: excluding a parent excludes
      # everything under it. Honour it here so a directory dropped from
      # the build on the Cargo side does not have to be dropped again in
      # Nix.
      declaredExcludes = cargoToml.workspace.exclude or [ ];
      isExcluded =
        relPath: builtins.any (ex: relPath == ex || lib.hasPrefix "${ex}/" relPath) declaredExcludes;

      expandRoot =
        rootName:
        let
          entries = builtins.readDir (rootDir + "/${rootName}");
          dirs = builtins.attrNames (lib.filterAttrs (_: type: type == "directory") entries);
        in
        map (d: "${rootName}/${d}") dirs;

      # A grouping directory that holds no `Cargo.toml` is not a member.
      # `crates/` gets away with assuming otherwise only because it
      # happens to contain nothing but crates.
      memberRelPaths = builtins.filter (
        relPath: !(isExcluded relPath) && builtins.pathExists (rootDir + "/${relPath}/Cargo.toml")
      ) (lib.concatMap expandRoot memberRootNames ++ literalMemberEntries);

      memberEntries = map (
        relPath:
        let
          parsed = builtins.fromTOML (builtins.readFile (rootDir + "/${relPath}/Cargo.toml"));
        in
        {
          name =
            parsed.package.name
              or (throw "xi/crane: workspace member ${relPath} has a Cargo.toml with no [package].name");
          path = rootDir + "/${relPath}";
        }
      ) memberRelPaths;

      # Two members resolving to one `package.name` would silently let one
      # win the attrset below and build the other's source under the
      # loser's name. Cargo rejects it too; say so here rather than
      # discovering it as a mystery in the build log.
      duplicateMemberNames = builtins.attrNames (
        lib.filterAttrs (_: group: builtins.length group > 1) (lib.groupBy (e: e.name) memberEntries)
      );

      memberPaths =
        if duplicateMemberNames != [ ] then
          throw "xi/crane: duplicate workspace member package name(s): ${builtins.concatStringsSep ", " duplicateMemberNames}"
        else
          builtins.listToAttrs (map (e: lib.nameValuePair e.name e.path) memberEntries);

      allMemberNames = builtins.attrNames memberPaths;

      discoveredDeps = builtins.listToAttrs (
        map (
          name:
          let
            manifest = memberPaths.${name} + "/Cargo.toml";
            parsed =
              if builtins.pathExists manifest then builtins.fromTOML (builtins.readFile manifest) else { };
            allDeps =
              (parsed.dependencies or { })
              // (parsed.dev-dependencies or { })
              // (parsed.build-dependencies or { });
          in
          {
            inherit name;
            value = builtins.filter (dep: builtins.elem dep allMemberNames) (builtins.attrNames allDeps);
          }
        ) allMemberNames
      );

      libMemberNames = builtins.filter (
        name: !(builtins.elem name cfg.workspace.excludeCrates) && name != cfg.workspace.binaryCrate
      ) allMemberNames;

      # ── Topological sort (Kahn's) ──────────────────────────────────
      #
      # BOTH SIDES have to be narrowed to `libMemberNames`, not just the
      # keys. `discoveredDeps` keeps every dependency that is any
      # workspace member (crane.nix:125), and that set includes
      # `binaryCrate` and `excludeCrates` - which are exactly the names
      # `libMemberNames` drops, so they never become keys here and can
      # never land in `resolved`. Filtering the keys alone leaves a lib
      # member that (dev-)depends on `xi` or `xtask` permanently
      # unready: `ready` is empty, `rest == remaining`, and `go` recurses
      # on an unchanged argument until `error: stack overflow;
      # max-call-depth exceeded`. Reproduced on a synthetic member set
      # (`bin` as `binaryCrate`, `lib-a` carrying `[dev-dependencies]
      # bin`); see the scenario "A lib member that dev-depends on the
      # binary crate still sorts" in
      # openspec/changes/nix-workspace-member-roots/specs/nix-workspace-member-roots/spec.md.
      #
      # This is latent in the workspace as it stands and reachable from
      # one `Cargo.toml` edit, which is precisely what
      # `workspace.members`-derived discovery promises costs nothing. A
      # dev-dependency on the binary crate is the ordinary way to write
      # an integration test against it.
      libMemberDeps = builtins.mapAttrs (
        _: deps: builtins.filter (d: builtins.elem d libMemberNames) deps
      ) (lib.filterAttrs (name: _: builtins.elem name libMemberNames) discoveredDeps);

      topoSort =
        let
          go =
            remaining: resolved:
            if remaining == { } then
              [ ]
            else
              let
                ready = lib.filterAttrs (_: deps: builtins.all (d: builtins.elem d resolved) deps) remaining;
                readyNames = builtins.attrNames ready;
                rest = builtins.removeAttrs remaining readyNames;
              in
              # With the dependency values narrowed above, an empty
              # `ready` over a non-empty `remaining` can only mean a real
              # cycle among lib members. Cargo rejects those, so this
              # should be unreachable - but the failure mode it replaces
              # is an unattributable `max-call-depth exceeded` deep
              # inside `builtins.attrNames`, which cost this change a
              # review cycle. Name the members instead.
              if readyNames == [ ] then
                throw "xi/crane: dependency cycle among workspace lib members: ${builtins.concatStringsSep ", " (builtins.attrNames remaining)}"
              else
                readyNames ++ (go rest (resolved ++ readyNames));
        in
        go libMemberDeps [ ];

      topoIndex = builtins.listToAttrs (lib.imap0 (i: name: lib.nameValuePair name i) topoSort);

      # ── Transitive deps ────────────────────────────────────────────
      transitiveDeps =
        memberName:
        let
          go =
            acc: toProcess:
            if toProcess == [ ] then
              acc
            else
              let
                current = builtins.head toProcess;
                rest = builtins.tail toProcess;
                newDeps = builtins.filter (d: !(builtins.elem d acc)) (discoveredDeps.${current} or [ ]);
              in
              go (acc ++ [ current ]) (rest ++ newDeps);
        in
        go [ ] (discoveredDeps.${memberName} or [ ]);

      # ── Per-member source filtering ────────────────────────────────
      mkMemberSrc =
        memberName:
        let
          fullSourceMembers = [ memberName ] ++ (transitiveDeps memberName);
          memberFilesets = map (name: memberPaths.${name}) fullSourceMembers;

          stubMembers = builtins.filter (
            name:
            !(builtins.elem name fullSourceMembers)
            && name != cfg.workspace.binaryCrate
            && !(builtins.elem name cfg.workspace.excludeCrates)
          ) allMemberNames;

          mkStubs =
            names:
            lib.concatMap (
              name:
              let
                memberDir = memberPaths.${name};
                toml = memberDir + "/Cargo.toml";
                libRs = memberDir + "/src/lib.rs";
                mainRs = memberDir + "/src/main.rs";
                testsDir = memberDir + "/tests";
                benchesDir = memberDir + "/benches";
                examplesDir = memberDir + "/examples";
              in
              [ toml ]
              ++ lib.optional (builtins.pathExists libRs) libRs
              ++ lib.optional (builtins.pathExists mainRs) mainRs
              # Cargo must find every file a [[test]]/[[bench]]/[[example]]
              # target points at just to PARSE the manifest, even for a
              # crate that isn't being built in this per-member source tree.
              ++ lib.optional (builtins.pathExists testsDir) testsDir
              ++ lib.optional (builtins.pathExists benchesDir) benchesDir
              ++ lib.optional (builtins.pathExists examplesDir) examplesDir
            ) names;

        in
        lib.fileset.toSource {
          root = rootDir;
          fileset = lib.fileset.unions (
            [
              (rootDir + "/.cargo")
              (rootDir + "/.config")
              cfg.workspace.root
              (rootDir + "/Cargo.lock")
            ]
            ++ memberFilesets
            ++ (mkStubs stubMembers)
            ++ (mkStubs [ cfg.workspace.binaryCrate ] ++ (mkStubs cfg.workspace.excludeCrates))
          );
        };

      # ── Common build args ──────────────────────────────────────────
      # Every member root `Cargo.toml` declares, so the set Nix stages
      # cannot disagree with the set Cargo parses. `nix/checks.nix`'s
      # `member-roots` check asserts that agreement; see its comment for
      # the failure it exists to catch.
      fullSrc = lib.fileset.toSource {
        root = rootDir;
        fileset = lib.fileset.intersection (lib.fileset.fromSource (lib.sources.cleanSource rootDir)) (
          lib.fileset.unions (
            [
              (rootDir + "/.cargo")
              (rootDir + "/.config")
              cfg.workspace.root
              (rootDir + "/Cargo.lock")
            ]
            ++ memberRoots
            ++ map (e: rootDir + "/${e}") literalMemberEntries
          )
        );
      };

      # ── Nix CLI schema (for nix-command build.rs) ──────────────────
      nixCliSchema =
        pkgs.runCommand "nix-cli-schema-${cfg.workspace.nixPackage.version or "unknown"}"
          {
            nativeBuildInputs = [ cfg.workspace.nixPackage ];
          }
          ''
            nix __dump-cli > $out
          '';

      commonArgs = {
        src = fullSrc;
        inherit version;
        pname = cfg.workspace.binaryCrate;
        strictDeps = true;
        nativeBuildInputs = cfg.workspace.nativeBuildInputs;
        buildInputs =
          cfg.workspace.buildInputs ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.libiconv ];
        env.XI_REV = rev;
        env.NIX_CLI_SCHEMA_PATH = "${nixCliSchema}";
      };

      # ── Artifact providers (DAG computation) ───────────────────────
      artifactProvider =
        memberName:
        let
          directDeps = builtins.filter (dep: builtins.elem dep topoSort) (
            discoveredDeps.${memberName} or [ ]
          );
          sorted = lib.sort (a: b: (topoIndex.${a} or 0) > (topoIndex.${b} or 0)) directDeps;
        in
        if sorted == [ ] then null else builtins.head sorted;

      cargoArtifacts = craneLib.buildDepsOnly commonArgs;

      cargoArtifactsCheck = craneLib.buildDepsOnly (
        commonArgs
        // {
          pname = "${cfg.workspace.binaryCrate}-deps-check";
          cargoCheckExtraArgs = "--all-targets";
        }
      );

      builtMembers = builtins.foldl' (
        acc: memberName:
        let
          provider = artifactProvider memberName;
          prevArtifacts = if provider != null then acc.${provider} else cargoArtifacts;
        in
        acc
        // {
          ${memberName} = craneLib.cargoBuild (
            commonArgs
            // {
              cargoArtifacts = prevArtifacts;
              src = mkMemberSrc memberName;
              pname = "${memberName}-build";
              cargoExtraArgs = "-p ${memberName}";
              doCheck = false;
              doInstallCargoArtifacts = true;
            }
          );
        }
      ) { } topoSort;

      lastMember = lib.last topoSort;

      # ── Test skip filter ───────────────────────────────────────────
      allTestSkips =
        cfg.workspace.testSkips
        ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin cfg.workspace.darwinTestSkips;

      nextestFilterExpr =
        if allTestSkips == [ ] then
          ""
        else
          let
            exprs = map (t: "not test(=${t})") allTestSkips;
          in
          "-E '${builtins.concatStringsSep " and " exprs}'";

      # ── Per-member test derivations ────────────────────────────────
      memberTests = builtins.listToAttrs (
        map (
          memberName:
          lib.nameValuePair "test-${memberName}" (
            craneLib.cargoNextest (
              commonArgs
              // {
                cargoArtifacts = cargoArtifactsCheck;
                src = mkMemberSrc memberName;
                pname = "${cfg.workspace.binaryCrate}-test-${memberName}";
                cargoNextestExtraArgs = "-p ${memberName} ${nextestFilterExpr}";
                nativeCheckInputs = lib.optionals (!pkgs.stdenv.hostPlatform.isDarwin) [ pkgs.sudo ];
              }
            )
          )
        ) topoSort
      );
    in
    {
      # ── Options (declarative interface) ────────────────────────────
      options._xi = {
        workspace = {
          root = mkOption {
            type = types.path;
            description = "Path to the workspace Cargo.toml";
          };
          binaryCrate = mkOption {
            type = types.str;
            description = "Name of the main binary crate";
          };
          excludeCrates = mkOption {
            type = types.listOf types.str;
            default = [ ];
            description = "Crate names to exclude from the build graph";
          };
          buildInputs = mkOption {
            type = types.listOf types.raw;
            default = [ ];
            description = "Build inputs for all crates";
          };
          nativeBuildInputs = mkOption {
            type = types.listOf types.raw;
            default = [ ];
            description = "Native build inputs for all crates";
          };
          testSkips = mkOption {
            type = types.listOf types.str;
            default = [ ];
            description = "Test names to skip in sandbox";
          };
          darwinTestSkips = mkOption {
            type = types.listOf types.str;
            default = [ ];
            description = "Additional test names to skip on Darwin";
          };
          nixPackage = mkOption {
            type = types.package;
            default = pkgs.nix;
            description = "Nix package used to generate the CLI flag schema at build time.";
          };
        };

        # Computed outputs (read-only)
        craneLib = mkOption {
          type = types.raw;
          readOnly = true;
        };
        commonArgs = mkOption {
          type = types.raw;
          readOnly = true;
        };
        cargoArtifacts = mkOption {
          type = types.raw;
          readOnly = true;
        };
        cargoArtifactsCheck = mkOption {
          type = types.raw;
          readOnly = true;
        };
        builtMembers = mkOption {
          type = types.raw;
          readOnly = true;
        };
        xiBinaryArtifacts = mkOption {
          type = types.raw;
          readOnly = true;
        };
        memberTests = mkOption {
          type = types.raw;
          readOnly = true;
        };
        libMembers = mkOption {
          type = types.listOf types.str;
          readOnly = true;
        };
        # `package.name -> absolute path`. Exported so a check can compare
        # the members Cargo declares against the members Nix stages
        # without either side writing the list down by hand.
        memberPaths = mkOption {
          type = types.raw;
          readOnly = true;
        };
        # The same members as workspace-relative paths, in declaration
        # order of `Cargo.toml`'s `workspace.members`.
        memberRelPaths = mkOption {
          type = types.listOf types.str;
          readOnly = true;
        };
        nextestFilterExpr = mkOption {
          type = types.str;
          readOnly = true;
        };
        mkMemberSrc = mkOption {
          type = types.raw;
          readOnly = true;
        };
      };

      # ── Config (computed from options) ─────────────────────────────
      config._xi = {
        inherit
          craneLib
          commonArgs
          cargoArtifacts
          cargoArtifactsCheck
          builtMembers
          memberTests
          nextestFilterExpr
          mkMemberSrc
          memberPaths
          memberRelPaths
          ;
        xiBinaryArtifacts = builtMembers.${lastMember};
        libMembers = topoSort;
      };
    };
}
