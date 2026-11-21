# Design: xi-nix-fact-repository

Four interfaces were designed under four opposing constraints, each judged on
three lenses (can it serve a stale fact, is it deep, can it be adopted here),
and the winner was then overruled on its central choice by a measurement I
ran afterwards. What follows is the design that survived that.

Provenance is marked throughout. **MEASURED** means I ran it in this tree and
the output is in `measurement-invalidation-key.md` or quoted here.
**VERIFIED** means an agent claimed it and I checked the named file myself.
Anything unmarked is reasoning and should be read as weaker.

## 1. The key

**`locked.narHash`**, from `nix flake metadata --json <root>
--no-write-lock-file`. `--no-write-lock-file` is not optional: without it,
computing a key writes the operator's `flake.lock`, which turns a read into a
mutation.

**MEASURED.** Eight mutations of a git flake. `narHash` is content-addressed
over the git index: blind to mtime, moves on a tracked edit, moves when any
file enters the index including a non-`.nix` one, does not move when content
is restaged unchanged.

### What was rejected, and why the top-ranked design lost its key

**`fingerprint` IS RUNTIME-DEPENDENT.** The winning design mixed "Nix's own
fingerprint" into all four of its key recipes. MEASURED across all three
runtimes present on this machine: PRESENT in all sixteen states on CppNix
2.34.7 and 2.34.8, ABSENT in all sixteen on Lix 2.95.2. A key that exists on
some supported runtimes and not others is a key on some machines and nothing
on others, and the failure mode is a store that silently has no identity.

It also MOVES ON A BARE `touch` on the `path:` fetcher, which would
reintroduce the mtime key this design rejects, for one whole fetcher. And it
is not cheaper: it arrives in the same `flake metadata --json` call as
`narHash`.

CORRECTION, because round 1 of the measurement got the reason right and the
fact wrong. Round 1 said "`fingerprint` is absent in every state" and
attributed `nix (Nix) 2.34.7` to xi's dev shim answering for itself, so a
design agent that quoted 2.34.7 "had measured the shim". Round 2 found THREE
real ELF runtimes here, two of them CppNix, and that the shim sets
`XI_NIX_BIN` to a real CppNix 2.34.7 and execs through it - so 2.34.7 was a
real runtime's real version, and the agent had only named the wrong one.

Worse for round 1: **`XI_NIX_BIN` wins over `PATH`**.
`nix-command/src/lib.rs:306-313` checks it first and xi's devshell sets it,
so inside this devshell xi invokes CppNix 2.34.7 while round 1's script
walked `PATH` and measured Lix. Resolve a binary the way
`find_real_nix_binary_uncached` actually does, INCLUDING the `XI_NIX_BIN`
branch. Both runtimes are supported deliberately: `nix/overlays.nix:38-46`
builds the wrapper from `realNix = prev.nix` and documents the Lix route, so
the consumer's overlay order decides which they get.

**No mtime pre-filter.** The top design guarded key derivation with "if
`(mtime, len)` of `flake.nix`, `flake.lock` and every tracked `*.nix` are
unchanged, reuse the stored fingerprint", defended as safe because "the
authoritative key is still Nix's fingerprint". A judge showed that is a logic
error worth keeping verbatim: *a gate in front of a recomputation inherits
the GATE's blindness, not the computation's exactness.* The pre-filter
decides whether the exact key is ever consulted, so for every state the
pre-filter cannot see, **the pre-filter is the key**.

Its attack, **VERIFIED** by me in this tree: `mkdir crates/nix-facts && git
add crates/nix-facts/Cargo.toml` changes the flake's output set, because
`nix/crane.nix:21-25` builds the member list from `builtins.readDir
cratesDir` and `:18-19` takes the version from `importTOML` of the root
`Cargo.toml`. Neither is a `.nix` file. Step H of the measurement shows
`narHash` catches that mutation, so the attack kills the pre-filter and not
the key. `narHash` is one subprocess; the pre-filter buys little and costs
correctness.

### The blind spot, and why it is the reason to choose this key

