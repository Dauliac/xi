{ lib, ... }:
let
  # The one key the declared-key guard waves through without a check,
  # kept byte-identical to `BUILTIN_ADVERTISED_KEYS` in
  # `crates/xi-core/src/sources/cache_prestage.rs`. Same rationale as
  # there: Nix compiles this key into every build as a default
  # `trusted-public-keys` entry, so naming it grants no trust the
  # machine did not already have, and warning about it would train the
  # operator to reach for `trustDeclaredKeys` - the opposite of what
  # the guard is for.
  builtinAdvertisedKeys = [
    "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
  ];
in
{
  nix-lib.lib.mkCacheNixSettings = {
    type = lib.types.raw;
    fn =
      {
        cache,
        cachePrestage,
        settingsCache ? { },
        scope,
      }:
      let
        # `programs.xi.settings` is a freeform TOML type, so nothing has
        # type-checked the shape of a `[cache.<name>]` entry at this
        # point. Guarding on `isAttrs` is what keeps a typo like
        # `settings.cache = "r2"` an ignored declaration rather than an
        # eval error inside this renderer, where the message would name
        # neither the option nor the mistake.
        settingsTargets =
          lib.mapAttrs
            (_: entry: {
              pullUrl = entry.pull_url;
              pullPublicKey = entry.pull_public_key or null;
            })
            (lib.filterAttrs (_: entry: lib.isAttrs entry && (entry.pull_url or null) != null) settingsCache);

        # `targets` on the right so an explicit declaration wins over
        # the same name folded in from `settings.cache`: the explicit
        # tree is the one the operator wrote for the host, and a host
        # may legitimately pull from a URL that differs from the one xi
        # pushes through (a CDN in front of the bucket, say).
        declared = lib.optionalAttrs cache.fromSettings settingsTargets // cache.targets;

        # Sorted by target name rather than left in attrset order so the
        # rendered list is stable across evaluations: `nix.conf` is
        # compared byte-for-byte by the imperative flavour's receipt
        # (`CacheReceipt`), and a list that reorders between two
        # otherwise identical configs would read as a change.
        names = lib.sort (a: b: a < b) (lib.attrNames declared);

        substituters = lib.unique (map (name: declared.${name}.pullUrl) names);
        trustedPublicKeys = lib.unique (
          lib.filter (key: key != null) (map (name: declared.${name}.pullPublicKey) names)
        );

        unverified = lib.filter (key: !(lib.elem key builtinAdvertisedKeys)) trustedPublicKeys;
        keyless = lib.filter (name: declared.${name}.pullPublicKey == null) names;

        prestageVerb = "xi ${scope} sources cache prestage";

        # The declared-key guard, as much of it as a pure evaluation can
        # run. `cache_prestage::Prestage::guard_keys` refuses an
        # unverified key outright and only warns when
        # `--trust-declared-keys` waves it through; here the polarity is
        # inverted, and that is not an oversight. Nix evaluation has no
        # network, so there is no `KeyAdvertiser` to ask and therefore no
        # verifying branch to refuse from: refusing by default would
        # make every key declaration an eval error and leave the
        # no-root operator with no route at all. So the key renders, and
        # `trustDeclaredKeys` is how the operator records that they
        # accepted their own declaration as the trust root.
        unverifiedWarning = lib.optional (!cachePrestage.trustDeclaredKeys && unverified != [ ]) ''
          programs.xi.cache renders declared public keys into
          nix.settings.extra-trusted-public-keys without checking any of them
          against its substituter: ${lib.concatStringsSep ", " unverified}. A Nix
          evaluation is pure, so it cannot do the HTTPS fingerprint fetch
          `${prestageVerb}` does through its KeyAdvertiser - the declaration
          itself is the only trust root available here. Run `${prestageVerb}` to
          have the keys checked against their caches, or set
          programs.xi.sources.cachePrestage.trustDeclaredKeys = true to record
          that you accept the declaration as the trust root and silence this.
        '';

        # A substituter with no trusted key is the exact failure the
        # proposal's reproduction hit from the other side: the cache is
        # configured, the daemon can reach it, and every path it serves
        # is still refused. Saying so at eval time is cheaper than
        # discovering it as a from-source rebuild.
        keylessWarnings = map (name: ''
          programs.xi.cache.targets.${name} declares pullUrl
          ${declared.${name}.pullUrl} but no pullPublicKey, so the substituter
          is added with nothing in nix.settings.extra-trusted-public-keys to
          accept what it serves. While require-sigs is on, every path from it is
          refused, which reads exactly like the cache being empty. Set
          programs.xi.cache.targets.${name}.pullPublicKey - `nix key
          convert-secret-to-public` prints it from the target's signing secret -
          or drop the target. `xi cache doctor` reports the same gap.
        '') keyless;
      in
      # `cachePrestage.enable` is the declarative flavour's half of the
      # same switch the imperative flavour reads: on a host whose
      # `nix.conf` is store-managed, this rendering IS the prestage, so
      # turning it off has to mean "do not teach this host about the
      # declared caches" at both flavours or the option would lie at
      # one of them. Off means a silent, empty render, not a warning:
      # an operator who turned it off does not need to be told on every
      # eval that it is off.
      if cachePrestage.enable then
        {
          inherit substituters trustedPublicKeys;
          warnings = unverifiedWarning ++ keylessWarnings;
        }
      else
        {
          substituters = [ ];
          trustedPublicKeys = [ ];
          warnings = [ ];
        };
    description = ''
      Render a scope's nix.settings.extra-substituters and
      extra-trusted-public-keys from a programs.xi.cache tree.
    '';
  };
}
