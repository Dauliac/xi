//! The one entry point, and the one place a key is composed.
//!
//! Was `crates/nix-facts/src/facts.rs` until bead `xi-c39m`. It moved
//! because [`Facts::get`] OBTAINS a fact and that crate performs no IO, so
//! the `get` written there could only ever fail; the crate docs carry the
//! full account.

use std::{
  any::TypeId,
  collections::HashMap,
  fmt,
  path::Path,
  sync::{PoisonError, RwLock},
};

use nix_command::NixCommand;
use nix_facts::{
  Env,
  Error,
  Installation,
  InstallationKey,
  Invocation,
  NoAnswer,
  Question,
  Recipe,
};

use crate::Memo;

/// The version of the key ENCODING, and the first thing in every key.
///
/// It is `format` from design.md section 2's tuple, and it answers a
/// different question from `DECODE_SCHEMA`: this one moves when the
/// bytes of a key change shape, that one when xi's reading of an ANSWER
/// changes. Bump it when [`Facts::key_of`] adds, drops or reorders a
/// component, and the cost is one cold start - every previously composed
/// key stops matching, which is the safe direction.
///
/// It is first so that a reader of a stored key can tell which encoding
/// to read the rest of it with before trying.
const KEY_FORMAT: &str = "1";

/// The version of xi's own decode of what Nix answered.
///
/// It is `schema` from design.md section 2's tuple. A fact is stored as
/// xi's reading of Nix's output, so a change to that reading makes every
/// stored answer a value of the old shape even though Nix, the flake and
/// the runtime are all untouched. Nothing else in the key can see that,
/// because nothing else in the key is about xi.
///
/// STORE-WIDE, which is COARSER than the design asks for, and the reason
/// is a trait this crate cannot reach. [`Question`] fixes its associated
/// items at an answer type, `FAMILY`, `RECIPE` and `discriminant`
/// (`crates/nix-facts/src/question.rs`), so there is no `Q::SCHEMA` to
/// read and a per-question schema cannot be spelled from here. The
/// consequence is declared rather than hidden: bumping this invalidates
/// every family at once and not just the one whose decode moved. That is
/// an over-approximation, so it costs time and never an answer - which is
/// exactly the latitude the tier invariant in `Memo` grants. It
/// becomes `Q::SCHEMA` in the bead that gives [`Question`] a decode
/// method, since that is the first code that can say what a schema is per
/// question.
const DECODE_SCHEMA: &str = "1";

