# Spike: numtide/iets as xi's evaluator

Branch `spike/iets-evaluator`, worktree `~/.herdr/worktrees/xi/iets-spike`.
Harness: `spike-iets/ab.sh`. Nothing measured yet (no `iets` on this box).

## The integration point already exists

`nix-command` resolves the nix binary once, with an explicit override:

- `find_real_nix_binary()` honours `XI_NIX_BIN`
  (crates/nix-command/src/lib.rs:298)
- `NixCommand::binary()` overrides it per-command
  (crates/nix-command/src/lib.rs:476)
- every nix call in the workspace goes through
  `NixCommand::new(CommandKind::_)`, 13 kinds, no stray `Command::new("nix")`
  outside `nix-locate`

So a whole-process swap is `XI_NIX_BIN=<path to a file named nix>` and zero xi
code. The `nix` filename matters: iets picks classic mode from argv[0]. A path
named `iets` makes it use its own CLI (`iets build`, `iets eval-jobs`, ...)
instead of pretending to be nix, so the harness symlinks it.

Real adoption, if the numbers hold, is also small, but NOT a match on
`CommandKind`: that enum's `Flake` variant covers `show`, `check`, `metadata`,
`init`, `lock` and `update` alike, and iets implements some of those and none of
the lock-writing ones. xi already computes the finer key,
`(CommandKind, Option<subcommand>)`, in `nix_command_shape`
(`crates/xi/src/interface.rs:497`), with a comment at `:494` saying why. Route
on that. Still one decision, not a new abstraction.

## Per-command verdict

Benefit tracks one thing only: how much of the command's wall-clock is Nix
_evaluation_. iets claims 1.5-1.8x on one core, 3.3-5x on four, for NixOS
configs. Build and copy time is unchanged (iets has no local store; builds go to
the daemon anyway).

| Command                                                                      | Nix work                                                                                  | iets benefit                                                                                                                                              |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ci`                                                                         | `flake show --json` over all outputs, then one big `build` (ci.rs:215, 437)               | **Highest.** Widest eval in the tool, and `eval-jobs` is iets's parallel path. Caveat: the lock-check step (ci.rs:58) uses `nix flake lock`, unsupported. |
| `os build/switch/boot/test`                                                  | config eval + `build` (xi-nixos, xi-core/command.rs:1303)                                 | **High.** Exactly iets's benchmark shape.                                                                                                                 |
| `home build/switch`, `darwin build/switch`, `system build/switch`            | `Eval` probes + `build` (home.rs:384,440)                                                 | **High.** Same shape, smaller closures.                                                                                                                   |
| `deploy` (and the push engine)                                               | `Eval` + `Build` + `Copy` per host (push/engine.rs:385,409,546)                           | **High.** Fleet eval is N independent evals, which is where the 4-worker number comes from.                                                               |
| `check`                                                                      | `flake check` + `build` (lib.rs:422,464)                                                  | **High**, eval-bound by definition.                                                                                                                       |
| `show`                                                                       | `flake show` (lib.rs:875)                                                                 | **High**, pure eval, no build at all.                                                                                                                     |
| `lib`                                                                        | 3 `Eval` calls over lib attrs (flake_lib.rs:42,149,187)                                   | **High**, pure eval.                                                                                                                                      |
| `test`                                                                       | 4 `Eval` + 1 `Build` (test.rs:210,229,269,381,887)                                        | **High.**                                                                                                                                                 |
| `doctor`                                                                     | `Eval` + `flake metadata` (doctor.rs:454,609)                                             | **Medium.** Eval-bound but small.                                                                                                                         |
| `develop` (+ daemon)                                                         | `PrintDevEnv`, `flake`, `build` (enter.rs:232,299,49; v3_handlers.rs:334)                 | **Medium-High.** iets implements `print-dev-env` natively and caches eval across invocations, which is the hot path the develop daemon exists to hide.    |
| `build`                                                                      | one `build` (lib.rs:259)                                                                  | **Medium.** Eval share depends on the target.                                                                                                             |
| `vm build/check`                                                             | `build` of the VM manifest (manifest.rs:107)                                              | **Medium**, eval of a NixOS config.                                                                                                                       |
| `agent context/outputs/devshell/manifest`                                    | reaches the eval paths above                                                              | **Medium**, inherited.                                                                                                                                    |
| `search`                                                                     | one `Eval` for local metadata; the rest is the search.nixos.org API and the offline index | **Low.** iets has `search`, xi does not use `nix search`.                                                                                                 |
| `run`                                                                        | `CommandKind::Run` (lib.rs:597)                                                           | **Low**, and often **blocked**: `nixpkgs#x` is a remote flake root.                                                                                       |
| `fmt`                                                                        | `build` + `nix fmt` (lib.rs:728,739)                                                      | **Low.** Formatter runtime dominates; `fmt` is not an iets command, classic mode delegates.                                                               |
| `os info`, `os rollback`                                                     | `path-info` (generations.rs:128,174)                                                      | **None.** Store query, no eval.                                                                                                                           |
| `repl`, `os/home/darwin repl`                                                | `CommandKind::Repl`                                                                       | **None / blocked.** No repl in iets.                                                                                                                      |
| `update`                                                                     | `nix flake update` (lib.rs:1004)                                                          | **Blocked.** iets does not implement `nix flake lock`.                                                                                                    |
| `init`                                                                       | `nix flake init` (lib.rs:968)                                                             | **None**, template copy.                                                                                                                                  |
| `cache *`, `clean *`, `auth`, `completions`, `help`, `* sources`, `* status` | none (`needs_nix()` is already false for several, interface.rs:339)                       | **None.**                                                                                                                                                 |
| `nix` (proxy)                                                                | passthrough                                                                               | **None.** Arbitrary user argv, keep real nix.                                                                                                             |

