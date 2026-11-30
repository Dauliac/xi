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
        # `a4960e6` then proved the list was drawn one directory too tight.
        # Only `lab/*/harness/**` was excluded, so all three formatters above
        # reached the lab's case files and its recorded logs, and all three
        # did it again (bead `xi-l9d4`):
        #
        #   `typos` turned `cfg.settings.bindAdress` into `bindAddress` in
        #   `eval/e04-missing-attribute.nix`. The attribute then RESOLVED, so
        #   the case could no longer produce the error it is named after, and
        #   the harness could never regenerate it. The eight recorded logs
        #   were corrected to match, leaving nix's own "Did you mean
        #   bindAddress?" line naming an attribute that exists.
        #
        #   `deadnix` removed `self` from `outputs = { self, vendored }:` in
        #   `cases/subflakes/bad-input/flake.nix` - the identical mistake it
        #   made on the xi-repl fixture above, in a second file - and `pkgs`
        #   from `cases/build/b11-wrong-system.nix`.
        #
        #   `nixfmt` rewrapped `cases/eval/e08-abort.nix` and the lab flake.
        #   Harmless to evaluate, and not harmless here: a `path:` flake is
        #   content-addressed, so moving a byte anywhere under `flake/`
        #   changes the store hash that every recorded log quotes.
        #
        # `_typos.toml` argues against path excludes because one would also
        # stop rustfmt reaching the same files. That objection does not apply
        # below: there is no Rust under `lab/*/flake` or `lab/*/logs`, so the
        # path is the right instrument there and a per-word exception is not.
        settings.global.excludes = [
          "crates/*/tests/corpus/**"
          "crates/*/tests/corpus-*/**"
          "crates/*/tests/snapshots/**"
          "crates/*/tests/fixtures/**"
          "lab/*/harness/**"
          # Deliberately-broken Nix: every case file IS a failure mode.
          "lab/*/flake/**"
          # Verbatim captures, and the source of `crates/*/tests/corpus`.
          "lab/*/logs/**"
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