/// The facts xi has learned from Nix, read by question type.
///
/// A CONSUMER learns one constructor and one reader - [`Facts::open`]
/// and [`Facts::get`] - which is the depth this module is argued from
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 3).
///
/// # Three public methods, not two, and why the third is here
///
/// This paragraph read "one constructor and one reader is the whole
/// interface a consumer learns" while there were three public methods,
/// so a reader checking the claim against the file found it false. The
/// third is [`Facts::key_of`], and it is public for one reason: the
/// scenarios that hold the composed key shut live in
/// `tests/bdd_seam.rs`, which is a separate crate, so `pub(crate)` was
/// not available to them.
///
/// That is a real trade and it is declared in design.md section 3
/// rather than left to be discovered. What was weighed:
///
/// * moving those scenarios in-crate would buy `pub(crate)` and would cost the
///   property they exist to demonstrate - that a question can be WRITTEN and a
///   key COMPOSED from outside this crate, by a test that cannot reach a
///   private field and so cannot cheat. The key is the one part of this design
///   that can turn a latency complaint into a wrong build, so its guard is the
///   one that must not be able to read the implementation.
/// * what `key_of` hands a consumer is a `String` and no capability. It obtains
///   nothing, stores nothing and reaches no tier. Composing a key is only
///   dangerous when something will FILE a fact under it, and the filing is
///   `get`'s, which answers nothing yet.
///
/// A tier is the opposite case and is treated as such: `Memo`
/// can ANSWER, so a consumer reaching it is a second access path and
/// not a widened surface. Bead `xi-0bci` is that one.
///
/// # There is deliberately no `trait FactStore`
///
/// This is a concrete struct and cannot be swapped, and that is the
/// point rather than an oversight. A swappable store hands every
/// consumer the power to inject one that lies - which destroys the
/// exact property the module exists to provide, since the property is
/// "a stale fact is never served" and a substitute implementation is
/// under no obligation to provide it. One adapter is a hypothetical
/// seam; here the "variation" is a capability nobody should have.
///
/// Testability does not need it. A fact is a plain value, so a test
/// constructs the answer it wants directly and asserts over it, and
/// the invalidation rules are reachable from that literal with no Nix
/// at all. That is what buying three crates bought.
pub struct Facts {
  env:          Env,
  /// The installation's contribution to every key this `Facts` composes.
  ///
  /// The KEY and not the [`Installation`], which is the whole of the
  /// "memoised once per process" half of bead `xi-watm.2.3` and is held
  /// by the type rather than by a test. [`Installation::key`] is called
  /// once, in [`Facts::open`], and the `Installation` is dropped there;
  /// after that there is nothing left in this struct to re-digest and
  /// nothing to re-sample, so two asks cannot disagree about which
  /// runtime answered.
  ///
  /// A field of type `Installation` would still have been correct and
  /// would have been re-digested per ask. A field holding a sampler - an
  /// `OnceLock<Installation>` filled on first use - would NOT have been
  /// correct, and that is the shape design.md section 3 refuses by name:
  /// a lazily filled installation has a key that silently omits the
  /// inputs it never sampled, which is the one failure class this design
  /// exists to prevent, and it looks like it works.
  installation: InstallationKey,
  /// The one tier this `Facts` consults, keyed by the composed key.
  ///
  /// `Memo<String>` and not `Memo<Q::Answer>` or anything per-family:
  /// one map for every question this process asks, partitioned by the
  /// key's `family` component. That is what "every tier answers the same
  /// question with the same key" requires - a tier per family could
  /// disagree with its siblings about what two asks mean, and then the
  /// difference between tiers would stop being latency.
  ///
  /// It is [`Memo::enabled`] for every `Facts`, which is the one thing
  /// `Memo`'s own docs argue should not be a default: "whether a tier is
  /// on is a policy the composition root owns ... so neither may be the
  /// one a construction site gets by saying nothing". That argument is
  /// accepted and the lever is OWED rather than taken, for a reason the
  /// invariant supplies: being disabled cannot change an answer, so the
  /// setting has no correctness content and a second constructor or a
  /// third argument to [`Facts::open`] is surface bought for an
  /// operability feature. It lands with the disk tier of bead
  /// `xi-watm.3.1`, where there are two tiers to bisect BETWEEN and
  /// where [`Env`] is being extended anyway. Until then
  /// [`Memo::disabled`] has no production caller and says so in its own
  /// `allow`.
  memo:         Memo<String>,
  /// Which question TYPE claimed each family, for as long as this
  /// `Facts` lives.
  ///
  /// THE FIX FOR A WRONG ANSWER, and the reason it is a field rather
  /// than a key component. Every component [`Facts::key_of`] composes is
  /// something a question DECLARES, so two distinct types that declare
  /// one family, one recipe and one discriminant compose a
  /// byte-identical key. MEASURED through [`Facts::obtain`]: the memo
  /// then served the first type's answer to the second, which is a tier
  /// changing WHICH answer comes back and is the one thing the
  /// latency-only invariant forbids.
  ///
  /// WHY TYPE IDENTITY IS NOT IN THE KEY, which was the other candidate
  /// fix and is the wrong one here. The key is a name a fact is filed
  /// under, and the disk tier of bead `xi-watm.3.1` digests it into a
  /// filename, so every component has to mean the same thing in the
  /// NEXT process. Neither spelling of a Rust type's identity does:
  /// `TypeId` is not stable across builds and `std::any::type_name`
  /// declines to be stable at all. A key carrying either would stop
  /// matching for reasons that have nothing to do with the fact, which
  /// is a cold start on every rebuild, and - worse - would make a
  /// recorded key unreadable by the process that has to prune it.
  /// `Question::FAMILY` is the one name for a question type that
  /// survives a process, so the key keeps carrying the family and this
  /// field makes the family's UNIQUENESS a thing something checks.
  ///
  /// A `TypeId` and not a `type_name`: see [`Question`], which argues
  /// the `'static` bound this needs.
  ///
  /// DECLARED BLIND SPOT, and it is the reason bead `xi-watm.3.1` may
  /// not land without a static check. This claim is per-PROCESS, so two
  /// colliding types are told apart only when both are asked by one
  /// `Facts`. A disk tier outlives the process: one run could file under
  /// a family from one type and the next run read it back from the
  /// other, and no claim map can see that. What closes it is a check
  /// over the whole program rather than over one run - the uniqueness of
  /// every declared `FAMILY`, enforced the way the architecture gate's
  /// classes are.
  claimed:      RwLock<HashMap<&'static str, TypeId>>,
}

