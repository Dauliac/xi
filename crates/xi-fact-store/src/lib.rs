//! How long a fact lives, when it is stale, and the one way to obtain one.
//!
//! A FACT is one piece of state xi learned from Nix, carried with the
//! identity of the thing it was learned about (`GLOSSARY.md`). The types a
//! fact is expressed in live in `nix-facts`, which performs no IO and names
//! no xi crate. This crate owns the three things that one deliberately does
//! not: the LIFETIME of a fact, the decision that it has gone stale, and
//! the invocation that obtains it when no tier can answer.
//!
//! # Why this is a crate of its own, and why two files moved into it
//!
//! [`Facts`] and `Memo` were committed in `crates/nix-facts` at 6c98ef6
//! and moved here by bead `xi-c39m`. The reason is a contradiction between
//! two sentences of one requirement in
//! `openspec/changes/xi-nix-fact-repository/specs/xi-nix-facts/spec.md`:
//! `nix-facts` "MUST perform no IO", and the fact store "is the only
//! module that obtains a fact by running anything". [`Facts::get`]
//! OBTAINS, and obtaining means running Nix, so `get` could not live
//! there.
//!
//! What makes that more than a tidiness argument is that the
//! implementation PROVED it rather than arguing it. The `get` that landed
//! in `nix-facts` returned `Error::NoAnswerObtained` unconditionally, and
//! no amount of care inside that crate could have written anything else.
//! That variant is spelled as a code span and not as a link because bead
//! `xi-lyxl` deleted it; an intra-doc link to a deleted item is a broken
//! one, and the sentence is history rather than a reference. It was found
//! by the agent on bead `xi-watm.2.6`,
//! which tried to USE the interface to migrate three `OnceLock`s and could
//! not - and which refused the two available workarounds for reasons worth
//! keeping, because both are still forbidden from here:
//!
//! * calling `Memo` directly from a consumer is the SECOND ACCESS PATH this
//!   design forbids. One access path is the property the whole thing is for, so
//!   a consumer names [`Facts`] and never a tier.
//!
//!   IT NO LONGER COMPILES, and this paragraph read "AND IT STILL COMPILES"
//!   for exactly as long as it did. The crate move did half of it -
//!   `nix_facts::Memo` is gone and `nix-facts` exports no tier - and bead
//!   `xi-0bci` did the other half: the tier is `pub(crate)`, the `pub use` of
//!   it that used to sit at the foot of this file is gone, and
//!   `tests/bdd_memo_tier.rs` no longer exists. That file was the proof the
//!   path was EXERCISED and not merely open, because an integration test is a
//!   separate crate and its `use xi_fact_store::Memo;` resolved.
//!
//!   Where its six scenarios went, and why not into `memo.rs`. They are the
//!   `tier` module at the foot of this file. A module beside `mod memo` is not
//!   a descendant of it, so they reach `enabled`, `disabled`, `answer` and
//!   `invalidate_all` and still cannot read the tier's map or either of its
//!   private helpers - `error[E0616]`, measured, not assumed. That is exactly
//!   what the integration test could see, so the access path closed at no cost
//!   to what the scenarios observe and at no gain in what they can agree with.
//!   A `#[cfg(test)]` module inside `memo.rs` would have handed them the
//!   private state, and a guard against a wrong answer is the last thing that
//!   should be able to read the implementation.
//!
//!   And why this is NOT the remedy [`Facts::key_of`] got, which the bead
//!   asked for consistency about: a key is a `String` and no capability, while
//!   a tier can ANSWER. Surface is not capability (bead `xi-mp43`).
//! * collapsing the three statics into one `OnceLock<Installation>` is unsafe
//!   for a subtler reason: a lazily filled installation has a key that silently
//!   omits the inputs it never sampled, which is the "key that fails to move"
//!   failure mode this design exists to prevent.
//!
//! `Memo` came across with [`Facts`] rather than staying beside the
//! types, because a tier is a lifetime concern and lifetime is this crate's
//! job. It only looked like it belonged next to the types because it was
//! the cheapest tier to write first.
//!
//! # The rule this crate lives by, which is not `nix-facts`' rule
//!
//! `nix-command` and `nix-facts` may name NO `xi-*` crate at all
//! (`docs/adr/0001-three-crates-for-nix-state.md`). This crate may, and is
//! held back from one thing instead: **it must never name a CONSUMER**, a
//! crate that asks for facts. A store that can reach its own caller is a
//! store that caller cannot be changed without, and the edge is also how a
//! fact would come to be obtained twice by two routes.
//!
//! That is the same shape as the architecture gate's
//! `renderer-names-consumer` class (`crates/xtask/src/arch/edges.rs`), and
//! `tests/bdd_manifest_discipline.rs` is where it fails the build instead
//! of a review. Today this crate names exactly one other crate,
//! `nix-facts`, so the permission is unused; that test is where the
//! conditions for using it are written down.
//!
//! # What is deliberately not here yet
//!
//! Bead `xi-c39m` MOVED a stub. Bead `xi-lyxl` made it answer, so the two
//! bullets that used to stand here are superseded and are quoted rather
//! than quietly dropped, because a reader auditing this design against
//! the code should be able to see which claim moved.
//!
//! * IT READ "**[`Facts::get`] still answers nothing**, and the error it
//!   returns still says so by name ... [`nix_facts::Question`] has no method
//!   that can produce an answer, so a cold miss has nothing to call and a tier
//!   would have nothing to retain." `Question` has two such methods now -
//!   [`nix_facts::Question::ask`] states an invocation and
//!   [`nix_facts::Question::decode`] reads the reply, and neither runs
//!   anything. `Error::NoAnswerObtained` is DELETED, which is what its own doc
//!   said must happen in the commit that gave `get` a tier to read.
//! * IT READ "**One tier, and [`Facts`] does not consult it.**" [`Facts`] holds
//!   a `Memo` keyed by the composed key and [`Facts::get`] asks it, so three of
//!   the four states the tier invariant names - COLD, WARM and CORRUPT - are
//!   now asserted through the entry point a consumer uses, in
//!   `src/obtaining.rs`. DISABLED is not, because [`Facts::open`] enables a
//!   memo unconditionally; that lever is weighed and OWED to bead
//!   `xi-watm.3.1`, and `Memo::disabled` says so at its own definition. ABSENT
//!   is still unassertable, for the reason `memo.rs` records: absence is
//!   relative to a STACK of tiers, the disk tier is bead `xi-watm.3.1` and the
//!   daemon tier is sequenced behind it, so nothing composes one yet.
//!
//!   THE PRICE THAT WENT WITH THEM. This paragraph read that "every item in
//!   that module is dead code in a build that does not compile tests, so it
//!   carries one `#![allow(dead_code)]` whose deletion condition is the first
//!   consultation". That consultation happened, the module-wide attribute is
//!   gone, and MEASURED: `cargo check -p xi-fact-store` with it deleted
//!   reported four diagnostics before and reports exactly two now,
//!   `Memo::disabled` and `Memo::invalidate_all`. Each carries its own
//!   targeted `allow` naming its own deletion condition, so the attribute can
//!   no longer hide anything else in that file.
//!
//! A KEY IS COMPOSED, and this paragraph used to deny it. It read "No key
//! is composed ... That is bead `xi-watm.2.3`, reopened for exactly this
//! half of its title", which was true when written and false by the time
//! anybody read it - the same defect that reopened that bead, inverted.
//! Prose promising code that does not exist and prose denying code that
//! does are one failure with two signs, and this is a crate's front door,
//! so it is the worst place for either.
//!
//! What is true now: [`Facts::key_of`] composes design.md section 2's
//! six-component tuple as length-framed records in a fixed order, for
//! the two recipes whose output is held on this side of the seam. The
//! components and their sequence are declared on [`Facts::key_of`]'s own
//! doc comment, on the line it marks `CANONICAL ORDER:`, and this
//! paragraph deliberately does not repeat them. [`Facts::open`] takes an
//! installation, keeps only its `InstallationKey`, and REFUSES one that
//! was never sampled in full, so "the installation is mixed into every
//! other key" is a property of the types rather than a sentence in a doc
//! comment. `tests/bdd_seam.rs` carries the seam's scenarios and the
//! mutation tables that show each guard going red.
//!
//! TWO THINGS WERE DELETED FROM THAT PARAGRAPH rather than corrected,
//! and both for the same reason. It used to spell the tuple out as
//! `(format, family, schema, ...)`, with the second and third components
//! transposed against what `key_of` emits, and it used to say
//! `tests/bdd_seam.rs` "carries the eighteen scenarios" when that file
//! held nineteen and its own run line said so. Bead `xi-voza` was filed,
//! fixed and reopened three times because each pass CORRECTED the copies
//! it could reach, which leaves the next reader a disagreement to
//! rediscover. A restated sequence and a hand-maintained count are the
//! same defect: a fact that lives here cannot change when the file it
//! describes changes. Pointing at the declaration costs a reader one
//! hop, and a count nobody writes down cannot be wrong.
//! `the_component_order_is_stated_once_in_the_prose_this_scan_can_read`
//! in `tests/bdd_seam.rs` now reds if a statement of the order comes
//! back into this file.
//!
//! What is still absent is a tier to file an answer under:
//!
//! * **`Recipe::FlakeSource` and `Recipe::Derivation` take no key at all.**
//!   Each needs a subprocess before its recipe output exists, and a key
//!   composed without that slot would be blind to the one thing it tracks. The
//!   refusal is the guard: a later bead has to produce the output before it can
//!   produce a key.
//! * **A half-sampled installation is refused and not yet unrepresentable.**
//!   `nix_facts::Installation::key` still exists on a value that was never
//!   fully sampled; what cannot exist is a [`Facts`] built from one, so no
//!   COMPOSED key can carry a blind installation. The stronger shape - a
//!   constructor that takes every input at once - is recorded in design.md
//!   section 3 and is `nix-facts`' own constructor to change.

