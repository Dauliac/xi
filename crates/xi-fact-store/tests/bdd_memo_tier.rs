//! Tier order is latency-only, proven on the tier with no excuse.
//!
//! `openspec/changes/xi-nix-fact-repository/design.md` section 4 states
//! the invariant every tier is built against: **every tier answers the
//! same question with the same key, so a tier that is absent, cold,
//! corrupt or disabled changes HOW LONG an answer takes and never WHAT
//! it is.** That is what makes any step of the migration in section 6
//! abandonable mid-flight, so the invariant is this tier's deliverable
//! and the map is only how it is delivered.
//!
//! Each scenario below therefore asserts TWO things, and would be worth
//! little asserting either alone: which answer came back, and how many
//! times the thing behind the tier was asked for it. The first without
//! the second passes for a memo that retains nothing at all; the second
//! without the first passes for a memo that retains a wrong value
//! forever.
//!
//! The expected answers are literals measured on this machine and are
//! never recomputed here, so no assertion below can agree with the code
//! by construction.
//!
//! Everything runs with no Nix store, no flake, no network and no
//! subprocess, which is the property
//! `docs/adr/0001-three-crates-for-nix-state.md` split three crates to
//! buy.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::cell::Cell;

use xi_fact_store::Memo;

/// What `nix --version` says on this machine, captured verbatim.
///
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`
/// line 47. A literal rather than anything derived here: an assertion
/// that recomputed its expected value the way the code under test does
/// would pass by construction and could never disagree.
const LIX_VERSION: &str = "nix (Lix, like Nix) 2.95.2";

/// What a different runtime on this machine says, captured verbatim.
///
/// Same measurement, line 52. The second literal exists because an
/// answer that changed under a memo is the only way to tell dropping an
/// entry apart from never having held it, and that measurement found
/// three real runtimes reachable from one devshell here - so "the
/// answer to this key changed" is a thing that happens rather than a
/// contrivance.
const CPPNIX_VERSION: &str = "nix (Nix) 2.34.8";

/// One already-assembled key.
///
/// A literal, and that is the point rather than a shortcut: the memo
/// does not assemble a key, because "every tier answers the same
/// question with the same key" is only provable if the key is computed
/// once ABOVE the tiers and handed to each. See [`Memo`]'s own docs.
const KEY: &str = "1/installation/1/nix-version";

/// A second key, differing from [`KEY`] only in its discriminant.
const OTHER_KEY: &str = "1/installation/1/nix-variant";

/// What a runtime that will not answer says.
///
/// A type of its own rather than a string, because one scenario below
/// turns on a memo being unable to hold one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Refused;

/// A stand-in for the one thing every tier sits in front of: asking.
///
/// It counts the asks, because the only thing a tier is permitted to
/// change is how many of them there are. It can refuse, because the
/// cold path it stands for is a subprocess and a tier has to behave
/// correctly when one fails.
struct Runtime {
  asks:   Cell<u32>,
  answer: Result<&'static str, Refused>,
}

impl Runtime {
  /// A runtime that answers `answer` and has not been asked yet.
  const fn answering(answer: &'static str) -> Self {
    Self {
      asks:   Cell::new(0),
      answer: Ok(answer),
    }
  }

  /// A runtime that will not answer, and has not been asked yet.
  const fn refusing() -> Self {
    Self {
      asks:   Cell::new(0),
      answer: Err(Refused),
    }
  }

  /// Ask it, which is the expensive thing in production.
  fn ask(&self) -> Result<String, Refused> {
    self.asks.set(self.asks.get() + 1);
    self.answer.map(str::to_owned)
  }

  /// How many times it has been asked.
  const fn asks(&self) -> u32 {
    self.asks.get()
  }
}

/// GIVEN an enabled memo, cold, and one assembled key
/// WHEN the same key is answered twice
/// THEN both answers are the measured literal
/// AND the runtime behind the memo was asked exactly once, so the
///   second answer differed from the first in latency alone
#[test]
fn a_warm_memo_answers_exactly_what_the_cold_one_answered() {
  let memo: Memo<&str> = Memo::enabled();
  let runtime = Runtime::answering(LIX_VERSION);

  let cold = memo.answer(KEY, || runtime.ask()).expect("it answers");
  let warm = memo.answer(KEY, || runtime.ask()).expect("it answers");

  assert_eq!(
    cold, LIX_VERSION,
    "a cold memo must serve what the runtime said"
  );
  assert_eq!(
    warm, LIX_VERSION,
    "a warm memo must serve the same answer, not a different one"
  );
  assert_eq!(
    runtime.asks(),
    1,
    "the second answer must have come from the memo, or this tier changed \
     nothing but the wall clock it exists to save"
  );
}

/// GIVEN an enabled memo warm on one key
/// WHEN a different key is answered
/// THEN it is asked rather than served, so the memo keys on the key
#[test]
fn a_different_key_is_not_served_the_first_keys_answer() {
  let memo: Memo<&str> = Memo::enabled();
  let version = Runtime::answering(LIX_VERSION);
  let variant = Runtime::answering("lix");

  let _ = memo.answer(KEY, || version.ask()).expect("it answers");
  let other = memo
    .answer(OTHER_KEY, || variant.ask())
    .expect("it answers");

  assert_eq!(
    other, "lix",
    "a second key must get its own answer and not the first key's"
  );
  assert_eq!(variant.asks(), 1, "a cold key must reach the runtime");
}

/// GIVEN one enabled memo and one disabled memo
/// WHEN each answers the same key twice
/// THEN all four answers are the measured literal, so being disabled
///   changed no answer
/// AND the enabled memo asked once while the disabled one asked twice,
///   so the only thing being disabled changed was how often the cold
///   path ran
///
/// This is the invariant's whole statement in one scenario: cold, warm
/// and disabled, with the answer held fixed and the ask count the only
/// thing that moves.
#[test]
fn a_disabled_memo_answers_what_an_enabled_one_answers() {
  let enabled: Memo<&str> = Memo::enabled();
  let disabled: Memo<&str> = Memo::disabled();
  let behind_enabled = Runtime::answering(LIX_VERSION);
  let behind_disabled = Runtime::answering(LIX_VERSION);

  let enabled_cold = enabled
    .answer(KEY, || behind_enabled.ask())
    .expect("it answers");
  let enabled_warm = enabled
    .answer(KEY, || behind_enabled.ask())
    .expect("it answers");
  let disabled_first = disabled
    .answer(KEY, || behind_disabled.ask())
    .expect("it answers");
  let disabled_second = disabled
    .answer(KEY, || behind_disabled.ask())
    .expect("it answers");

  for (which, answer) in [
    ("enabled, cold", &enabled_cold),
    ("enabled, warm", &enabled_warm),
    ("disabled, first ask", &disabled_first),
    ("disabled, second ask", &disabled_second),
  ] {
    assert_eq!(
      answer, &LIX_VERSION,
      "{which} must answer the measured literal: tier state may change \
       latency and never the answer"
    );
  }

  assert_eq!(
    behind_enabled.asks(),
    1,
    "an enabled memo must spend the cold path once"
  );
  assert_eq!(
    behind_disabled.asks(),
    2,
    "a disabled memo must retain nothing, or it is not disabled"
  );
}

/// GIVEN an enabled memo warm on a key, whose subject then changes
/// WHEN the memo is invalidated and the key is answered again
/// THEN the new answer comes back and the old one does not
/// AND the same memo served the OLD answer before the invalidation, so
///   the invalidation is what made the difference rather than the two
///   runtimes merely differing
///
/// This is the memo's answer to a judge's finding, which is that a memo
/// living too long is a stale serve rather than a slow one. The develop
/// daemon's `IDLE_TIMEOUT_SECS` is 3600
/// (`crates/xi-develop/src/daemon/server.rs:72`), so a memoised key in
/// that process could live an hour. A tier with no way to be
/// invalidated could not be used there safely at all, which is why
/// `Memo::invalidate_all` exists before the daemon tier does.
#[test]
fn an_invalidated_memo_serves_the_new_answer_and_not_the_old() {
  let memo: Memo<&str> = Memo::enabled();
  let before = Runtime::answering(LIX_VERSION);
  let after = Runtime::answering(CPPNIX_VERSION);

  let cold = memo.answer(KEY, || before.ask()).expect("it answers");
  let warm = memo.answer(KEY, || after.ask()).expect("it answers");

  memo.invalidate_all();

  let fresh = memo.answer(KEY, || after.ask()).expect("it answers");

  assert_eq!(cold, LIX_VERSION, "the cold ask reaches the runtime");
  assert_eq!(
    warm, LIX_VERSION,
    "while warm the memo must serve the held answer, so the runtime \
     disagreeing with it is not yet visible"
  );
  assert_eq!(
    fresh, CPPNIX_VERSION,
    "after invalidation the held answer must be gone, not merely re-confirmed"
  );
  assert_eq!(
    after.asks(),
    1,
    "the runtime must be reached exactly once: not while the memo was warm, \
     and once after it was invalidated"
  );
}

/// GIVEN a memo holding a number under a key
/// WHEN that key is answered as a string
/// THEN the string answer comes back from the runtime
/// AND nothing panicked, so a corrupt tier cost a recomputation and
///   not an answer
///
/// This is the CORRUPT leg of the invariant, and it is reachable here
/// because a key is a string of components rather than a type. The
/// family is one of those components (design.md section 2), so two
/// answer types under one key means the key was assembled wrongly -
/// which is a bug a later bead can introduce, and this is what it would
/// cost: a miss. The two implementations this rules out are the one
/// that panics on the mismatch, because a key bug would then be a crash
/// in front of an operator, and any that serves the held bytes anyway.
#[test]
fn a_held_answer_of_the_wrong_type_is_a_miss_and_not_a_wrong_answer() {
  let memo: Memo<&str> = Memo::enabled();
  let runtime = Runtime::answering(LIX_VERSION);

  let number: u64 = memo
    .answer(KEY, || Ok::<u64, Refused>(2_095_002))
    .expect("the literal answers");
  let text = memo.answer(KEY, || runtime.ask()).expect("it answers");

  assert_eq!(number, 2_095_002, "the first ask is an ordinary cold one");
  assert_eq!(
    text, LIX_VERSION,
    "an answer of the asked type must come back, from the runtime if the memo \
     holds something else under that key"
  );
  assert_eq!(
    runtime.asks(),
    1,
    "the mismatch must be served as a miss, so the cold path runs"
  );
}

/// GIVEN a memo whose cold path failed for a key
/// WHEN the same key is answered again and the cold path succeeds
/// THEN the answer comes back
/// AND the cold path was reached, so the failure was not held
///
/// A tier that memoised failures would turn a transient one - a Nix
/// that was busy, a store that was locked - into a permanent
/// non-answer, and that changes WHAT comes back rather than how long it
/// takes. It is the one case where paying the cold path repeatedly is
/// the correct behaviour, so it is pinned before a tier exists that
/// would be tempted to optimise it.
#[test]
fn a_failed_ask_is_not_held_as_though_it_were_an_answer() {
  let memo: Memo<&str> = Memo::enabled();
  let refusing = Runtime::refusing();
  let runtime = Runtime::answering(LIX_VERSION);

  let refused: Result<String, Refused> = memo.answer(KEY, || refusing.ask());
  let answered = memo.answer(KEY, || runtime.ask()).expect("it answers");

  assert_eq!(
    refused,
    Err(Refused),
    "a failed cold path must be reported as the failure it was"
  );
  assert_eq!(refusing.asks(), 1, "the failing cold path did run");
  assert_eq!(
    answered, LIX_VERSION,
    "the next ask must get the answer, not the earlier refusal"
  );
  assert_eq!(
    runtime.asks(),
    1,
    "the cold path must be reached again, so nothing was held for a key that \
     was never answered"
  );
}
