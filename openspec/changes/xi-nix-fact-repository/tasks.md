# Tasks: xi-nix-fact-repository

Eight steps. No step is a flag day: the old door stays open throughout, the gate
lands with its allowlist pre-populated, and the latency-only invariant means any
step can be abandoned mid-flight without changing an answer.

Ordering is not cosmetic. Free keys before expensive ones, the disk format
proved on the family that cannot go stale, and the gate armed only once the
re-export is closed.

## 0. The measurement that must precede the format (P1, blocks step 2)

- [x] 0.1 Measure `path:`-fetcher identity, the one case the git measurement did
      not settle. Two agents contradicted each other here and both were right
      about different fetchers: for a git flake `narHash` is blind to mtime
      (measured), while a judge saw `fingerprint` move on a bare `touch` of a
      `path:` flake. Extend `scripts/measure-flake-identity.sh` with a `path:`
      variant and record the result beside the git table. Until this lands, a
      `path:` fact is not stored at all. DONE.
      `scripts/measure-flake-identity.sh` grew the `path:` variant; it diverges
      from git on four of eight states, so a `path:` fact is not stored.
      bd:xi-watm.1.1.
- [x] 0.2 Record whether `fingerprint` is emitted by any runtime we support. It
      is ABSENT in all eight states on Lix 2.95.2, which is what cost the
      winning design its key. If CppNix emits it, say so and say explicitly that
      we still do not use it, so a future reader does not reintroduce a
      runtime-dependent key.

      DONE, and it changed the answer's REASON. Three real runtimes on this
      machine: `fingerprint` PRESENT on CppNix 2.34.7 and 2.34.8, ABSENT on
      Lix 2.95.2. And `XI_NIX_BIN` wins over `PATH`, so round 1's script
      measured a runtime xi does not use. bd:xi-watm.1.2.

## 1. The crate, free keys only (P1, blocks everything)

- [x] 1.1 Create `crates/nix-facts`: `publish = true`, its own version line,
      dependency table `["serde", "serde_json", "sha2", "thiserror"]` and ZERO
      xi crates. Pin that list with its own `tests/bdd_manifest_discipline.rs`
      carrying an `ALLOWED` const and a prose reason per entry, in the shape
      `crates/xi-nixlog`'s already uses. The name omits the `xi-` prefix
      deliberately: a crate whose name is not xi's is inverted by construction
      rather than by rule. THE LIST USED TO READ
      `["nix-command", "serde", "serde_json", "sha2",
      "thiserror"]`, and
      `nix-command` is gone from it. That entry was argued on "a question's
      RECIPE names the invocation whose output answers it", and the types landed
      naming it in two doc comments and nowhere else: dropping the dependency
      leaves `cargo check -p nix-facts
      --all-targets` at exit 0 with zero
      warnings, measured. It moved to `crates/xi-fact-store`, together with the
      architecture gate's only `FACT_HOMES` entry, because the crate that may
      name the runner has to be the crate that runs it. bd:xi-yrrm. DONE for the
      three spellings known when it was written, FIVE MORE were found and fixed,
      and THREE MORE still bypass it (bd:xi-pjlg). The enumeration is NOT
      finished, and the guard's own doc claiming it is finished is part of what
      bd:xi-pjlg corrects. The surviving three are a TOML literal string as the
      rename value, a TOP-LEVEL DOTTED dependency table with no `[dependencies]`
      header (which needs no rename at all and makes `declared_dependencies`
      return an empty vector), and a multi-line or `\uXXXX`-escaped value that
      only the ALLOWED catch-all notices while the prefix rule stays blind.
      MEASURED with a control in each case: the control reds at exit 100 while
      the variant stays at exit 0 with `cargo tree` listing the forbidden crate.
      AND THE FIX IS CHEAPER THAN THE ROUND ARGUED:
      `crates/xtask/src/arch/
      facts.rs` already reads manifests with
      `toml_edit` and CATCHES ALL THREE, so the gate these BDD guards are
      modelled on is strictly stronger than they are. The guard caught the
      dependency key, a member-local `package =`, and an inherited `package =`
      written INLINE in root `[workspace.dependencies]`. It did NOT catch a
      quoted key, spaces around a dot, a quoted FIRST header segment, the dotted
      spelling of an inline rename in the root, or the dotted spelling of a
      member-local one - because the reader compared a TOML key as a STRING and
      TOML normalizes all of that. MEASURED, each one: cargo resolves `xi-view`
      as a direct dependency of nix-facts and the guard stayed GREEN at exit 0,
      while the inline control reds at exit 100. All five now red on the prefix
      rule with the alias AND the real name in `ALLOWED`, so the independent
      half is what fires. Both guards changed, and the inherited-rename reader
      now takes the root manifest's TEXT so the spellings are fixtures rather
      than hand attacks. bd:xi-c9xu, bd:xi-watm.2.1.