## Blockers to measure for, not around

1. **No remote flake roots.** `github:...` / `nixpkgs#...` are unsupported. xi
   does not hardcode any (the hits are tests, cache globs and override-input),
   but they arrive from user argv, `--override-input` and the cache config, so
   any such invocation must fall back to nix.
2. **`nix flake lock` missing.** Kills `update` outright and the lock-check step
   of `ci`.
3. **No IFD.** `ci` already has a `--no-ifd` switch, so the tool knows this
   hurts, but a user flake using IFD fails under iets regardless.
4. **`--impure`.** xi emits it (xi-core/src/args.rs:598,
   xi-flake/src/args.rs:105) and iets is pure-by-default. First thing to test.
5. **Classic-mode fallback is the safety net.** Called as `nix`, iets delegates
   what it cannot do to the real binary, so a wholesale swap degrades rather
   than breaks. That is what makes the `XI_NIX_BIN` experiment cheap.
6. **"LLM-ware", experimental, by the maintainer's own README.** Fine for an
   opt-in `XI_NIX_BIN`, not for a default.

## Next step

```sh
nix build github:numtide/iets
IETS_BIN=$PWD/result/bin/iets ./spike-iets/ab.sh
```

Then point `FLAKE` at a real NixOS config (`ci`, `os build`, `deploy` are the
three that decide whether this is worth wiring in).

## Measured eval fraction (this repo, debug xi, warm)

Non-eval floor is 52 ms per invocation: `xi --version` = 7 ms (xi's own code),
`xi nix eval --expr 1 --impure` = 52 ms (xi + nix process startup + daemon
connect, no flake). Everything above 52 ms is evaluation.

| command          | measured | eval share   | at 1.5x | at 1.8x |
| ---------------- | -------- | ------------ | ------- | ------- |
| `xi vm list`     | 98 ms    | 46 ms (47%)  | 1.18x   | 1.26x   |
| `xi lib`         | 246 ms   | 194 ms (79%) | 1.36x   | 1.54x   |
| `xi show --json` | 848 ms   | 796 ms (94%) | 1.45x   | 1.72x   |

Amdahl, not the headline factor: speedup = total / (52 + eval / factor). On a
real NixOS config the eval is seconds, the floor becomes noise, and the raw
factor is what you get. The 3.3-5x four-worker claim needs N independent evals,
so `ci` (all outputs, all systems) and `deploy` (one per host) are the only
commands positioned to collect it. Projecting 3.3x onto `show --json` here gives
~290 ms, about 2.9x.

Caveat: `nix` on PATH in this setup is xi's own alias wrapper (a `#!` script),
so timing a bare `nix build` from a shell measures the wrapper, not an eval.
`find_real_nix_binary` skips `#!` scripts, so xi itself is unaffected.