impl Facts {
  /// Open the facts that are true of `env`, as answered by
  /// `installation`.
  ///
  /// Takes both rather than sampling either. See [`Env`] for why that is
  /// load-bearing and not a convenience; the argument for the
  /// `Installation` is the same one and one step stronger, because
  /// sampling it means resolving a binary, running it and reading every
  /// `nix.conf` in play.
  ///
  /// # Why the installation is REQUIRED and not optional
  ///
  /// A `Facts` cannot exist without one, so no key this type composes
  /// can be missing its installation component. That is what makes
  /// `crates/nix-facts/src/recipe/installation.rs`'s claim - that the
  /// installation is mixed into every other key - a property of the code
  /// rather than a statement of intent. An `Option` here, or a
  /// `with_installation` builder step, would make "a `Facts` that keys
  /// without one" expressible, and a family keyed by such a `Facts`
  /// would silently opt out of upgrade invalidation.
  ///
  /// # Why it can REFUSE, which is the half that was missing
  ///
  /// Requiring an `Installation` turned out not to be enough.
  /// `Installation::new(binary, version)` alone used to yield a `key()`
  /// and this function used to take it without complaint, so a
  /// COMPLETE-LOOKING composed key could be built from a runtime
  /// identity blind to four of its six inputs - no `nix.conf`, no
  /// experimental features, neither environment variable. The facts
  /// behind such a key survive a `nix.conf` edit and a feature being
  /// enabled, which is a fast stale answer and therefore a wrong build.
  ///
  /// The sentence that was supposed to prevent it said the installation
  /// is "complete or absent, never half-sampled". It was prose, it was
  /// false, and the suite's own fixtures were built the refuted way -
  /// so nothing would have gone red if the real composition root had
  /// been too. This function now asks
  /// [`nix_facts::Installation::unsampled`] and returns
  /// [`UnderSampled`] naming every input nobody looked up, and the
  /// `Result` is what makes a caller confront it: there is no `Facts`
  /// value for a half-sampled installation to be behind.
  ///
  /// What a refusal is NOT is an operator's problem. It means the code
  /// that sampled the runtime skipped a step, so the names in it are
  /// for whoever writes a composition root.
  ///
  /// # DECLARED BLIND SPOT: the two arguments can disagree
  ///
  /// `env.nix()` and the binary inside `installation` are both paths to
  /// a `nix`, and nothing here checks that they are the same path. A
  /// composition root that pairs them wrongly gets a key that follows
  /// the `Installation` and an [`Error`] that names the `Env`, so the
  /// damage is a misleading message and never a stale fact: the key
  /// still moves whenever the installation it was built from moves.
  ///
  /// The shape that would make the disagreement impossible is for
  /// [`Env`] to CARRY the `Installation`, which
  /// `crates/nix-facts/src/env.rs` anticipates in as many words - "the
  /// rest of the installation identity ... joins this type in the bead
  /// that computes that recipe". That is a change to `Env`, and `Env`
  /// was outside this bead's partition, so it is reported rather than
  /// taken.
  ///
  /// # Borrowed rather than consumed
  ///
  /// The `Installation` stays the composition root's, because the root
  /// has its own uses for it: xi prints a Nix version, and
  /// `Installation::variant` is what the runtime-dependent branches read
  /// (`crates/xi-core/src/util.rs`'s `get_nix_variant` is the existing
  /// one). Taking it by value would have signalled "this is yours now"
  /// and bought nothing, since `Installation` is [`Clone`] and a root
  /// that wanted a second one could make one either way. What stops a
  /// second, divergent installation from reaching a key is that this
  /// type keeps the KEY and not the value.
  ///
  /// # Errors
  ///
  /// [`UnderSampled`], when `installation` cannot answer for every one
  /// of its inputs. Argued above.
  pub fn open(
    env: Env,
    installation: &Installation,
  ) -> Result<Self, UnderSampled> {
    let unsampled = installation.unsampled();
    if !unsampled.is_empty() {
      return Err(UnderSampled { unsampled });
    }
    Ok(Self {
      installation: installation.key(),
      env,
      memo: Memo::enabled(),
      claimed: RwLock::new(HashMap::new()),
    })
  }

