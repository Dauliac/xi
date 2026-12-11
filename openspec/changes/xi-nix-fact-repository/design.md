# Design: xi-nix-fact-repository

Four interfaces were designed under four opposing constraints, each judged on
three lenses (can it serve a stale fact, is it deep, can it be adopted here),
and the winner was then overruled on its central choice by a measurement I ran
afterwards. What follows is the design that survived that.

Provenance is marked throughout. **MEASURED** means I ran it in this tree and
the output is in `measurement-invalidation-key.md` or quoted here. **VERIFIED**
means an agent claimed it and I checked the named file myself. Anything unmarked
is reasoning and should be read as weaker.

## 1. The key

**`locked.narHash`**, from
`nix flake metadata --json <root>
--no-write-lock-file`. `--no-write-lock-file`
is not optional: without it, computing a key writes the operator's `flake.lock`,
which turns a read into a mutation.

**MEASURED.** Eight mutations of a git flake. `narHash` is content-addressed
over the git index: blind to mtime, moves on a tracked edit, moves when any file
enters the index including a non-`.nix` one, does not move when content is
restaged unchanged.

### What was rejected, and why the top-ranked design lost its key

**`fingerprint` IS RUNTIME-DEPENDENT.** The winning design mixed "Nix's own
fingerprint" into all four of its key recipes. MEASURED across all three
runtimes present on this machine: PRESENT in all sixteen states on CppNix 2.34.7
and 2.34.8, ABSENT in all sixteen on Lix 2.95.2. A key that exists on some
supported runtimes and not others is a key on some machines and nothing on
others, and the failure mode is a store that silently has no identity.

It also MOVES ON A BARE `touch` on the `path:` fetcher, which would reintroduce
the mtime key this design rejects, for one whole fetcher. And it is not cheaper:
it arrives in the same `flake metadata --json` call as `narHash`.

CORRECTION, because round 1 of the measurement got the reason right and the fact
wrong. Round 1 said "`fingerprint` is absent in every state" and attributed
`nix (Nix) 2.34.7` to xi's dev shim answering for itself, so a design agent that
quoted 2.34.7 "had measured the shim". Round 2 found THREE real ELF runtimes
here, two of them CppNix, and that the shim sets `XI_NIX_BIN` to a real CppNix
2.34.7 and execs through it - so 2.34.7 was a real runtime's real version, and
the agent had only named the wrong one.

Worse for round 1: **`XI_NIX_BIN` wins over `PATH`**.
`nix-command/src/lib.rs:306-313` checks it first and xi's devshell sets it, so
inside this devshell xi invokes CppNix 2.34.7 while round 1's script walked
`PATH` and measured Lix. Resolve a binary the way
`find_real_nix_binary_uncached` actually does, INCLUDING the `XI_NIX_BIN`
branch. Both runtimes are supported deliberately: `nix/overlays.nix:38-46`
builds the wrapper from `realNix = prev.nix` and documents the Lix route, so the
consumer's overlay order decides which they get.

**No mtime pre-filter.** The top design guarded key derivation with "if
`(mtime, len)` of `flake.nix`, `flake.lock` and every tracked `*.nix` are
unchanged, reuse the stored fingerprint", defended as safe because "the
authoritative key is still Nix's fingerprint". A judge showed that is a logic
error worth keeping verbatim: _a gate in front of a recomputation inherits the
GATE's blindness, not the computation's exactness._ The pre-filter decides
whether the exact key is ever consulted, so for every state the pre-filter
cannot see, **the pre-filter is the key**.

Its attack, **VERIFIED** by me in this tree:
`mkdir crates/nix-facts && git
add crates/nix-facts/Cargo.toml` changes the
flake's output set, because `nix/crane.nix:21-25` builds the member list from
`builtins.readDir
cratesDir` and `:18-19` takes the version from `importTOML` of
the root `Cargo.toml`. Neither is a `.nix` file. Step H of the measurement shows
`narHash` catches that mutation, so the attack kills the pre-filter and not the
key. `narHash` is one subprocess; the pre-filter buys little and costs
correctness.

### The blind spot, and why it is the reason to choose this key

`narHash` cannot see untracked files. **That is correct, not a hazard.** Nix's
git fetcher copies the _tracked_ tree into the store and evaluates that, so an
untracked file is invisible to the evaluation too. The key's blind spot and the
evaluator's blind spot are the same blind spot, and that equivalence is the only
thing that makes a cheap key safe.

Where the equivalence breaks, facts MUST NOT be stored - ask, return, store
nothing:

- `--impure` evaluation, which can read outside the flake entirely.
- `builtins.readFile` or `getEnv` reaching an absolute path outside the tracked
  tree. Note `nix/crane.nix:18`'s `importTOML cfg.workspace.root` is _inside_
  the tree and is therefore covered.
- `path:` flakes, a different fetcher. This is where two agents' measurements
  contradicted each other, and it must be measured separately before any `path:`
  fact is stored.

## 2. Key recipes

A key is
`(format, schema, family, recipe output, question discriminant,
installation)`.
The recipe is chosen by the question's author, never by the caller, so a caller
cannot key a fact wrongly.

