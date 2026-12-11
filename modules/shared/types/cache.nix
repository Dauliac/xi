{ lib, ... }:
let
  # A pull URL and its key are plain `str`, not `path`/`package`: both
  # are public metadata that belongs in the closure, but the same rule
  # `modules/shared/types/sources.nix` states for secrets applies in
  # reverse here - a `path` option fed a path literal is copied into the
  # store, and a substituter URL is not a file on this host.
  target = lib.types.submodule {
    options = {
      pullUrl = lib.mkOption {
        type = lib.types.str;
        example = "https://cache.example.com";
        description = ''
          Substituter URL this host should pull from, rendered into
          `nix.settings.extra-substituters`.

          Required, with no default, because a target in *this* tree
          exists in order to be pulled from. A `[cache.<name>]` target
          that is configured for push only has no entry here; it is
          `xi cache doctor`'s job to say so, not this module's.

          Mirrors the `pull_url` key of xi's own
          `[cache.<name>]` table (`programs.xi.settings.cache.<name>`),
          spelled camelCase per nixpkgs convention.
        '';
      };

      pullPublicKey = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "cache.example.com-1:abc...=";
        description = ''
          Public half of the target's signing key, rendered into
          `nix.settings.extra-trusted-public-keys`.

          Left nullable rather than required so a cache whose paths are
          already covered by a key Nix trusts for other reasons can be
          declared without repeating it. A substituter declared with no
          trusted key is still reported, because Nix will refuse every
          path it serves while `require-sigs` is on, which looks exactly
          like the cache being empty.

          Mirrors the `pull_public_key` key of `[cache.<name>]`.
        '';
      };
    };
  };
in
{
  options._xi.types.cache = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = "Binary-cache pull submodule type (xi binary cache pull).";
  };

  # One definition shared by the nixos/system-manager head and the
  # home-manager head, for the same reason `_xi.types.sources` is
  # shared: the two surfaces differ only in WHICH `nix.conf` the
  # rendered settings land in (`/etc/nix` versus
  # `$XDG_CONFIG_HOME/nix`), never in which keys exist. A no-root user
  # whose `~/.config/nix/nix.conf` is store-managed has the
  # home-manager head as their only route, so the two trees drifting
  # would strand exactly the operator this capability exists for.
  #
  # This tree is NOT the same thing as `programs.xi.settings.cache.*`.
  # That one is xi's own `config.toml`: it tells `xi push`/`xi build`
  # where the bucket is, which credentials to use, and which key to
  # sign with, and it only ever reaches processes xi itself spawns. This
  # tree tells the *host* about the cache, so a plain `nix build`, the
  # daemon's own substitution during a switch, another user on the
  # machine, and every non-xi tool see it too. Conflating them is the
  # bug `xi-binary-cache-pull` was filed for: a target configured for
  # push was silently unusable for pull because the pull list only ever
  # existed as per-invocation CLI flags.
  config._xi.types.cache = lib.types.submodule {
    options = {
      targets = lib.mkOption {
        type = lib.types.attrsOf target;
        default = { };
        example = lib.literalExpression ''
          {
            r2.pullUrl = "https://cache.example.com";
            r2.pullPublicKey = "cache.example.com-1:abc...=";
          }
        '';
        description = ''
          Caches this host should pull from, keyed by the same name the
          `[cache.<name>]` table uses, so a target reads the same in
          both places.
        '';
      };

      fromSettings = lib.mkOption {
        type = lib.types.bool;
        default = false;
        example = true;
        description = ''
          Also fold every `programs.xi.settings.cache.<name>` entry that
          carries a `pull_url` into the rendered lists, so an operator
          who already declares the target for xi does not declare the
          same URL and key a second time under `targets`.

          Opt-in, not the default, deliberately: with it on, adding a
          `pull_url` to xi's own config would rewrite this host's
          `nix.conf` as a side effect, and an operator upgrading this
          module must not silently acquire a new substituter they did
          not ask the host to trust. `targets` above stays the explicit
          route; this is the one-line shortcut once the operator has
          decided the two should agree.

          An entry with no `pull_url` contributes nothing here. It is
          not dropped silently overall - `xi cache doctor` reports a
          push-only target as "pull not configured" - but a module
          warning would fire on every eval for a cache the operator may
          legitimately only ever push to.
        '';
      };
    };
  };
}