  /// The key `q`'s answer would be filed under, if one can be composed.
  ///
  /// This is the one function that composes a key. That matters beyond
  /// tidiness: `Memo` refuses to derive its own key precisely so that
  /// "every tier answers the same question with the same key" is
  /// provable, and it is only provable if the key is computed ONCE above
  /// the tiers and handed to each. So every tier that lands takes its
  /// key from here.
  ///
  /// # The canonical component order, written down exactly once
  ///
  /// CANONICAL ORDER: `format`, `schema`, `family`, `recipe-output`,
  /// `discriminant`, `installation`.
  ///
  /// That line is NORMATIVE, and it is the only statement of the
  /// sequence in the prose of the two files
  /// `the_component_order_is_stated_once_in_the_prose_this_scan_can_read`
  /// in `tests/bdd_seam.rs` reads. That scenario reds if a second one
  /// appears in either. This crate's module doc points here instead of
  /// restating it, because restating it is what went wrong: bead
  /// `xi-voza` was filed, fixed, and reopened three times over copies of
  /// the same sentence drifting apart one at a time. A sentence that
  /// exists once cannot disagree with itself.
  ///
  /// WHAT THIS PARAGRAPH USED TO CLAIM, and the measurement that moved
  /// it. It said the canonical line "is the only place in this crate the
  /// sequence should be spelled out" - present tense, on a pass that had
  /// not counted. An exhaustive scan of every `.rs` and `.md` file in
  /// the worktree found FIVE full statements of the order: this one and
  /// four others, three of which are still there. So the sentence was
  /// false at the moment it was written, which is this bead's own defect
  /// with the word "only" in front of it. The claim above is now about
  /// what a scenario CHECKS rather than about what a crate contains,
  /// because the first can be made true by a build and the second only
  /// by everybody remembering.
  ///
  /// The scan is worth reproducing rather than re-inventing. A one-line
  /// `rg` finds three of the five and reports success: every copy
  /// wrapped across a doc-comment line break, so no single line held the
  /// sequence. Flatten each RUN of doc-comment lines first, then look
  /// for the six component words with only short connective text between
  /// them. `order_statements` in `tests/bdd_seam.rs` is that method in
  /// Rust, and its own control scenario is what shows it is not just
  /// matching nothing.
  ///
  /// WHERE THE OTHER COPIES ARE, measured when this paragraph was
  /// written rather than recalled:
  ///
  /// * design.md section 2 keeps its own copy deliberately, because a spec has
  ///   to read standalone. It states the tuple and then defers to this line for
  ///   the normative sequence, so it is a copy a reader is told to distrust,
  ///   which is not the same thing as four copies that each claim to be the
  ///   answer.
  /// * `src/memo.rs` and `crates/nix-facts/src/recipe/store_path.rs` each still
  ///   restate it, both with the second and third components transposed.
  ///   Neither is a copy to CORRECT: correcting is what the three reopened
  ///   passes did, and it leaves the next reader a disagreement to rediscover.
  ///   Delete the spelling and point here, after which `memo.rs` can join the
  ///   scan's file list in one line.
  /// * `src/lib.rs` carried a third until this pass and no longer does, which
  ///   is what let it into the scan.
  ///
  /// `KEY_FORMAT`'s own doc is what makes the order contractual rather
  /// than cosmetic: it says to bump "when [`Facts::key_of`] adds, drops
  /// or reorders a component". So a reader reconciling a future change
  /// against a stale copy would reason about a sequence this function
  /// never emitted, and the whole point of a format number is that the
  /// order is part of the contract.
  ///
  /// The line is spelled with the TAGS this function emits rather than
  /// with the design's wording - `recipe-output` and not "recipe
  /// output", `discriminant` and not "question discriminant" - for two
  /// reasons. The tags are what a reader finds in a stored key, and
  /// they are what
  /// `the_documented_component_order_is_the_order_a_key_is_emitted_in`
  /// in `tests/bdd_seam.rs` reads this doc comment for: that scenario
  /// parses the sequence out of the line above and compares it against
  /// the tags of a key this function actually composed, so the two can
  /// no longer drift in silence. It is the guard that the four-way
  /// drift did not have.
  ///
  /// NO format bump was needed for any of those corrections, because
  /// nothing moved: the emission order has never changed and only its
  /// descriptions were wrong. Bumping would have cost one cold start for
  /// a typo.
  ///
  /// DECLARED BLIND SPOT, in the manner this crate's neighbours declare
  /// theirs. The scenarios read `src/facts.rs` and `src/lib.rs` and no
  /// other file, so a sequence that drifts in `src/memo.rs`, in
  /// `nix-facts` or in design.md is invisible to them. `memo.rs` is
  /// missing from that list for a measured reason and not by oversight:
  /// it still holds its copy, so adding it today lands a RED test rather
  /// than a guard. `tests/bdd_seam.rs`' own caveat records the other
  /// half of the cost - a guard that reads a file a sibling is editing
  /// flaps, and a harness that cannot tell a flap from a kill scores a
  /// no-op as a success.
  ///
  /// # `None` is a refusal, and it is the guard rather than a gap
  ///
  /// Two of the four recipes have an output this side of the seam
  /// already holds: [`Recipe::StorePath`]'s output is the store path,
  /// which is what a store-path question's own discriminant is, and
  /// [`Recipe::Installation`]'s output is the installation key this
  /// `Facts` was opened with. For those two the key is COMPLETE.
  ///
  /// [`Recipe::FlakeSource`] and [`Recipe::Derivation`] are the two that
  /// need a subprocess before there is anything to put in that slot -
  /// `locked.narHash` from `nix flake metadata`, and the `.drv` path
  /// from `nix eval --raw`. Returning a key for them would return one
  /// that is BLIND to the very thing it is supposed to track, and a
  /// `FlakeSource` fact filed under a key that cannot see the flake's
  /// source is the wrong-build failure this whole capability is built to
  /// prevent. So there is no key for them at all until there is a value
  /// for the slot, which is the one arrangement a later bead cannot
  /// forget its way past: it has to produce the output before it can
  /// produce a key.
  ///
  /// WHICH flake that value is about is not this function's to decide
  /// and is not obvious, so the bead that fills the slot has to read
  /// [`Recipe::FlakeSource`]'s own doc first: under the aggregate the
  /// flake nix was invoked on is xi's vendored wrapper and NOT the
  /// target, and the wrapper's hash is the same on every project. The
  /// contract is stated there once rather than restated here, because
  /// four-way drift of a key rule is a defect this module has already
  /// paid for.
  ///
  /// # Six components, and the one that is NOT here
  ///
  /// The tuple is six long and the recipe's NAME is not one of the six.
  /// A draft of this function put `recipe=store-path` in as a seventh
  /// component, on the unexamined grounds that the recipe is part of how
  /// a fact is identified. It was removed before it shipped, for the
  /// reason two of this module's neighbours have already recorded about
  /// their own deleted additions: no test could be written that it made
  /// pass. [`Question`] fixes `RECIPE` per TYPE and `FAMILY` per type as
  /// well, so two questions that shared a family would have to share a
  /// recipe, and the component could never differ while anything else
  /// held still. A key component nothing can distinguish is an
  /// untestable reassurance, and it is also one more thing a `format`
  /// bump has to carry.
  ///
  /// `KEY_FORMAT` and `DECODE_SCHEMA` are in the same position of
  /// being indistinguishable today, and they stay because design.md
  /// section 2 names both in the tuple and because each is the lever
  /// that makes a future encoding or decode change invalidate rather
  /// than mislead. What stands in for a scenario over them is
  /// `the_whole_key_is_spelled_out_so_a_change_to_it_is_deliberate` in
  /// `tests/bdd_seam.rs`, which pins the entire composed key as a
  /// hand-written literal: it cannot tell a wrong value from a right
  /// one, but it does fail if either is dropped, renamed or reordered.
  ///
  /// # The framing, and why it is not a `format!`
  ///
  /// Each component goes in as `tag=<byte length>:<value>` in a fixed
  /// order, so the encoding of a tuple of components is injective: a
  /// value cannot absorb the component after it, and no separator has to
  /// be forbidden inside a value. A `nix.conf` path, an attribute path
  /// and a family name can all contain any of the punctuation here.
  /// Plain concatenation would give `("a", "bc")` and `("ab", "c")` one
  /// key, which is two questions sharing one answer. See `framed`,
  /// which is the same argument `Installation::key`'s own `tagged`
  /// helper makes one crate out.
  ///
  /// It is READABLE and it is NOT path-safe, and the two go together. A
  /// key carrying `/nix/store/...` verbatim is a key an operator can
  /// read back out of a `--json` dump and match against the question
  /// they asked, which is worth more here than brevity. What it is not
  /// is a filename: the disk tier of bead `xi-watm.3.1` has to digest
  /// this string rather than spell a path with it, and digesting a key
  /// that is already unambiguous is always safe. Composing a shorter key
  /// HERE would not be, because a digest cannot be read.
  #[must_use]
  pub fn key_of<Q: Question>(&self, q: &Q) -> Option<String> {
    let discriminant = q.discriminant();
    let output = match Q::RECIPE {
      // The path itself, which for a question keyed this way is the
      // same string as its discriminant. design.md section 2 gives this
      // recipe's output as "the store path string", and a store-path
      // question is distinguished from the rest of its family by which
      // path it is about, so two components of the tuple coincide here.
      // Both are spelled out rather than one dropped, because they
      // coincide for THIS recipe and not by definition: a question may
      // be keyed by one path while being distinguished by something
      // else, and the day one is written the slot is already there.
      //
      // PARSED, not trusted (bead xi-keum): `RECIPE` is a const any
      // consumer can write, and this recipe's facts are immortal - a
      // non-store-path subject filed under it would be served stale
      // forever, with a perfectly well-formed key hiding it. So the
      // claim is checked at the one place every key passes through,
      // and a subject `StorePath::parse` refuses gets NO key: the
      // question still answers, uncached, which is the same
      // cost-a-recomputation outcome the family-collision guard
      // chose. `parse` is exactly the refusal the recipe's own doc
      // calls load-bearing.
      Recipe::StorePath => {
        if nix_facts::StorePath::parse(&discriminant).is_err() {
          return None;
        }
        discriminant.clone()
      },
      // The runtime's own identity, which is also the installation
      // component. A question about the installation is keyed by the
      // installation twice, and that is correct rather than redundant:
      // one slot is which runtime the fact is ABOUT and the other is
      // which runtime ANSWERED, and for this one family they are the
      // same runtime.
      Recipe::Installation => self.installation.as_str().to_owned(),
      // No key, rather than an incomplete one. Argued above.
      Recipe::FlakeSource | Recipe::Derivation => return None,
    };

    let mut key = String::new();
    framed(&mut key, "format", KEY_FORMAT);
    framed(&mut key, "schema", DECODE_SCHEMA);
    framed(&mut key, "family", Q::FAMILY);
    framed(&mut key, "recipe-output", &output);
    framed(&mut key, "discriminant", &discriminant);
    framed(&mut key, "installation", self.installation.as_str());
    Some(key)
  }

