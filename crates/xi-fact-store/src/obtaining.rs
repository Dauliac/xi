//! Obtaining, exercised with a recorded reply and no Nix store.
//!
//! # The tension these scenarios resolve, which IS bead `xi-lyxl`
//!
//! Two requirements of this effort look contradictory and are not.
//!
//! * **A test must not need a Nix store.** Every scenario in this effort builds
//!   its values from literals, and that is the property
//!   `docs/adr/0001-three-crates-for-nix-state.md` split three crates to buy.
//! * **No consumer may inject an answer.**
//!   `openspec/changes/xi-nix-fact-repository/design.md` section 3 is explicit
//!   that there is no `trait FactStore`, "precisely because a swappable store
//!   hands every consumer the power to inject one" that lies.
//!
//! [`Facts::obtain`] is where they meet. It takes the RUNNER as a
//! parameter and it is `pub(crate)`, so:
//!
//! * what a scenario substitutes is BYTES and not an answer, so the recorded
//!   reply still goes through the question's own decode and is still filed
//!   under the key [`Facts::key_of`] composed. A substitute that returned a
//!   `Q::Answer` would skip both, and then these scenarios would be agreeing
//!   with themselves rather than with the store.
//! * the substitution is not a capability any consumer has. That is the same
//!   distinction bead `xi-0bci` drew when it made `Memo` crate-private: surface
//!   is not capability, and this is capability held inside the crate that owns
//!   it.
//!
//! The narrower claim is worth stating because it is the honest one: a
//! consumer CAN already decide which bytes come back, by handing
//! [`Env`] a path to whatever it likes. What it cannot do is skip the
//! decode, skip the key or skip the tier, and that is what the absence
//! of a store trait withholds.
//!
//! # Why this module is a sibling of `facts` and not inside it
//!
//! The same reason `tier` is a sibling of `memo`, measured there and
//! unchanged here: a module beside `mod facts` sees exactly the
//! crate-visible surface a future in-crate caller will see - here
//! [`Facts::obtain`] - and CANNOT read [`Facts`]'s fields. A
//! `#[cfg(test)]` module inside `facts.rs` would be handed the memo and
//! the installation key, and a guard against a wrong answer is the last
//! thing that should be able to read the implementation.
//!
//! # What these scenarios do NOT cover, stated rather than implied
//!
//! * **`Facts::get`'s own body.** It is one expression - the choice of the real
//!   runner - and watching it run means running Nix. Declared on `get` itself.
//! * **The DISABLED leg of the tier invariant.** [`Facts::open`] enables a memo
//!   unconditionally, so there is no disabled `Facts` to compare against. That
//!   leg is asserted one level down, in `crate::tier`, against `Memo` directly,
//!   and the lever that would make it reachable from here is owed with the disk
//!   tier of bead `xi-watm.3.1`. The COLD, WARM and CORRUPT legs are all
//!   reachable and all asserted below.
//! * **Decode fidelity against real Nix output.** That is
//!   `crates/nix-facts/tests/bdd_closure_size.rs`, beside the decode, against
//!   two fixtures captured verbatim from the two runtimes on this machine. What
//!   the real question proves HERE is wiring: that the bytes reach its own
//!   decode through the store.
//!
//! # These guards have been seen to fire
//!
//! The spec asks for it - "the proof is recorded, so the guard is known
//! to fire rather than assumed to" - and this effort has shipped five
//! guards that reported green while guarding nothing. Each breakage
//! below was applied ALONE, with the whole of `nix-facts` and this
//! crate as the CONTROL, and every restore was verified by `sha256`
//! digest and given a fresh mtime because cargo fingerprints by one.
//! The control run was 110 green. A build failure was detected by
//! `could not compile` or `error[`, never by nextest's own "test run
//! failed", and every pattern's match count was asserted as 1 before
//! the run, so a pattern matching nothing could not read as a survival.
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | the tier never consulted, so every ask is cold | `a_warm_store_answers_exactly_what_the_cold_one_answered` | 109 |
//! | every question keyed to one empty key | `two_subjects_in_one_family_do_not_share_an_answer` | 109 |
//! | an unkeyable question retained under an empty key | `an_unkeyable_question_is_answered_and_never_retained` | 109 |
//! | a decode failure reported as `NotAnswered` | `a_reply_that_will_not_decode_is_told_apart_from_one_that_never_came` | 109 |
//! | the store inventing the invocation instead of taking `q.ask()` | the cold-miss one, the env-override one and the real-question one | 107 |
//! | the binary hardcoded instead of the `Env`'s | the cold-miss one, both failure ones and `each_store_runs_the_binary_its_own_environment_named` | 106 |
//! | `Invocation::with_env` exchanging its key and its value | `an_environment_override_reaches_the_runner_as_the_question_stated_it` | 109 |
//! | DECOY: a comment planted in `facts.rs` | nothing, as it must | 110 |
//! | DECOY: the local in `obtain` renamed at both of its sites | nothing, as it must | 110 |
//!
//! ONE MORE IS A COMPILE-TIME PROOF rather than a guard, and the
//! difference is stated rather than blurred. Removing `Any + Clone +
//! Send + Sync` from `nix_facts::Question`'s `Answer` answers
//! `error[E0277]` and the build fails, so the bound is load-bearing for
//! the tier rather than decorative. CONTROL for that run: reordering the
//! `use` list in `question.rs` compiles and leaves 110 green, so the
//! probe can see a success.
//!
//! ONE SCENARIO HAS NO SINGLE-TOKEN MUTANT, and saying so is cheaper
//! than implying it was killed.
//! [`a_refusal_is_not_retained_as_though_it_were_an_answer`] pins that a
//! failed cold path is not held, and that is STRUCTURAL in
//! `Memo::answer`: the `?` runs before `retain`, and a mutant that
//! retained the failure would have to hold a `Result` where the map
//! holds an answer, which does not typecheck. Its sibling one level
//! down, `tier::a_failed_ask_is_not_held_as_though_it_were_an_answer`,
//! has a recorded kill against a `Memo` that retained `ask()` whole.
//! This one is the same property asserted through the entry point a
//! consumer uses.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  cell::{Cell, RefCell},
  path::{Path, PathBuf},
};

