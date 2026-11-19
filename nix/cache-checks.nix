{
  self,
  lib,
  inputs,
  ...
}:
let
  repoRoot = ../.;

  cacheTypeModule = repoRoot + "/modules/shared/types/cache.nix";
  sourcesTypeModule = repoRoot + "/modules/shared/types/sources.nix";
  nixosHead = repoRoot + "/modules/nixos/cache.nix";
  homeManagerHead = repoRoot + "/modules/home-manager/cache.nix";

  # The renderer, reached directly rather than through nix-lib's
  # `nix-lib.lib.*` plumbing, exactly as `nix/sources-checks.nix` reaches
  # `mkSourcesFile`: it lets a fixture evaluate a single head instead of
  # dragging in the whole module tree.
  mkCacheNixSettings =
    (import (repoRoot + "/modules/shared/lib/cache-settings.nix") { inherit lib; })
    .nix-lib.lib.mkCacheNixSettings.fn;

  # Copied from nixpkgs' `nixos/modules/config/nix.nix`, the file both
  # NixOS and system-manager get `nix.settings` from. Copied rather than
  # referenced so a stub does not pull the whole NixOS option tree in;
  # the property under test is the merge, and it is the real one:
  # `either atom (listOf atom)` delegates to `listOf`'s merge as soon as
  # the first definition is a list, which is what makes two modules both
  # contributing to `extra-substituters` concatenate rather than clash.
  semanticConfType =
    let
      confAtom = lib.types.nullOr (
        lib.types.oneOf [
          lib.types.bool
          lib.types.int
          lib.types.float
          lib.types.str
          lib.types.path
          lib.types.package
        ]
      );
    in
    lib.types.attrsOf (lib.types.either confAtom (lib.types.listOf confAtom));

  # Minimal stand-ins for the host options the cache head writes into,
  # plus the `programs.xi.*` siblings it reads. Spelled as a module
  # function rather than a bare attrset because `programs.xi.sources`
  # has to be declared with the shared type, which only exists once
  # `modules/shared/types/sources.nix` has contributed it to `config`.
  cacheStub =
    { config, ... }:
    {
      options = {
        warnings = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [ ];
        };
        nix.settings = lib.mkOption {
          type = semanticConfType;
          default = { };
        };
        lib = lib.mkOption {
          type = lib.types.attrsOf lib.types.unspecified;
          default = { };
        };
        programs.xi.enable = lib.mkEnableOption "xi";
        # Freeform on the real heads (`pkgs.formats.toml`'s type); an
        # untyped attrs is enough here, because the only thing either
        # head does with it is look for a `cache` attribute.
        programs.xi.settings = lib.mkOption {
          type = lib.types.attrsOf lib.types.unspecified;
          default = { };
        };
        programs.xi.sources = lib.mkOption {
          type = config._xi.types.sources;
          default = { };
        };
      };
      config.lib = { inherit mkCacheNixSettings; };
    };

  evalHead =
    {
      head,
      modules ? [ ],
    }:
    lib.evalModules {
      modules = [
        cacheTypeModule
        sourcesTypeModule
        head
        cacheStub
      ]
      ++ modules;
    };

  systemWith =
    modules:
    (evalHead {
      head = nixosHead;
      inherit modules;
    }).config;

  userWith =
    modules:
    (evalHead {
      head = homeManagerHead;
      inherit modules;
    }).config;

  enabled = {
    programs.xi.enable = true;
  };

  oneTarget = {
    programs.xi.cache.targets.r2 = {
      pullUrl = "https://cache.example.com";
      pullPublicKey = "cache.example.com-1:abc=";
    };
  };

  # The one key `BUILTIN_ADVERTISED_KEYS`
  # (crates/xi-core/src/sources/cache_prestage.rs) waves through,
  # spelled here byte-identically so a drift on either side shows up as
  # a failing case rather than as a silent extra warning.
  nixosOrgKey = "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=";

  systemOne = systemWith [
    enabled
    oneTarget
  ];

  userOne = userWith [
    enabled
    oneTarget
  ];

  warnsAbout = config: needle: lib.any (w: lib.hasInfix needle w) config.warnings;

  cases = [
    # "Module renders the lists additively", first half: the lists carry
    # what was declared.
    {
      name = "system head renders pullUrl into nix.settings.extra-substituters";
      ok = systemOne.nix.settings.extra-substituters == [ "https://cache.example.com" ];
    }

    {
      name = "system head renders pullPublicKey into nix.settings.extra-trusted-public-keys";
      ok = systemOne.nix.settings.extra-trusted-public-keys == [ "cache.example.com-1:abc=" ];
    }

    # The `extra-` prefix is the whole reason the rendering is additive.
    # The unprefixed forms REPLACE the host's lists, so a case that only
    # checked "the URL is in there somewhere" would pass on the broken
    # spelling too.
    {
      name = "system head never assigns the replacing substituters/trusted-public-keys forms";
      ok = !(systemOne.nix.settings ? substituters) && !(systemOne.nix.settings ? trusted-public-keys);
    }

    # "Module renders the lists additively", second half: a second
    # module contributing to the same option keeps its entry.
    {
      name = "extra-substituters concatenates with another module's definition";
      ok =
        let
          merged = systemWith [
            enabled
            oneTarget
            { nix.settings.extra-substituters = [ "https://other.example" ]; }
          ];
        in
        lib.sort (a: b: a < b) merged.nix.settings.extra-substituters == [
          "https://cache.example.com"
          "https://other.example"
        ];
    }

    {
      name = "extra-trusted-public-keys concatenates with another module's definition";
      ok =
        let
          merged = systemWith [
            enabled
            oneTarget
            { nix.settings.extra-trusted-public-keys = [ "other.example-1:def=" ]; }
          ];
        in
        lib.sort (a: b: a < b) merged.nix.settings.extra-trusted-public-keys == [
          "cache.example.com-1:abc="
          "other.example-1:def="
        ];
    }

    # An unconfigured host must not acquire an empty `extra-substituters`
    # line, which is what a flat `= [ ]` assignment would render.
    {
      name = "an unconfigured host assigns no nix.settings at all";
      ok = (systemWith [ enabled ]).nix.settings == { };
    }

    {
      name = "a disabled xi assigns no nix.settings at all";
      ok = (systemWith [ oneTarget ]).nix.settings == { };
    }

    # xi-23ug: `cachePrestage.enable` was declared and unread. It is the
    # declarative flavour's half of the same switch, so turning it off
    # has to suppress this rendering too.
    {
      name = "cachePrestage.enable = false renders nothing and says nothing";
      ok =
        let
          off = systemWith [
            enabled
            oneTarget
            { programs.xi.sources.cachePrestage.enable = false; }
          ];
        in
        off.nix.settings == { } && off.warnings == [ ];
    }

    # xi-wsb2: `trustDeclaredKeys` was declared and unread too.
    {
      name = "a declared key is reported as unchecked while trustDeclaredKeys is off";
      ok = warnsAbout systemOne "without checking" && warnsAbout systemOne "cache.example.com-1:abc=";
    }

    {
      name = "trustDeclaredKeys = true accepts the declaration and stops saying it";
      ok =
        let
          trusting = systemWith [
            enabled
            oneTarget
            { programs.xi.sources.cachePrestage.trustDeclaredKeys = true; }
          ];
        in
        !(warnsAbout trusting "without checking")
        && trusting.nix.settings.extra-trusted-public-keys == [ "cache.example.com-1:abc=" ];
    }

    # Mirrors `BUILTIN_ADVERTISED_KEYS`'s own rationale: warning about
    # the key every Nix already trusts would teach the operator to turn
    # the guard off, which is the opposite of what it is for.
    {
      name = "cache.nixos.org's builtin key is not reported as unchecked";
      ok =
        let
          builtinOnly = systemWith [
            enabled
            {
              programs.xi.cache.targets.nixos-org = {
                pullUrl = "https://cache.nixos.org";
                pullPublicKey = nixosOrgKey;
              };
            }
          ];
        in
        !(warnsAbout builtinOnly "without checking")
        && builtinOnly.nix.settings.extra-trusted-public-keys == [ nixosOrgKey ];
    }

    {
      name = "a substituter declared with no key is named, not silently useless";
      ok =
        let
          keyless = systemWith [
            enabled
            { programs.xi.cache.targets.r2.pullUrl = "https://cache.example.com"; }
          ];
        in
        warnsAbout keyless "no pullPublicKey"
        && keyless.nix.settings.extra-substituters == [ "https://cache.example.com" ]
        && !(keyless.nix.settings ? extra-trusted-public-keys);
    }

    {
      name = "fromSettings folds a [cache.*] target that carries a pull_url";
      ok =
        let
          folded = systemWith [
            enabled
            {
              programs.xi.cache.fromSettings = true;
              programs.xi.settings.cache.r2 = {
                pull_url = "https://cache.example.com";
                pull_public_key = "cache.example.com-1:abc=";
              };
            }
          ];
        in
        folded.nix.settings.extra-substituters == [ "https://cache.example.com" ]
        && folded.nix.settings.extra-trusted-public-keys == [ "cache.example.com-1:abc=" ];
    }

    # The push-only target from the proposal's own reproduction. It
    # contributes nothing here on purpose; `xi cache doctor` is what
    # names it, because a module warning would fire on every eval for a
    # cache the operator may legitimately only ever push to.
    {
      name = "fromSettings ignores a push-only [cache.*] target";
      ok =
        (systemWith [
          enabled
          {
            programs.xi.cache.fromSettings = true;
            programs.xi.settings.cache.r2 = {
              bucket = "xi-cache";
              credentials = "r2";
            };
          }
        ]).nix.settings == { };
    }

    {
      name = "fromSettings off reads programs.xi.settings.cache not at all";
      ok =
        (systemWith [
          enabled
          { programs.xi.settings.cache.r2.pull_url = "https://cache.example.com"; }
        ]).nix.settings == { };
    }

    {
      name = "an explicit target wins over the same name folded from settings";
      ok =
        (systemWith [
          enabled
          oneTarget
          {
            programs.xi.cache.fromSettings = true;
            programs.xi.settings.cache.r2.pull_url = "https://bucket.example.invalid";
          }
        ]).nix.settings.extra-substituters == [ "https://cache.example.com" ];
    }

    # "home-manager head renders the lists". Required, not a nicety: a
    # standalone-home-manager user on a non-NixOS host has no other
    # non-root route.
    {
      name = "home-manager head renders the user-scope nix settings";
      ok =
        userOne.nix.settings.extra-substituters == [ "https://cache.example.com" ]
        && userOne.nix.settings.extra-trusted-public-keys == [ "cache.example.com-1:abc=" ];
    }

    {
      name = "home-manager head is gated by programs.xi.enable like the system one";
      ok = (userWith [ oneTarget ]).nix.settings == { };
    }

    # Scope-aware remedy: the user-scope head must never send a no-root
    # operator at a system-scope verb.
    {
      name = "each head's remedy names its own scope's prestage verb";
      ok =
        warnsAbout systemOne "xi system sources cache prestage"
        && warnsAbout userOne "xi home sources cache prestage"
        && !(warnsAbout userOne "xi system sources cache prestage");
    }
  ];

  broken = lib.filter (case: !case.ok) cases;

  # ---------------------------------------------------------------------
  # The reduced option surface
  # ---------------------------------------------------------------------

  # Same fixture shape as `xi-sources-nixos-module-system-manager-clash`
  # in `nix/sources-checks.nix`, for the same reason: a real
  # system-manager host configuration is not an input of this flake, so
  # the surface is reproduced from the module classes that are. What
  # this check adds over that one is a `programs.xi.cache` config that
  # actually forces the two option paths `modules/nixos/cache.nix`
  # assigns into, so a future head reaching for a path system-manager
  # does not declare fails here rather than in a consumer's evaluation.
  #
  # `nix.settings` and `warnings` are the real paths with the real
  # types: system-manager imports nixpkgs' `config/nix.nix` for the
  # first and declares the second itself, right beside `assertions`.
  surfaceStub = {
    options = {
      assertions = lib.mkOption {
        type = lib.types.listOf lib.types.unspecified;
        default = [ ];
      };
      warnings = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ ];
      };
      nix.settings = lib.mkOption {
        type = semanticConfType;
        default = { };
      };
      nix.package = lib.mkOption {
        type = lib.types.unspecified;
        default = null;
      };
      environment.etc = lib.mkOption {
        type = lib.types.attrsOf (lib.types.attrsOf lib.types.unspecified);
        default = { };
      };
      environment.systemPackages = lib.mkOption {
        type = lib.types.listOf lib.types.unspecified;
        default = [ ];
      };
      systemd.tmpfiles.rules = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ ];
      };
      systemd.services = lib.mkOption {
        type = lib.types.attrsOf lib.types.unspecified;
        default = { };
      };
      users.groups = lib.mkOption {
        type = lib.types.attrsOf (lib.types.attrsOf lib.types.unspecified);
        default = { };
      };
    };
  };