CORRECTED, from bead `xi-voza`. This line read `(format, family, schema,
...)`
with the second and third components transposed against the code.
`Facts::key_of` emits `format`, `schema`, `family`, and `KEY_FORMAT`'s own doc
says to bump it "when `key_of` adds, drops or reorders a component" - so the
ORDER is contractual, and a reader reconciling a future change would have
reasoned about the wrong sequence. The CODE is taken as truth and the prose
follows it. **No format bump is needed**: nothing about the emission order
changed, only its description.

THE SINGLE STATEMENT, which is the durable half and the reason this bead was
filed three times. The order was written out in FOUR places and they drifted
apart one at a time, so each round fixed the copies it could reach and left the
rest to be rediscovered. The order is now declared ONCE, in `Facts::key_of`'s
own doc comment, on a line beginning `CANONICAL ORDER:`. Every other site points
at it rather than restating it, because a sentence that exists once cannot
disagree with itself. This line keeps the tuple because a spec has to read
standalone, and it defers to that declaration for the normative sequence.

AND IT IS NOW CHECKED, which none of the four copies were.
`the_documented_component_order_is_the_order_a_key_is_emitted_in` in
`crates/xi-fact-store/tests/bdd_seam.rs` parses the declared sequence out of
that doc comment and compares it against the tags of a key `key_of` actually
composed, read back along the key's own length-prefixed framing. The expected
value is prose a human wrote and the actual value is the key the code built, so
neither is recomputed the way the other is. MEASURED, each mutation applied
alone against the rest of that binary as the control, with every restore
verified by digest: transposing the two `framed` calls reds it and both
whole-key literals; renaming the `schema` tag reds the same three; **transposing
the declared order in the doc while leaving the code untouched reds that
scenario ALONE**, which is the defect that actually happened and the one nothing
could see before. Three no-op decoys - a planted comment, a renamed local in
`key_of`, a reordered `use` list - all stayed at 19 green.

Two copies of the transposed spelling remain, at
`crates/xi-fact-store/src/lib.rs:118` and `src/memo.rs:77`. Both were outside
the partition that landed the single statement. The fix is not to correct them:
it is to DELETE each spelling and point at `Facts::key_of`, after which there is
nothing left in those files for a scan to guard. The new scenario reads
`src/facts.rs` and no other file, which is a declared blind spot rather than an
oversight - this module's own notes record that a test reading a sibling's
source flaps while that sibling is being edited, and a harness that cannot tell
a flap from a kill scores a no-op as a success.

| Recipe         | Output                                                                                                                                                                                        | Cost             | Expiry                                                             |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- | ------------------------------------------------------------------ |
| `Installation` | realpath of the resolved binary (already a store path, so content-addressed), `--version`, sorted experimental-features, hash of each `nix.conf` in play, `NIX_CONFIG`, `NIX_USER_CONF_FILES` | once per process | n/a                                                                |
| `StorePath`    | the store path string                                                                                                                                                                         | free             | never: immutable for all time, plus an existence predicate on read |
| `FlakeSource`  | `locked.narHash`                                                                                                                                                                              | one subprocess   | on key change                                                      |
| `Derivation`   | the `.drv` path from `nix eval --raw <attr>.drvPath`                                                                                                                                          | one eval         | output path must exist                                             |

CORRECTED, from bead `xi-npda`. That `Installation` row read
`..., variant,
sorted experimental-features, hash of each nix.conf in play, NIX_CONFIG`
and was wrong in TWO ways at once, which is why it looked right: it was still
six items long. It named `variant`, which `Installation` does not digest, and it
omitted `NIX_USER_CONF_FILES`, which it does.

The code is taken as truth here too, and it had already argued the point.
`Installation::variant` is DERIVED from the version string rather than accepted
as an input, and its own doc says why: a `variant` taken separately makes it
possible to build an installation claiming Lix out of a `CppNix` version, which
is a disagreement between two inputs that no key can detect because both get
digested and both are wrong together. It is therefore not fed to the digest at
all - the version string is digested whole, so a variant cannot change without
the key moving. `NIX_USER_CONF_FILES`, meanwhile, is `nix_trust.rs:114`'s whole
subtlety, named two paragraphs down, so the list that left it out contradicted
the paragraph that explains it.

MEASURED, by reading what `Installation::key` feeds `tagged` and
`tagged_option`: the tags are `binary`, `version`, `experimental-feature` (one
record per feature), `config-file-path` and `config-file-contents` (one pair per
file), `NIX_CONFIG`, `NIX_USER_CONF_FILES`. Six inputs, and `variant` is not one
of them. **No format bump**, because the digest is unchanged; only its
description was. One more copy of the list that includes `variant` is in
`crates/nix-facts/src/recipe.rs`'s `Recipe::Installation` doc, which was outside
the partition this correction landed in and is still wrong at the time of
writing.

RE-READ while the env-var newtypes were landed, because a brief arrived
asserting this row still named `variant` and that `installation.rs` said so
twice. Neither holds. The row above names the six it names and `variant` is not
among them; `installation.rs` carries the claim ONCE, with the correction
immediately under it. What IS still wrong is only the `Recipe::Installation`
copy named in the paragraph above - it still reads `its variant` and still omits
`NIX_USER_CONF_FILES` - and `src/recipe.rs` was outside that partition too.
Typing the two environment variables did not move the list either: a newtype
changes how an input is STATED, not which inputs there are.