// One concept per file, re-exported flat, which is the layout `nix-facts`
// uses and for the same reason: a consumer writes `xi_fact_store::Facts`,
// so which file a tier is defined in stays a decision this crate can
// revisit without breaking a path somebody imported.
mod facts;
mod memo;
// A SIBLING of `mod facts` and not a `#[cfg(test)]` module inside it, for
// the reason `tier` is a sibling of `mod memo`: a sibling sees exactly the
// crate-visible surface a future in-crate caller will see - here
// `Facts::obtain` - and cannot read `Facts`' fields. A guard against a
// wrong answer is the last thing that should be able to read the
// implementation.
#[cfg(test)] mod obtaining;

pub use crate::facts::{Facts, UnderSampled};
// NOT `pub use`, and that line is what bead `xi-0bci` was: a tier can
// ANSWER, which is a second path to a fact and the one thing the facade
// exists to own. The name stays at the crate root because `facts.rs`
// reaches it through five `crate::Memo` intra-doc links and because the
// `tier` scenarios below import it from here; neither counts as a use in
// a build without tests, which is the whole of what the allow is for.
//
// While this stays `pub(crate)`, widening it in one file is not possible:
// `pub use crate::memo::Memo;` against a crate-visible struct is
// `error[E0365]`, measured on this tree, and the scan in `tier` catches
// the other order.
// The `#[allow(unused_imports, reason = "read by intra-doc links and by
// `tier`")]` that used to sit on this line is gone, because `facts.rs`
// now imports the name through it: bead `xi-lyxl` gave `Facts` a
// `Memo<String>` field and `Facts::obtain` asks it. MEASURED: `cargo
// check -p xi-fact-store` is clean without the attribute.
pub(crate) use crate::memo::Memo;