  /// Answer `q`, from the tier if it holds one and from Nix if not.
  ///
  /// THE ONE FUNCTION A CONSUMER LEARNS in order to read a fact.
  /// Everything behind it is this type's and not the caller's: which
  /// binary, which arguments, which tier answered, and what was filed
  /// under which key.
  ///
  /// Dispatch is by TYPE. The family, the recipe, the invocation, the
  /// decode and the answer type all come from `Q` rather than from
  /// anything this function matches on, so adding a question changes no
  /// interface and gives no existing caller anything new to read. See
  /// [`Question`].
  ///
  /// # Errors
  ///
  /// [`Error::NotAnswered`] when the invocation could not be run or
  /// refused to answer, and [`Error::Unreadable`] when Nix answered and
  /// `q`'s own decode could not read what it said. Both name the
  /// question and the runtime that was asked.
  ///
  /// WHAT IS GONE FROM HERE. This function used to have one body -
  /// `Err(Error::NoAnswerObtained)` - and could not return `Ok` for any
  /// question, because [`Question`] had no method that could produce an
  /// answer: a cold miss had nothing to call and a tier nothing to
  /// retain. Bead `xi-lyxl` is that gap closed, and the error variant is
  /// deleted rather than left warm, which is what its own doc demanded.
  ///
  /// # It is one line, and the line is the whole of what it adds
  ///
  /// Every decision is in [`Facts::obtain`], which takes the RUNNER as a
  /// parameter; this function's content is the choice of [`run`] as that
  /// runner. That split is the resolution of the one tension bead
  /// `xi-lyxl` was filed for. Obtaining is IO, and a test must not need
  /// a Nix store (`docs/adr/0001-three-crates-for-nix-state.md`), so
  /// something has to be able to stand in for running - while
  /// design.md section 3 forbids handing any consumer the power to
  /// inject an answer. [`Facts::obtain`] is `pub(crate)`, so what can
  /// stand in is not a capability a consumer has, which is the same
  /// distinction bead `xi-0bci` drew for `Memo`: surface is not
  /// capability.
  ///
  /// It is also narrower than an injected answer in a way that matters
  /// even in-crate. A recorded reply is BYTES, so it still goes through
  /// `q`'s own decode and is still filed under the key [`Facts::key_of`]
  /// composed. A substitute that returned a `Q::Answer` would skip both,
  /// and then the scenarios would be agreeing with themselves.
  ///
  /// DECLARED BLIND SPOT. No scenario can watch THIS function's body,
  /// because exercising it runs Nix. What is unproven is therefore one
  /// expression - that the runner handed over is [`run`] - and nothing
  /// else about the seam shares that gap.
  pub fn get<Q: Question>(&self, q: &Q) -> Result<Q::Answer, Error> {
    self.obtain(q, run)
  }

