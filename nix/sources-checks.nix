{
  config,
  self,
  lib,
  inputs,
  ...
}:
let
  # The doubles live in `nix/test-doubles/`, one file each, so this file
  # and `nix/cache-checks.nix` share one definition of each host surface
  # instead of copies that can drift. See
  # `openspec/changes/xi-test-doubles-dendritic/`.
  inherit (config._xi.testDoubles)
    heads
    evalHead
    stubs
    hmLib
    userHome
    ;

  # ---------------------------------------------------------------------
  # Option-tree parity
  # ---------------------------------------------------------------------

  descriptionOf =
    opt:
    let
      d = opt.description or null;
    in
    if d == null then
      ""
    else if lib.isAttrs d then
      d.text
    else
      d;

  # Walk an option set, recording every leaf and every sub-option a
  # submodule contributes, so a head that redeclares or drops anything
  # shows up as a line-level diff.
  collect =
    prefix: tree:
    lib.concatMap (
      name:
      let
        value = tree.${name};
        path = prefix ++ [ name ];
      in
      if lib.isOption value then
        let
          # `attrsOf` hides a name level that the option paths should
          # show, so it is spelled explicitly rather than collapsed.
          subPrefix =
            if
              lib.elem value.type.name [
                "attrsOf"
                "lazyAttrsOf"
              ]
            then
              path ++ [ "<name>" ]
            else
              path;
        in
        [
          {
            option = lib.concatStringsSep "." path;
            type = value.type.description;
            default = if value ? default then builtins.toJSON value.default else "<required>";
            description = descriptionOf value;
          }
        ]
        ++ collect subPrefix (value.type.getSubOptions subPrefix)
      else
        collect path value
    ) (lib.sort (a: b: a < b) (lib.attrNames tree));

  renderTree =
    leaves:
    lib.concatMapStrings (leaf: ''
      ${leaf.option}
        type: ${leaf.type}
        default: ${leaf.default}
        description: ${leaf.description}
    '') leaves;

  treeOf =
    {
      head,
      stub,
      path,
      specialArgs ? { },
    }:
    let
      evaluated = evalHead { inherit head stub specialArgs; };
      option = lib.getAttrFromPath path evaluated.options;
    in
    renderTree (collect [ ] (option.type.getSubOptions [ ]));

  # The three heads whose option trees must match, each with the stub
  # surface it is evaluated against. Not `_xi.testDoubles.heads`, which
  # is the module *paths*; this is what the parity check iterates.
  parityHeads = {
    nixos = {
      head = heads.nixosSources;
      stub = stubs.nixos;
      path = [
        "programs"
        "xi"
        "sources"
      ];
    };
    home-manager = {
      head = heads.homeManagerSources;
      stub = stubs.homeManager;
      specialArgs.lib = hmLib;
      path = [
        "programs"
        "xi"
        "sources"
      ];
    };
    flake-parts = {
      head = heads.flakePartsSources;
      stub = stubs.flakeParts;
      path = [
        "xi"
        "sources"
      ];
    };
  };

  # ---------------------------------------------------------------------
  # Behaviour fixtures
  # ---------------------------------------------------------------------

  # Every head below writes a store path through `mkSourcesFile`, which
  # needs `pkgs`. The fixtures are therefore a function of the system's
  # package set rather than top-level `let` bindings: a stub cannot
  # conjure `pkgs` into `_module.args`, and reading `config` without it
  # fails the whole flake eval (the devshell pulls `config.checks` in).
  fixtures =
    pkgs:
    let
      nixosWith =
        settings:
        (evalHead {
          head = heads.nixosSources;
          stub = stubs.nixos;
          specialArgs = { inherit pkgs; };
          modules = [ settings ];
        }).config;

      homeManagerWith =
        settings:
        (evalHead {
          head = heads.homeManagerSources;
          stub = stubs.homeManager;
          specialArgs = {
            lib = hmLib;
            inherit pkgs;
          };
          modules = [ settings ];
        }).config;

      flakePartsWith =
        settings:
        (evalHead {
          head = heads.flakePartsSources;
          stub = stubs.flakeParts;
          modules = [ settings ];
        }).config;

      failures = config: map (a: a.message) (lib.filter (a: !a.assertion) config.assertions);

      failsWith =
        config: needle:
        let
          messages = failures config;
        in
        messages != [ ] && lib.any (m: lib.hasInfix needle m) messages;

      enabledSystem = {
        programs.xi.enable = true;
        programs.xi.sources.enable = true;
        programs.xi.sources.remote = "git@github.com:you/nix-config.git";
      };

      enabledUser = {
        programs.xi.enable = true;
        programs.xi.sources.enable = true;
        programs.xi.sources.remote = "git@github.com:you/dotfiles.git";
      };

      systemHappy = nixosWith (
        lib.recursiveUpdate enabledSystem {
          programs.xi.sources.pollInterval = "5m";
          programs.xi.sources.bootstrap.installer = "lix";
        }
      );

      # xi-sources-push: the build-location ladder's Nix-module rung
      # renders as a sibling `[push]` table in the same file, not a
      # second file - `xi_deploy::push::config::PushConfig::from_toml_file`
      # reads whichever table is present at a given path.
      systemWithRemoteBuild = nixosWith (
        lib.recursiveUpdate enabledSystem {
          programs.xi.sources.push.remoteBuild = true;
        }
      );

      # xi-sources-push: the backend ladder's Nix-module rung renders
      # into the same sibling `[push]` table as `remoteBuild` above, not
      # a second table.
      systemWithBackend = nixosWith (
        lib.recursiveUpdate enabledSystem {
          programs.xi.sources.push.backend = "colmena";
        }
      );

      userHappy = homeManagerWith (
        lib.recursiveUpdate enabledUser {
          programs.xi.sources.workingDir = "${userHome}/src/dotfiles";
        }
      );

      projectHappy = flakePartsWith {
        xi.enable = true;
        xi.sources.enable = true;
        xi.sources.remote = "git@github.com:you/nix-config.git";
        xi.sources.syncMode = "never";
        xi.sources.bootstrap.installer = "detsys";
      };

      userActivation = userHappy.home.activation.xiSourcesDirs.data;
      projectSources = projectHappy.xi.settings.sources;

      # xi-llb.1: the gitops daemon's systemd unit, each scope. `pkgs.hello`
      # stands in for `programs.xi.package` - the fixture only inspects the
      # rendered `ExecStart` string, never runs it, so any cheap derivation
      # that is already in the test closure will do.
      systemGitops = nixosWith (
        lib.recursiveUpdate enabledSystem {
          programs.xi.package = pkgs.hello;
          programs.xi.sources.gitops.enable = true;
        }
      );

      userGitops = homeManagerWith (
        lib.recursiveUpdate enabledUser {
          programs.xi.package = pkgs.hello;
          programs.xi.sources.gitops.enable = true;
        }
      );

      systemGitopsExecStart = systemGitops.systemd.services.xi-sources-daemon.serviceConfig.ExecStart;
      userGitopsExecStart = userGitops.systemd.user.services.xi-sources-daemon.Service.ExecStart;

      # A second, execution-based fixture alongside the string-matching
      # cases below. Those cases prove the activation script CONTAINS the
      # right mkdir/chmod invocation; this one actually runs it and
      # stats the result, so a quoting or ordering bug that still
      # happens to contain the right substrings cannot slip through.
      #
      # The real `xdg.dataHome`/`xdg.stateHome` point under the real
      # user's home, which a sandboxed build cannot write to, so this
      # fixture re-evaluates the head against a second stub whose XDG
      # roots are a relative, build-writable directory instead. `run` is
      # home-manager's own activation-script helper (defined by
      # home-manager's activation wrapper, not by this head); since
      # there is no home-manager input here to supply the real one, the
      # test shims it as a plain passthrough so the exact script the
      # head emits runs unmodified.
      homeManagerActivationHome = "home-real";

      userActivatedForReal =
        (evalHead {
          head = heads.homeManagerSources;
          stub = stubs.homeManagerAt homeManagerActivationHome;
          specialArgs = {
            lib = hmLib;
            inherit pkgs;
          };
          modules = [ enabledUser ];
        }).config;

      homeManagerActivation = {
        home = homeManagerActivationHome;
        script = userActivatedForReal.home.activation.xiSourcesDirs.data;
      };

      cases = [
        {
          name = "system scope refuses workingDir";
          ok = failsWith (nixosWith (
            lib.recursiveUpdate enabledSystem { programs.xi.sources.workingDir = "/root/dotfiles"; }
          )) "user scope only";
        }

        {
          name = "requireSigned without a trust root is refused at system scope";
          ok = failsWith (nixosWith (
            lib.recursiveUpdate enabledSystem { programs.xi.sources.requireSigned = true; }
          )) "needs a trust root";
        }

        {
          name = "requireSigned without a trust root is refused at user scope";
          ok = failsWith (homeManagerWith (
            lib.recursiveUpdate enabledUser { programs.xi.sources.requireSigned = true; }
          )) "needs a trust root";
        }

        {
          name = "gpgPublicKeys alone satisfies requireSigned";
          ok =
            failures (
              nixosWith (
                lib.recursiveUpdate enabledSystem {
                  programs.xi.sources.requireSigned = true;
                  # Any path that really exists; the head only checks
                  # that the list is non-empty and the file is readable,
                  # never that it parses as a key.
                  programs.xi.sources.gpgPublicKeys = [ ../flake.nix ];
                }
              )
            ) == [ ];
        }

        {
          name = "dual-scope gitops on the same remote is refused";
          ok = failsWith (nixosWith (
            lib.recursiveUpdate enabledSystem {
              programs.xi.sources.gitops.enable = true;
              home-manager.users.anon.programs.xi.sources = {
                enable = true;
                remote = "git@github.com:you/nix-config.git";
                gitops.enable = true;
              };
            }
            # The needle stays inside one line of the message: an
            # assertion keeps the line wrapping of its source literal, so
            # a phrase that reads as contiguous in the module is not
            # contiguous in the string.
          )) "owns activation for every embedded user";
        }

        {
          # Broadened on purpose: an embedded user's daemon races the
          # one generation system-manager/NixOS already owns activation
          # for, regardless of which remote either scope tracks - two
          # different remotes used to be accepted, which this case used
          # to assert; it is refused now.
          name = "dual-scope gitops on different remotes is refused too";
          ok = failsWith (nixosWith (
            lib.recursiveUpdate enabledSystem {
              programs.xi.sources.gitops.enable = true;
              home-manager.users.anon.programs.xi.sources = {
                enable = true;
                remote = "git@github.com:you/dotfiles.git";
                gitops.enable = true;
              };
            }
          )) "owns activation for every embedded user";
        }

        {
          name = "embedded gitops alone, with system-scope gitops off, is accepted";
          ok =
            failures (
              nixosWith (
                lib.recursiveUpdate enabledSystem {
                  programs.xi.sources.gitops.enable = true;
                  home-manager.users.anon.programs.xi.sources = {
                    enable = true;
                    remote = "git@github.com:you/dotfiles.git";
                    gitops.enable = true;
                  };
                }
              )
            ) == [ ];
        }

        {
          name = "system head asserts nothing on the happy path";
          ok = failures systemHappy == [ ];
        }

        {
          name = "system head creates the sources dir 0750 and state dir 0770, both root:xi-status";
          ok = lib.all (rule: lib.elem rule systemHappy.systemd.tmpfiles.rules) [
            "d /var/lib/xi/sources 0750 root xi-status -"
            "d /var/lib/xi/state 0770 root xi-status -"
          ];
        }

        {
          name = "programs.xi.sources.push.remoteBuild renders a [push] table";
          ok = failures systemWithRemoteBuild == [ ];
        }

        {
          name = "programs.xi.sources.push.backend renders a [push] table";
          ok = failures systemWithBackend == [ ];
        }

        {
          name = "user head creates the XDG dirs with mode 700";
          ok =
            let
              # `escapeShellArg` quotes only an argument that needs it, so
              # the expectation is spelled with the same helper the head
              # uses rather than hard-coding one of the two renderings.
              dirs = lib.escapeShellArgs [
                "${userHome}/.local/share/xi/sources"
                "${userHome}/.local/state/xi"
              ];
            in
            lib.hasInfix "mkdir -p ${dirs}" userActivation && lib.hasInfix "chmod 700 ${dirs}" userActivation;
        }

        {
          name = "user head runs after the home-manager write boundary";
          ok = userHappy.home.activation.xiSourcesDirs.after == [ "writeBoundary" ];
        }

        {
          name = "user head renders the XDG sources.toml";
          ok = userHappy.xdg.configFile ? "xi/sources.toml";
        }

        {
          name = "gitops disabled defines no systemd unit at either scope";
          ok =
            !(systemHappy.systemd.services ? "xi-sources-daemon")
            && !(userHappy.systemd.user.services ? "xi-sources-daemon");
        }

        {
          name = "system head's gitops unit execs xi-sources-daemon --scope system";
          ok =
            lib.hasSuffix "/bin/xi-sources-daemon --scope system" systemGitopsExecStart
            && lib.hasPrefix "${pkgs.hello}" systemGitopsExecStart;
        }

        {
          name = "system head's gitops unit is wanted by multi-user.target";
          ok = systemGitops.systemd.services.xi-sources-daemon.wantedBy == [ "multi-user.target" ];
        }

        {
          name = "user head's gitops unit execs xi-sources-daemon --scope user";
          ok =
            lib.hasSuffix "/bin/xi-sources-daemon --scope user" userGitopsExecStart
            && lib.hasPrefix "${pkgs.hello}" userGitopsExecStart;
        }

        {
          name = "user head's gitops unit is wanted by default.target";
          ok = userGitops.systemd.user.services.xi-sources-daemon.Install.WantedBy == [ "default.target" ];
        }

        {
          name = "flake-parts head folds kebab-case keys into the wrapper settings";
          ok =
            projectSources == {
              remote = "git@github.com:you/nix-config.git";
              sync-mode = "never";
              installer = "detsys";
            };
        }
      ];

      broken = lib.filter (case: !case.ok) cases;
    in
    {
      inherit
        systemHappy
        systemWithRemoteBuild
        systemWithBackend
        broken
        homeManagerActivation
        ;
    };