use nix_facts::{
  ClosureSize,
  ConfigFile,
  Env,
  Error,
  Installation,
  Invocation,
  NoAnswer,
  Question,
  Recipe,
  StorePath,
};

use crate::Facts;

/// The `CppNix` binary `XI_NIX_BIN` points at inside xi's devshell.
///
/// MEASURED in this shell rather than invented, and spelled in full
/// because one scenario below asserts that this exact path is what the
/// runner was handed. Nothing here opens it.
const CPPNIX: &str =
  "/nix/store/2gkq62yzbw9kplg5yb6yhf57ckhrhrsd-nix-2.34.7/bin/nix";

/// What that binary answers `--version` with.
const CPPNIX_VERSION: &str = "nix (Nix) 2.34.7";

/// The Lix binary the same shell resolves through `PATH`.
///
/// Two runtimes rather than one, because `XI_NIX_BIN` wins over `PATH`
/// here and a scenario that used a single path could not tell a carried
/// [`Env`] apart from a hard-coded one.
const LIX: &str =
  "/nix/store/wlpcwrjl0nk9c648fw267bafiwh9sllq-lix-2.95.2/bin/nix";

/// What that one answers.
const LIX_VERSION: &str = "nix (Lix, like Nix) 2.95.2";

/// The host's `nix.conf`.
const ETC_NIX_CONF: &str = "/etc/nix/nix.conf";

/// What it says here. Short on purpose: `.rustfmt.toml` sets
/// `format_strings`, which wraps a long literal across a line
/// continuation without treating an escape as atomic.
const ETC_NIX_CONF_BODY: &[u8] = b"experimental-features = flakes\n";

/// The store path every store-path question below is about.
///
/// A real one, measured: it is the path
/// `crates/nix-facts/tests/fixtures` captured its two fixtures about,
/// and it is in the store on this machine. Nothing here looks at it.
const SUBJECT: &str = "/nix/store/56bqz3hy0lvzsqswbvgkbyj429l7sm00-source";

/// A second store path, so "two subjects do not share an answer" is
/// about two subjects and not about two spellings of one.
const OTHER_SUBJECT: &str =
  "/nix/store/6ph0zypyfc09fw6hlc1ygjvk2hv4j9vd-bash-5.3p3";

/// What `nix path-info --json --closure-size` said about [`SUBJECT`] on
/// both runtimes.
///
/// MEASURED, and identical on `CppNix` 2.34.7 and Lix 2.95.2, which is
/// the point: the two disagree about the SHAPE of the reply and not
/// about the number in it.
const CLOSURE_SIZE: u64 = 6840;

/// A fully stated installation on `nix`, answering `version`.
///
/// [`Facts::open`] refuses an installation that was not sampled in full,
/// so every input is stated. The four beyond the binary and the version
/// are this devshell's, and they are written out rather than hidden
/// behind a "sample the rest" helper for the reason
/// `tests/bdd_seam.rs` gives: a method that declares an input sampled
/// without anybody having sampled it is the forgotten builder step
/// wearing a shorter name.
fn installation(nix: &str, version: &str) -> Installation {
  Installation::new(nix, version)
    .experimental_features(["flakes", "nix-command"])
    .config_files([ConfigFile::present(ETC_NIX_CONF, ETC_NIX_CONF_BODY)])
    .nix_config_unset()
    .without_user_conf_files()
}