`Installation` is mixed into every other key, so a Nix upgrade invalidates
everything. That converts an unbounded correctness risk - Nix changing what an
answer _means_ - into a bounded cold-start cost.

`nix_trust.rs:114` is the subtlety a migration must not flatten. It sets
`NIX_USER_CONF_FILES=""` deliberately, to ask for the host's answer rather than
the invoking user's self-report. **That env override is part of the question,
not of the invocation**, or the fact is keyed wrong and trust detection breaks.

## 3. The interface

Deep: one entry point, type-indexed. A CONSUMER learns two functions and one
trait - `open` and `get`, and `Question` to state what it is asking. The type
carries a third public function, `key_of`, which is declared below rather than
pretended away.

### CORRECTION: the seam is in the fact store, not in `nix-facts`

A draft of this section put the whole seam in `crates/nix-facts` and that is
wrong. It was found by the agent on bead `xi-watm.2.6`, which tried to USE the
interface to migrate three `OnceLock`s and could not, because the implementation
had faithfully built what this section described:
`crates/nix-facts/src/facts.rs` returns `Error::NoAnswerObtained`
UNCONDITIONALLY. It is a stub, and it cannot be anything else.

The contradiction is between two sentences I wrote myself:

- `specs/xi-nix-facts/spec.md:12`: `nix-facts` "MUST perform no IO".
- the same requirement: the fact store "is the only module that obtains a fact
  by running anything".

`Facts::get` OBTAINS. Obtaining means running Nix. So `get` cannot live in
`nix-facts`, and no amount of care inside that crate can make it work.

The agent was right to refuse both available workarounds, and its reasons are
worth keeping:

- calling `nix_facts::Memo` directly from a consumer compiles today, but it
  creates a SECOND access path, which is the one thing section 2's "one access
  path" forbids. Step 3 would then have to unpick it.
- collapsing the three statics into one `OnceLock<Installation>` is unsafe for a
  subtler reason: a lazily filled `Installation` has a `key()` that silently
  omits inputs it never sampled. That is the "key that fails to move" failure
  mode, which is the one class of bug this whole design exists to prevent.
  Filling it eagerly instead adds a subprocess to commands that currently pay
  none.

SO THE SPLIT, corrected:

| Crate          | Holds                                                      | IO     |
| -------------- | ---------------------------------------------------------- | ------ |
| `nix-command`  | how to invoke Nix                                          | spawns |
| `nix-facts`    | `Question`, `Recipe`, `Env`, the fact TYPES, and decode    | none   |
| the fact store | `Facts::open`, `Facts::get`, the three tiers, the invoking | yes    |

`crates/nix-facts/src/facts.rs` and `src/memo.rs` therefore belong in the fact
store crate. A tier is a lifetime concern and lifetime is the store's job; the
memo only looked like it belonged beside the types because it was the cheapest
tier to write first.

WHAT THIS DOES NOT CHANGE: the seam's SHAPE is unaffected. `get` stays
type-indexed, `open` still takes an `Env` rather than sampling, and there is
still no `trait FactStore`. Only the crate changes, and the tests that construct
a fact from literals keep working because the TYPES stay in `nix-facts` where
they have no IO.

ONE MORE ORDERING CONSEQUENCE, which the same agent spotted: section 6's step 1
says the three `OnceLock`s are deleted in the step that lands the crate. The
`Installation` family is the WORST first migration, because its key contains its
own answer - it is the key material every other family mixes in. `StorePath`
consumers should migrate first, on a family whose key is genuinely free. Section
6's step order is corrected to match.

```rust
// crates/nix-facts: the types and the decode, no IO
pub trait Question {
  type Answer;
  const FAMILY: &'static str;
  const RECIPE: Recipe;
  fn discriminant(&self) -> String;
}

// crates/xi-fact-store: the entry point, the tiers, the invoking
pub struct Facts { /* private */ }

impl Facts {
  // Env AND installation are passed, never sampled. Refuses an
  // installation that was not sampled in full.
  pub fn open(env: Env, installation: &Installation)
    -> Result<Self, UnderSampled>;
  pub fn get<Q: Question>(&self, q: &Q) -> Result<Q::Answer, Error>;
  // Declared, not private. Argued immediately below.
  pub fn key_of<Q: Question>(&self, q: &Q) -> Option<String>;
}
```

### CORRECTION: `open` takes two arguments, can refuse, and `key_of` is public

The block above read `pub fn open(env: Env) -> Self` and declared two methods.
The implementation has three and a different `open`, and the drift went
undeclared for two beads - so a reader checking the code against this section
found the section narrower than the seam, which is the direction that misleads.
Each difference and what moved it:

**`open` takes an `Installation` as well as an `Env`.** The installation recipe
is mixed into every other key (section 2), so a `Facts` that could exist without
one would compose keys that silently opt out of upgrade invalidation. Passing it
keeps the "never samples" property: resolving a binary, running `--version` and
reading every `nix.conf` is IO, and the composition root does it once.