`narHash` cannot see untracked files. **That is correct, not a hazard.**
Nix's git fetcher copies the *tracked* tree into the store and evaluates
that, so an untracked file is invisible to the evaluation too. The key's
blind spot and the evaluator's blind spot are the same blind spot, and that
equivalence is the only thing that makes a cheap key safe.

Where the equivalence breaks, facts MUST NOT be stored - ask, return, store
nothing:

- `--impure` evaluation, which can read outside the flake entirely.
- `builtins.readFile` or `getEnv` reaching an absolute path outside the
  tracked tree. Note `nix/crane.nix:18`'s `importTOML cfg.workspace.root` is
  *inside* the tree and is therefore covered.
- `path:` flakes, a different fetcher. This is where two agents' measurements
  contradicted each other, and it must be measured separately before any
  `path:` fact is stored.

## 2. Key recipes

A key is `(format, family, schema, recipe output, question discriminant,
installation)`. The recipe is chosen by the question's author, never by the
caller, so a caller cannot key a fact wrongly.

| Recipe | Output | Cost | Expiry |
| --- | --- | --- | --- |
| `Installation` | realpath of the resolved binary (already a store path, so content-addressed), `--version`, variant, sorted experimental-features, hash of each `nix.conf` in play, `NIX_CONFIG` | once per process | n/a |
| `StorePath` | the store path string | free | never: immutable for all time, plus an existence predicate on read |
| `FlakeSource` | `locked.narHash` | one subprocess | on key change |
| `Derivation` | the `.drv` path from `nix eval --raw <attr>.drvPath` | one eval | output path must exist |

`Installation` is mixed into every other key, so a Nix upgrade invalidates
everything. That converts an unbounded correctness risk - Nix changing what
an answer *means* - into a bounded cold-start cost.

`nix_trust.rs:114` is the subtlety a migration must not flatten. It sets
`NIX_USER_CONF_FILES=""` deliberately, to ask for the host's answer rather
than the invoking user's self-report. **That env override is part of the
question, not of the invocation**, or the fact is keyed wrong and trust
detection breaks.

## 3. The interface

Deep: one entry point, type-indexed. A caller learns one function and one
trait.

### CORRECTION: the seam is in the fact store, not in `nix-facts`

A draft of this section put the whole seam in `crates/nix-facts` and that is
wrong. It was found by the agent on bead `xi-watm.2.6`, which tried to USE
the interface to migrate three `OnceLock`s and could not, because the
implementation had faithfully built what this section described:
`crates/nix-facts/src/facts.rs` returns `Error::NoAnswerObtained`
UNCONDITIONALLY. It is a stub, and it cannot be anything else.

The contradiction is between two sentences I wrote myself:

- `specs/xi-nix-facts/spec.md:12`: `nix-facts` "MUST perform no IO".
- the same requirement: the fact store "is the only module that obtains a
  fact by running anything".

`Facts::get` OBTAINS. Obtaining means running Nix. So `get` cannot live in
`nix-facts`, and no amount of care inside that crate can make it work.

The agent was right to refuse both available workarounds, and its reasons
are worth keeping:

- calling `nix_facts::Memo` directly from a consumer compiles today, but it
  creates a SECOND access path, which is the one thing section 2's "one
  access path" forbids. Step 3 would then have to unpick it.
- collapsing the three statics into one `OnceLock<Installation>` is unsafe
  for a subtler reason: a lazily filled `Installation` has a `key()` that
  silently omits inputs it never sampled. That is the "key that fails to
  move" failure mode, which is the one class of bug this whole design exists
  to prevent. Filling it eagerly instead adds a subprocess to commands that
  currently pay none.

SO THE SPLIT, corrected:

| Crate | Holds | IO |
| --- | --- | --- |
| `nix-command` | how to invoke Nix | spawns |
| `nix-facts` | `Question`, `Recipe`, `Env`, the fact TYPES, and decode | none |
| the fact store | `Facts::open`, `Facts::get`, the three tiers, the invoking | yes |

`crates/nix-facts/src/facts.rs` and `src/memo.rs` therefore belong in the
fact store crate. A tier is a lifetime concern and lifetime is the store's
job; the memo only looked like it belonged beside the types because it was
the cheapest tier to write first.

