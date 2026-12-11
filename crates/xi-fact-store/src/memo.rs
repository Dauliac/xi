//! The first tier, and where the tier contract gets established.
//!
//! Was `crates/nix-facts/src/memo.rs` until bead `xi-c39m`. A tier is a
//! lifetime concern and lifetime is this crate's job; it only looked like
//! it belonged beside the fact types because it was the cheapest tier to
//! write first, and because it performs no IO itself - which turns out to
//! say where it MAY live, never where it SHOULD.

// THE BLANKET ALLOW THAT WAS HERE IS GONE, and the condition it named is
// what removed it. It read `#![allow(dead_code, reason = "no in-crate
// caller until a tier is consulted")]` and said "DELETE THIS with the
// first in-crate consultation of a tier". Bead `xi-lyxl` is that
// consultation: `Facts` holds a `Memo<String>` and `Facts::obtain` asks
// it, so `Memo`, `enabled`, `answer`, `served` and `retain` all have a
// production caller.
//
// Measured rather than predicted, which is how the blanket one was
// argued too. `cargo check -p xi-fact-store` with the attribute deleted
// reported FOUR diagnostics before that consultation existed and reports
// exactly TWO now: `associated function disabled is never used` and
// `method invalidate_all is never used`. Those two carry their own
// `allow` at their own definitions, each with its own deletion
// condition, so the attribute can no longer hide a defect anywhere else
// in this file - which is the whole of what a blanket allow costs.
//
// `expect` rather than `allow` is still WRONG for the two that remain,
// and that measurement has not moved: with `#![expect(dead_code)]` here,
// `cargo check -p xi-fact-store --all-targets` reported `this lint
// expectation is unfulfilled` for the `lib test` target, because the
// `tier` scenarios one file over DO use every item. The attribute would
// move the warning rather than remove it.

use std::{
  any::Any,
  collections::HashMap,
  hash::Hash,
  sync::{Arc, PoisonError, RwLock},
};