**`open` returns a `Result`.** MEASURED, and this is the refutation that matters
most in this section: requiring an `Installation` was not enough.
`Installation::new(binary, version)` alone yielded a `key()`, and `open`
accepted it, so a COMPLETE-LOOKING composed key could be built from a runtime
identity blind to four of its six inputs. The sentence that was supposed to
prevent this - that an installation is "complete or absent, never
half-sampled" - was prose and was false, and the seam's own thirteen fixtures
were built the refuted way, so nothing in the suite would have gone red if the
real composition root had been too. `Installation` now remembers which inputs
were STATED as against defaulted, `open` asks and refuses, and `UnderSampled`
names the inputs nobody looked up. A `Result` rather than a `bool` because the
realistic mistake is one forgotten builder step out of four.

THE END STATE IS STRONGER THAN THIS, and is recorded here so the next bead does
not have to rediscover it: a half-sampled `Installation` should be
UNREPRESENTABLE rather than refused - one constructor taking every input at
once, so there is no partial value to observe and `key()` is not a method a
partial value has. Weighed against two alternatives and chosen over both. A
typestate builder makes every caller learn the state machine to read one fact,
which is shallow by the same argument section 8 used to reject a trait registry.
A separate complete type that only a finished builder yields collapses into the
all-at-once constructor anyway, because the builder's terminal method has to
require the missing inputs or it is the same hole. What stopped the all-at-once
constructor from landing with the refusal was partition and not design: it
changes `Installation::new`, and therefore every scenario in
`crates/nix-facts/tests/bdd_installation.rs`, which the bead could not write to.
It must not be spelled as six positional arguments - two of them are
`Option<String>` env vars and a swapped pair digests wrongly and stably, which
is a disagreement no key detects, the same hazard section 2's variant decode
avoids.

**MEASURED: the next bead needs eight files, not six.** Bead `xi-0qif` lists
installation.rs, recipe.rs, bdd_installation.rs, facts.rs, bdd_seam.rs and this
section. A probe put `pub struct Probe;` in
`crates/nix-facts/src/recipe/installation.rs` and asked for it as
`nix_facts::Probe` from `crates/nix-facts/tests/bdd_installation.rs`:
`error[E0425]`, plus a "never constructed" warning on the struct itself.
`mod recipe;` is PRIVATE in `crates/nix-facts/src/lib.rs` and the crate root
re-exports an enumerated list, so a required-fields record cannot be named by
the scenarios that have to construct it unless both `src/recipe.rs` AND
`src/lib.rs` are edited. The far end is the same shape: `UnderSampled` is
re-exported from `crates/xi-fact-store/src/lib.rs` alongside `Facts`, so
DELETING it - which this change must do rather than leave it warm behind a
`Result` that can no longer be `Err` - edits that file too. Both missing files
are one line each, and neither was reachable from the partition that tried.

**REFINED: the eight files are about NAMING, and only one of the two halves
needs a name.** The probe above is reproducible and its conclusion held, but it
measured the wrong thing to generalise from, so a third attempt was about to be
blocked by it unnecessarily. A sharper probe put `pub struct ProbeValue(u8)` in
`installation.rs` with an associated function on `Installation` RETURNING it and
a method TAKING it, and called both from
`crates/nix-facts/tests/bdd_installation.rs` without naming the type at all.
`cargo clippy -p nix-facts --all-targets` exits 0 with zero warnings - the
`unnameable_types` lint is allow-by-default and `private_interfaces` does not
fire - and the scenario passes. So type inference means a type in a private
module is perfectly usable from outside as long as nobody has to WRITE its path.

The two halves of this change therefore cost different things:

- a COMPLETENESS PROOF - a value, obtainable only from an `Installation` that
  states every input, whose only method is `key()`, so that `key()` is not a
  method a partial value has - is produced and consumed and never named, and
  needs NO new export line.
- a REQUIRED-FIELDS RECORD must be named by the scenarios that construct it,
  because a struct literal spells the type. That one still needs `src/recipe.rs`
  and `src/lib.rs`.

**REFUTED, and this is what unblocked the env-var half after three attempts had
declared it out of reach.** The bullet above used to end "and equally the two
env-var NEWTYPES that make a swap refuse to compile ... a tuple-struct call
spells the type". True of a tuple-struct call and FALSE of the change, because
the caller never has to make one. The newtype is handed out by an associated
function on `Installation`, which is exactly the shape the probe one paragraph
up had already measured as costing nothing - the refinement was recorded and
then not applied to the case it unblocked. Re-measured before landing: a
`pub struct ProbeTwo(String)` in `installation.rs`, an associated function
returning it, a method taking it, both called from
`crates/nix-facts/tests/bdd_installation.rs` without naming the type;
`cargo clippy -p nix-facts --all-targets` exit 0, scenario green.

**LANDED: the two env-var newtypes, in one file.** `Installation::nix_config`
takes a `NixConfigValue` and `Installation::user_conf_files` takes a
`UserConfFilesValue`, each produced by `Installation::nix_config_value` and
`Installation::user_conf_files_value`. No export line, no change to
`src/recipe.rs`, `src/lib.rs` or anything in `crates/xi-fact-store`, and no
change to the digest: the tags, their order and the bytes under them are
untouched, so `FULLY_STATED_DIGEST` and `CPPNIX_DIGEST` both still hold and **no
format bump is needed**. `cargo clippy -p nix-facts --all-targets` and
`cargo clippy -p xi-fact-store --all-targets` both exit 0 with zero warnings;
`nix-facts` is 49/49 and `xi-fact-store` 41/41, which includes
`never_sampled_and_sampled_as_absent_digest_identically`, so the deliberate
never-sampled / sampled-as-absent equivalence survived.

