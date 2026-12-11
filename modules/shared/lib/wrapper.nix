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
        pathPrefix = lib.optionalString (toolPackages != [ ]) ''
          export PATH="${lib.makeBinPath toolPackages}:$PATH"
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
        toolPackages = config.lib.mkToolPackages cfg;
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