/// Answers this process has already been given, held by key.
///
/// The simplest of the three tiers in
/// `openspec/changes/xi-nix-fact-repository/design.md` section 4, and
/// the one that must exist before the others, because it is where the
/// contract all three are built against is stated:
///
/// **Tier order is latency-only.** Every tier answers the same question
/// with the same key, so a tier that is absent, cold, corrupt or
/// disabled changes HOW LONG an answer takes and never WHAT it is.
///
/// That is the deliverable, not the map. It is what lets any step of the
/// migration in section 6 be abandoned mid-flight: a half-landed tier
/// can only cost time. The six `tier` scenarios in this crate's root
/// module assert THREE of the four states that clause names - cold,
/// corrupt and disabled - and every one of them was watched to fail
/// against a deliberately broken memo rather than assumed to. They were
/// `tests/bdd_memo_tier.rs` until bead `xi-0bci`, for the reason the
/// visibility section below gives.
///
/// ABSENT is the state it does NOT assert, and this sentence read
/// "asserts each of the four states" until an adversarial verifier
/// measured it. A tier is absent only relative to a STACK of tiers, and
/// nothing composes one yet, so absence has no shape here to take. The
/// nearest thing is [`Self::disabled`], whose map is literally absent,
/// and that is a different claim.
///
/// # It does not assemble its key, deliberately
///
/// A key is a tuple of six components and NONE of them is composed
/// here. The generic `K` is opaque to this type, which only hashes and
/// compares it.
///
/// The sequence is declared exactly once, on [`crate::Facts::key_of`]'s
/// own doc comment, on the line it marks `CANONICAL ORDER:`. This
/// paragraph used to restate it, with the second and third components
/// transposed against what the code emits, and that copy is DELETED
/// rather than corrected: bead `xi-voza` was filed, fixed and reopened
/// three times because each pass corrected the copies it could reach and
/// left the next reader a disagreement to rediscover. A sentence that
/// exists once cannot disagree with itself. Deleting it is also what
/// lets this file join the file list of
/// `the_component_order_is_stated_once_in_the_prose_this_scan_can_read`
/// in `tests/bdd_seam.rs`, which that scenario's own blind-spot note
/// says it could not do while the copy was here.
///
/// That is the invariant's own requirement and not a convenience. "Every
/// tier answers the same question with the same key" is only provable if
/// the key is computed ONCE above the tiers and handed to each of them.
/// A tier that derived its own key could disagree with its siblings
/// about what two asks mean, and then the difference between tiers would
/// stop being latency - which is the one thing the contract forbids and
/// the thing nothing downstream could detect.
///
/// # It performs no IO, which is now a property and not a permission
///
/// This paragraph read "No IO, which is why it can live here" while this
/// file sat in `crates/nix-facts`, and the reasoning was backwards: the
/// crate it was in forbade IO, so "performs none" was the condition for
/// being allowed to stay. The crate it is in now allows IO, and this
/// type still performs none - it retains what it is handed and asks a
/// closure for what it has not been handed. The expensive thing behind
/// that closure - a subprocess, a read of the state dir, a round trip to
/// the develop daemon - stays on the caller's side.
///
/// That is worth keeping deliberately rather than by inheritance. The
/// disk and daemon tiers DO perform IO, and the invariant above says all
/// three must answer identically; a tier that cannot fail on its own is
/// the one the other two are read against.
///
/// # It is `pub(crate)`, which is a capability decision and not tidying
///
/// Every item here was public and re-exported from the crate root until
/// bead `xi-0bci`, which is how `tests/bdd_memo_tier.rs` - a separate
/// crate - held six scenarios against it. That re-export was a SECOND
/// ACCESS PATH TO A FACT rather than a wide surface: a consumer that
/// named the tier could obtain an answer without the facade, which is
/// the one thing `openspec/changes/xi-nix-fact-repository/design.md`
/// section 3 forbids. It is deliberately NOT the answer
/// [`crate::Facts::key_of`] got, and the distinction is SURFACE versus
/// CAPABILITY (bead `xi-mp43`): a composed key is a `String` that
/// obtains nothing, stores nothing and reaches no tier, so it may be
/// public for the sake of a guard that cannot read private state.
/// Answering IS the capability.
///
/// Two layers hold it shut and neither is a convention. The scan in
/// this crate's `tier` module reds if any item here stops being
/// crate-visible, which the compiler cannot do for us - a widened
/// method on a crate-private type compiles silently, and that is the
/// shape a regression would take. And while the struct is
/// crate-visible, re-exporting it at the crate root is
/// `error[E0365]: Memo is only public within the crate, and cannot be
/// re-exported outside`, measured on this tree, so the hole cannot be
/// reopened one file at a time the way it was opened.
///
/// The scenarios moved to the crate root module rather than into a
/// `#[cfg(test)]` module in this file, and that placement is the whole
/// of what the move buys. A module beside `mod memo` is not a
/// descendant of it, so those scenarios reach [`Self::enabled`],
/// [`Self::disabled`], [`Self::answer`] and [`Self::invalidate_all`]
/// and CANNOT reach `entries`, [`Self::served`] or [`Self::retain`] -
/// measured, `error[E0616]: field entries of struct Memo is private`.
/// That is exactly what the integration test could see, so closing the
/// access path cost no assertion and bought the scenarios no new way to
/// agree with the implementation. A `#[cfg(test)]` module here would
/// have handed them the private state, which is the one thing a guard
/// against a wrong answer must not be able to read.
///
/// # Two limits, declared rather than discovered
///
/// * **It is shared by `&` and is therefore locked, not owned.** The develop
///   daemon is the process this tier matters most in and it is multi-threaded,
///   so every method takes `&self` and the map sits behind an `RwLock`. A
///   poisoned lock is recovered with [`PoisonError::into_inner`] rather than
///   propagated: the only mutation here replaces a whole entry, so a panic
///   elsewhere cannot leave a torn one, and refusing to serve afterwards would
///   be this tier changing an answer - which is the one thing it may not do.
/// * **Nothing is evicted but everything, and only when asked.** There is no
///   size bound and no eviction policy. Within one process the key set is the
///   set of distinct questions that process asks, which is small and bounded by
///   the code rather than by input. A long- lived holder - the daemon - is the
///   case where that stops being true, and its answer is
///   [`Self::invalidate_all`] driven by its watcher. The disk tier's growth is
///   a different problem with its own bead; this is not it.
// WHY THE LINT IS WRONG HERE, and it is the only `allow` in this file
// that argues with a tool rather than with a build. `redundant_pub_crate`
// reasons about reachability TODAY: `mod memo` is private, so making this
// item fully visible would widen nothing, and the lint says to. Taking
// its suggestion restores exactly the hole bead `xi-0bci` closed. The
// crate-visible spelling is what makes re-exporting the tier at the
// crate root `error[E0365]: Memo is only public within the crate, and
// cannot be re-exported outside` - measured on this tree - so the hole
// takes two files to reopen instead of the one line it was opened with.
// What the lint calls redundant is the second of the two layers.
#[allow(
  clippy::redundant_pub_crate,
  reason = "crate visibility is what makes a root re-export E0365"
)]
pub(crate) struct Memo<K> {
  /// `None` is a disabled tier.
  ///
  /// An `Option` rather than a `bool` beside a map, so that a disabled
  /// memo has nowhere to put an answer. A flag can be read wrongly by
  /// one of two methods; an absent map cannot be written to at all.
  entries: Option<RwLock<HashMap<K, Arc<dyn Any + Send + Sync>>>>,
}