WHAT THIS DOES NOT CHANGE: the seam's SHAPE is unaffected. `get` stays
type-indexed, `open` still takes an `Env` rather than sampling, and there is
still no `trait FactStore`. Only the crate changes, and the tests that
construct a fact from literals keep working because the TYPES stay in
`nix-facts` where they have no IO.

ONE MORE ORDERING CONSEQUENCE, which the same agent spotted: section 6's
step 1 says the three `OnceLock`s are deleted in the step that lands the
crate. The `Installation` family is the WORST first migration, because its
key contains its own answer - it is the key material every other family
mixes in. `StorePath` consumers should migrate first, on a family whose key
is genuinely free. Section 6's step order is corrected to match.

```rust
// crates/nix-facts: the types and the decode, no IO
pub trait Question {
  type Answer;
  const FAMILY: &'static str;
  const RECIPE: Recipe;
  fn discriminant(&self) -> String;
}

pub struct Facts { /* private */ }

impl Facts {
  pub fn open(env: Env) -> Self;          // Env is passed, never sampled
  pub fn get<Q: Question>(&self, q: &Q) -> Result<Q::Answer, Error>;
}
```

`get` is type-indexed dispatch rather than an enum match, which is what keeps
the small interface from becoming a god-function: "do anything to Nix" cannot
accumulate behind it, because each question is its own type in its own file.
That exclusion is structural, not a doc comment.

`open` takes an `Env` rather than reading the process environment, for the
reason the skill states as *accept dependencies, don't create them* - and
because a consumer's BDD test is a reader too. Without it, a test in
`xi-develop` either pollutes `$XDG_STATE_HOME` or cannot be written. There is
precedent for the override shape in `XI_NIX_BIN`.

**There is deliberately no `trait FactStore`.** A swappable store hands every
consumer the power to inject a lying one, destroying the exact property the
module exists to provide. The judge called this the best call in the winning
design and I agree: one adapter is a hypothetical seam, and here the
"variation" is a capability nobody should have.

### Deletion test

Delete `nix-facts` and complexity does not vanish - it reappears as the six
partial representations that exist today, plus every call site re-deciding
how to ask. It earns its keep.

## 4. Lifetimes: three tiers, one mechanism

| Tier | Holder | Exists today |
| --- | --- | --- |
| memo | in-process map | no |
| daemon | the develop daemon | PARTLY: `daemon/state_meta.rs` has a `StateMeta` catalogue, `state_responder.rs` has `StateEntry` and `FlakeOutputsPayload` |
| disk | under the state dir | no, and this is what a cold `xi show` depends on |

**Invariant: tier order is latency-only.** Every tier answers the same
question with the same key, so a tier that is absent, cold, corrupt or
disabled changes *how long* an answer takes and never *what* it is. That is
what makes every migration step abandonable mid-flight.

**The daemon memo must be invalidated by its watcher, not by time.** The
daemon's `IDLE_TIMEOUT_SECS` is 3600, so a memoised key could live an hour.
It already has a file watcher; invalidate on any event, which is a strict
over-approximation and therefore safe.

## 5. The gate: three classes, not one

Phrased in the voice of the five that exist today, all of which read zero
findings and must keep doing so.

**Class 1, `nix-command-outside-facts`** - manifest level, modelled on
`crates/xtask/src/arch/presentation.rs`, which already bans a dependency name
per crate with per-crate exemptions and dev-dependency filtering. Swap its
`BANNED` for `["nix-command"]` and its homes for `nix-facts`, the composition
root, and the named act sites. Exact and zero false positives, because it
reads manifests.

**MEASURED landing state:** nine member crates declare `nix-command` today -
`xi`, `xi-agent`, `xi-core`, `xi-deploy`, `xi-develop`, `xi-flake`,
`xi-remote`, `xi-repl`, `xi-vm`.

**Class 2, `nix-command-reexport-leak`** - and this is the class every design
missed, without which the word "impossible" is a lie.

The winning design rested the guarantee on Cargo: "Cargo will not let you
write `nix_command::NixCommand::new(..)` in a crate that does not declare the
dependency; it is a compile error. That is bypass made impossible by the
build system." **VERIFIED false in this tree:**

