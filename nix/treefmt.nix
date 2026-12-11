{
  ...
}:
{
  perSystem =
    { pkgs, ... }:
    {
      treefmt = {
        projectRootFile = "flake.nix";

        # A FIXTURE'S VALUE IS THAT IT IS BYTE-EXACT, so no formatter may
        # touch one. Three of the formatters below rewrote test data and
        # cost five red tests (bead `xi-nrwd.17`):
        #
        #   `typos` corrected the DELIBERATE typo `build` to `build` in
        #   three `typo.err` fixtures, making them describe a command that
        #   exists, and clipped the `t` from `format` in an insta snapshot
        #   where it was a word truncated by an elision marker rather than
        #   a misspelling.
        #
        #   `deadnix` removed `self` from `outputs = { self }:` in
        #   `crates/xi-repl/tests/fixtures/mini-flake/flake.nix`. It cannot
        #   see that Nix calls `outputs` with a named attrset, so a used
        #   argument looked dead. Three xi-develop daemon tests died with
        #   "function 'outputs' called with unexpected argument 'self'".
        #
        #   `nixfmt` rewrapped that same fixture's lists, which is harmless
        #   on its own and still churn in a file nobody reads for style.
        #
        # The goals are incompatible by construction: a fixture is valuable
        # because its bytes do not move, and a formatter's job is to move
        # bytes. So the exclusion is global rather than per-formatter: a
        # formatter added later inherits it instead of rediscovering this.
        #
        # `lab/*/` is the same argument one directory up. The lab is a
        # research corpus, not source (`lab/nix-error-dx/README.md`: "it is
        # the research artifact, not a build product"), and bead `xi-yex5`
        # caught two formatters damaging it:
        #
        #   `nixfmt` cannot parse `flake/cases/eval/e01-syntax-error.nix`
        #   and failed the whole check on it. That file is a flake
        #   "engineered to break", and what the committed corpus records
        #   about it is a line and column, so its bytes may not move.
        #
        #   `typos` read the tail of a seven-character git short SHA as a
        #   misspelling and lengthened it to eight. It reports eleven such
        #   lines, all of them in the one file that carries that SHA,
        #   `design/xi-design-system.html`, moving a column in an artifact
        #   whose entire subject is where columns land. (It did the same to
        #   this comment when the SHA was quoted here, which is why it is
        #   described rather than written.) `deno` separately reflowed that
        #   same file from 4924 lines to 10520.
        #
        # The globs are directory-shaped, so what stays formatted in the
        # lab is only what sits at a project's root: `README.md` and
        # `ANALYSIS.md`, read for their words rather than their bytes.
        # `design/README.md` is prose too and is excluded all the same,
        # because it shares a directory with the artifacts whose bytes may
        # not move.
        #
        # These excludes bind treefmt only. treefmt hands each formatter an
        # explicit file list, but `just check` and `just fix` run `deno fmt`
        # over the whole tree, and that traversal reads `fmt.exclude` in
        # deno.json instead. Keep the two lists in step; nix/checks.nix's
        # `deno-fmt-excludes` check fails when they are not.
        settings.global.excludes = [
          "crates/*/tests/corpus/**"
          "crates/*/tests/corpus-*/**"
          # The GOLDEN models, which are the other half of a corpus and
          # were missing here while the corpus itself was protected -
          # so `typos --write-changes` "corrected" `bindAdress` in a
          # recorded model while the recording kept the misspelling,
          # and the pair stopped matching. That spelling is not a typo
          # to fix: it is why the attribute in that capture is MISSING,
          # which is the whole subject of the fixture. Bead xi-ktjl's
          # sibling, found with the workspace at one failing test.
          "crates/*/tests/golden/**"
          "crates/*/tests/keep-going/**"
          "crates/*/tests/snapshots/**"
          "crates/*/tests/fixtures/**"
          "lab/*/harness/**"
          "lab/*/flake/**"
          "lab/*/design/**"
          "lab/*/logs/**"
          # A spike's recorded evidence, for the same reason as the
          # golden models above. `spike-rustfs/evidence.log` is a
          # verbatim VM boot capture, and `typos --write-changes`
          # rewrites iPXE's own `PnP` to `OnP` in two of its lines -
          # measured on a copy, 2 occurrences to 0. Only the recording
          # is excluded; the spike's `.nix` files are code and stay
          # formatted.
          "spike-*/*.log"
        ];

        programs = {
          # Nix
          nixfmt.enable = true;
          deadnix.enable = true;

          # Rust
          rustfmt = {
            enable = true;
            edition = "2024";
            # .rustfmt.toml sets `unstable_features = true` and four
            # options that only nightly honours (struct field alignment,
            # import layout, comment wrapping, string formatting). Stable
            # rustfmt ignores them and reformats every file the devshell
            # just formatted, so the two formatters would fight over most
            # of the tree and `treefmt --check` could never agree with
            # `just check`. Same binary as nix/devShells.nix's RUSTFMT.
            package = pkgs.rustfmt.override { asNightly = true; };
          };

          # TOML
          taplo.enable = true;

          # Markdown
          deno.enable = true;

          # Spell checker
          typos.enable = true;

          # Shell scripts
          shellcheck.enable = true;
          shfmt.enable = true;
        };
      };
    };
}