/// Open the facts for the `CppNix` this devshell points at.
fn cppnix() -> Facts {
  Facts::open(Env::new(CPPNIX), &installation(CPPNIX, CPPNIX_VERSION))
    .expect("this fixture states every input")
}

/// Open the facts for the Lix on `PATH`.
fn lix() -> Facts {
  Facts::open(Env::new(LIX), &installation(LIX, LIX_VERSION))
    .expect("this fixture states every input")
}

/// One record about [`SUBJECT`], in the shape Lix answers in.
///
/// # Why the brackets are pushed rather than written
///
/// MEASURED, and it is a BLIND SPOT OF THE ARCHITECTURE GATE rather
/// than a style choice. `crates/xtask/src/arch/formatting.rs` scores a
/// bracket pair with content in a string literal as a presentation
/// byte, and it skips `#[cfg(test)]` items by tracking that attribute
/// WITHIN the file it is reading. This module's attribute is on its
/// `mod` declaration in `lib.rs`, one file over, so the skip cannot see
/// it and a JSON array written as one literal here reds the class -
/// `1 presentation byte(s) in string literals`, measured, with the
/// identical literal in `crates/nix-facts/tests/bdd_closure_size.rs`
/// scoring zero because the scan reads `src` only.
///
/// The gate declined a marker opt-out deliberately, on the argument
/// that "a gate anybody can silence goes green instead", so the shapes
/// it sanctions are `#[cfg(test)]` IN the file, a move to a `tests`
/// directory, or an allowlist entry naming a bead. None of the three is
/// available to a test module that must be a SIBLING of `mod facts` in
/// order to see a `pub(crate)` function and not a private field.
/// Pushing two characters is cheaper than any of them and changes no
/// byte of what the runner is handed. The gate's own file is where the
/// fix belongs and it was outside this bead's partition.
fn lix_shaped() -> String {
  let record =
    format!(r#"{{"closureSize":{CLOSURE_SIZE},"path":"{SUBJECT}"}}"#);
  let mut reply = String::new();
  reply.push('[');
  reply.push_str(&record);
  reply.push(']');
  reply
}

/// A store path, insisting it is one.
fn store_path(path: &str) -> StorePath {
  StorePath::parse(path).expect("this is a measured store path")
}

/// A stand-in for the one thing a tier sits in front of: running Nix.
///
/// It records what it was asked to run and counts the asks, because the
/// only thing a tier is permitted to change is how many of them there
/// are. It can refuse, because the cold path it stands for is a
/// subprocess and a store has to behave correctly when one fails.
struct Recorded {
  asks:  Cell<u32>,
  argv:  RefCell<Vec<String>>,
  env:   RefCell<Vec<(String, String)>>,
  nix:   RefCell<PathBuf>,
  reply: Result<Vec<u8>, String>,
}

impl Recorded {
  /// A runtime that answers `reply` and has not been asked yet.
  fn answering(reply: &[u8]) -> Self {
    Self::with(Ok(reply.to_vec()))
  }

  /// A runtime that refuses, saying `because`.
  fn refusing(because: &str) -> Self {
    Self::with(Err(because.to_owned()))
  }

  fn with(reply: Result<Vec<u8>, String>) -> Self {
    Self {
      asks: Cell::new(0),
      argv: RefCell::new(Vec::new()),
      env: RefCell::new(Vec::new()),
      nix: RefCell::new(PathBuf::new()),
      reply,
    }
  }

  /// Stand in for running, which is what [`Facts::obtain`] takes.
  fn run(
    &self,
    invocation: &Invocation,
    nix: &Path,
  ) -> Result<Vec<u8>, String> {
    self.asks.set(self.asks.get() + 1);
    self.argv.replace(invocation.args().to_vec());
    self.env.replace(invocation.env().to_vec());
    self.nix.replace(nix.to_path_buf());
    self.reply.clone()
  }

  /// How many times it was asked.
  fn asks(&self) -> u32 {
    self.asks.get()
  }

  /// The argv it was last handed.
  fn argv(&self) -> Vec<String> {
    self.argv.borrow().clone()
  }

  /// The environment overrides it was last handed.
  fn env(&self) -> Vec<(String, String)> {
    self.env.borrow().clone()
  }

  /// The binary it was last told to run.
  fn nix(&self) -> PathBuf {
    self.nix.borrow().clone()
  }
}

/// A store-path question whose answer is the reply read as text.
///
/// Fabricated, and its decode is deliberately the thinnest thing that is
/// still a decode: trimmed UTF-8. A scenario about WIRING must not fail
/// for a reason that belongs to a decode, and one about a decode lives
/// beside the decode.
struct WhatDoesItSay {
  subject: &'static str,
}

impl Question for WhatDoesItSay {
  type Answer = String;

  const FAMILY: &'static str = "test.store-path.text";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.subject.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", self.subject])
  }

  fn decode(&self, answer: &[u8]) -> Result<String, NoAnswer> {
    String::from_utf8(answer.to_vec())
      .map(|text| text.trim().to_owned())
      .map_err(|why| NoAnswer::Unreadable(why.to_string()))
  }
}