- [x] 1.2 `Question`, `Recipe`, `Facts::open(Env)`, `Facts::get<Q>`. `open`
      TAKES an `Env` and never samples the process, because a consumer's BDD
      test is a reader too and would otherwise pollute `$XDG_STATE_HOME`. No
      `trait FactStore`: a swappable store hands every consumer the power to
      inject a lying one, which destroys the property the module exists for.
      This read PARTIAL, with the gap recorded as "`Facts::open`/`Facts::get`
      landed in the WRONG CRATE: `get` must OBTAIN and `nix-facts` performs no
      IO, so it returns `Error::NoAnswerObtained` unconditionally. The seam
      moves in 1b.1." 1b.1 moved it and bd:xi-lyxl made it OBTAIN: `Question`
      gained `ask` (states an `Invocation`, runs nothing) and `decode` (reads
      the reply), `Facts::get` runs what was stated through `nix-command` and
      files the answer under the composed key in the memo tier, and
      `Error::NoAnswerObtained` is deleted. No `trait FactStore` was added: the
      runner is a parameter of a `pub(crate)` `Facts::obtain`, so what a test
      substitutes is BYTES rather than an answer, and it still goes through the
      question's own decode and the composed key. bd:xi-watm.2.2, bd:xi-c39m,
      bd:xi-lyxl.
- [ ] 1.3 The `Installation` recipe, memoised once per process, mixed into every
      other key so a Nix upgrade invalidates everything. Resolve the binary the
      way `find_real_nix_binary_uncached` does - walk `PATH`, skip anything
      whose first two bytes are `#!` - because the `nix` on PATH in this repo is
      xi's dev shim and two separate measurements were wrong about the runtime
      for exactly that reason. PARTIAL, and the remaining half is now the FIRST
      half of the title rather than the second. This note read "the second half
      of its own title did not [land]. 'Mixed into every other key' is asserted
      at `installation.rs:382` ('by design') and wired nowhere: `store_path.rs`
      never names the installation, and `Facts::get` is a stub so nothing
      composes a key." The mixing landed with `Facts::key_of`, which carries an
      `InstallationKey` into every key it composes and which `Facts::open`
      refuses to hand out without a fully sampled installation; and `Facts::get`
      is no longer a stub (bd:xi-lyxl). What is still open is "MEMOISED ONCE PER
      PROCESS" as a thing a CONSUMER gets: the installation is digested once in
      `Facts::open` and the value is dropped, so a consumer that wants the
      version or the variant still has nowhere to read it from but `xi-core`'s
      three `OnceLock`s. That is bd:xi-watm.2.6's reshape, and bd:xi-watm.2.6's
      own notes measured why it cannot be served through `get`: this family's
      key contains its own answer, so these are key MATERIAL. bd:xi-watm.2.3.
- [x] 1.4 The `StorePath` recipe: the path string is the key, free and
      content-addressed by construction, with an existence predicate on read.
      DONE, and the claim I ticked here last round was WRONG in the way that
      matters. I wrote "16 scenarios, every guard mutation-proven" on the
      porting agent's self-report. A 32-mutant adversarial sweep found FOUR
      SURVIVORS: the `NOT_UTF8` refusal replaced by lossy acceptance (live code,
      zero coverage), and `INSIDE_A_STORE_PATH`, `NO_NAME` and `HASH` each
      blanked to the empty string. Three of the four refusal reasons are
      asserted by nothing. It also found four scenarios strictly subsumed by a
      stronger sibling, so the honest reading is "16 scenarios, 10 of which are
      independently proven to fire". SUPERSEDED BY MEASUREMENT, twice over. The
      suite has since grown while fixing bd:xi-w8yv and bd:xi-ax51, and its port
      proposed "18 scenarios, 11 proven to red alone, 5 more that red only
      alongside a sibling they do not subsume, 2 annotated as subsumed". An
      adversarial sweep measured 13 / 3 / 2 - so the port UNDERSTATED its own
      suite, which is the opposite of this effort's usual error and still wrong.
      Use 13 / 3 / 2. THREE MUTANTS STILL SURVIVE the whole suite (bd:xi-b86z):
      the DOUBLE SEPARATOR, the hash length's UPPER bound (the wrong-length
      scenario uses only the truncated spelling), and the documented reason at
      `store_path.rs:170-174` for checking absoluteness BEFORE the
      trailing-slash trim. In each case the shipped code is CORRECT and nothing
      proves it stays correct, which is the shape this effort keeps finding.
      bd:xi-3nfe carries the remainder. TWO MORE, neither visible to any mutant:
      `Validity` cannot tell ABSENT from UNREADABLE and its doc names a cause it
      cannot establish (bd:xi-w8yv, which now blocks the disk tier), and
      `parse_in` accepts a RELATIVE store and path, keying an immortal fact to
      the working directory (bd:xi-ax51). The auditor had to write probes for
      both. VINDICATED, measured: the key IS the path string with nothing mixed
      in, and that does NOT contradict `installation.rs:382`. design.md section
      2 defines a key as a TUPLE, `StorePathKey` is the recipe-output component,
      and the installation mixes at composition time in `Facts::get`. My brief
      called these contradictory; they are consistent. No scenario recomputes
      its expected value, verified arithmetically across all 16. bd:xi-watm.2.4.