#[cfg(test)]
mod tier {
  //! Tier order is latency-only, proven on the tier with no excuse.
  //!
  //! `openspec/changes/xi-nix-fact-repository/design.md` section 4
  //! states the invariant every tier is built against: **every tier
  //! answers the same question with the same key, so a tier that is
  //! absent, cold, corrupt or disabled changes HOW LONG an answer takes
  //! and never WHAT it is.** That is what makes any step of the
  //! migration in section 6 abandonable mid-flight, so the invariant is
  //! this tier's deliverable and the map is only how it is delivered.
  //!
  //! Each scenario below therefore asserts TWO things, and would be
  //! worth little asserting either alone: which answer came back, and
  //! how many times the thing behind the tier was asked for it. The
  //! first without the second passes for a memo that retains nothing at
  //! all; the second without the first passes for a memo that retains a
  //! wrong value forever.
  //!
  //! The expected answers are literals measured on this machine and are
  //! never recomputed here, so no assertion below can agree with the
  //! code by construction.
  //!
  //! Everything runs with no Nix store, no flake, no network and no
  //! subprocess, which is the property
  //! `docs/adr/0001-three-crates-for-nix-state.md` split three crates to
  //! buy.
  //!
  //! # Why these are here and not in `tests/`, and not in `memo.rs`
  //!
  //! They were `tests/bdd_memo_tier.rs` until bead `xi-0bci`. An
  //! integration test is a separate crate, so holding them there
  //! required [`Memo`] to be public - which is a SECOND ACCESS PATH to a
  //! fact, the one thing this crate's facade exists to own, and one that
  //! was exercised rather than merely open.
  //!
  //! This module is a SIBLING of `mod memo` rather than a `#[cfg(test)]`
  //! module inside it, and that is deliberate. A sibling sees exactly
  //! the crate-visible surface a future in-crate caller will see:
  //! [`Memo::enabled`], [`Memo::disabled`], [`Memo::answer`] and
  //! [`Memo::invalidate_all`], and NOT the map or the two private
  //! helpers behind them. So the scenarios kept the property that
  //! justified keeping them out of the crate in the first place - a
  //! guard that cannot read the implementation cannot agree with it -
  //! and the access path still closed. Measured: reading the map from
  //! here is `error[E0616]: field entries of struct Memo is private`,
  //! and the same line inside `memo.rs` compiles.