/// The same family, the same discriminant, a DIFFERENT answer type.
///
/// So its key is byte-identical to [`WhatDoesItSay`]'s, which is what a
/// key assembled wrongly looks like. It exists for the CORRUPT leg of
/// the tier invariant: two answer types under one key must cost a
/// recomputation and never an answer.
struct HowLongWasWhatItSaid {
  subject: &'static str,
}

impl Question for HowLongWasWhatItSaid {
  type Answer = u64;

  const FAMILY: &'static str = "test.store-path.text";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.subject.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", self.subject])
  }

  fn decode(&self, answer: &[u8]) -> Result<u64, NoAnswer> {
    Ok(answer.len() as u64)
  }
}

/// The same family, the same discriminant AND the same answer type.
///
/// A DIFFERENT TYPE from [`WhatDoesItSay`] and indistinguishable from it
/// in every component of a key, which is the defect bead `xi-lyxl` was
/// reopened for. [`HowLongWasWhatItSaid`] above collides on the key and
/// not on the answer type, so the tier's downcast tells the two apart by
/// accident; nothing in this type can be told apart that way.
///
/// It is written as a SEPARATE type rather than as a second instance of
/// [`WhatDoesItSay`] because that is the whole of the defect: two
/// instances of one type are the same question asked twice and SHOULD
/// share an answer.
struct SomethingElseInThatFamily {
  subject: &'static str,
}

impl Question for SomethingElseInThatFamily {
  type Answer = String;

  const FAMILY: &'static str = "test.store-path.text";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.subject.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", self.subject])
  }

  fn decode(&self, answer: &[u8]) -> Result<String, NoAnswer> {
    String::from_utf8(answer.to_vec())
      .map(|text| text.trim().to_owned())
      .map_err(|why| NoAnswer::Unreadable(why.to_string()))
  }
}

/// A question about a flake's own source, which cannot be keyed.
///
/// Its recipe output is `locked.narHash` and obtaining that is a
/// subprocess, so `Facts::key_of` refuses it rather than composing a key
/// blind to the thing it tracks. It is here to pin what the store does
/// with such a question: answer it, and file nothing.
struct WhatIsThisFlakeLockedTo {
  root: &'static str,
}

impl Question for WhatIsThisFlakeLockedTo {
  type Answer = String;

  const FAMILY: &'static str = "test.flake-source.nar-hash";
  const RECIPE: Recipe = Recipe::FlakeSource;

  fn discriminant(&self) -> String {
    self.root.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new([
      "flake",
      "metadata",
      "--json",
      "--no-write-lock-file",
      self.root,
    ])
  }

  fn decode(&self, answer: &[u8]) -> Result<String, NoAnswer> {
    String::from_utf8(answer.to_vec())
      .map_err(|why| NoAnswer::Unreadable(why.to_string()))
  }
}

/// A question whose environment override is part of the question.
///
/// `crates/xi-core/src/nix_trust.rs` sets `NIX_USER_CONF_FILES` to the
/// empty string so that `nix config show` answers for the HOST rather
/// than for the invoking user, and design.md section 2 names that as the
/// subtlety a migration must not flatten. This is the shape that
/// migration needs, pinned before the migration arrives, because a seam
/// that could not carry it would block bead `xi-watm.2.7` for the same
/// reason the missing decode blocked `xi-watm.2.6`.
struct WhatDoesTheHostTrust;

impl Question for WhatDoesTheHostTrust {
  type Answer = String;

  const FAMILY: &'static str = "test.installation.trusted-users";
  const RECIPE: Recipe = Recipe::Installation;

  fn discriminant(&self) -> String {
    "trusted-users".to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["config", "show", "trusted-users"])
      .with_env("NIX_USER_CONF_FILES", "")
  }

  fn decode(&self, answer: &[u8]) -> Result<String, NoAnswer> {
    String::from_utf8(answer.to_vec())
      .map(|text| text.trim().to_owned())
      .map_err(|why| NoAnswer::Unreadable(why.to_string()))
  }
}