- [x] 1.5 The memo tier, and the invariant test that tier order is LATENCY-ONLY:
      the same question with the same key returns the same answer with the memo
      cold, warm, and disabled. DONE. The latency-only invariant is asserted
      cold, warm and disabled. bd:xi-watm.2.5.
- [ ] 1.6 Migrate the three `OnceLock`s in `crates/xi-core/src/util.rs:26-28`.
- [ ] 1.7 Migrate `crates/xi-core/src/nix_trust.rs:114`. Do NOT flatten its
      `NIX_USER_CONF_FILES=""`: that override asks for the host's answer rather
      than the invoking user's self-report, so it is part of the QUESTION and
      must enter the key. A migration that ignored the comment there would break
      trust detection.
- [ ] 1.8 Migrate `crates/xi-core/src/sources/deployment.rs:396`, two
      `path-info` spawns per call, into one keyed question.

## 1b. The crate the seam actually belongs in (P1, blocks 1.6-1.8 and 2)

Added after section 1 landed, because the correction to design.md section 3
created work this list did not describe. CLAUDE.md's plan-drift rule says to
update the plan in the same breath rather than diverge silently.

- [x] 1b.1 Create the fact store crate and move `crates/nix-facts/src/facts.rs`
      and `src/memo.rs` into it. bd:xi-c39m. `nix-facts` says it performs no IO
      and `Facts::get` must OBTAIN, so the seam cannot live there - the
      implementation faithfully built a `get` that returns
      `Error::NoAnswerObtained` unconditionally and could not have built
      anything else. Found by the agent on 1.6, which tried to USE the
      interface. The new crate MAY name xi crates but must NEVER name a
      consumer, which is the shape the existing `renderer-names-consumer` rule
      already has. `nix-facts` keeps `Question`, `Recipe`, `Env`, the types and
      decode, and must still name ZERO xi crates. The seam's SHAPE does not
      change: `get` stays type-indexed, `open` still takes an `Env`, still no
      `trait FactStore`. DONE as `crates/xi-fact-store`, with the name argued at
      its manifest: `nix-command` and `nix-facts` omit the prefix because they
      are inverted BY CONSTRUCTION, while this crate is held back only BY RULE,
      so the prefix tells a reader which discipline they hold. `git mv` kept all
      four files reading as renames. Its new guard reds on all three rename
      spellings, each confirmed a real edge with `cargo tree`, and each run with
      the name ALSO in `ALLOWED` so the consumer rule was proven to fail alone.
      I REPRODUCED all three myself rather than trusting the report, and they
      hold - including the independence claim, which is the guard's whole value.
      One correction to my own method: allowing only the local key does NOT
      satisfy the catch-all, because the guard resolves the rename to the real
      package name, so both names are needed. The porting agent said so and was
      right. BUT A FOURTH SPELLING BYPASSES IT, inherited by copying nix-facts'
      resolver: see bd:xi-c9xu. bd:xi-c39m. THE PROPERTY THE SPLIT WAS ARGUED
      FROM HELD, and two test files moved, which is the evidence worth having:
      `bdd_seam.rs` and `bdd_memo_tier.rs` moved because they exercise `Facts`
      and `Memo`, not because any literal became unreachable. Both still build
      every value from literals with no Nix store, flake or subprocess. TWO
      PREMISES IN MY OWN BRIEF WERE WRONG, both measured by the agent. (a) The
      `xi-` prefix was justified by "it knows xi's state directory and the
      develop daemon". It knows NEITHER: the state directory arrives through
      `Env` because `open` never samples one, and the daemon tier CANNOT be an
      edge from this crate at all, since the daemon lives in `xi-develop`, which
      is a consumer - so that tier must arrive by inversion. The prefix was kept
      on the grounds that do hold. (b) `nix-facts` does not use `nix-command`:
      removing the dep leaves `cargo check -p nix-facts --all-targets` at exit
      0, and the name appears only in two doc comments. Filed as bd:xi-yrrm
      together with the stale `FACT_HOMES` designation, because both are the one
      question "who may name the runner" and must move in a single commit. ONE
      RESIDUE: `bdd_seam.rs` now imports from BOTH crates, so "one access path"
      means one function reached across two manifests. Worth knowing before the
      migrations write their `use` lines.