  /// Answer `q`, with `run` standing in for the one thing that runs.
  ///
  /// # What this function is, in order
  ///
  /// Compose the key, ask the tier, and on a miss ask `run` for the
  /// bytes and `q` to decode them. The tier is consulted ONLY through
  /// the key [`Facts::key_of`] composed, which is what makes "every tier
  /// answers the same question with the same key" a property of the code
  /// rather than of a convention: no tier here derives a key of its own.
  ///
  /// # A question with no key is answered and not filed
  ///
  /// [`Facts::key_of`] returns `None` for [`Recipe::FlakeSource`] and
  /// [`Recipe::Derivation`], whose recipe output has to be obtained
  /// before it exists. Such a question is still ANSWERED - a cold miss
  /// must always be correct, and refusing would make the store
  /// authoritative over Nix - and nothing is retained, because the only
  /// key available would be blind to the thing it tracks. That is
  /// design.md section 1's own rule for where a key cannot see its
  /// subject: **ask, return, store nothing.**
  ///
  /// # Why a FAILURE is not retained either
  ///
  /// `Memo::answer` keeps only the `Ok`, deliberately, and its own doc
  /// carries the reason: a tier that memoised a failure turns a
  /// transient one into a permanent non-answer, which changes WHAT comes
  /// back rather than how long it takes. Nothing here second-guesses
  /// that.
  ///
  /// # Errors
  ///
  /// As [`Facts::get`], which is this function with the real runner.
  pub(crate) fn obtain<Q: Question>(
    &self,
    q: &Q,
    run: impl FnOnce(&Invocation, &Path) -> Result<Vec<u8>, String>,
  ) -> Result<Q::Answer, Error> {
    let nix = self.env.nix();
    let cold = || {
      let said = run(&q.ask(), nix).map_err(|because| {
        Error::NotAnswered {
          family: Q::FAMILY,
          recipe: Q::RECIPE,
          discriminant: q.discriminant(),
          nix: nix.to_path_buf(),
          because,
        }
      })?;
      // `NoAnswer` is two readings, not one sentence, so the store is
      // the tier that turns them into two different errors. A decode
      // knows only what the bytes said; only here are the family, the
      // recipe, the discriminant and the `nix` on hand to name it. Bead
      // `xi-pbj1`: an absent store path used to arrive as `Unreadable`,
      // whose own doc says the remedy is never an operator's, which
      // sent the one person who could fix it to the wrong place.
      q.decode(&said).map_err(|no_answer| {
        match no_answer {
          NoAnswer::Absent => {
            Error::Absent {
              family:       Q::FAMILY,
              recipe:       Q::RECIPE,
              discriminant: q.discriminant(),
              nix:          nix.to_path_buf(),
            }
          },
          NoAnswer::Unreadable(because) => {
            Error::Unreadable {
              family: Q::FAMILY,
              recipe: Q::RECIPE,
              discriminant: q.discriminant(),
              nix: nix.to_path_buf(),
              because,
            }
          },
        }
      })
    };

    // `let ... else` rather than a `match`, which `clippy::option_if_let_else`
    // would ask to be a `map_or_else` - and that rewrite does not compile
    // here, because the cold path is an `FnOnce` and `map_or_else` wants it
    // in two places at once.
    let Some(key) = self.key_of(q) else {
      return cold();
    };
    // A family another TYPE already claimed buys no tier, so the two
    // cannot be served each other's answers. Argued on `claims`.
    if !self.claims::<Q>() {
      return cold();
    }
    self.memo.answer(key, cold)
  }