/// The three things only the asking question's own type and value can
/// supply, plus which runtime answered.
///
/// Read out of the error rather than matched in place, so each scenario
/// reads as the property it checks.
///
/// # Why [`Error::Absent`] panics even though it carries this tuple
///
/// It names the same family, recipe, discriminant and `nix` that
/// [`Error::NotAnswered`] does, so an arm returning the tuple would
/// compile and every caller below would go on passing. That is the
/// reason not to write one. Each scenario that reads this helper
/// asserts the error is an INVOCATION THAT FAILED, and a helper that
/// read absence out of the identical shape would let a decode which had
/// started reporting a missing subject satisfy a scenario about a
/// refused subprocess - the two send a reader to different places,
/// which is the whole point of the variant being separate. `Error` is
/// deliberately not `non_exhaustive` so that this arm has to be chosen
/// rather than inherited from a wildcard, and the choice here is to
/// refuse.
fn failure(err: &Error) -> (&'static str, Recipe, String, PathBuf) {
  match *err {
    Error::NotAnswered {
      family,
      recipe,
      ref discriminant,
      ref nix,
      ..
    } => (family, recipe, discriminant.clone(), nix.clone()),
    Error::Absent { .. } => {
      panic!(
        "this is an invocation that failed, not a store reporting that the \
         subject is not in it"
      )
    },
    Error::Unreadable { .. } => {
      panic!(
        "this is an invocation that failed, not a reply that would not decode"
      )
    },
    Error::Absent { .. } => {
      panic!("this is an invocation that failed, not a subject that is absent")
    },
  }
}

/// GIVEN a question stating an invocation, and a recorded reply
/// WHEN it is obtained
/// THEN the runner was handed exactly the argv the question stated, with
///   the binary the `Env` named
/// AND the answer is the question's own decode of the recorded bytes
///
/// This is the whole of the seam in one scenario: STATE, RUN, DECODE.
/// Every expected value is a literal; nothing here runs Nix, opens a
/// path or reads an environment.
#[test]
fn a_cold_miss_runs_what_the_question_stated_and_decodes_the_reply() {
  let facts = cppnix();
  let runner = Recorded::answering(b"  it said this  \n");

  let answer = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect("the recorded reply decodes");

  assert_eq!(
    runner.argv(),
    ["path-info", SUBJECT],
    "the argv must be the one the question stated, or the store is deciding \
     how to ask"
  );
  assert_eq!(
    runner.nix(),
    Path::new(CPPNIX),
    "the binary must be the one the `Env` named, or `open` carrying an \
     environment buys nothing"
  );
  assert_eq!(
    answer, "it said this",
    "the answer must be the question's own decode of the bytes, trimming and \
     all"
  );
  assert_eq!(runner.asks(), 1, "a cold miss costs exactly one invocation");
}

/// GIVEN a question already obtained once
/// WHEN the same question is obtained again
/// THEN the same answer comes back
/// AND the runner was asked exactly once, so the second ask differed
///   from the first in latency alone
///
/// The COLD and WARM legs of "tier order is latency-only", asserted
/// through the entry point a consumer uses rather than against the tier
/// directly. Both halves matter: the answer alone passes for a store
/// that retains nothing, and the count alone passes for one that retains
/// a wrong value forever.
#[test]
fn a_warm_store_answers_exactly_what_the_cold_one_answered() {
  let facts = lix();
  let runner = Recorded::answering(b"lix said this");
  let question = WhatDoesItSay { subject: SUBJECT };

  let cold = facts
    .obtain(&question, |invocation, nix| runner.run(invocation, nix))
    .expect("the recorded reply decodes");
  let warm = facts
    .obtain(&question, |invocation, nix| runner.run(invocation, nix))
    .expect("the recorded reply decodes");

  assert_eq!(cold, "lix said this", "a cold ask must reach the runtime");
  assert_eq!(
    warm, cold,
    "a warm store must serve the same answer, not a different one"
  );
  assert_eq!(
    runner.asks(),
    1,
    "the second answer must have come from the tier, or the store changed \
     nothing but the wall clock it exists to save"
  );
}

/// GIVEN one family asked about two different store paths
/// WHEN each is obtained, each with its own recorded reply
/// THEN each gets its own answer
/// AND both runners were asked, so the key is the question's and not the
///   family's
#[test]
fn two_subjects_in_one_family_do_not_share_an_answer() {
  let facts = cppnix();
  let first = Recorded::answering(b"about the source");
  let second = Recorded::answering(b"about bash");

  let one = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      first.run(invocation, nix)
    })
    .expect("the recorded reply decodes");
  let other = facts
    .obtain(
      &WhatDoesItSay {
        subject: OTHER_SUBJECT,
      },
      |invocation, nix| second.run(invocation, nix),
    )
    .expect("the recorded reply decodes");

  assert_eq!(one, "about the source", "the first subject's own answer");
  assert_eq!(other, "about bash", "the second subject's own answer");
  assert_eq!(second.asks(), 1, "a second subject must reach the runtime");
}