  #![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "a test must be allowed to insist on the shape it set up"
  )]

  use std::cell::Cell;

  use crate::Memo;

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
  /// answer that changed under a memo is the only way to tell dropping
  /// an entry apart from never having held it, and that measurement
  /// found three real runtimes reachable from one devshell here - so
  /// "the answer to this key changed" is a thing that happens rather
  /// than a contrivance.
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

  /// Lines of `source` declaring an item more visible than the crate.
  ///
  /// Comment lines are dropped first, because `memo.rs` has to be able
  /// to write the word it forbids in order to explain why it forbids it,
  /// and a scan that counted prose would forbid its own rationale.
  ///
  /// A free function over text rather than an inline loop, so that the
  /// table in
  /// [`the_scan_reports_widening_and_not_crate_visibility`] can hold it
  /// against inputs whose verdict is known. A scan of one known-good
  /// file passes identically when it detects nothing at all.
  fn widened(source: &str) -> Vec<&str> {
    source
      .lines()
      .filter(|line| !line.trim_start().starts_with("//"))
      .filter(|line| {
        line.split_whitespace().any(|word| {
          word == "pub" || (word.starts_with("pub(") && word != "pub(crate)")
        })
      })
      .map(str::trim)
      .collect()
  }

  /// GIVEN lines a tier's source may and may not contain
  /// WHEN each is scanned by [`widened`]
  /// THEN every widened spelling is reported
  /// AND no crate-visible or commented one is
  ///
  /// The CONTROL for the scenario below it, and it is here because this
  /// effort has shipped five guards that reported green while guarding
  /// nothing. A detector that matched nothing would pass the scan of
  /// `memo.rs` whether the tier were sealed or wide open; these rows are
  /// the half of the result that makes the other half mean something.
  ///
  /// Three of the rejected rows are not the obvious spelling. A space
  /// before the restriction, `pub(super)` and `pub(in crate)` are what a
  /// bypass actually looks like - the same shape as the quoted key and
  /// the spaced dot that walked past a config-header guard three fixes
  /// in a row.
  #[test]
  fn the_scan_reports_widening_and_not_crate_visibility() {
    for widened_line in [
      "pub struct Memo<K> {",
      "  pub fn answer<A, E>(",
      "  pub const fn disabled() -> Self {",
      "pub (crate) struct Memo<K> {",
      "  pub(super) fn enabled() -> Self {",
      "  pub(in crate) fn invalidate_all(&self) {",
    ] {
      assert_eq!(
        widened(widened_line),
        [widened_line.trim()],
        "a scan blind to this spelling passes on a sealed tier and on a \
         reopened one alike, which is a guard that guards nothing"
      );
    }

    for kept in [
      "pub(crate) struct Memo<K> {",
      "  pub(crate) fn answer<A, E>(",
      "  entries: Option<RwLock<HashMap<K, Arc<dyn Any + Send + Sync>>>>,",
      "/// Every item here was public until bead `xi-0bci`.",
      "//! the `pub use` that used to sit at the foot of this file",
    ] {
      assert!(
        widened(kept).is_empty(),
        "the scan must not red on `{kept}`: a guard that forbids explaining \
         itself gets deleted rather than obeyed"
      );
    }
  }

  /// GIVEN the tier's own source
  /// WHEN every line that is not a comment is scanned
  /// THEN no item is declared more visible than this crate
  ///
  /// The compiler cannot hold this: a widened method on a crate-private
  /// type compiles silently, which is the shape the regression would
  /// take. What the compiler DOES hold is the other order - `pub use` of
  /// a crate-visible struct is `error[E0365]` - so between the two, the
  /// hole cannot be reopened one file at a time the way it was opened.
  ///
  /// Why it matters that it reds rather than being reviewed: the tier
  /// was public from `nix-facts` through the crate move and past one
  /// bead that renamed the hole instead of closing it (`xi-0bci`), and
  /// every step of that was readable prose nobody's build disagreed
  /// with.
  #[test]
  fn the_tier_declares_no_item_beyond_this_crate() {
    let widened_items = widened(include_str!("memo.rs"));

    assert!(
      widened_items.is_empty(),
      "a tier item visible outside this crate is a second path to a fact, and \
       the facade exists to be the only one: {widened_items:?}"
    );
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
  /// This is the memo's answer to a judge's finding, which is that a
  /// memo living too long is a stale serve rather than a slow one. The
  /// develop daemon's `IDLE_TIMEOUT_SECS` is 3600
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
      "after invalidation the held answer must be gone, not merely \
       re-confirmed"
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
  /// which is a bug a later bead can introduce, and this is what it
  /// would cost: a miss. The two implementations this rules out are the
  /// one that panics on the mismatch, because a key bug would then be a
  /// crash in front of an operator, and any that serves the held bytes
  /// anyway.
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
      "an answer of the asked type must come back, from the runtime if the \
       memo holds something else under that key"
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
  /// non-answer, and that changes WHAT comes back rather than how long
  /// it takes. It is the one case where paying the cold path repeatedly
  /// is the correct behaviour, so it is pinned before a tier exists that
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
      "the cold path must be reached again, so nothing was held for a key \
       that was never answered"
    );
  }
}