The guard is a COMPILE-TIME one, so it was measured rather than asserted, each
run with a control and a decoy, every restore rewriting the text and calling
`os.utime` because cargo fingerprints by mtime:

| planted in `bdd_installation.rs`                             | before             | after                             |
| ------------------------------------------------------------ | ------------------ | --------------------------------- |
| the two env-var VALUES exchanged between the two statements  | exit 0, 0 warnings | `error[E0308]`, could not compile |
| the same chain with the values paired correctly (CONTROL)    | exit 0             | exit 0, 0 warnings                |
| `Installation::new(LIX, 7u8)` (CONTROL, must red either way) | `error[E0277]`     | `error[E0277]`                    |
| a planted comment (DECOY, must not red)                      | exit 0             | exit 0                            |

That table is a MEASUREMENT and not a checked guard, which is the honest
difference. Turning it into one means a `trybuild` case, which means a
dev-dependency, which means `crates/nix-facts/Cargo.toml` AND
`crates/nix-facts/tests/bdd_manifest_discipline.rs` - its `ALLOWED` list pairs
every edge with the table that argued for it and fails the build on a name that
is not there, which is that guard working rather than an obstacle. Two more
files, both one line, neither in the partition that closed the hazard. Recorded
so the next attempt budgets for it instead of rediscovering it, which is what
three attempts spent themselves on.

**DECLARED: what the newtypes do not close, measured rather than guessed.** A
reading has to be TYPED WHERE IT IS READ. Two typed locals exchanged between the
two statements answers `error[E0308]`; the two RAW readings exchanged and each
re-wrapped beside the method that takes it compiles at exit 0 with zero
warnings, because the wrapper and the method then agree by construction. So the
type turns a silent wrong-and-stable key into a compile error for a composition
root that wraps at the read and leaves it silent for one that wraps at the use.
A real narrowing, not a closure, and it is written down because the second shape
is the one a caller reaches for when the first looks verbose.

**MEASURED: the completeness half needs two files this partition did not have,
and the reason is call sites rather than naming.** Making `key()` unreachable
from outside its module - the cheapest faithful stand-in for "`key()` is not a
method a partial value has" - answers `error[E0624]` and fails the build, with
the out-of-partition hit in `crates/xi-fact-store/src/facts.rs` (one site,
`installation.key()` inside `Facts::open`). Past that,
`crates/xi-fact-store/tests/bdd_seam.rs` writes `Installation::new` thirteen
times with two `&str`s each, calls `.key()` on exactly such a value at
`never_sampled_and_sampled_as_absent_digest_
identically`, and NAMES
`Installation` in five `fn` signatures - `lix`, `cppnix`, `cppnix_next`,
`sampled` and `open` - so the type cannot be split into a partial one and a
complete one either, since those signatures would each have to choose. That also
blocks the second of the three swaps below: narrowing either parameter of
`Installation::new` breaks the same thirteen calls.

**MEASURED, and this is the part that needs a decision rather than an agent.**
The two constraints this bead is held to are mutually exclusive as written.
"`key()` is not a method a partial value has" and
"`never_sampled_and_sampled_as_absent_digest_identically` must keep passing"
cannot both hold, because that scenario's entire subject is the key of a value
that was never sampled: it builds `Installation::new(bin, ver)`, calls `.key()`
on it, and asserts the digest equals the one a sampled-and-absent value
produces. Make the partial value unable to key and the scenario is not red, it
is UNWRITABLE.

That is the bead landing rather than a regression, and the distinction matters:
what must not happen is the digest learning to TELL the two apart, which would
be a silent cold start for every family at once. What the scenario exists to pin
survives in a stronger form - `FULLY_STATED_DIGEST` in
`crates/nix-facts/tests/bdd_installation.rs` and `CPPNIX_DIGEST` in
`crates/xi-fact-store/tests/bdd_seam.rs` both pin a fully stated installation's
bytes against a hand-derivation, and neither moves. Note the knock-on: once
`Installation` cannot exist half-sampled, the private `Stated` enum,
`Installation::unsampled`, `Facts::open`'s `Result` and `UnderSampled` are ALL
unnecessary together, and leaving any one of them warm is the outcome this bead
was filed to prevent. It is one change or none.

**A THIRD SWAP, unnamed by the bead and measured here.** The hazard is wider
than the two `Option<String>` env vars. `Installation::new` takes
`impl Into<PathBuf>` then `impl Into<String>` and a `&str` satisfies both, so
`Installation::new(version, binary)` compiles and yields a 64-character key.
`Installation::config_files` takes Nix's precedence order, so two
correctly-typed files in the wrong order key wrongly too. Both were written and
compiled, with `Installation::new(path, 7u8)` as the CONTROL - `error[E0277]`,
build fails - so "it compiled" is a result and not a harness that cannot fail; a
planted comment compiles, so a no-op is not scored as a kill either. Whatever
shape lands must take the binary and the version as distinguishable statements
as well, or it closes two thirds of the hazard and documents the rest.