in
{
  perSystem =
    { pkgs, ... }:
    let
      inherit (fixtures pkgs)
        systemHappy
        systemWithRemoteBuild
        systemWithBackend
        broken
        homeManagerActivation
        ;
    in
    {
      checks = {
        # SC-N-001: the three heads expose the same option tree.
        xi-sources-option-parity =
          pkgs.runCommand "xi-sources-option-parity"
            (lib.mapAttrs' (
              name: head: lib.nameValuePair "tree_${lib.replaceStrings [ "-" ] [ "_" ] name}" (treeOf head)
            ) parityHeads)
            ''
              printf '%s' "$tree_nixos" > nixos.txt
              printf '%s' "$tree_home_manager" > home-manager.txt
              printf '%s' "$tree_flake_parts" > flake-parts.txt

              status=0
              for head in home-manager flake-parts; do
                if ! diff -u nixos.txt "$head.txt"; then
                  echo "xi.sources option tree drifted between nixos and $head" >&2
                  status=1
                fi
              done

              if [ "$status" -ne 0 ]; then
                echo "the tree lives in modules/shared/types/sources.nix; a head must not redeclare it" >&2
                exit 1
              fi

              cp nixos.txt "$out"
            '';

        # SC-N-002 / SC-N-003 / SC-N-005: scope assertions and the
        # activation surface of each head, evaluated against stubs.
        xi-sources-module-fixtures =
          pkgs.runCommand "xi-sources-module-fixtures"
            {
              sourcesToml = systemHappy.environment.etc."xi/sources.toml".source;
              remoteBuildToml = systemWithRemoteBuild.environment.etc."xi/sources.toml".source;
              backendToml = systemWithBackend.environment.etc."xi/sources.toml".source;
              brokenCases = lib.concatMapStringsSep "\n" (case: case.name) broken;
            }
            ''
              if [ -n "$brokenCases" ]; then
                echo "xi.sources module fixtures failed:" >&2
                printf '%s\n' "$brokenCases" | sed 's/^/  - /' >&2
                exit 1
              fi

              # SC-N-004: the rendered file is a snapshot of the options,
              # spelled in the kebab-case keys xi's parser accepts.
              grep -q '^poll-interval = "5m"$' "$sourcesToml"
              grep -q '^installer = "lix"$' "$sourcesToml"
              grep -q '^\[sources\]$' "$sourcesToml"

              # xi-sources-push's build-location and backend ladders:
              # left unset, no [push] table at all (the silent rung);
              # set, a sibling [push] table in the same file.
              ! grep -q '^\[push\]$' "$sourcesToml"
              grep -q '^\[push\]$' "$remoteBuildToml"
              grep -q '^remote-build = true$' "$remoteBuildToml"
              grep -q '^\[push\]$' "$backendToml"
              grep -q '^backend = "colmena"$' "$backendToml"

              # Options the tree declares but xi's closed key set does not
              # accept yet must stay out of the file, or loading it is an
              # error rather than a no-op.
              ! grep -q 'gitops\|secrets\|credentials\|prestage' "$sourcesToml"

              cp "$sourcesToml" "$out"
            '';

        # SC-N-003, execution-based: runs the home-manager head's own
        # activation script (not a string match on it) against a
        # build-writable fake XDG tree, and stats the real result. `run`
        # is shimmed as a passthrough since home-manager's activation
        # wrapper, which normally defines it, is not part of this flake.
        xi-sources-home-manager-activation =
          pkgs.runCommand "xi-sources-home-manager-activation"
            {
              activationScript = homeManagerActivation.script;
              home = homeManagerActivation.home;
            }
            ''
              run() { "$@"; }
              export -f run

              mkdir -p "$home"
              bash -eu -c "$activationScript"

              sourcesDir="$home/.local/share/xi/sources"
              stateDir="$home/.local/state/xi"

              test -d "$sourcesDir"
              test -d "$stateDir"
              test 700 = "$(stat -c %a "$sourcesDir")"
              test 700 = "$(stat -c %a "$stateDir")"

              touch "$out"
            '';
      }
      // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
        # SC-N-002: the real thing, in a VM, through the real NixOS
        # module system rather than the stubs above.
        xi-sources-nixos = pkgs.testers.runNixOSTest {
          name = "xi-sources-nixos";

          nodes.machine = {
            imports = [ self.nixosModules.default ];

            # xi-j055.5.1: dhcpcd backgrounds immediately instead of gating
            # multi-user.target ~10 s on a lease slirp always answers with
            # 10.0.2.15. Removes a wait, not the slirp transport (task 5.2).
            networking.dhcpcd.wait = "background";

            # xi-j055.4.1: the nixpkgs default msize of 16384 made stage-1's
            # 9p store mount a third of the boot. 512 KiB is the virtio-9p
            # client's effective ceiling.
            virtualisation.msize = 524288;

            programs.xi = {
              enable = true;
              sources = {
                enable = true;
                remote = "https://example.invalid/nix-config.git";
                pollInterval = "5m";
                # xi-llb.1: exercises the gitops systemd unit through the
                # real module system, not just the stub fixtures above.
                gitops.enable = true;
              };
            };
          };

          testScript = ''
            machine.wait_for_unit("multi-user.target")

            # xi-j055.5.1: `wait = "background"` renders as a `background`
            # directive in the dhcpcd.conf that ExecStart names; without it,
            # multi-user.target waits on the lease again.
            status, _ = machine.execute(
                "conf=$(systemctl show -p ExecStart dhcpcd.service"
                " | tr ' ' '\n' | grep -m1 'dhcpcd.conf');"
                ' grep -qx background "$conf"'
            )
            if status != 0:
                raise Exception(
                    'networking.dhcpcd.wait = "background" stopped being read: '
                    "multi-user.target is gated on the DHCP lease again"
                )

            # The dirs are activation output, so they are there before
            # anything xi-related could have created them on demand.
            machine.succeed("test -d /var/lib/xi/sources")
            machine.succeed("test -d /var/lib/xi/state")
            machine.succeed("test 750 = $(stat -c %a /var/lib/xi/sources)")
            machine.succeed("test 770 = $(stat -c %a /var/lib/xi/state)")
            machine.succeed("test root:xi-status = $(stat -c %U:%G /var/lib/xi/sources)")
            machine.succeed("test root:xi-status = $(stat -c %U:%G /var/lib/xi/state)")

            machine.succeed("test -f /etc/xi/sources.toml")
            machine.succeed(
                "grep -q '^remote = \"https://example.invalid/nix-config.git\"$' /etc/xi/sources.toml"
            )
            machine.succeed("grep -q '^poll-interval = \"5m\"$' /etc/xi/sources.toml")

            # xi-llb.1: the gitops unit is defined (unit name fixed, per
            # `xi_core::sources::log::SYSTEMD_UNIT`) and execs the daemon
            # binary with the scope flag matching this module.
            machine.succeed(
                "systemctl show -p ExecStart xi-sources-daemon.service | grep -q -- '--scope system '"
            )
            machine.succeed(
                "systemctl show -p ExecStart xi-sources-daemon.service | grep -q '/bin/xi-sources-daemon'"
            )
          '';
        };

        # SC-NMC-003: the same VM test as `xi-sources-nixos` above, but
        # against `nixosModules.sources` instead of `.default`, proving
        # the narrower module activates `programs.xi.sources` identically
        # on a plain NixOS fixture that never needed the system-manager
        # precondition in the first place.
        xi-sources-nixos-sources-module = pkgs.testers.runNixOSTest {
          name = "xi-sources-nixos-sources-module";

          nodes.machine = {
            # `nixosModules.sources` deliberately does *not* import a
            # nix-lib module class itself (see `nix/modules.nix`): it is the
            # narrow head for a consumer whose own evaluation already
            # provides one. A bare `runNixOSTest` node provides none, so
            # without this line `modules/shared/lib/*.nix` write into an
            # undeclared `nix-lib` option and the node fails to evaluate
            # with "The option `nodes.machine.nix-lib' does not exist".
            # Importing it here is what makes this fixture a *consumer*
            # rather than a module tree floating free of its precondition.
            imports = [
              inputs.nix-lib.nixosModules.default
              self.nixosModules.sources
            ];

            # xi-j055.5.1: same as xi-sources-nixos  -  no DHCP-lease wait.
            networking.dhcpcd.wait = "background";

            # xi-j055.4.1: same as xi-sources-nixos  -  the default msize of
            # 16384 made stage-1's 9p store mount a third of the boot.
            virtualisation.msize = 524288;

            programs.xi = {
              enable = true;
              sources = {
                enable = true;
                remote = "https://example.invalid/nix-config.git";
                pollInterval = "5m";
                gitops.enable = true;
              };
            };
          };

          testScript = ''
            machine.wait_for_unit("multi-user.target")

            # xi-j055.5.1: same guard as xi-sources-nixos.
            status, _ = machine.execute(
                "conf=$(systemctl show -p ExecStart dhcpcd.service"
                " | tr ' ' '\n' | grep -m1 'dhcpcd.conf');"
                ' grep -qx background "$conf"'
            )
            if status != 0:
                raise Exception(
                    'networking.dhcpcd.wait = "background" stopped being read: '
                    "multi-user.target is gated on the DHCP lease again"
                )

            machine.succeed("test -d /var/lib/xi/sources")
            machine.succeed("test -d /var/lib/xi/state")
            machine.succeed("test 750 = $(stat -c %a /var/lib/xi/sources)")
            machine.succeed("test 770 = $(stat -c %a /var/lib/xi/state)")
            machine.succeed("test root:xi-status = $(stat -c %U:%G /var/lib/xi/sources)")
            machine.succeed("test root:xi-status = $(stat -c %U:%G /var/lib/xi/state)")

            machine.succeed("test -f /etc/xi/sources.toml")
            machine.succeed(
                "grep -q '^remote = \"https://example.invalid/nix-config.git\"$' /etc/xi/sources.toml"
            )
            machine.succeed("grep -q '^poll-interval = \"5m\"$' /etc/xi/sources.toml")

            machine.succeed(
                "systemctl show -p ExecStart xi-sources-daemon.service | grep -q -- '--scope system '"
            )
            machine.succeed(
                "systemctl show -p ExecStart xi-sources-daemon.service | grep -q '/bin/xi-sources-daemon'"
            )
          '';
        };

        # xi-9m39 / SC-NMC-001/002: `nixosModules.sources` is importable
        # alongside a consumer's own, separately-provided nix-lib head
        # (here `inputs.nix-lib.systemManagerModules.default`, standing
        # in for `inputs.nlib.systemManagerModules.default` in a real
        # `nix-lib.follows`-based consumer); `nixosModules.default`
        # still reproduces the original clash against the exact same
        # fixture, proving this is a faithful reproduction of the bug
        # rather than a vacuous pass.
        xi-sources-nixos-module-system-manager-clash =
          let
            sourcesConfig = {
              programs.xi.enable = true;
              programs.xi.sources.enable = true;
            };
            evalWith =
              head:
              lib.evalModules {
                specialArgs = {
                  inherit pkgs;
                };
                modules = [
                  inputs.nix-lib.systemManagerModules.default
                  stubs.systemManagerSurface
                  head
                  sourcesConfig
                ];
              };
            # Forces every option path `nixosModules.sources` is known to
            # touch, without `deepSeq`-ing `environment.systemPackages`'s
            # elements: those are real package derivations (xi's own
            # build), and `deepSeq` walking a full stdenv derivation tree
            # hits Nix's max call depth. A merge error ("option does not
            # exist", or a declaration clash) surfaces from forcing the
            # option *path* itself, not from walking a package's internals.
            succeeds =
              head:
              (builtins.tryEval (
                builtins.deepSeq {
                  assertions = (evalWith head).config.assertions;
                  etcNames = builtins.attrNames (evalWith head).config.environment.etc;
                  systemPackagesLength = builtins.length (evalWith head).config.environment.systemPackages;
                  serviceNames = builtins.attrNames (evalWith head).config.systemd.services;
                  tmpfilesRules = (evalWith head).config.systemd.tmpfiles.rules;
                  groupNames = builtins.attrNames (evalWith head).config.users.groups;
                } true
              )).success;
            narrowSucceeds = succeeds self.nixosModules.sources;
            defaultSucceeds = succeeds self.nixosModules.default;
          in
          pkgs.runCommand "xi-sources-nixos-module-system-manager-clash"
            {
              narrowSucceeds = builtins.toJSON narrowSucceeds;
              defaultSucceeds = builtins.toJSON defaultSucceeds;
            }
            ''
              if [ "$narrowSucceeds" != "true" ]; then
                echo "nixosModules.sources must evaluate cleanly alongside a" >&2
                echo "consumer-provided systemManagerModules.default head (SC-NMC-001)" >&2
                exit 1
              fi

              if [ "$defaultSucceeds" != "false" ]; then
                echo "nixosModules.default was expected to still clash against this" >&2
                echo "fixture (SC-NMC-002) - it no longer reproduces xi-9m39, so this" >&2
                echo "check is not proving .sources fixed anything real" >&2
                exit 1
              fi

              touch "$out"
            '';
      };
    };
}
