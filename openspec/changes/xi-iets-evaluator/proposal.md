# Proposal

## Why

`numtide/iets` is a Rust re-implementation of the Nix client that claims
1.5-1.8x faster evaluation on one core and 3.3-5x on four workers. xi is a Nix
front end whose every command pays an evaluation, so the question is whether
adopting it is worth the correctness risk.

This change exists to answer that with measurements instead of a README. The
analysis below is measured on this tree; the iets factors are NOT, and nothing
here authorises a migration.

**1. The swap seam already exists and costs nothing to try.** `nix-command`
resolves the nix binary exactly once, in `find_real_nix_binary()`
(`crates/nix-command/src/lib.rs:298`), which honours an `XI_NIX_BIN` override,
and `NixCommand::binary()` (`crates/nix-command/src/lib.rs:476`) overrides it
per command. Every nix call in the workspace is constructed through
`NixCommand::new(CommandKind::_)` over 13 kinds
(`crates/nix-command/src/lib.rs:59-73`). The only nix-adjacent process built
outside that type is `nix-locate` (`crates/xi-flake/src/locate.rs:269`). So a
whole-process swap needs zero xi code. Per-command routing needs one decision
keyed on the `(CommandKind, Option<subcommand>)` pair that `nix_command_shape`
(`crates/xi/src/interface.rs:497`) already returns: the `Flake` kind alone
cannot express that `show` may route while `update` must not.

**2. The benefit is bounded by evaluation share, and the floor is 52 ms.**
Measured on this worktree with the debug binary, warm:

| probe                                                        | wall clock |
| ------------------------------------------------------------ | ---------- |
| `xi --version` (xi's own code)                               | 7 ms       |
| `xi nix eval --expr 1 --impure` (xi + nix startup, no flake) | 52 ms      |
| `xi vm list`                                                 | 98 ms      |
| `xi lib`                                                     | 246 ms     |
| `xi show --json`                                             | 848 ms     |

Everything above 52 ms is evaluation, so the projection is Amdahl, not the
headline factor: `speedup = total / (52 + eval / factor)`.

| command          | eval share   | at 1.5x | at 1.8x |
| ---------------- | ------------ | ------- | ------- |
| `xi vm list`     | 46 ms (47%)  | 1.18x   | 1.26x   |
| `xi lib`         | 194 ms (79%) | 1.36x   | 1.54x   |
| `xi show --json` | 796 ms (94%) | 1.45x   | 1.72x   |

**3. Evaluation is in-process in both daemon and local store modes**, so the 52
ms floor, the store round trips, the lock verification and the build time are
untouched by any evaluator. iets itself has no local store and sends builds to a
daemon or remote builder, which confirms it changes the eval term only.

**4. Four commands cannot migrate at all.** iets implements no `nix flake lock`,
so `xi update` (`crates/xi-flake/src/lib.rs:1004`) and the lock-check step of
`xi ci` (`crates/xi-flake/src/ci.rs:58`) have no backend. It has no repl, so
`xi repl` and the three `<scope> repl` verbs have none either. Remote flake
roots such as `github:owner/repo#attr` are unsupported, which reaches any
user-supplied installable and `--override-input`.

**5. The highest-value target is not the one with the best ratio.** `xi ci`
evaluates every output across every system (`crates/xi-flake/src/ci.rs:215`) and
`xi deploy` evaluates once per host (`crates/xi-deploy/src/push/engine.rs:385`).
Those are the only commands shaped to collect the four-worker number; every
other command is a single eval on the single-core path.

## What Changes

- Add a reproducible A/B harness that runs identical xi invocations against real
  nix and against iets, and records host conditions alongside the numbers.
- Measure the eval share of the commands that matter on a real NixOS
  configuration, not on this repo's flake.
- Verify the five correctness risks that would make the speedup irrelevant:
  `--impure`, IFD, remote flake roots, settings filtering under the daemon, and
  store-path identity of the outputs.
- Produce a go or no-go recommendation with a decision record either way.
- IF and ONLY IF the measurements justify it, route by invocation shape so that
  `Eval`, `Build` and `PrintDevEnv` can reach iets while every other kind stays
  on nix.

## Non-Goals

- **Making iets the default.** Its own README calls it experimental and
  substantially LLM-generated. Any adoption is opt-in, behind an explicit
  setting, with nix as the fallback.
- **A new abstraction for evaluator selection.** `XI_NIX_BIN` and
  `NixCommand::binary()` already exist. If routing is added it is one decision
  over the invocation shape xi already computes, not a trait, a registry or a
  config subsystem.
- **Reimplementing or vendoring any part of iets.** It is an external binary
  resolved at runtime, like nix.
- **Migrating `update`, `repl`, or the `<scope> repl` verbs.** No backend
  exists. They stay on nix permanently, not as a deferred task.
- **Speeding up builds, copies, substitution or lock verification.** No
  evaluator change touches those, and claiming otherwise is the specific error
  this proposal is written to prevent.
- **Replacing `nix-locate`.** `xi run` locate mode resolves through the system
  nix-index database and is out of scope.