ONE OF THE THREE IS NOW CLOSED and the other two are not, so that last sentence
came true as written. The env-var pair is a compile error; the
binary-and-version pair is blocked by the same thirteen `Installation::new`
calls a crate out; and the `config_files` order is not closable by a type at
all, because a sequence whose order IS the meaning has no wrong-order variant to
refuse. The third is the one worth saying out loud rather than carrying as a
to-do: no spelling of this recipe can tell which precedence the caller meant,
and the honest ceiling on this hazard is two of three.

The three swaps are declared as a blind spot in `Installation`'s own doc
comment, in the manner this effort's other modules declare theirs, so the hazard
is visible to a reader for as long as the fix is blocked - with the closed row
kept and marked CLOSED rather than deleted, so a reader can see which shape
worked.

**One shape IS reachable without a new type, and was refused.** Make
`Installation`'s six fields `pub`, so a struct literal demands each by name,
there is no partial value to observe and no `Default` to fall back on;
`Installation` is already exported, so nothing else moves. Refused on two
counts. It deletes `without_user_conf_files`, whose entire content is that
`NIX_USER_CONF_FILES=""` is a DECISION and not an empty string somebody can tidy
into an `unwrap_or_default` - which is what that method's own doc says must not
be allowed to happen. And it would have to spell the feature set as a `BTreeSet`
to keep "sorted and deduplicated" a property of the type rather than of a
constructor, which turns `the_experimental_features_are_a_set_and_not_a_list`
into a statement about `BTreeSet` instead of about this recipe. The record
consumed by a constructor keeps both and costs two re-export lines, so the two
lines are the cheaper thing to buy.

**`key_of` is public.** Forced rather than chosen: the scenarios that hold the
composed key shut live in `crates/xi-fact-store/tests/`, a separate crate, so
`pub(crate)` was unavailable. Moving them in-crate would buy the narrower
surface and cost the property they exist to demonstrate - that a key can be
composed from OUTSIDE by a test that cannot read a private field and therefore
cannot cheat. The key is the one part of this design that turns a latency
complaint into a wrong build, so its guard is the one that must not be able to
read the implementation. What `key_of` hands a consumer is a `String` and no
capability: it obtains nothing, stores nothing, reaches no tier.

**A tier was the opposite case and got the opposite answer.**
`xi_fact_store::Memo` WAS `pub` and could ANSWER, which is a SECOND ACCESS PATH
and not a widened surface - the one thing this section forbids. It was
unexploitable only while no crate outside the store declared the store, which
would have ended at the first migrated consumer. CLOSED in bead `xi-0bci`, by
exactly the prescribed remedy: `pub(crate)` plus its scenarios moved in-crate.
That is deliberately NOT the remedy chosen for `key_of`, because the distinction
is capability and not surface area - `key_of` hands back a `String`, a tier
hands back an answer.

This paragraph is in the past tense because it spent two beads in the present
one, so a reader auditing the design against the code found a live hole
described here and no hole in the tree. MEASURED, with controls:
`use xi_fact_store::Memo` from `crates/xi-fact-store/tests/bdd_seam.rs` is
`error[E0603]` and the crate fails to compile. CONTROL:
`use xi_fact_store::Facts` in the same place compiles clean, so the probe can
see a success. DECOY: naming an item that does not exist at all answers
`error[E0432]`, not `E0603`, so the `E0603` is privacy and not absence; and a
trailing comment changes nothing. The lesson is the one this document keeps
relearning - a remedy written in the present tense survives its own landing and
then reads as a defect.

`get` is type-indexed dispatch rather than an enum match, which is what keeps
the small interface from becoming a god-function: "do anything to Nix" cannot
accumulate behind it, because each question is its own type in its own file.
That exclusion is structural, not a doc comment.

`open` takes an `Env` rather than reading the process environment, for the
reason the skill states as _accept dependencies, don't create them_ - and
because a consumer's BDD test is a reader too. Without it, a test in
`xi-develop` either pollutes `$XDG_STATE_HOME` or cannot be written. There is
precedent for the override shape in `XI_NIX_BIN`.

**There is deliberately no `trait FactStore`.** A swappable store hands every
consumer the power to inject a lying one, destroying the exact property the
module exists to provide. The judge called this the best call in the winning
design and I agree: one adapter is a hypothetical seam, and here the "variation"
is a capability nobody should have.

### LANDED: `Question` can produce an answer, and `get` OBTAINS

Bead `xi-lyxl`. The trait above is quoted from this section's first draft and it
fixed `Question` at an associated type, two constants and `discriminant` -
**none of which can produce an answer**. That was not a gap in an
implementation, it was a gap in this block, and it blocked `xi-watm.2.6`, `2.7`
and `2.8` for two beads while `Facts::get` had one body and it was
`Err(Error::NoAnswerObtained)`.

THE SPLIT THE NO-IO RULE FORCES, and it is the only shape that satisfies both
halves of `specs/xi-nix-facts/spec.md`'s one requirement. A question STATES an
invocation and DECODES a reply; the store RUNS what was stated. Two methods,
neither of which runs anything:

```rust
// crates/nix-facts, still no IO
pub trait Question {
  type Answer: Any + Clone + Send + Sync;
  const FAMILY: &'static str;
  const RECIPE: Recipe;
  fn discriminant(&self) -> String;
  fn ask(&self) -> Invocation;
  fn decode(&self, answer: &[u8]) -> Result<Self::Answer, String>;
}
```