  /// Whether `Q` may read and write a tier under its own `FAMILY`.
  ///
  /// `true` for the first type to ask in a family and for every later
  /// ask by that same type; `false` for any OTHER type declaring the
  /// same family, which is a defect in the question set rather than
  /// anything an operator did.
  ///
  /// # What a refusal costs, and why it is not an error
  ///
  /// A refused family is answered COLD every time and nothing is filed,
  /// which is the arrangement [`Facts::obtain`] already uses for a
  /// recipe whose output needs a subprocess: **ask, return, store
  /// nothing** (design.md section 1). So a collision costs time.
  ///
  /// Returning an `Error` was weighed and rejected on the spec's own
  /// ranking. "A cold miss MUST always be correct. Nix remains the
  /// source of truth; the store memoises answers and never becomes
  /// authoritative over them" - and refusing to answer a question Nix
  /// would have answered is exactly the store becoming authoritative.
  /// The same requirement ranks the alternative: "a slow correct answer
  /// is a latency complaint; a fast stale answer is a wrong build". An
  /// error would also be WORSE than it looks, because which of the two
  /// colliding types got refused would depend on which was asked first,
  /// so one of two unrelated commands would fail depending on call
  /// order. Withholding a tier is order-dependent in the same way and
  /// the thing that varies is latency.
  ///
  /// The order dependence is therefore declared and not hidden: the
  /// first type to ask in a family keeps the tier for the life of this
  /// `Facts` and the others never get one. Both are correct; which one
  /// pays is whichever asked second.
  ///
  /// # Why the whole check is one `entry`
  ///
  /// `or_insert_with` makes the first claim and the comparison one
  /// operation under one write lock, so there is no window in which two
  /// threads both read "unclaimed" and both proceed. A read lock
  /// followed by a write would have one.
  fn claims<Q: Question>(&self) -> bool {
    let mut claimed =
      self.claimed.write().unwrap_or_else(PoisonError::into_inner);
    *claimed.entry(Q::FAMILY).or_insert_with(TypeId::of::<Q>)
      == TypeId::of::<Q>()
  }
}