- [x] 1b.2 Give `Question` a way to produce an answer and make `Facts::get`
      OBTAIN. bd:xi-lyxl, added because 1b.1 moved a STUB and nothing in this
      list described the half that makes it answer - which was the real blocker
      under 1.6, 1.7 and 1.8 and under all of section 4. THE SPLIT THE NO-IO
      RULE FORCES: `Question::ask` states an `Invocation` and `Question::decode`
      reads the reply, and neither runs anything; the store runs what was
      stated, against the binary its `Env` names, through `nix-command`.
      `Invocation` carries NO binary, because a question that could choose its
      own runtime could be answered by a runtime the installation key does not
      describe. `type Answer` is bounded `Any + Clone + Send + Sync` so a tier
      can hold it; MEASURED, removing the bound answers `error[E0277]`.
      `Error::NoAnswerObtained` deleted, replaced by `Error::NotAnswered` and
      `Error::Unreadable`, which are the two different things a caller can do
      about. THE TENSION RESOLVED, which is this task's whole content: a test
      must not need a Nix store and no consumer may inject an answer.
      `Facts::get` is one line over a `pub(crate)` `Facts::obtain` that takes
      the RUNNER as a parameter, and `crates/xi-fact-store/src/obtaining.rs` is
      a `#[cfg(test)]` SIBLING of `mod facts`, so it reaches `obtain` and cannot
      read `Facts`' fields. What it substitutes is BYTES, which still go through
      the question's own decode and the composed key; an injected `Q::Answer`
      would skip both. Honest narrowing: a consumer can already choose the bytes
      by handing `Env` any path. ONE CHEAP FAMILY END TO END:
      `nix_facts::ClosureSize`, on `Recipe::StorePath`,
      `nix path-info --json --closure-size`. MEASURED, and it is task 0.2's
      `fingerprint` finding one layer down: that reply is a JSON OBJECT keyed by
      store path on `CppNix` 2.34.7 and a JSON ARRAY of records on Lix 2.95.2,
      and `--json-format 1` is unusable because Lix answers
      `error: unrecognised flag` and exits 1. Both replies committed verbatim
      under `crates/nix-facts/tests/fixtures`, which is the first thing in this
      change to satisfy the spec's "decode is verified against real output"
      scenario. 20 mutations, each applied alone with both crates' suites as the
      control at 110 green, every restore verified by digest: 16 kills and 4
      decoys green. Tables in `src/obtaining.rs`, `tests/bdd_closure_size.rs`
      and `tests/bdd_seam.rs`. The sweep found that reading `narSize` instead of
      `closureSize` leaves BOTH fixture scenarios green, because both runtimes
      report the two as the same 6840 for that path.

## 2. The disk tier, on the one recipe that cannot go stale (P1)

- [ ] 2.1 On-disk format for `StorePath` facts only: a format number, write via
      tmp-plus-rename, prune on write. Immortal facts with a free key, so a bug
      here costs a recomputation rather than a wrong build.
- [ ] 2.2 Two xi processes starting at the same moment, as a test rather than an
      assumption. This is the case the cold-path design was built around and the
      one with no prior art in this workspace.
- [ ] 2.3 Corruption: a truncated file, a wrong format number and a garbage body
      each produce a cold miss and never an error an operator sees.
- [ ] 2.4 A growth bound that is asserted, not hoped for.

## 3. Close the re-export, then arm the gate (P1, blocks 4)