`Invocation` is data: the argv after the binary, plus environment overrides. It
deliberately carries NO binary - the store supplies one from `Env`, because a
question that could choose its own runtime could be answered by a runtime the
installation key does not describe, and then the key would fail to move on an
upgrade for exactly those questions. Set-only environment overrides, because the
one override in the tree is `nix_trust.rs`'s `NIX_USER_CONF_FILES=""`, which is
a SET to empty and not a removal; section 2 calls that override part of the
QUESTION and this is where a question states it.

`Answer` is bounded because a tier has to HOLD it, and "tier order is
latency-only" means an answer a tier cannot hold would be the one question for
which a tier changes behaviour rather than latency. MEASURED: removing the bound
answers `error[E0277]` and the build fails. The bound is on the associated type
rather than on `get` because there are no consumers yet, so this is the moment
it is free.

**THE TENSION THIS BEAD WAS FILED TO RESOLVE, and the resolution.** A test must
not need a Nix store - that is what buying three crates bought - and obtaining
is IO. But this section forbids a `trait FactStore` precisely because a
swappable store lets every consumer inject a lying answer. Both hold, and the
resolution is that **the substitutable thing is BYTES and it is `pub(crate)`**:

- `Facts::get` is one line: `self.obtain(q, run)`.
- `Facts::obtain` is `pub(crate)` and takes the runner as a PARAMETER.
- `crates/xi-fact-store/src/obtaining.rs` is a `#[cfg(test)]` sibling of
  `mod facts`, so it reaches `obtain` and cannot read `Facts`' fields.

What that substitutes still goes through the question's own decode and is still
filed under the key `key_of` composed, so a recorded reply cannot skip either;
an injected `Q::Answer` would skip both. It is the same
surface-versus-capability distinction bead `xi-0bci` drew for `Memo`. The honest
narrowing: a consumer can ALREADY choose which bytes come back, by handing `Env`
a path to whatever it likes. What it cannot do is skip the decode, the key or
the tier.

What is NOT proven by any scenario is `get`'s own body, because exercising it
runs Nix. That is one expression - the choice of the real runner - and it is
declared on `get` itself.

**A question with no key is answered and never filed.** `key_of` returns `None`
for `FlakeSource` and `Derivation`, and `obtain` runs the cold path and retains
nothing, which is section 1's own rule for where a key cannot see its subject:
ask, return, store nothing. Refusing would make the store authoritative over
Nix; filing would file under a key blind to the thing it tracks.

**MEASURED, and it is section 1's `fingerprint` finding one layer down.** The
first shipped question is `ClosureSize`, on `Recipe::StorePath`,
`nix path-info --json --closure-size <path>`. Its reply has TWO INCOMPATIBLE
SHAPES on the two supported runtimes, both captured verbatim under
`crates/nix-facts/tests/fixtures`:

- `CppNix` 2.34.7 answers a JSON OBJECT keyed by store path, and ends its output
  with a newline. It also writes a deprecation warning about `--json-format` to
  stderr on a fully successful run, which is why a decode is fed stdout alone.
- Lix 2.95.2 answers a JSON ARRAY of records, each naming its subject in a
  `path` field, and ends with the closing bracket and no newline.

`--json-format 1` is not a way out: `CppNix` 2.34.7 accepts it and Lix 2.95.2
answers `error: unrecognised flag '--json-format'` and exits 1. This is the
strongest argument in the effort for mixing the installation into every key,
because what an answer MEANS moves between runtimes and a fact keyed without the
runtime that produced it would be read back under another shape's assumptions.

### Deletion test

Delete `nix-facts` and complexity does not vanish - it reappears as the six
partial representations that exist today, plus every call site re-deciding how
to ask. It earns its keep.

## 4. Lifetimes: three tiers, one mechanism

| Tier   | Holder              | Exists today                                                                                                                |
| ------ | ------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| memo   | in-process map      | YES, and consulted: bead `xi-lyxl`                                                                                          |
| daemon | the develop daemon  | PARTLY: `daemon/state_meta.rs` has a `StateMeta` catalogue, `state_responder.rs` has `StateEntry` and `FlakeOutputsPayload` |
| disk   | under the state dir | no, and this is what a cold `xi show` depends on                                                                            |

**Invariant: tier order is latency-only.** Every tier answers the same question
with the same key, so a tier that is absent, cold, corrupt or disabled changes
_how long_ an answer takes and never _what_ it is. That is what makes every
migration step abandonable mid-flight.

**The daemon memo must be invalidated by its watcher, not by time.** The
daemon's `IDLE_TIMEOUT_SECS` is 3600, so a memoised key could live an hour. It
already has a file watcher; invalidate on any event, which is a strict
over-approximation and therefore safe.

**WHICH LEGS OF THAT INVARIANT ARE ASSERTED THROUGH `get`, measured rather than
claimed.** Bead `xi-lyxl` wired the memo behind `Facts::get`, so the invariant
is now assertable at the entry point a consumer uses and not only against `Memo`
directly. COLD, WARM and CORRUPT are asserted there
(`crates/xi-fact-store/src/obtaining.rs`). DISABLED is NOT, because
`Facts::open` enables a memo unconditionally: the policy lever `Memo`'s own docs
argue for was weighed and OWED rather than taken, since a second constructor or
a third argument to `open` is surface bought for a setting the invariant says
cannot change an answer. It lands with step 2, where there are two tiers to
bisect BETWEEN and where `Env` is being extended anyway. Until then that leg is
asserted one level down, against `Memo`, and `Memo::disabled` carries an
`allow(dead_code)` naming this as its deletion condition. ABSENT is still
unassertable for the reason `Memo` records: absence is relative to a STACK of
tiers and nothing composes one yet.