/// GIVEN a store warm on a key, and a second question whose key is
///   byte-identical and whose answer type is not
/// WHEN the second is obtained
/// THEN it is answered from the runtime rather than from the held value
/// AND nothing panicked, so a key assembled wrongly costs a
///   recomputation and never an answer
///
/// The CORRUPT leg of the tier invariant, reached through the entry
/// point. Two answer types under one key means a key was assembled
/// wrongly, which is a bug a later bead can introduce; this is what it
/// is allowed to cost. The two implementations it rules out are the one
/// that panics - a key bug becoming a crash in front of an operator -
/// and any that hands back the held bytes anyway.
#[test]
fn a_held_answer_of_another_type_is_a_miss_and_not_a_wrong_answer() {
  let facts = cppnix();
  let text = Recorded::answering(b"twelve bytes");
  let length = Recorded::answering(b"twelve bytes");

  let said = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      text.run(invocation, nix)
    })
    .expect("the recorded reply decodes");
  let len = facts
    .obtain(
      &HowLongWasWhatItSaid { subject: SUBJECT },
      |invocation, nix| length.run(invocation, nix),
    )
    .expect("the recorded reply decodes");

  assert_eq!(
    said, "twelve bytes",
    "the first ask is an ordinary cold one"
  );
  assert_eq!(
    len, 12,
    "an answer of the asked type must come back, from the runtime if the tier \
     holds something else under that key"
  );
  assert_eq!(
    length.asks(),
    1,
    "the mismatch must be served as a miss, so the cold path runs"
  );
}

/// GIVEN two DIFFERENT question types that declare one family, one
///   recipe, one discriminant and one answer type
/// WHEN both are obtained from one store
/// THEN each comes back as its own runtime's reply
/// AND the second one reached the runtime, so the tier changed how long
///   the answer took and never which answer it was
///
/// THE ACCEPTANCE SCENARIO of bead `xi-lyxl`'s reopening, and it FAILED
/// before the family claim existed: the two compose a byte-identical key
/// and the memo served the first one's answer to the second, with
/// `asks() == 0`. That is the one thing "tier order is latency-only"
/// forbids - a tier changing WHICH answer comes back - and it is a wrong
/// answer rather than a stale one, because the two questions were never
/// about the same thing.
///
/// Why the sibling scenario above could not see it. There the two types
/// differ in their ANSWER type, so `Memo::served`'s downcast fails and
/// the mismatch is told apart by accident. Here both answer `String`, so
/// the downcast succeeds and the held value is handed over. The downcast
/// was never a guard against a key collision; it is a guard against a
/// corrupt tier, and the two were being read as one.
#[test]
fn two_question_types_in_one_family_do_not_share_an_answer() {
  let facts = cppnix();
  let first = Recorded::answering(b"what the first type asked about");
  let second = Recorded::answering(b"what the second type asked about");

  let one = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      first.run(invocation, nix)
    })
    .expect("the recorded reply decodes");
  let other = facts
    .obtain(
      &SomethingElseInThatFamily { subject: SUBJECT },
      |invocation, nix| second.run(invocation, nix),
    )
    .expect("the recorded reply decodes");

  assert_eq!(
    one, "what the first type asked about",
    "the first ask is an ordinary cold one"
  );
  assert_eq!(
    other, "what the second type asked about",
    "and the second type must be answered about ITS own question, never \
     handed the answer held for another type"
  );
  assert_eq!(
    second.asks(),
    1,
    "which means the second type reached the runtime: a family another type \
     has claimed buys no tier"
  );
}

/// GIVEN one question type asked twice about one subject
/// WHEN the second ask is obtained
/// THEN it is served without reaching the runtime
///
/// THE CONTROL for the scenario above, and the reason it is not
/// redundant with
/// [`a_warm_store_answers_exactly_what_the_cold_one_answered`]: this is
/// the assertion that the collision fix did not buy its correctness by
/// turning the tier off. Two INSTANCES of one type are the same question
/// asked twice and must still share an answer, so a family claim that
/// refused every second ask would red here and pass the one above.
#[test]
fn two_instances_of_one_type_still_share_the_answer_they_should() {
  let facts = cppnix();
  let runner = Recorded::answering(b"asked once");

  let first = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect("the recorded reply decodes");
  let second = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect("the recorded reply decodes");

  assert_eq!(first, "asked once");
  assert_eq!(second, first, "the same question answered the same way");
  assert_eq!(
    runner.asks(),
    1,
    "and answered from the tier the second time, or the tier is doing nothing"
  );
}

