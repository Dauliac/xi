# Design

## The seam

There is one, it already exists, and it is the whole reason this is cheap.

```
xi command  ->  NixCommand::new(CommandKind::_)  ->  find_real_nix_binary()  ->  exec
                crates/nix-command/src/lib.rs:59   crates/nix-command/src/lib.rs:298
```

`find_real_nix_binary()` reads `XI_NIX_BIN` first, then walks `$PATH` for a
`nix` that is not a `#!` script. `NixCommand::binary()`
(`crates/nix-command/src/lib.rs:476`) overrides it for a single invocation. All
13 `CommandKind` variants flow through the same constructor, so there is exactly
one place to route from.

`iets` selects classic mode (behave like `nix`) from `argv[0]`. An override
pointing at a file named `iets` gets its own CLI (`iets build`,
`iets
eval-jobs`) instead of nix compatibility, so the override MUST point at a
path whose basename is `nix`. The harness uses a symlink. This is the single
mechanical fact that makes or breaks the experiment.

## How to reproduce the measurement

`nix` on `$PATH` in this setup is xi's own alias wrapper, a `#!` script that
re-enters `xi build`. Timing `nix build ...` from a shell measures the wrapper
rejecting a flag, not an evaluation. Two consequences:

- Always measure through `./target/debug/xi` (or `xi nix -- ...`), never through
  a bare `nix` on `$PATH`.
- xi itself is unaffected: `find_real_nix_binary_uncached` skips `#!` scripts by
  reading the first two bytes (`crates/nix-command/src/lib.rs:331-343`).

The non-eval floor is obtained from `xi nix eval --expr 1 --impure`, which pays
process start, dynamic linking, daemon socket connect and the protocol handshake
without touching a flake. Subtract it from any command to get the eval term.
Record whether the eval cache was enabled: `NIX_CONFIG='eval-cache = false'`
roughly doubled `xi vm list` here (98 ms to 214-290 ms).

## The iets surface, mapped onto xi's invocation shapes

Upstream surface this is written against: six native commands (`build`,
`eval-jobs`, `search`, `diff`, `prefetch`, `print-dev-env`), a classic mode
selected by `argv[0]` for `nix`, `nix-build`, `nix-shell` and `nix-instantiate`,
and a published non-support list (remote flake roots, import-from-derivation,
`nix flake lock`, `hg` fetching, `fetchClosure` with `toPath`, no local store).

Capability `specs/iets-backend-contract/spec.md` makes the two halves of this
table normative. The table itself lives here because it is a statement about an
external tool at one revision, not about xi.

May be routed to iets, subject to the probes in `tasks.md` section 2:

| xi invocation shape  | iets surface                |
| -------------------- | --------------------------- |
| `Build`              | native `build`              |
| `Eval`               | classic mode                |
| `PrintDevEnv`        | native `print-dev-env`      |
| `Flake` + `show`     | evaluation of flake outputs |
| `Flake` + `check`    | evaluation of checks        |
| `Flake` + `metadata` | flake metadata              |

MUST reach nix:

| xi invocation shape                  | why                                                         |
| ------------------------------------ | ----------------------------------------------------------- |
| `Flake` + `lock`, `Flake` + `update` | no `nix flake lock` upstream                                |
| `Flake` + `init`                     | template instantiation, not evaluation                      |
| `Repl`                               | no repl upstream                                            |
| `Fmt`, `Run`                         | not an upstream command                                     |
| `Copy`, `PathInfo`, `Store`          | store operations, no local store upstream                   |
| `Config`                             | effective settings must come from the client nix speaks for |
| `Shell`, `Develop`                   | spawns an interactive process, probe before routing         |

Three of iets's six native commands have no xi caller at all: see "What this
design withdraws" below.

## Alternatives considered

**A. Whole-process swap, `XI_NIX_BIN` only, no xi code.** The spike mechanism.
Lost on production use: it is all or nothing, and the operator cannot see which
binary served a given command. Adequate for measurement, inadequate to ship.

**B. Route by `CommandKind`.** One match arm sending `Eval`, `Build` and
`PrintDevEnv` to iets and everything else to nix. Chosen IF the numbers justify
adoption, because it is the smallest change that keeps `update` and `repl`
correct without relying on iets's own delegation.

