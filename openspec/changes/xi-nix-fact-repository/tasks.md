# Tasks: xi-nix-fact-repository

Eight steps. No step is a flag day: the old door stays open throughout, the
gate lands with its allowlist pre-populated, and the latency-only invariant
means any step can be abandoned mid-flight without changing an answer.

Ordering is not cosmetic. Free keys before expensive ones, the disk format
proved on the family that cannot go stale, and the gate armed only once the
re-export is closed.

## 0. The measurement that must precede the format (P1, blocks step 2)

- [ ] 0.1 Measure `path:`-fetcher identity, the one case the git measurement
      did not settle. Two agents contradicted each other here and both were
      right about different fetchers: for a git flake `narHash` is blind to
      mtime (measured), while a judge saw `fingerprint` move on a bare
      `touch` of a `path:` flake. Extend `scripts/measure-flake-identity.sh`
      with a `path:` variant and record the result beside the git table.
      Until this lands, a `path:` fact is not stored at all.
- [ ] 0.2 Record whether `fingerprint` is emitted by any runtime we support.
      It is ABSENT in all eight states on Lix 2.95.2, which is what cost the
      winning design its key. If CppNix emits it, say so and say explicitly
      that we still do not use it, so a future reader does not reintroduce a
      runtime-dependent key.

## 1. The crate, free keys only (P1, blocks everything)

- [ ] 1.1 Create `crates/nix-facts`: `publish = true`, its own version line,
      dependency table `["nix-command", "serde", "serde_json", "sha2",
      "thiserror"]` and ZERO xi crates. Pin that list with its own
      `tests/bdd_manifest_discipline.rs` carrying an `ALLOWED` const and a
      prose reason per entry, in the shape `crates/xi-nixlog`'s already uses.
      The name omits the `xi-` prefix deliberately: a crate whose name is not
      xi's is inverted by construction rather than by rule.
- [ ] 1.2 `Question`, `Recipe`, `Facts::open(Env)`, `Facts::get<Q>`. `open`
      TAKES an `Env` and never samples the process, because a consumer's BDD
      test is a reader too and would otherwise pollute `$XDG_STATE_HOME`.
      No `trait FactStore`: a swappable store hands every consumer the power
      to inject a lying one, which destroys the property the module exists
      for.
- [ ] 1.3 The `Installation` recipe, memoised once per process, mixed into
      every other key so a Nix upgrade invalidates everything. Resolve the
      binary the way `find_real_nix_binary_uncached` does - walk `PATH`,
      skip anything whose first two bytes are `#!` - because the `nix` on
      PATH in this repo is xi's dev shim and two separate measurements were
      wrong about the runtime for exactly that reason.
- [ ] 1.4 The `StorePath` recipe: the path string is the key, free and
      content-addressed by construction, with an existence predicate on read.
- [ ] 1.5 The memo tier, and the invariant test that tier order is
      LATENCY-ONLY: the same question with the same key returns the same
      answer with the memo cold, warm, and disabled.
- [ ] 1.6 Migrate the three `OnceLock`s in `crates/xi-core/src/util.rs:26-28`.
- [ ] 1.7 Migrate `crates/xi-core/src/nix_trust.rs:114`. Do NOT flatten its
      `NIX_USER_CONF_FILES=""`: that override asks for the host's answer
      rather than the invoking user's self-report, so it is part of the
      QUESTION and must enter the key. A migration that ignored the comment
      there would break trust detection.
- [ ] 1.8 Migrate `crates/xi-core/src/sources/deployment.rs:396`, two
      `path-info` spawns per call, into one keyed question.

## 2. The disk tier, on the one recipe that cannot go stale (P1)

- [ ] 2.1 On-disk format for `StorePath` facts only: a format number, write
      via tmp-plus-rename, prune on write. Immortal facts with a free key, so
      a bug here costs a recomputation rather than a wrong build.
- [ ] 2.2 Two xi processes starting at the same moment, as a test rather than
      an assumption. This is the case the cold-path design was built around
      and the one with no prior art in this workspace.
- [ ] 2.3 Corruption: a truncated file, a wrong format number and a garbage
      body each produce a cold miss and never an error an operator sees.
- [ ] 2.4 A growth bound that is asserted, not hoped for.

## 3. Close the re-export, then arm the gate (P1, blocks 4)