- [x] 3.1 Delete
      `pub use nix_command::{CommandKind, NixCommand,
      find_real_nix_binary};`
      from `crates/xi-core/src/command.rs:16`, and add
      `nix-command.workspace = true` to `crates/xi-darwin` and
      `crates/xi-nixos`, which are legitimate ACT sites
      (`nix-env
      --set-profile`, `switch-to-configuration`) and keep the
      door on purpose. This is the hole that makes "impossible" a lie without
      it: both crates call `find_real_nix_binary()` today (`darwin.rs:240`,
      `nixos.rs:497`) while neither manifest declares `nix-command`, and
      seventeen crates name `xi-core`. DONE, and WIDER than this item says. I
      wrote that two crates reached the re-export; `codegraph callers` found
      SEVEN, including `crates/xi-search/src/render/common.rs` importing
      `xi_core::command::{CommandKind, NixCommand}` outright. All seven now
      declare `nix-command` honestly. bd:xi-watm.4.1.
- [x] 3.2 Gate class `nix-command-outside-facts`, manifest level, modelled on
      `crates/xtask/src/arch/presentation.rs`. Nine member crates declare
      `nix-command` today: `xi`, `xi-agent`, `xi-core`, `xi-deploy`,
      `xi-develop`, `xi-flake`, `xi-remote`, `xi-repl`, `xi-vm`. DONE as
      `crates/xtask/src/arch/facts.rs`, reading 13 found / 13 known / 0 new,
      every entry naming bd:xi-watm.8.1. Its agent died without reporting, so
      the class was PROVEN to fire rather than assumed: adding `nix-command` to
      `crates/xi-auth` fails the build naming the file. bd:xi-watm.4.2.
- [ ] 3.3 Gate class `nix-command-reexport-leak`. The class every design missed.
      Same shape as the design system's `layer-reexport-leak`, which exists
      because `xi_core::glyph` did exactly this.
- [ ] 3.4 Gate class `nix-resolve-outside-facts`, source level: no source
      outside `nix-facts` resolves the nix binary to ask a question. Catches the
      hand-rolled spawn neither other class sees.
- [ ] 3.5 Pre-populate `crates/xtask/arch-allowlist.json` with every current
      violation, each naming a bead, and keep all five existing structural rules
      at zero findings. Prove each new class FIRES, by introducing a violation
      and watching the build fail, then reverting byte-identically.

## 4. The expensive keys (P2, blocked by 1 and 3)

- [ ] 4.1 The `FlakeSource` recipe: `locked.narHash` from
      `flake metadata
      --json --no-write-lock-file`. `--no-write-lock-file`
      is not optional - without it, computing a key writes the operator's
      lockfile and a read becomes a mutation.
- [ ] 4.2 The `Derivation` recipe: the `.drv` path from
      `nix eval --raw
      <attr>.drvPath`, with output-path existence as the
      validity predicate.
- [ ] 4.3 Refuse to store impure and `path:` facts: ask, return, store nothing.
      Cheaper to implement than to get wrong.
- [ ] 4.4 The staleness scenarios from the spec, each PROVEN to fire by breaking
      the rule and watching the test go red. Including the attack a judge
      constructed and that `narHash` catches:
      `mkdir crates/<new> &&
      git add crates/<new>/Cargo.toml` changes the
      output set because `nix/crane.nix:21-25` reads
      `builtins.readDir cratesDir`.
- [ ] 4.5 Declare the blind spot where a reader will find it, in the manner of
      the architecture gate's own declared blind spots: `narHash` does not see
      untracked files, which is correct because the evaluator does not either.

## 5. The six partial representations collapse (P2, blocked by 4)

- [ ] 5.1 `FlakeSummary` and `FlakeReference`, `crates/xi-agent/src/schema.rs`
      at 134 and 238.
- [ ] 5.2 `FlakeFeatures`, `crates/xi-core/src/checks.rs:188`.
- [ ] 5.3 `DaemonFlakeArgs`, `crates/xi-develop/src/args.rs:179`.
- [ ] 5.4 `FlakeFacts`, `crates/xi-develop/src/status.rs:82`. Keep its
      observe/view split, which is already the right shape and is the precedent
      this whole design was argued from.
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

- [ ] 7.1 Work the three new classes' allowlist entries to zero, or restate any
      that turn out to be a spec question rather than a port - the same
      definition of done `xi-ui-design-system-layers` task 8.5 used.
- [ ] 7.2 Unblock `bd:xi-xoz7` and `bd:xi-0jfi`. Both wait on facts having an
      owner rather than on any rendering decision: once a consumer takes typed
      cells from the fact store, `InventoryItem.description` stops being a
      smuggling channel and the two renderers may legitimately differ.
