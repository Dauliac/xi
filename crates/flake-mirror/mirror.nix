{
  # The mechanism here is devour-flake's, by Sridhar Ratnakumar (srid):
  # <https://github.com/srid/devour-flake>. A wrapper flake with one input
  # named `flake` and a `packages.default` depending on every output of
  # that input, aimed with `--override-input flake <ref>`. xi fetched and
  # built srid's flake directly until this file replaced it, and the
  # replacement is the same idea rather than a different one.
  #
  # What changed is ownership, not design: the revision was pinned in a
  # Rust constant that `flake.lock` could not see and no update tooling
  # could reach, and fetching it made the documented `xi ci --offline`
  # impossible on a cold store. Vendoring fixes both. Where this file does
  # diverge, in the generated category list and in an input with no url at
  # all, the divergence is argued at the point it appears.
  #
  # The comment sits inside the braces rather than above them because
  # `tests/bdd_prepare_seam.rs` asserts the text is readable as a flake
  # from its first byte.
  description = "xi's consumer flake: one aggregate derivation over every buildable output of the flake it wraps";

  # NO URL, deliberately, and the absence is load-bearing twice over.
  #
  # MEASURED on Lix 2.95.2 and recorded in
  # `openspec/changes/xi-single-build-backend/design.md` under "What the
  # mirror does NOT need": an input declared with no url at all makes nix
  # write no lock file. So this flake needs no `flake.lock` beside it,
  # nothing has to notice when one goes stale, and the directory holding
  # this file can be read-only - which is what lets the packaged mirror be
  # a store path rather than a writable temporary directory.
  #
  # The second reason is that every OTHER input would need a url, and a url
  # is a fetch. `nixpkgs` is the one this flake would obviously want, for
  # `runCommand`; the aggregate below is written against `derivation` and
  # `builtins` alone so that it does not.
  inputs.flake = { };

  outputs =
    { flake, ... }:
    let
      # SPLICE POINT, and the only generated text in this file.
      #
      # `flake-mirror`'s generator replaces the line below VERBATIM, which
      # means the literal has to stay spelled exactly as nixfmt spells an
      # empty attrset binding at this indentation. A reformat that respells
      # it fails `tests/bdd_consumer_flake_text.rs` rather than silently
      # producing a mirror that depends on nothing, which is the failure
      # this comment exists to make impossible: an un-spliced mirror builds
      # successfully and builds nothing.
      #
      # It carries two fields:
      #   systems    - the systems this flake exposes `packages.<system>` for
      #   categories - one record per buildable output category, each with
      #                `name`, `perSystem`, `depth` and `path`
      generated = { };

      inherit (builtins)
        attrNames
        concatMap
        filter
        foldl'
        isAttrs
        ;

      # Reach `path` inside `entry`, yielding a one-element list when every
      # attribute along the way is there and the EMPTY list when one is not.
      #
      # Empty rather than an error on purpose. A flake is free to declare a
      # category whose entries are not shaped the way the category's kind
      # implies - a `nixosConfigurations` entry that is a function, say -
      # and an aggregate that threw on one of those would make a single odd
      # output fail the build of every other output in the flake.
      reach =
        path: entry:
        foldl' (
          acc: attr:
          concatMap (value: if isAttrs value && value ? ${attr} then [ value.${attr} ] else [ ]) acc
        ) [ entry ] path;

      # The attrset a category's entries live under, for one system, as a
      # list so that "the flake does not declare this category" and "the
      # flake does not declare it for this system" are the same empty.
      scopedOf =
        system: category:
        let
          top = flake.${category.name} or null;
        in
        if top == null then
          [ ]
        else if category.perSystem then
          (if top ? ${system} then [ top.${system} ] else [ ])
        else
          [ top ];

      # The entries of one category for one system.
      #
      # `depth` is what tells `formatter.<system>`, which IS the derivation,
      # apart from `packages.<system>`, which is an attrset OF them. The
      # taxonomy in `nix-flake-output` knows per-system from flat and does
      # not know this, so the generator supplies it.
      entriesOf =
        system: category:
        concatMap (
          scoped:
          if category.depth == "entry" then
            [ scoped ]
          else if isAttrs scoped then
            map (name: scoped.${name}) (attrNames scoped)
          else
            [ ]
        ) (scopedOf system category);

      # Every derivation one category contributes to one system's aggregate.
      drvsOf =
        system: category:
        let
          reached = concatMap (reach category.path) (entriesOf system category);
        in
        if category.perSystem then
          reached
        else
          # A FLAT category can name an output for a system this machine
          # cannot build - a `darwinConfigurations` entry read from an
          # x86_64-linux mirror is the ordinary case, not a pathological
          # one. Depending on it would fail every build on a derivation the
          # caller never asked for. Per-system categories need no filter
          # because the attribute key already did it.
          filter (drv: (drv.system or system) == system) reached;

      # One derivation per system, depending on every buildable output of
      # the wrapped flake for that system.
      #
      # MEASURED, in `measurement-eval-sharing-and-the-aggregate.md`: an
      # aggregate over ten leaves emits ELEVEN `actBuild` events, one per
      # leaf plus the aggregate, and reaches peak concurrency equal to
      # `max-jobs`. The aggregate costs neither reporting granularity nor
      # parallelism, and it is the only submission shape whose EVALUATION
      # cost does not grow with the number of outputs.
      aggregate =
        system:
        derivation {
          name = "flake-mirror";
          inherit system;
          # The build sandbox provides `/bin/sh`, which is why
          # `crates/xi-repl/tests/fixtures/mini-flake/flake.nix` builds the
          # same way. Using it is what keeps this flake free of a `nixpkgs`
          # input, and the absence of that input is what keeps the lock file
          # absent with it.
          builder = "/bin/sh";
          args = [
            "-c"
            "printf '%s\\n' $mirrored > $out"
          ];
          # Nix coerces a list of derivations to their store paths WITH
          # string context, and context is the dependency edge. Nothing ever
          # reads this file; the edges are the whole product.
          mirrored = concatMap (drvsOf system) generated.categories;
        };
    in
    {
      # `packages.<system>.default`, because the argv contract aims the
      # build at `#default` and nix resolves a bare `#default` through
      # `packages.<currentSystem>`. The contract lives in Rust, in
      # `src/invocation.rs`; this is its other half.
      packages = foldl' (
        acc: system:
        acc
        // {
          ${system}.default = aggregate system;
        }
      ) { } generated.systems;
    };
}
