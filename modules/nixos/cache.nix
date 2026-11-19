{
  config,
  lib,
  ...
}:
let
  cfg = config.programs.xi;

  # `settingsCache` is a thunk until `cache.fromSettings` forces it, so
  # the default path (`fromSettings = false`) never reads
  # `programs.xi.settings` at all. That matters: `modules/nixos/package.nix` also writes into
  # `programs.xi.settings`, and pulling that option through a condition
  # on this module's own `config` section would couple two heads that
  # have no reason to know about each other.
  rendered = config.lib.mkCacheNixSettings {
    cache = cfg.cache;
    inherit (cfg.sources) cachePrestage;
    settingsCache = cfg.settings.cache or { };
    scope = "system";
  };
in
{
  options.programs.xi.cache = lib.mkOption {
    type = config._xi.types.cache;
    default = { };
    description = ''
      System-scope binary caches this host pulls from.

      Renders `nix.settings.extra-substituters` and
      `nix.settings.extra-trusted-public-keys`. The `extra-` prefix is
      load-bearing: Nix APPENDS those to the lists it already has, so
      declaring a cache here never silently drops `cache.nixos.org` or
      anything another module contributed.

      This is the declarative flavour of `xi system sources cache
      prestage`. On a host whose `/etc/nix/nix.conf` is a store symlink
      - NixOS, nix-darwin, system-manager - that verb refuses to write
      and names this option instead, because replacing the symlink with
      a regular file would take `nix.conf` out of declarative
      management and the next switch would revert the prestage.

      Note for a system-manager host specifically: system-manager
      defaults `nix.enable` to false, and with it false nothing renders
      `/etc/nix/nix.conf` at all, so these settings are declared and
      inert. Set `nix.enable = true` there as well.

      Example:
        programs.xi.cache.targets.r2 = {
          pullUrl = "https://cache.example.com";
          pullPublicKey = "cache.example.com-1:abc...=";
        };
    '';
  };

  # Three separate `mkIf`s rather than one block, so an unconfigured
  # host assigns nothing at all: `extra-substituters = [ ]` would still
  # render an empty `extra-substituters =` line into `nix.conf` and put
  # xi's name on a file it had no reason to touch.
  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      (lib.mkIf (rendered.substituters != [ ]) {
        nix.settings.extra-substituters = rendered.substituters;
      })

      (lib.mkIf (rendered.trustedPublicKeys != [ ]) {
        nix.settings.extra-trusted-public-keys = rendered.trustedPublicKeys;
      })

      # `warnings`, not `assertions`: both are declared by the same
      # nixpkgs module (`nixos/modules/misc/assertions.nix`) and
      # system-manager declares both itself, so this is no wider an
      # option surface than `sources.nix` already assigns into. An
      # unverified or key-less cache is a degraded config, not a broken
      # one, and failing the whole evaluation over it would strand the
      # operator this capability exists to unblock.
      (lib.mkIf (rendered.warnings != [ ]) {
        warnings = rendered.warnings;
      })
    ]
  );
}
