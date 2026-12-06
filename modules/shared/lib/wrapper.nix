{ config, lib, ... }:
{
  nix-lib.lib.mkWrappedPackage = {
    type = lib.types.raw;
    fn =
      {
        pkgs,
        package,
        configFile ? null,
        binPath ? null,
        toolPackages ? [ ],
      }:
      let
        storeBin = lib.getExe package;
        # XI_TOOL_PATH is the same directories again, named: it is how
        # the git seam's resolver (xi-git-one-seam GS-003) can tell "the
        # packaging declared this tool" from "ambient PATH happened to
        # have one", which a bare prepend erases.
        pathPrefix = lib.optionalString (toolPackages != [ ]) ''
          export XI_TOOL_PATH="${lib.makeBinPath toolPackages}"
          export PATH="$XI_TOOL_PATH:$PATH"
        '';
        configExport = lib.optionalString (configFile != null) ''
          export XI_CONFIG=${configFile}
        '';
        wrapperBody =
          if binPath != null then
            ''
              ${pathPrefix}${configExport}exec ${binPath} "$@"
            ''
          else
            ''
              ${pathPrefix}${configExport}exec ${storeBin} "$@"
            '';
        wrapper = pkgs.writeShellScriptBin "xi" wrapperBody;
      in
      if binPath != null then
        pkgs.symlinkJoin {
          name = "xi-wrapped";
          paths = [ wrapper ];
          meta.mainProgram = "xi";
        }
      else
        pkgs.symlinkJoin {
          name = "xi-wrapped";
          paths = [
            wrapper
            package
          ];
          meta.mainProgram = "xi";
        };
    description = "Build a bash wrapper that sets XI_CONFIG and execs the real xi binary.";
  };

  nix-lib.lib.mkToolPackages = {
    type = lib.types.raw;
    fn =
      cfg:
      let
        # nix-fast-build was collected here. xi no longer invokes it, so
        # wrapping it would put a package on PATH that nothing calls and
        # enlarge every xi closure for it. The option it read is kept,
        # ignored, and documented as removed.
        fixedTools = builtins.filter (p: p != null) [
          (if (cfg.test.nixUnit.enable or false) then (cfg.test.nixUnit.package or null) else null)
          (if (cfg.test.nixt.enable or false) then (cfg.test.nixt.package or null) else null)
          (if (cfg.test.namaka.enable or false) then (cfg.test.namaka.package or null) else null)
        ];
        fmtTools = lib.pipe (cfg.fmt.tools or { }) [
          builtins.attrValues
          (builtins.filter (t: (t.enable or false) && (t.package or null) != null))
          (map (t: t.package))
        ];
      in
      fixedTools ++ fmtTools;
    description = "Collect enabled tool packages (test runners, fmt tools) from cfg.";
  };

  nix-lib.lib.mkFinalPackage = {
    type = lib.types.raw;
    fn =
      { pkgs, cfg }:
      let
        configFile = config.lib.mkConfigFile {
          inherit pkgs;
          inherit (cfg) settings;
        };
        # git is unconditional, not an enabled tool: a normally installed
        # xi must never search for one (xi-git-one-seam GS-004).
        # gitMinimal rather than git: the full package's delta is perl
        # and send-email plumbing nothing in xi invokes, measured at
        # 357 MB closure versus 155 MB in the change's
        # measurement-obtaining-git.md.
        toolPackages = config.lib.mkToolPackages cfg ++ [ pkgs.gitMinimal ];
        hasConfig = configFile != null;
        hasTools = toolPackages != [ ];
        needsWrapper = cfg.wrapper.enable && (hasConfig || cfg.binPath != null || hasTools);
      in
      if needsWrapper then
        config.lib.mkWrappedPackage {
          inherit pkgs configFile toolPackages;
          inherit (cfg) package binPath;
        }
      else
        cfg.package;
    description = "Produce the final xi package, optionally wrapped with config.";
  };
}
