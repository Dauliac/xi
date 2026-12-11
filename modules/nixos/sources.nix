{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.xi;

  # Present only when home-manager is imported as a NixOS module, which
  # is the one arrangement where both scopes land in a single
  # evaluation and the cross-scope conflict is therefore detectable.
  # With a standalone home-manager there is no shared eval and no
  # runtime guard either: xi-sources-race gives each scope its own
  # lock in its own state dir and rules out cross-scope interaction,
  # so a standalone user's gitops daemon racing this one is currently
  # unguarded.
  hmUsers = config.home-manager.users or { };

  gitopsEnabledAt =
    userCfg:
    let
      sources = userCfg.programs.xi.sources or null;
    in
    sources != null && sources.enable && sources.gitops.enable;

  # Any embedded user with their own gitops daemon on, regardless of
  # which remote they track. Broader than a same-remote check on
  # purpose: when home-manager is embedded like this, system-manager/
  # NixOS already owns activation for every one of `hmUsers` (it is
  # what builds and switches the combined generation they are part
  # of), so a user-scope daemon independently re-activating
  # home-manager on its own schedule races that one generation no
  # matter whose remote it polls - two daemons touching the same
  # activation path is the conflict, not two daemons touching the same
  # git history.
  gitopsEnabledHmUsers = lib.filter (user: gitopsEnabledAt hmUsers.${user}) (lib.attrNames hmUsers);
in
{
  options.programs.xi.sources = lib.mkOption {
    type = config._xi.types.sources;
    default = { };
    description = ''
      System-scope config-repo sources.

      Writes `/etc/xi/sources.toml` and pre-creates `/var/lib/xi/sources`
      and `/var/lib/xi/state` at activation, so the directories exist
      before any `xi` command or gitops unit runs.

      This is the fourth rung of the precedence ladder: a CLI flag, an
      `XI_SOURCES_*` variable, or a project `.xi.toml [sources]` key all
      still override what is set here.

      Example:
        programs.xi.sources = {
          enable = true;
          remote = "git@github.com:you/nix-config.git";
          pollInterval = "5m";
        };
    '';
  };

  config = lib.mkIf (cfg.enable && cfg.sources.enable) {
    assertions = [
      {
        assertion =
          cfg.sources.requireSigned != true
          || cfg.sources.allowedSigners != null
          || cfg.sources.gpgPublicKeys != [ ];
        message = ''
          programs.xi.sources.requireSigned needs a trust root: set
          programs.xi.sources.allowedSigners to an SSH allowed_signers
          file, or programs.xi.sources.gpgPublicKeys to a non-empty list
          of GPG public keys. Verifying against an empty trust root is
          worse than not verifying, because it looks safe.
        '';
      }

      {
        assertion = cfg.sources.workingDir == null;
        message = ''
          programs.xi.sources.workingDir is user scope only, and this is
          the system-scope module. A system-wide option cannot name one
          user's editable checkout; the system sources dir is
          /var/lib/xi/sources and has no working dir of its own. Move
          the setting to home-manager's programs.xi.sources.workingDir.
        '';
      }

      {
        assertion = !cfg.sources.gitops.enable || gitopsEnabledHmUsers == [ ];
        message = ''
          programs.xi.sources.gitops.enable is true at system scope and
          at user scope for ${lib.concatStringsSep ", " gitopsEnabledHmUsers}
          (embedded home-manager on this same host). The gitops daemon
          can run at exactly one scope here: system-manager/NixOS already
          owns activation for every embedded user, so an embedded user's
          own daemon independently re-activating home-manager races that
          same generation regardless of which remote each scope tracks.
          Enable gitops at system scope only, or at exactly one embedded
          user's scope with system-scope gitops left off - never both.
        '';
      }
    ];

    environment.etc."xi/sources.toml".source = config.lib.mkSourcesFile {
      inherit pkgs;
      inherit (cfg) sources;
    };

    # root:xi-status, created at activation time, neither world-writable
    # nor world-readable. The top dir and the sources dir (a clone xi
    # trusts) are group-*read*-only, 0750: `xi system status`/`xi system
    # sources status` only ever read them, and gating that read behind
    # sudo made the read-only commands as privileged as `switch`/`build`.
    #
    # The state dir is group-*write*, 0770: `xi deploy`/`xi system switch`
    # run unprivileged and elevate internally only for the activation
    # itself (crates/xi/src/system/mod.rs refuses to even start as root),
    # so `record_activation`'s write of the new generation - bookkeeping
    # metadata, not the trusted source - happens back in the unprivileged
    # caller, after the elevated step returns. It is deliberately
    # best-effort (a failed write only warns, never fails the command -
    # see `record_activation`'s own doc comment) but should still
    # succeed on every normal run rather than silently degrade `xi
    # system status` to `Pending` forever.
    #
    # Every embedded home-manager user on this host (`hmUsers`, below) is
    # a member of `xi-status` by default; an operator can extend
    # `users.groups.xi-status.members` for anyone else who should be able
    # to run these without sudo.
    # The control socket gets its own directory one level down, and that
    # directory is group-read-only (0750) rather than group-write.
    # Write permission on a directory governs unlink and create, so a
    # socket sitting directly in the group-writable state dir could be
    # deleted and replaced by any `xi-status` member, who would then
    # receive whatever an operator believed it was sending to the
    # daemon. Group members still need to *reach* the socket (`xi push`
    # pauses the tick loop through it), hence 0750 and not 0700. The
    # daemon applies the same mode itself at startup; declaring it here
    # means the directory is already correct before anything starts, and
    # stays correct if the daemon never runs.
    systemd.tmpfiles.rules = [
      "d /var/lib/xi 0750 root xi-status -"
      "d /var/lib/xi/sources 0750 root xi-status -"
      "d /var/lib/xi/state 0770 root xi-status -"
      "d /var/lib/xi/state/control 0750 root xi-status -"
      # Remove the pre-move socket if an older xi left one behind: it
      # answers nobody now, but it sits in the group-writable parent
      # where a member could bind their own in its place and catch a
      # not-yet-upgraded client's traffic.
      "r /var/lib/xi/state/control.sock"
    ];

    users.groups.xi-status.members = lib.attrNames hmUsers;

    # The pull-GitOps loop (xi-sources-gitops). Unit name is fixed at
    # `xi-sources-daemon` - `xi_core::sources::log::SYSTEMD_UNIT` and
    # `xi sources log tail` both hard-code it to shell out to
    # `journalctl -u xi-sources-daemon`, so renaming this stanza's
    # attribute name would silently break that readout.
    systemd.services.xi-sources-daemon = lib.mkIf cfg.sources.gitops.enable {
      description = "xi sources gitops daemon (system scope)";
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      wantedBy = [ "multi-user.target" ];

      # Everything the daemon spawns by bare name: git + ssh (fetch),
      # xi (activate; it in turn runs nix), nix-env (profile
      # registration), sh (on_advance hooks), gpg/ssh-keygen (signature
      # verification). A NixOS system unit's default PATH has none of
      # these. finalPackage first so the daemon's `xi` is the wrapped
      # one (XI_CONFIG + tool PATH); cfg.package still provides the
      # fallback bins. cfg.nix.package, not config.nix.package: with
      # programs.xi.nix.wrapAlias the latter's bin/nix is the xi proxy,
      # which the daemon's own xi must not re-enter.
      path = [
        cfg.finalPackage
        cfg.package
        pkgs.git
        pkgs.openssh
        pkgs.bash
        pkgs.gnupg
        cfg.nix.package
      ];

      # The daemon execs `xi <verb> build` / `xi deploy --local` as this
      # unit's root user, and xi refuses to run as root under any
      # elevation strategy except `none` (has_elevation_status in
      # crates/xi-nixos/src/nixos.rs). `none` is also what keeps
      # sudo/doas out of this unit's process tree entirely.
      environment.XI_ELEVATION_STRATEGY = "none";

      serviceConfig = {
        ExecStart = "${lib.getExe' cfg.package "xi-sources-daemon"} --scope system";
        Restart = "on-failure";
        RestartSec = "10s";
        # A not-yet-cloned sources dir makes startup fail permanently until
        # the operator's first switch; back off instead of a 10s loop, but
        # never stop retrying, so the daemon self-heals after that switch.
        RestartSteps = 8;
        RestartMaxDelaySec = "10min";

        # The daemon currently logs plain fmt to stderr - its structured
        # `xi_sources_observability::journald` sink is not wired up yet
        # (see xi-sources-daemon's setup_logging). These directives pin
        # stdout/stderr to the journal explicitly (systemd's default via
        # DefaultStandardOutput, but that can be overridden host-wide) so
        # `journalctl -u xi-sources-daemon`, which `xi sources log tail`
        # shells out to, keeps working regardless.
        StandardOutput = "journal";
        StandardError = "journal";

        # Mild hardening only, deliberately: this unit's children run nix
        # builds against the local store and re-exec
        # switch-to-configuration, so mount-namespace options
        # (ProtectSystem/ProtectHome/PrivateTmp/ProtectKernel*) would hide
        # its /etc, /boot and sysctl writes from the host,
        # RestrictSUIDSGID would break /run/wrappers setuid creation, and
        # SystemCallArchitectures/LockPersonality would break i686 builds.
        # NNP is safe because the whole chain already runs as root with
        # elevation strategy `none` (no setuid exec anywhere).
        NoNewPrivileges = true;
        RestrictRealtime = true;
      };
    };
  };
}