impl<K> Memo<K> {
  /// A memo that retains answers, holding none yet.
  ///
  /// There is no `new` and no [`Default`] on purpose. Whether a tier is
  /// on is a policy the composition root owns, and the invariant says
  /// both settings are correct - so neither may be the one a
  /// construction site gets by saying nothing.
  #[must_use]
  pub(crate) fn enabled() -> Self {
    Self {
      entries: Some(RwLock::new(HashMap::new())),
    }
  }

  /// A memo that retains nothing, ever.
  ///
  /// This exists because the invariant makes it a legitimate
  /// configuration rather than a test affordance: "a tier that is
  /// absent, cold, corrupt or DISABLED changes how long an answer takes
  /// and never what it is". A tier that could not be turned off would
  /// leave that clause unassertable, and an unassertable clause of a
  /// correctness invariant is a hope.
  ///
  /// It is also the shape a bisect wants. If an operator reports a
  /// wrong answer, disabling the tier is the one-line experiment that
  /// decides whether the tier is implicated, and it is only a valid
  /// experiment because turning it off cannot change a correct answer.
  // DELETE THIS when a composition root can choose the policy. The lever
  // belongs with the disk tier of bead `xi-watm.3.1`, where there are two
  // tiers to bisect BETWEEN and where `nix_facts::Env` is being extended
  // anyway; `Facts::open` enables a memo unconditionally today and
  // `crate::Facts`' own field doc argues why that is the cheaper trade.
  // The scenarios in `crate::tier` use this, so it is dead only in a
  // build that compiles no tests.
  #[allow(dead_code, reason = "no composition root chooses a tier policy yet")]
  #[must_use]
  pub(crate) const fn disabled() -> Self {
    Self { entries: None }
  }
}