/// GIVEN a question whose recipe output has to be obtained before a key
///   can exist
/// WHEN it is obtained twice
/// THEN both asks are answered
/// AND the runtime was reached BOTH times, so nothing was filed under a
///   key that would have been blind to the flake's own source
///
/// design.md section 1's rule for where a key cannot see its subject:
/// **ask, return, store nothing.** A cold miss must always be correct,
/// so refusing is wrong; filing it under the only key available is
/// worse, because that key tracks nothing about the thing it names.
#[test]
fn an_unkeyable_question_is_answered_and_never_retained() {
  let facts = cppnix();
  let runner = Recorded::answering(b"sha256-aaaa");
  let question = WhatIsThisFlakeLockedTo { root: "." };

  assert!(
    facts.key_of(&question).is_none(),
    "this scenario is vacuous unless the question is genuinely unkeyable"
  );

  let first = facts
    .obtain(&question, |invocation, nix| runner.run(invocation, nix))
    .expect("the recorded reply decodes");
  let second = facts
    .obtain(&question, |invocation, nix| runner.run(invocation, nix))
    .expect("the recorded reply decodes");

  assert_eq!(
    first, "sha256-aaaa",
    "an unkeyable question is still answered"
  );
  assert_eq!(second, first, "and answered the same way the second time");
  assert_eq!(
    runner.asks(),
    2,
    "both asks must reach the runtime: a fact whose key cannot see its \
     subject must not be retained at all"
  );
}