/// Run `invocation` against the binary at `nix`, and hand back stdout.
///
/// THE ONLY PLACE IN THIS CRATE THAT SPAWNS ANYTHING, which is what the
/// architecture gate's `nix-command-outside-facts` class grants this
/// crate and no other (`crates/xtask/src/arch/facts.rs`, whose
/// `FACT_HOMES` holds this crate's name alone).
///
/// # Stdout is the answer and stderr is only a complaint
///
/// On success stderr is DISCARDED, and that is measured rather than
/// tidy: `nix path-info --json` on `CppNix` 2.34.7 writes a deprecation
/// warning about `--json-format` to stderr on a completely successful
/// run, so a decode fed both streams would be fed a sentence Nix did not
/// mean as the answer. On failure stderr is the whole of what a reader
/// has, so it is what the message carries.
///
/// # DECLARED: a binary is resolved here and thrown away
///
/// `NixCommand::raw` calls `nix_command::find_real_nix_binary`, which
/// reads `XI_NIX_BIN` and walks `PATH`, and `binary` then overrides it
/// with the one [`Env`] named. So this samples the process environment
/// for a value it discards - which is work, and is the shape design.md
/// section 3 forbids for the value it KEEPS. It is harmless because the
/// binary that runs is always the `Env`'s, and the honest fix is a
/// `NixCommand` constructor that takes a binary rather than finding one;
/// that is `crates/nix-command`'s own change and it was outside this
/// bead's partition.
///
/// # DECLARED: the ambient environment is inherited
///
/// Only `invocation`'s own overrides are set, so `NIX_CONFIG`,
/// `NIX_USER_CONF_FILES` and the rest reach the child as they are in
/// this process. That is correct rather than overlooked: those are
/// inputs the installation recipe DIGESTS (design.md section 2), so a
/// composed key already moves when any of them does, and clearing them
/// would make the store answer a question nobody asked.
fn run(invocation: &Invocation, nix: &Path) -> Result<Vec<u8>, String> {
  let said = NixCommand::raw()
    .binary(nix)
    .args(invocation.args())
    .envs(invocation.env().iter().map(|(key, value)| (key, value)))
    .output()
    .map_err(|why| why.to_string())?;

  if !said.status.success() {
    let complaint = String::from_utf8_lossy(&said.stderr);
    return Err(format!("it failed ({}): {}", said.status, complaint.trim()));
  }

  Ok(said.stdout)
}

/// Append one named component to `key`, length-prefixed.
///
/// The length is in BYTES and precedes the value, so a reader that knows
/// the component order can split the key back into its tuple without a
/// separator the values are forbidden to contain. That is the whole
/// reason this is a helper rather than one `format!`: every component
/// here is free text somebody else chose - a family name, an attribute
/// path, a store path, a digest - and plain concatenation gives two
/// different tuples one key whenever a boundary can be moved between
/// neighbours.
///
/// The tags are mixed into the key, so renaming one invalidates every
/// fact that carried it. That is a correct outcome and a cheap one, the
/// same way `Recipe::as_str`'s spelling is, but it should be a decision
/// rather than a side effect of tidying a word.
fn framed(key: &mut String, tag: &str, value: &str) {
  key.push_str(tag);
  key.push('=');
  key.push_str(&value.len().to_string());
  key.push(':');
  key.push_str(value);
}

/// What [`Facts::open`] says before it refuses: the inputs of the
/// installation that nobody sampled.
///
/// It is a REFUSAL rather than a warning, and the `Result` is the whole
/// mechanism: a half-sampled installation has no `Facts` to compose a
/// key with, so the key that would have failed to move is never built.
/// The alternative shapes were considered and are worse. A `bool` or an
/// `Option<Facts>` throws away which input to go and sample, and the
/// realistic mistake is one forgotten builder step out of four. A
/// `debug_assert` holds in tests and not in a release binary, which is
/// the wrong way round for a correctness guard. A doc comment is what
/// was there, and it is the thing this type replaces: the claim that an
/// installation is "complete or absent, never half-sampled" was false
/// for the whole life of that sentence.
///
/// The one shape that is strictly better is a value that cannot EXIST
/// half-sampled, so that this type and its check are both unnecessary.
/// That is `nix_facts::Installation`'s own constructor to change and it
/// is recorded in `openspec/changes/xi-nix-fact-repository/design.md`
/// section 3 as the end state; see
/// [`nix_facts::Installation::unsampled`] for why it was reported
/// rather than taken here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnderSampled {
  unsampled: Vec<&'static str>,
}

impl UnderSampled {
  /// The inputs nobody sampled, in the order the digest reads them.
  ///
  /// Never empty: an empty list is an installation that was sampled in
  /// full, and that one gets a [`Facts`] instead of this.
  #[must_use]
  pub fn unsampled(&self) -> &[&'static str] {
    &self.unsampled
  }
}

/// What a refusal says before it lists the inputs.
///
/// Its own const because `.rustfmt.toml` sets `format_strings`, which
/// wraps a long literal across a line continuation without treating an
/// escape sequence as atomic - so a sentence this long belongs
/// somewhere short rather than inside a `write!`.
const REFUSAL: &str = "this installation was never sampled for";

impl fmt::Display for UnderSampled {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{REFUSAL}: {}", self.unsampled.join(", "))
  }
}

impl std::error::Error for UnderSampled {}