**C. `nix-eval-jobs` instead of iets, for `ci` and `deploy` only.** This is the
serious competitor and it must be measured against iets, not assumed inferior.
The 3.3-5x four-worker number is the largest in the proposal and nix-eval-jobs
delivers parallel evaluation today, is not experimental, and is widely deployed.
What it loses: no speedup for single-eval commands (`os build`, `show`, `lib`),
so it cannot address the interactive case at all.

**D. Fix the command instead of the evaluator.** `xi vm list` spends a full
evaluation to discover that an attribute is absent
(`crates/xi-vm/src/manifest.rs:105`, returning `Ok(None)` via
`reports_attribute_absent`). Making that evaluation 1.6x faster still spends it;
not performing it reaches xi's 7 ms floor. This beats any evaluator swap for
this command and must be recorded as the better fix rather than hidden by a
global speedup.

**E. Lix.** Already modelled as a variant (`NixVariant`,
`crates/xi-core/src/util.rs:20-24`) with its own minimum version gate
(`crates/xi-core/src/checks.rs:70`). Lost on relevance: it makes no evaluation
speedup claim of this magnitude.

## What this design withdraws

**"`xi vm list` takes 8 s, so iets would make it about 5 s."** Killed by
measurement. Warm is 98 ms and eval-cache-off is 214-290 ms on this tree. The
reported 8 s did not reproduce and therefore was not shown to be
evaluation-bound at all; a cold page cache, an input re-fetch or a first-run
daemon connect all fit the observation equally well. Any projection onto an
unreproduced single observation is arithmetic, not evidence.

**"Baseline with a bare `nix build` from the shell."** Killed in the same run:
it returned in 38 ms, faster than `nix --version`, because it was the alias
wrapper printing a flag error.

**"Point `XI_NIX_BIN` at the iets binary."** Killed by iets's `argv[0]`
dispatch. The override must be a symlink named `nix`.

**"iets's `diff`, `prefetch` and `search` can replace xi's equivalents."**
Killed by the deletion test against what xi already uses: diffs go through the
`dix` crate (`crates/xi-diff`, `print_dix_diff`), search goes to the
search.nixos.org API plus an offline index (`crates/xi-search/src/online.rs`,
`offline.rs`), and command lookup goes to the system nix-index database
(`crates/xi-flake/src/locate.rs:269`). None of the three calls the nix CLI, so
three of iets's six native commands are irrelevant to this codebase.

## Gates the implementation must not trip

1. **No new abstraction, and route on the shape that already exists.**
   `XI_NIX_BIN` and `NixCommand::binary()` exist. A trait, a registry, a plugin
   system or a config subsystem for evaluator selection fails this gate. The
   permitted shape is a decision over the `(CommandKind, Option<subcommand>)`
   pair that `nix_command_shape` (`crates/xi/src/interface.rs:497`) already
   returns. `CommandKind` alone is NOT sufficient and an earlier revision of
   this gate said it was: the `Flake` variant covers `show`, `check`,
   `metadata`, `init`, `lock` and `update` alike, and iets implements some of
   those and none of the lock-writing ones. The code already carries that
   distinction, with the comment explaining why, at
   `crates/xi/src/interface.rs:494`. See capability
   `specs/iets-backend-contract/spec.md` for the per-shape table.
2. **Store-path identity.** An output realised through iets MUST land on the
   same store path as through nix. Cache matching
   (`crates/xi-core/src/cache_match.rs`) and the cache key logic key on those
   paths; a divergence is a correctness bug, not a performance result.
3. **No silent evaluator.** When a command is served by something other than
   nix, that MUST be discoverable in the output or the logs. A speedup the
   operator cannot attribute is unreviewable.
4. **Redaction holds across both binaries.** Nix invocation logging already
   redacts cache URLs and credentials. A second binary MUST route through the
   same redaction, not around it.
5. **Do not attribute daemon settings filtering to the evaluator.** An untrusted
   client's `--option` is dropped by the daemon, with the effective values
   visible through `CommandKind::Config` (`crates/xi-core/src/util.rs:688`). A
   nix-versus-iets delta caused by that is a measurement artefact.
6. **Measurement hygiene.** Every recorded number carries: eval cache on or off,
   warm or cold, the flake measured, and the host conditions. A number without
   them does not enter the decision record.
7. **No-go is a valid outcome.** The change is allowed to conclude that iets is
   not worth adopting, and that conclusion MUST be written down with the numbers
   that produced it rather than left as an abandoned branch.
