{
  config,
  lib,
  ...
}:
let
  cfg = config.programs.xi;

  # Same renderer as the system head, so the two scopes cannot drift in
  # which keys they accept or in what they warn about. See
  # `modules/nixos/cache.nix` for why `settingsCache` is passed as a
  # thunk rather than read here.
  rendered = config.lib.mkCacheNixSettings {
    cache = cfg.cache;
    inherit (cfg.sources) cachePrestage;
    settingsCache = cfg.settings.cache or { };
    scope = "home";
  };
in
{
  options.programs.xi.cache = lib.mkOption {
    type = config._xi.types.cache;
    default = { };
    description = ''
      User-scope binary caches this user pulls from.

      Renders `nix.settings.extra-substituters` and
      `nix.settings.extra-trusted-public-keys`, which home-manager
      writes to `$XDG_CONFIG_HOME/nix/nix.conf` (usually
      `~/.config/nix/nix.conf`). The `extra-` prefix is load-bearing
      here too: Nix APPENDS to the lists it already has.

      Not a convenience duplicate of the system-scope option. A
      standalone-home-manager user on a non-NixOS host has an
      `/etc/nix` that is imperative but root-owned, and a
      `~/.config/nix/nix.conf` that home-manager's own `nix.settings`
      already store-symlinks through `xdg.configFile` - so both the
      privileged write and the unprivileged one are closed, and this
      option is their only route to a working pull. A remedy that names
      an `/etc/nix` edit as the only fix is wrong for exactly this
      operator.

      home-manager refuses to generate `nix.conf` at all unless
      `nix.package` is set ("A corresponding Nix package must be
      specified via `nix.package`"), so a standalone user declaring a
      cache here has to set that too. Called out here because the
      assertion names home-manager's own option and not this one, so it
      reads like an unrelated failure.

      Because `substituters` is a trusted Nix setting, a user-scope
      declaration only takes effect when the daemon trusts this user:
      the invoking user must be in `trusted-users`, or an administrator
      must list the cache in `trusted-substituters`. Declaring it here
      without one of those is config the daemon reads and ignores.

      Example:
        programs.xi.cache.targets.r2 = {
          pullUrl = "https://cache.example.com";
          pullPublicKey = "cache.example.com-1:abc...=";
        };
    '';
  };

  # Split the same way the system head splits it, and for the same
  # reason: an unconfigured user must not acquire an empty
  # `extra-substituters` line in a `nix.conf` home-manager would then
  # start managing on their behalf.
  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      (lib.mkIf (rendered.substituters != [ ]) {
        nix.settings.extra-substituters = rendered.substituters;
      })

      (lib.mkIf (rendered.trustedPublicKeys != [ ]) {
        nix.settings.extra-trusted-public-keys = rendered.trustedPublicKeys;
      })

      (lib.mkIf (rendered.warnings != [ ]) {
        warnings = rendered.warnings;
      })
    ]
  );
}