- [ ] 3.1 Delete `pub use nix_command::{CommandKind, NixCommand,
      find_real_nix_binary};` from `crates/xi-core/src/command.rs:16`, and
      add `nix-command.workspace = true` to `crates/xi-darwin` and
      `crates/xi-nixos`, which are legitimate ACT sites (`nix-env
      --set-profile`, `switch-to-configuration`) and keep the door on
      purpose.
      This is the hole that makes "impossible" a lie without it: both crates
      call `find_real_nix_binary()` today (`darwin.rs:240`, `nixos.rs:497`)
      while neither manifest declares `nix-command`, and seventeen crates
      name `xi-core`.
- [ ] 3.2 Gate class `nix-command-outside-facts`, manifest level, modelled on
      `crates/xtask/src/arch/presentation.rs`. Nine member crates declare
      `nix-command` today: `xi`, `xi-agent`, `xi-core`, `xi-deploy`,
      `xi-develop`, `xi-flake`, `xi-remote`, `xi-repl`, `xi-vm`.
- [ ] 3.3 Gate class `nix-command-reexport-leak`. The class every design
      missed. Same shape as the design system's `layer-reexport-leak`, which
      exists because `xi_core::glyph` did exactly this.
- [ ] 3.4 Gate class `nix-resolve-outside-facts`, source level: no source
      outside `nix-facts` resolves the nix binary to ask a question. Catches
      the hand-rolled spawn neither other class sees.
- [ ] 3.5 Pre-populate `crates/xtask/arch-allowlist.json` with every current
      violation, each naming a bead, and keep all five existing structural
      rules at zero findings. Prove each new class FIRES, by introducing a
      violation and watching the build fail, then reverting byte-identically.

## 4. The expensive keys (P2, blocked by 1 and 3)

- [ ] 4.1 The `FlakeSource` recipe: `locked.narHash` from `flake metadata
      --json --no-write-lock-file`. `--no-write-lock-file` is not optional -
      without it, computing a key writes the operator's lockfile and a read
      becomes a mutation.
- [ ] 4.2 The `Derivation` recipe: the `.drv` path from `nix eval --raw
      <attr>.drvPath`, with output-path existence as the validity predicate.
- [ ] 4.3 Refuse to store impure and `path:` facts: ask, return, store
      nothing. Cheaper to implement than to get wrong.
- [ ] 4.4 The staleness scenarios from the spec, each PROVEN to fire by
      breaking the rule and watching the test go red. Including the attack a
      judge constructed and that `narHash` catches: `mkdir crates/<new> &&
      git add crates/<new>/Cargo.toml` changes the output set because
      `nix/crane.nix:21-25` reads `builtins.readDir cratesDir`.
- [ ] 4.5 Declare the blind spot where a reader will find it, in the manner
      of the architecture gate's own declared blind spots: `narHash` does not
      see untracked files, which is correct because the evaluator does not
      either.

## 5. The six partial representations collapse (P2, blocked by 4)

- [ ] 5.1 `FlakeSummary` and `FlakeReference`, `crates/xi-agent/src/schema.rs`
      at 134 and 238.
- [ ] 5.2 `FlakeFeatures`, `crates/xi-core/src/checks.rs:188`.
- [ ] 5.3 `DaemonFlakeArgs`, `crates/xi-develop/src/args.rs:179`.
- [ ] 5.4 `FlakeFacts`, `crates/xi-develop/src/status.rs:82`. Keep its
      observe/view split, which is already the right shape and is the
      precedent this whole design was argued from.
- [ ] 5.5 `FlakeOutputsPayload`,
      `crates/xi-develop/src/daemon/state_responder.rs:251`.

## 6. The daemon tier (P2, blocked by 5)

- [ ] 6.1 Serve facts from the daemon, reusing `daemon/state_meta.rs`'s
      catalogue and `state_responder.rs` rather than rebuilding them.
- [ ] 6.2 Invalidate the daemon memo from its WATCHER, not on a timer.
      `IDLE_TIMEOUT_SECS` is 3600, so a memoised key could otherwise live an
      hour. The watcher already exists; invalidating on any event is a strict
      over-approximation and therefore safe.

## 7. Done means the gate is at zero, or each entry is restated (P3)

- [ ] 7.1 Work the three new classes' allowlist entries to zero, or restate
      any that turn out to be a spec question rather than a port - the same
      definition of done `xi-ui-design-system-layers` task 8.5 used.
- [ ] 7.2 Unblock `bd:xi-xoz7` and `bd:xi-0jfi`. Both wait on facts having an
      owner rather than on any rendering decision: once a consumer takes
      typed cells from the fact store, `InventoryItem.description` stops
      being a smuggling channel and the two renderers may legitimately
      differ.