- `crates/xi-core/src/command.rs:16` is
  `pub use nix_command::{CommandKind, NixCommand, find_real_nix_binary};`
- `crates/xi-darwin/src/darwin.rs:240` and `crates/xi-nixos/src/nixos.rs:497`
  both call `find_real_nix_binary()`
- neither `crates/xi-darwin/Cargo.toml` nor `crates/xi-nixos/Cargo.toml`
  declares `nix-command`

Seventeen crates name `xi-core`, so a manifest-only gate reports **green for
all of them while the door stands open**. This is the same shape as the
design system's `layer-reexport-leak` class, which exists precisely because
`xi_core::glyph` re-exported the value tier - so the pattern, and the lesson,
are already in the tree.

**Class 3, `nix-resolve-outside-facts`** - source level: no source outside
`nix-facts` resolves the nix binary in order to ask a question. Catches the
hand-rolled spawn that neither manifest nor re-export class sees.

Each class lands with its current violations pre-populated in
`crates/xtask/arch-allowlist.json`, each entry naming a bead. That is the
existing ratchet and it is why no step is a flag day.

## 6. Migration: eight steps, none a flag day

The structural reason, rather than a careful one: **the old door stays open
throughout and the gate lands with its allowlist pre-populated.** Every
consumer migrates while still able to compile against `nix-command`, and the
latency-only invariant means any step can be abandoned without changing an
answer.

| Step | What lands | Tree after |
| --- | --- | --- |
| 0 | the `path:`-fetcher measurement | unchanged; one bead with a recorded result |
| 1 | the crate, free keys only (`Installation`, `StorePath`), memo tier | three `OnceLock`s in `util.rs` deleted; `nix_trust.rs:114` and `sources/deployment.rs:396` migrated; nothing forbidden yet |
| 2 | the disk tier, on `StorePath` only | first on-disk facts, on the family where a bug costs a recomputation rather than a wrong build |
| 3 | close the re-export, arm all three classes | `pub use` deleted from `command.rs:16`; `xi-darwin` and `xi-nixos` declare `nix-command` directly as legitimate act sites; allowlist pre-populated |
| 4 | `FlakeSource` and `Derivation` recipes | the expensive keys, after the cheap ones proved the mechanism |
| 5 | the six partial representations collapse | `FlakeSummary`, `FlakeReference`, `FlakeFeatures`, `DaemonFlakeArgs`, `FlakeFacts`, `FlakeOutputsPayload` |
| 6 | the daemon tier reuses `state_responder` | across-process sharing while the devshell runs |
| 7 | allowlist to zero, or each entry restated | the gate's own definition of done |

Step 1 before step 2 before step 4 is the ordering a judge insisted on and it
is right: prove the memo end to end on free keys, then prove the disk format
on the family that cannot go stale, and only then introduce a key that costs
a subprocess.

## 7. Not doing, and what it costs

- **Not reimplementing Nix's eval cache.** If Nix's own identity becomes
  readable, read it. Cost: we pay one `flake metadata` per cold key.
- **Not making the store authoritative.** Nix remains the source of truth; a
  cold miss must always be correct. Cost: no offline mode.
- **Not storing impure or `path:` facts.** Cost: those paths get no speed-up,
  which is the right trade against a wrong build.
- **Not touching any renderer.** The operator's ruling permits `xi show` and
  `xi os status` to own entirely separate `xi-view` components; what it
  forbids is two sources of data. Only the data path moves.

## 8. Where the judges disagreed, and the ruling

**Depth versus extensibility.** The flexible design scored lowest (55) and
the minimal highest (62). The depth judge's reasoning decides it: a registry
of traits makes every caller learn the extension mechanism to read one fact,
which is shallow by definition. Ruling: type-indexed `get` is the extension
mechanism, so adding a family is a new file and no interface change.

**Cold path versus daemon.** The cold-path design scored 59, second. Its
concern was right and is absorbed as the step 2/step 6 ordering: disk before
daemon, because the cold case is the one with no prior art and the one the
operator's speed-up actually rests on.

**One judge found no fatal flaw in the minimal design** and listed six
attacks it tried. That is worth more than an unexamined pass, and it is why
the minimal frame survives here despite losing its key.