impl<K: Eq + Hash> Memo<K> {
  /// Answer `key`, asking `ask` only if this memo cannot.
  ///
  /// `ask` is the tier's cold path and is the only thing here that can
  /// cost anything. It returns a `Result` because the cold path can
  /// fail - Nix can be absent, or can refuse - and the caller has to be
  /// told which.
  ///
  /// `A` must be [`Clone`] because an answer is served to every asker
  /// while staying held for the next one. Answers are small by nature
  /// (a version string, a store path, a sorted feature list), so the
  /// clone is cheap, and it keeps the storage representation out of the
  /// answer type: an `Arc<Q::Answer>` in the seam would make every
  /// consumer carry the tier's bookkeeping in its own types.
  ///
  /// # Errors
  ///
  /// Whatever `ask` returns, unchanged. Nothing here can fail on its
  /// own.
  pub(crate) fn answer<A, E>(
    &self,
    key: K,
    ask: impl FnOnce() -> Result<A, E>,
  ) -> Result<A, E>
  where
    A: Any + Clone + Send + Sync,
  {
    if let Some(held) = self.served(&key) {
      return Ok(held);
    }

    // Only the `Ok` is retained, and the `?` is what makes that true.
    // A tier that memoised the whole `Result` - which is what anyone
    // trying to stop paying for a failing subprocess would reach for -
    // turns a transient failure into a permanent non-answer, and that
    // changes WHAT comes back rather than how long it takes.
    // PROVEN: retaining `ask()` whole instead reds exactly
    // `a_failed_ask_is_not_held_as_though_it_were_an_answer` and
    // leaves the other scenarios green.
    let answer = ask()?;
    self.retain(key, answer.clone());
    Ok(answer)
  }

  /// Drop everything held, so the next ask of every key is cold.
  ///
  /// Whole-memo rather than per-key, and that is the right shape for
  /// the only caller that will have one. The develop daemon's
  /// `IDLE_TIMEOUT_SECS` is 3600
  /// (`crates/xi-develop/src/daemon/server.rs:72`), so a key memoised
  /// in that process can live an hour, and a memo that lives too long
  /// is a stale serve rather than a slow one. design.md section 4 says
  /// to invalidate from the daemon's WATCHER and not on a timer: a
  /// watcher event names a path, not a key, and mapping one to the
  /// other would be a guess about which facts a file can influence.
  /// Dropping everything is a strict over-approximation, so it is safe
  /// by construction, and the cost it pays is exactly the cost the
  /// invariant says a tier is allowed to pay - time.
  ///
  /// There is deliberately no expiry and no clock here. A time-based
  /// rule serves a stale answer for the length of its window by design,
  /// and no window is short enough to make that a latency question.
  // DELETE THIS with the daemon tier, bead `xi-watm.6.1`. The caller this
  // exists for is the develop daemon's file watcher, and the daemon
  // cannot be named from here at all - it lives in `xi-develop`, a fact
  // consumer - so the tier has to arrive by inversion and this method
  // waits for the transport that brings it.
  #[allow(dead_code, reason = "its caller is the daemon watcher")]
  pub(crate) fn invalidate_all(&self) {
    let Some(entries) = self.entries.as_ref() else {
      return;
    };

    entries
      .write()
      .unwrap_or_else(PoisonError::into_inner)
      .clear();
  }

  /// What is held for `key`, if it is an `A`.
  fn served<A>(&self, key: &K) -> Option<A>
  where
    A: Any + Clone + Send + Sync,
  {
    let held = {
      let entries = self
        .entries
        .as_ref()?
        .read()
        .unwrap_or_else(PoisonError::into_inner);
      Arc::clone(entries.get(key)?)
    };

    // A mismatch is a MISS and never a panic. The key carries the
    // family (design.md section 2), so two answer types under one key
    // means a key was assembled wrongly - and the invariant says a
    // corrupt tier costs time and not an answer. Panicking here would
    // turn a later bead's key bug into a crash in front of an
    // operator; returning `None` turns it into a recomputation.
    // PROVEN: replacing this with a panic on the mismatch reds exactly
    // `a_held_answer_of_the_wrong_type_is_a_miss_and_not_a_wrong_answer`
    // and leaves the other scenarios green.
    held.downcast_ref::<A>().cloned()
  }

  /// Hold `answer` under `key` for the next asker.
  fn retain<A>(&self, key: K, answer: A)
  where
    A: Any + Send + Sync,
  {
    let Some(entries) = self.entries.as_ref() else {
      return;
    };

    let mut entries = entries.write().unwrap_or_else(PoisonError::into_inner);
    entries.insert(key, Arc::new(answer));
  }
}
