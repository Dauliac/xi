//! One question, one type, one file.

use std::any::Any;

use crate::{Invocation, NoAnswer, Recipe};

/// Something xi can ask about Nix, together with what the answer is.
///
/// # Why this is a trait and not a variant
///
/// The store's `get` - `xi_fact_store::Facts::get`, one crate out and
/// so not linkable from here - is indexed by this trait's implementor
/// rather than matching on an enum, and that exclusion is structural
/// rather than a doc comment
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 3). An
/// enum of questions is one type that every family has to be added to,
/// so "ask Nix anything" accumulates behind one entry point and the
/// entry point's signature has to widen to carry the union of every
/// answer. Here a new family is a new file: one type, one `impl`, no
/// change to any interface and nothing for an existing caller to read.
///
/// The cost is that a question cannot be chosen at runtime from a
/// string. That is accepted, and it is the half of the trade a reader
/// should know about, because it means a `--json` flag cannot be
/// handed a family name and asked to go fetch it.
///
/// # Asking is split in two, and that split IS the three-crate design
///
/// [`Self::ask`] states an invocation and [`Self::decode`] reads the
/// reply. Neither runs anything, because this crate performs no IO
/// (`docs/adr/0001-three-crates-for-nix-state.md`). The store runs what
/// [`Self::ask`] stated, against the binary its [`crate::Env`] names,
/// and hands the bytes back to [`Self::decode`].
///
/// WHAT THIS PARAGRAPH REPLACES, because the gap it records was the
/// blocker under three migrations and is worth being able to recognise
/// again. It read: "There is NO method here that produces an
/// [`Self::Answer`] ... So the store's `get` cannot return `Ok` for any
/// question yet, and today it does not." That was true for two beads,
/// and `xi_fact_store::Facts::get` had one body which was an error. It
/// was left as the design wrote it deliberately, "because the shape of
/// the missing method is the next real decision". Bead `xi-lyxl` is that
/// decision.
///
/// THE OPEN QUESTION IT NAMED, and the answer. It asked whether the
/// bytes a decode reads should be `&[u8]` or `&str`, noting that `&[u8]`
/// "is what a process writes and what a path on Linux is allowed to be"
/// while `&str` "is what `serde_json` wants and would move the UTF-8
/// decision out of each question and into the seam". It is `&[u8]`, and
/// the deciding argument is the second half of that sentence rather than
/// the first: moving the UTF-8 decision INTO the seam makes it one
/// decision for every family, and the seam is the one place that cannot
/// know whether a given family's answer is text. `serde_json::from_slice`
/// takes bytes, so the convenience the other spelling was argued from
/// does not exist.
///
/// A COLD MISS COSTS EXACTLY ONE INVOCATION, which is a property of this
/// shape and not of the store. One [`Self::ask`] per cold miss, one
/// [`Self::decode`] of its output; there is no place in this trait to
/// hang a second round trip, so a family cannot quietly become two
/// subprocesses.
///
/// # What a question may NOT be handed
///
/// An ANSWER, through [`crate::Env`] or through anything else. An `Env`
/// that could carry answers is a swappable store wearing data's
/// clothes, and it would hand every consumer the power to inject a lying
/// one - which is the exact capability the absence of a `trait
/// FactStore` exists to withhold.
///
/// Note where the store's own test seam therefore had to go, because the
/// two requirements look contradictory and are not. A test must be able
/// to supply a RECORDED reply with no Nix store, so something has to
/// stand in for running. What stands in is a parameter of a
/// crate-private function in `crates/xi-fact-store`, not a public one
/// here: recorded BYTES still go through this trait's own decode, under
/// this trait's own key, so the substitution cannot skip either. An
/// injected ANSWER would skip both.
///
/// # Why the trait is `'static`, which is a bound on the QUESTION
///
/// A question type has to be TELLABLE APART from every other question
/// type, and the store is what has to do the telling. [`Self::FAMILY`]
/// is the name a question declares for itself and it is the only name
/// that survives a process, so it is the name a key carries; but nothing
/// stops two types declaring one family, and when two do, every
/// component of their key agrees and the tier serves one type's answer
/// to the other. MEASURED as a wrong answer through the store's own
/// entry point, which is why bead `xi-lyxl` was reopened.
///
/// `xi_fact_store::Facts` closes that by holding which TYPE claimed each
/// family, and the only type identity Rust guarantees to be unique is
/// `std::any::TypeId`, which exists for `'static` types alone.
/// `std::any::type_name` needs no bound and was rejected: its own
/// documentation declines to guarantee that two distinct types get
/// distinct strings, and the failure direction of a collision there is
/// the wrong answer this bound exists to prevent.
///
/// WHAT IT COSTS, stated rather than discovered: a question may not
/// BORROW its subject. It has to own it, or hold a `&'static` one. That
/// is no cost at all today - every question in this tree holds owned
/// data or a `&'static str`, measured - and [`Self::Answer`] already
/// carries the same restriction through [`Any`], so the bound does not
/// introduce the restriction to this trait so much as finish it.
pub trait Question: 'static {
  /// What this question comes back as.
  ///
  /// It is per-question rather than a shared union, so a caller of
  /// `get` gets the one type it asked about and never has to unwrap a
  /// variant it knows cannot occur.
  ///
  /// # Why it is bounded, and why the bound is on the TYPE
  ///
  /// A tier holds answers, and the tier contract is that **tier order is
  /// latency-only**: every tier answers the same question with the same
  /// key, so a tier that is absent, cold, corrupt or disabled changes
  /// how long an answer takes and never what it is (design.md section
  /// 4). An answer a tier cannot HOLD breaks that by construction - it
  /// would be the one kind of question for which a tier changes
  /// behaviour rather than latency - so being holdable is a property of
  /// an answer and belongs here.
  ///
  /// The bound is on the associated type rather than on `get`, which was
  /// the other shape available. A `where Q::Answer: ...` on `get` is
  /// invisible until a caller trips it, and it would let a question
  /// exist that cannot be asked through the only entry point there is.
  /// Stated here it is one sentence a question author reads once.
  ///
  /// It costs nothing today and would have cost every consumer later:
  /// there are no consumers yet, so this is the moment the bound is free
  /// (bead `xi-lyxl`). [`Clone`] because an answer is served to every
  /// asker while staying held for the next one; [`Any`] because a tier
  /// holds answers of many families in one map; [`Send`] and [`Sync`]
  /// because the develop daemon is the process a tier matters most in and
  /// it is multi-threaded.
  type Answer: Any + Clone + Send + Sync;

  /// The family of questions this one belongs to.
  ///
  /// Mixed into the key, so it partitions facts: two questions with
  /// the same discriminant and different families cannot collide.
  /// Stable across releases by intent, since renaming one invalidates
  /// every fact in its family.
  ///
  /// # It MUST be unique to this type, and that is an obligation
  ///
  /// This paragraph replaces an assumption. The sentence above says two
  /// questions with different families cannot collide, and the converse
  /// was left to be inferred: two types with the SAME family and the
  /// same discriminant collide completely, because every other
  /// component of their key is equal too. MEASURED as a wrong answer -
  /// the tier served the first type's answer to the second - which is
  /// why bead `xi-lyxl` was reopened.
  ///
  /// So a family name is this type's own and no other type's, and that
  /// is not left to care. `xi_fact_store::Facts` holds which TYPE
  /// claimed each family and withholds a tier from any other type
  /// declaring it, so a collision costs a recomputation instead of an
  /// answer. See the `'static` paragraph above for why that check needs
  /// a `TypeId` and what it cannot see, which is a second process.
  const FAMILY: &'static str;

  /// How the subject of this question is identified.
  ///
  /// Chosen by the question's author, never by the caller. See
  /// [`Recipe`].
  const RECIPE: Recipe;

  /// What distinguishes this instance from the others in its family.
  ///
  /// A `String` rather than a borrow because most discriminants are
  /// built rather than stored: a question about a flake output is
  /// keyed by an attribute path it assembles, not by a field it holds.
  /// The allocation is once per ask, against a key computation that is
  /// at minimum a digest and at worst a subprocess.
  fn discriminant(&self) -> String;

  /// The invocation that would answer this question.
  ///
  /// Stated and not run. See [`Invocation`] for what it may and may not
  /// carry, and why the binary is not among it.
  ///
  /// It is called on a COLD MISS only, so a question may build its argv
  /// here rather than hold one.
  fn ask(&self) -> Invocation;

  /// Read `answer`, the bytes [`Self::ask`]'s invocation wrote to
  /// stdout.
  ///
  /// Stdout and not stderr, and that is a decision a reader will want
  /// the reason for. MEASURED on this machine: `nix path-info --json`
  /// on `CppNix` 2.34.7 writes a deprecation warning about
  /// `--json-format` to stderr on a completely successful run, so a
  /// decode fed both streams would be fed a sentence Nix did not intend
  /// as the answer. The store reports stderr when the invocation FAILS,
  /// where it is the only thing a reader has.
  ///
  /// # Errors
  ///
  /// [`NoAnswer`], which the store wraps with the identity of the
  /// question and of the runtime that answered.
  ///
  /// WHAT THIS REPLACES, and the measurement that moved it. It was a
  /// bare `String` - "a `String` rather than a type because WHY is the
  /// whole of what a decode knows" - and the first half of that is still
  /// true: a decode does not know which `nix` produced the bytes or
  /// which `Facts` asked for them, and [`NoAnswer::Unreadable`] still
  /// carries exactly the sentence it carried. What was wrong is "the
  /// whole". MEASURED on both supported runtimes: `nix path-info` exits
  /// 0 for a store path that is not there, so the only thing that can
  /// tell "the subject is missing" from "I could not read this" is the
  /// decode, and a sentence gave it no way to say which. Bead `xi-pbj1`
  /// is that gap, and `String` still converts into the reading that does
  /// not claim absence, so a decode with no notion of it writes what it
  /// always wrote.
  fn decode(&self, answer: &[u8]) -> Result<Self::Answer, NoAnswer>;
}