in
{
  perSystem =
    { pkgs, ... }:
    let
      surfaceEval = lib.evalModules {
        specialArgs = {
          inherit pkgs;
        };
        modules = [
          inputs.nix-lib.systemManagerModules.default
          surfaceStub
          self.nixosModules.sources
          {
            programs.xi.enable = true;
            programs.xi.sources.enable = true;
            programs.xi.cache.targets.r2 = {
              pullUrl = "https://cache.example.com";
              pullPublicKey = "cache.example.com-1:abc=";
            };
          }
        ];
      };

      # Forces the option *paths* the cache head assigns into, plus the
      # ones its module neighbours touch, without `deepSeq`-ing
      # `environment.systemPackages`'s elements: those are real
      # derivations (xi's own build) and walking a full stdenv tree hits
      # Nix's max call depth. A module-merge error - an undeclared
      # option path, or a declaration clash - surfaces from forcing the
      # path itself, not from walking a package's internals.
      surfaceSucceeds =
        (builtins.tryEval (
          builtins.deepSeq {
            inherit (surfaceEval.config) assertions warnings;
            nixSettings = surfaceEval.config.nix.settings;
            etcNames = builtins.attrNames surfaceEval.config.environment.etc;
            systemPackagesLength = builtins.length surfaceEval.config.environment.systemPackages;
            serviceNames = builtins.attrNames surfaceEval.config.systemd.services;
          } true
        )).success;

      # A pass is only meaningful if the settings actually arrived: a
      # fixture that evaluated cleanly because the head contributed
      # nothing would be a vacuous success.
      surfaceRenders =
        surfaceEval.config.nix.settings.extra-substituters == [ "https://cache.example.com" ];
    in
    {
      checks = {
        # 7.4 / 7.7: both heads' rendering, evaluated against stubs.
        xi-cache-module-fixtures =
          pkgs.runCommand "xi-cache-module-fixtures"
            {
              brokenCases = lib.concatMapStringsSep "\n" (case: case.name) broken;
              caseCount = toString (builtins.length cases);
            }
            ''
              if [ -n "$brokenCases" ]; then
                echo "programs.xi.cache module fixtures failed:" >&2
                printf '%s\n' "$brokenCases" | sed 's/^/  - /' >&2
                exit 1
              fi

              echo "$caseCount programs.xi.cache cases passed" > "$out"
            '';

        # 7.5: the system head evaluates under a reduced option surface,
        # assigning into nothing system-manager does not declare.
        xi-cache-system-manager-surface =
          pkgs.runCommand "xi-cache-system-manager-surface"
            {
              succeeds = builtins.toJSON surfaceSucceeds;
              renders = builtins.toJSON surfaceRenders;
            }
            ''
              if [ "$succeeds" != "true" ]; then
                echo "programs.xi.cache must evaluate against system-manager's reduced" >&2
                echo "option surface: the head may assign only into option paths" >&2
                echo "system-manager declares (nix.settings, warnings), and lib.mkIf" >&2
                echo "does not excuse an undeclared path - see" >&2
                echo "openspec/changes/xi-nixos-module-system-manager-clash" >&2
                exit 1
              fi

              if [ "$renders" != "true" ]; then
                echo "the reduced-surface fixture evaluated but rendered nothing, so it" >&2
                echo "proves nothing about the cache head - check the fixture config" >&2
                exit 1
              fi

              touch "$out"
            '';
      };
    };
}