## 5. The gate: three classes, not one

Phrased in the voice of the five that exist today, all of which read zero
findings and must keep doing so.

**Class 1, `nix-command-outside-facts`** - manifest level, modelled on
`crates/xtask/src/arch/presentation.rs`, which already bans a dependency name
per crate with per-crate exemptions and dev-dependency filtering. Swap its
`BANNED` for `["nix-command"]` and its homes for `nix-facts`, the composition
root, and the named act sites. Exact and zero false positives, because it reads
manifests.

**MEASURED landing state:** nine member crates declare `nix-command` today -
`xi`, `xi-agent`, `xi-core`, `xi-deploy`, `xi-develop`, `xi-flake`, `xi-remote`,
`xi-repl`, `xi-vm`.

**Class 2, `nix-command-reexport-leak`** - and this is the class every design
missed, without which the word "impossible" is a lie.

The winning design rested the guarantee on Cargo: "Cargo will not let you write
`nix_command::NixCommand::new(..)` in a crate that does not declare the
dependency; it is a compile error. That is bypass made impossible by the build
system." **VERIFIED false in this tree:**

- `crates/xi-core/src/command.rs:16` is
  `pub use nix_command::{CommandKind, NixCommand, find_real_nix_binary};`
- `crates/xi-darwin/src/darwin.rs:240` and `crates/xi-nixos/src/nixos.rs:497`
  both call `find_real_nix_binary()`
- neither `crates/xi-darwin/Cargo.toml` nor `crates/xi-nixos/Cargo.toml`
  declares `nix-command`

Seventeen crates name `xi-core`, so a manifest-only gate reports **green for all
of them while the door stands open**. This is the same shape as the design
system's `layer-reexport-leak` class, which exists precisely because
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
throughout and the gate lands with its allowlist pre-populated.** Every consumer
migrates while still able to compile against `nix-command`, and the latency-only
invariant means any step can be abandoned without changing an answer.

| Step | What lands                                                         | Tree after                                                                                                                                         |
| ---- | ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0    | the `path:`-fetcher measurement                                    | unchanged; one bead with a recorded result                                                                                                         |
| 1    | the crate, free keys only (`Installation`, `StorePath`), memo tier | three `OnceLock`s in `util.rs` deleted; `nix_trust.rs:114` and `sources/deployment.rs:396` migrated; nothing forbidden yet                         |
| 2    | the disk tier, on `StorePath` only                                 | first on-disk facts, on the family where a bug costs a recomputation rather than a wrong build                                                     |
| 3    | close the re-export, arm all three classes                         | `pub use` deleted from `command.rs:16`; `xi-darwin` and `xi-nixos` declare `nix-command` directly as legitimate act sites; allowlist pre-populated |
| 4    | `FlakeSource` and `Derivation` recipes                             | the expensive keys, after the cheap ones proved the mechanism                                                                                      |
| 5    | the six partial representations collapse                           | `FlakeSummary`, `FlakeReference`, `FlakeFeatures`, `DaemonFlakeArgs`, `FlakeFacts`, `FlakeOutputsPayload`                                          |
| 6    | the daemon tier reuses `state_responder`                           | across-process sharing while the devshell runs                                                                                                     |
| 7    | allowlist to zero, or each entry restated                          | the gate's own definition of done                                                                                                                  |

Step 1 before step 2 before step 4 is the ordering a judge insisted on and it is
right: prove the memo end to end on free keys, then prove the disk format on the
family that cannot go stale, and only then introduce a key that costs a
subprocess.

## 7. Not doing, and what it costs

- **Not reimplementing Nix's eval cache.** If Nix's own identity becomes
  readable, read it. Cost: we pay one `flake metadata` per cold key.
- **Not making the store authoritative.** Nix remains the source of truth; a
  cold miss must always be correct. Cost: no offline mode.
- **Not storing impure or `path:` facts.** Cost: those paths get no speed-up,
  which is the right trade against a wrong build.
- **Not touching any renderer.** The operator's ruling permits `xi show` and
  `xi os status` to own entirely separate `xi-view` components; what it forbids
  is two sources of data. Only the data path moves.

## 8. Where the judges disagreed, and the ruling

**Depth versus extensibility.** The flexible design scored lowest (55) and the
minimal highest (62). The depth judge's reasoning decides it: a registry of
traits makes every caller learn the extension mechanism to read one fact, which
is shallow by definition. Ruling: type-indexed `get` is the extension mechanism,
so adding a family is a new file and no interface change.

**Cold path versus daemon.** The cold-path design scored 59, second. Its concern
was right and is absorbed as the step 2/step 6 ordering: disk before daemon,
because the cold case is the one with no prior art and the one the operator's
speed-up actually rests on.

**One judge found no fatal flaw in the minimal design** and listed six attacks
it tried. That is worth more than an unexamined pass, and it is why the minimal
frame survives here despite losing its key.