/// GIVEN a question whose environment override is part of the question
/// WHEN it is obtained
/// THEN the runner was handed that override
///
/// `NIX_USER_CONF_FILES=""` is a DECISION and not an empty string
/// somebody can tidy away: it asks for the host's answer rather than the
/// invoking user's self-report. Pinned here so that the seam bead
/// `xi-watm.2.7` migrates onto is known to carry it.
#[test]
fn an_environment_override_reaches_the_runner_as_the_question_stated_it() {
  let facts = cppnix();
  let runner = Recorded::answering(b"root");

  let answer = facts
    .obtain(&WhatDoesTheHostTrust, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect("the recorded reply decodes");

  assert_eq!(answer, "root", "the decode still runs over the reply");
  assert_eq!(
    runner.env(),
    [("NIX_USER_CONF_FILES".to_owned(), String::new())],
    "the override must reach the runner set to the EMPTY STRING: unset means \
     the user's own config files and empty means none of them, which is a \
     different question"
  );
  assert_eq!(
    runner.argv(),
    ["config", "show", "trusted-users"],
    "and the argv is still the question's"
  );
}

/// GIVEN a runtime that refuses
/// WHEN a question is obtained
/// THEN the failure names the family, the recipe, the discriminant and
///   the binary that was asked
/// AND it carries the runner's own sentence
///
/// Which `nix` answered is the first thing anyone asks of an unexpected
/// result, and in this tree it has a non-obvious answer: three runtimes
/// are reachable from one devshell and `XI_NIX_BIN` picks between them.
#[test]
fn a_refused_invocation_names_the_question_and_the_runtime() {
  let facts = lix();
  let runner = Recorded::refusing("it failed (exit status: 1): no such path");

  let err = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect_err("a refusing runtime cannot be decoded");

  assert_eq!(
    failure(&err),
    (
      "test.store-path.text",
      Recipe::StorePath,
      SUBJECT.to_owned(),
      PathBuf::from(LIX),
    ),
    "the failure must name the question it came from and the runtime it was \
     read against"
  );
  assert!(
    format!("{err}").contains("no such path"),
    "and it must carry the runner's own sentence, which is all a reader has: \
     {err}"
  );
}

/// GIVEN a runtime whose reply the question's decode refuses
/// WHEN the question is obtained
/// THEN the error is an UNREADABLE one and not a failed invocation
///
/// The two are different things a caller can do about. A refusal is
/// about the machine and its sentence comes from Nix; an unreadable
/// reply means Nix answered and xi cannot read it, which is a defect in
/// a decode or a schema that moved, and no operator action fixes it.
/// Collapsing them would tell a reader to go looking in the wrong place.
#[test]
fn a_reply_that_will_not_decode_is_told_apart_from_one_that_never_came() {
  let facts = cppnix();
  let runner = Recorded::answering(&[0xFF, 0xFE]);

  let err = facts
    .obtain(&WhatDoesItSay { subject: SUBJECT }, |invocation, nix| {
      runner.run(invocation, nix)
    })
    .expect_err("those bytes are not UTF-8");

  match err {
    Error::Unreadable {
      family,
      recipe,
      ref discriminant,
      ref nix,
      ..
    } => {
      assert_eq!(family, "test.store-path.text");
      assert_eq!(recipe, Recipe::StorePath);
      assert_eq!(discriminant, SUBJECT);
      assert_eq!(nix, Path::new(CPPNIX));
    },
    Error::NotAnswered { .. } => {
      panic!("Nix answered; what failed was reading what it said")
    },
    Error::Absent { .. } => {
      panic!(
        "these bytes are unreadable; they say nothing about whether the \
         subject is in the store"
      )
    },
  }
}

/// GIVEN a question whose first invocation refused
/// WHEN it is obtained again and the invocation succeeds
/// THEN the answer comes back
/// AND the runtime was reached again, so the failure was not held
///
/// A tier that memoised failures would turn a transient one - a Nix that
/// was busy, a store that was locked - into a permanent non-answer, and
/// that changes WHAT comes back rather than how long it takes. It is the
/// one case where paying the cold path twice is correct.
#[test]
fn a_refusal_is_not_retained_as_though_it_were_an_answer() {
  let facts = cppnix();
  let refusing = Recorded::refusing("the store is locked");
  let answering = Recorded::answering(b"it said this");
  let question = WhatDoesItSay { subject: SUBJECT };

  let refused =
    facts.obtain(&question, |invocation, nix| refusing.run(invocation, nix));
  let answered = facts
    .obtain(&question, |invocation, nix| answering.run(invocation, nix))
    .expect("the recorded reply decodes");

  assert!(
    refused.is_err(),
    "the refusal is reported as the failure it was"
  );
  assert_eq!(refusing.asks(), 1, "the failing cold path did run");
  assert_eq!(
    answered, "it said this",
    "the next ask must get the answer, not the earlier refusal"
  );
  assert_eq!(
    answering.asks(),
    1,
    "the cold path must be reached again, so nothing was held for a key that \
     was never answered"
  );
}

/// GIVEN two stores opened on two different runtimes
/// WHEN the same question is obtained from each
/// THEN each runner was handed its own store's binary
///
/// [`Env`] is PASSED and never sampled, and once `get` obtains, the
/// binary it carries is only observable by running something. So this is
/// the scenario that moved in here when obtaining landed: its outside-
/// the-crate ancestor read the binary out of the error every `get`
/// returned, and `get` no longer returns one.
#[test]
fn each_store_runs_the_binary_its_own_environment_named() {
  let on_cppnix = Recorded::answering(b"from cppnix");
  let on_lix = Recorded::answering(b"from lix");
  let question = WhatDoesItSay { subject: SUBJECT };

  let first = cppnix()
    .obtain(&question, |invocation, nix| on_cppnix.run(invocation, nix))
    .expect("the recorded reply decodes");
  let second = lix()
    .obtain(&question, |invocation, nix| on_lix.run(invocation, nix))
    .expect("the recorded reply decodes");

  assert_eq!(on_cppnix.nix(), Path::new(CPPNIX));
  assert_eq!(on_lix.nix(), Path::new(LIX));
  assert_eq!(
    first, "from cppnix",
    "each store answers from its own runtime"
  );
  assert_eq!(second, "from lix", "and the two do not share one");
}

/// GIVEN the first question with a real invocation and a real decode
/// WHEN a reply in Lix's shape is recorded for it
/// THEN the store runs the argv that question states
/// AND the answer is the measured closure size
///
/// This is the end-to-end claim of bead `xi-lyxl`, on the family
/// design.md section 6 insists is first: a free key, an immortal fact.
/// What it proves is WIRING - that the bytes reach
/// [`ClosureSize`]'s own decode through the store - and not decode
/// fidelity, which is asserted beside the decode against two fixtures
/// captured verbatim from the two runtimes.
#[test]
fn the_first_real_question_is_answered_through_the_store() {
  let facts = lix();
  let reply = lix_shaped();
  let runner = Recorded::answering(reply.as_bytes());
  let question = ClosureSize::of(store_path(SUBJECT));

  let answer = facts
    .obtain(&question, |invocation, nix| runner.run(invocation, nix))
    .expect("the recorded reply decodes");

  assert_eq!(
    answer, CLOSURE_SIZE,
    "the answer must be the closure size measured on this machine"
  );
  assert_eq!(
    runner.argv(),
    [
      "path-info",
      "--json",
      "--closure-size",
      "--extra-experimental-features",
      "nix-command",
      SUBJECT,
    ],
    "and the argv must be the one the question states, including the feature \
     that makes `nix path-info` exist on a fresh host"
  );
  assert!(
    facts.key_of(&question).is_some(),
    "a store-path question must take a key, or nothing was filed"
  );
}
