//! The seam, exercised the way a consumer will exercise it.
//!
//! `openspec/changes/xi-nix-fact-repository/design.md` section 3 fixes
//! the interface at one trait and three functions - `open`, `get` and
//! `key_of`, of which a consumer learns the first two - and three
//! properties of it are load-bearing. Two of the three are checkable
//! from outside the crate and are what this file checks:
//!
//! * dispatch is by TYPE and not by a match on a family name, which is what
//!   stops "ask Nix anything" accumulating behind one entry point;
//! * `open` is GIVEN its environment and never samples the process it runs in,
//!   so a consumer's BDD test can construct one instead of either polluting
//!   `$XDG_STATE_HOME` or going unwritten.
//!
//! The third - that there is deliberately no `trait FactStore` - is the
//! absence of a type, so nothing here can observe it. What stands in
//! for it is that [`Facts`] is a concrete struct: a test cannot swap it
//! for a lying one, which is the capability the design withholds.
//!
//! Everything below runs with NO Nix store, no flake, no network and no
//! subprocess. That is the property
//! `docs/adr/0001-three-crates-for-nix-state.md` split three crates to
//! buy, and it is why the questions here are fabricated rather than
//! real: a real question needs a recipe, a recipe needs an invocation,
//! and an invocation is one crate out.
//!
//! What this file deliberately does NOT check is decode fidelity. The
//! spec's "decode is verified against real output" scenario needs a
//! real question and a captured fixture, and [`Question`] has no decode
//! method yet - see its own docs for why that is a gap and not a
//! choice. That scenario belongs to the bead that lands the first real
//! question.
//!
//! # The composed key, which is the second thing this file checks
//!
//! Bead `xi-watm.2.3` was reopened because the `Installation` recipe had
//! landed while the MIXING had not: the recipe's own doc claimed it was
//! "mixed into every other key by design" and nothing composed a key at
//! all. `Facts::key_of` is that composition and the scenarios below are
//! what make the claim checkable rather than asserted - a Nix upgrade
//! has to move every key, and nothing else may.
//!
//! ## These guards have been seen to fire
//!
//! The spec asks for it - "the proof is recorded, so the guard is known
//! to fire rather than assumed to" - and this effort has shipped five
//! guards that reported green while guarding nothing, every one found
//! exactly this way. Nine deliberate breakages of `src/facts.rs`, each
//! applied on its own, each run with the other twelve scenarios as the
//! CONTROL, each reverted afterwards from a saved copy whose restore was
//! confirmed by `sha256sum`. The control run before any of them had all
//! thirteen green.
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | the installation component dropped | `the_key_moves_when_the_installation_is_upgraded`, `one_installation_key_reaches_every_question_of_one_process`, `the_whole_key_is_spelled_out_so_a_change_to_it_is_deliberate` | 10 |
//! | the installation component replaced by a fixed placeholder | the same three | 10 |
//! | `framed` replaced by plain concatenation of the values | `two_questions_cannot_collide_by_moving_a_boundary`, `the_key_stays_put_when_the_installation_does_not`, `one_installation_key_reaches_every_question_of_one_process`, the whole-key one | 9 |
//! | `family` dropped | `two_families_asking_about_one_subject_do_not_share_a_key`, `the_key_stays_put_when_the_installation_does_not`, the whole-key one | 10 |
//! | `discriminant` dropped | `two_settings_of_one_installation_do_not_share_a_key`, the whole-key one | 11 |
//! | `recipe-output` dropped | the whole-key one, and nothing else | 12 |
//! | `FlakeSource` and `Derivation` given a key anyway | `a_recipe_whose_output_needs_a_subprocess_takes_no_key` | 12 |
//! | the key composed from `env.nix()` instead of the installation | `the_key_follows_the_installation_and_not_the_env`, `one_installation_key_reaches_every_question_of_one_process`, the whole-key one | 10 |
//! | `format` and `schema` dropped | the whole-key one, and nothing else | 12 |
//!
//! Two rows are findings rather than reassurances, and they are why the
//! run was worth the time.
//!
//! The DISCRIMINANT row was `two_subjects_in_one_family_do_not_share_a_key`
//! in the first draft of this table and that was WRONG. Dropping the
//! discriminant left every store-path scenario green, because on
//! `Recipe::StorePath` the recipe output and the discriminant are the
//! same string and the key still carried the path once.
//! [`WhichSettingIsSetTo`] and its scenario were added for that reason -
//! an installation-keyed family whose output is identical for every
//! instance - and they are what makes the row true.
//!
//! The RECIPE-OUTPUT row is still only held by the whole-key literal,
//! and that is honest rather than fixed: for both recipes that can be
//! keyed at all today, the output DUPLICATES another component - the
//! discriminant on `Recipe::StorePath`, the installation on
//! `Recipe::Installation` - so no pair of questions can be built that
//! the component separates. It earns a scenario of its own on the day
//! `Recipe::FlakeSource` can be keyed, because `locked.narHash`
//! duplicates nothing.
//!
//! Also measured, and reassuring about the first row rather than about
//! the code: dropping the installation component reds
//! `the_key_moves_when_the_installation_is_upgraded` even though that
//! scenario's two `Facts` were opened on different `Env`s as well. The
//! `Env` is not in the key, so the scenario is reading the installation
//! and nothing else.
//!
//! # The second round, and what the thirteen above could not see
//!
//! The thirteen scenarios held the key's SHAPE shut and left two holes,
//! both found by breaking things rather than by reading. The first was
//! that every one of them keyed off an installation blind to four of
//! its six inputs, because the three fixtures were
//! `Installation::new(bin, ver)` and nothing else - so the mixing was
//! wired and the GUARANTEE around it was not. The second was a live
//! arm of the composition with no guard at all. Five more deliberate
//! breakages, same protocol as above: each applied alone, each run with
//! the rest as the CONTROL, each restored from a saved copy and the
//! restore confirmed by `sha256sum -c`. The control was 76 green.
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | the refusal in `Facts::open` removed, so every installation opens | `an_installation_that_was_never_fully_sampled_cannot_open_a_fact_store`, `each_input_left_unsampled_is_named_on_its_own` | 74 |
//! | `Installation::unsampled` made all-or-nothing: it reports only when EVERY input is unsampled | `each_input_left_unsampled_is_named_on_its_own` alone | 75 |
//! | an unsampled variable digested differently from one sampled and found unset | `never_sampled_and_sampled_as_absent_digest_identically`, plus `an_unset_variable_is_not_the_same_as_an_empty_one` and `clearing_nix_user_conf_files_is_a_different_installation` one crate out | 73 |
//! | the `Recipe::Installation` arm of `key_of` replaced by the discriminant | `the_whole_key_of_an_installation_question_is_spelled_out_too` alone | 75 |
//! | the refusal made to demand NON-EMPTY inputs instead of sampled ones | `an_installation_sampled_and_found_empty_opens`, `each_input_left_unsampled_is_named_on_its_own` | 74 |
//! | the three fixtures put back to `Installation::new(bin, ver)` and nothing else | 14 of the 18, every one that opens a `Facts` through [`open`] | 4 |
//!
//! The last row is the one that says this file could not have stayed as
//! it was. Reverting the fixtures to the shape that carried the gap reds
//! three quarters of the suite, so the refuted value is no longer
//! something a scenario here can be written against by accident. The
//! four that survive it are the refusal and digest scenarios, which
//! build their own installations because the state they are about is the
//! one the helpers can no longer produce.
//!
//! ## The two whole-key scenarios were tautologies, and this is the fix
//!
//! Bead `xi-jaia`. Both of them built their expected value with
//! `expected.push_str(installation.key().as_str())`, recomputing the
//! installation component THE WAY THE CODE DOES, so a digest that was
//! wrong and STABLE satisfied the two assertions that read as this
//! file's strongest. `CPPNIX_DIGEST` replaces that call with a literal
//! derived from the recipe's documented framing. Two breakages of
//! `crates/nix-facts/src/recipe/installation.rs`, one crate out, each
//! applied alone, each restored from a saved copy with the restore
//! confirmed by `sha256sum`, and one no-op DECOY as the control:
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | the two environment variables' digest tags swapped | both whole-key scenarios | 16 |
//! | the length prefixes dropped from `tagged`, the tags kept | both whole-key scenarios | 16 |
//! | DECOY: a comment added inside `Installation::key` | nothing, as it must | 18 |
//!
//! The control is the first row's history: before the literal, that
//! same swap was green across all 76 scenarios in both crates, and with
//! the pinned literal deleted from
//! `crates/nix-facts/tests/bdd_installation.rs` and the swap reapplied
//! the recipe's own suite goes back to 15 of 15 green. So the literal
//! is what catches it and not a bystander.
//!
//! One measured caveat, because it cost a run. The DECOY first reported
//! red on `the_tier_declares_no_item_beyond_this_crate`, a unit test in
//! `src/lib.rs` that reads `src/memo.rs` through `include_str!` - and a
//! sibling was editing `memo.rs` in this worktree at the time. Scoping
//! the run to this test binary made the decoy green and left both kills
//! intact. A guard that reads another file's SOURCE flaps under
//! concurrent editing, and a harness that cannot tell a flap from a
//! kill will score a no-op as a success.
//!
//! Three of the first five rows are findings and not reassurances.
//!
//! Row 2 is why `each_input_left_unsampled_is_named_on_its_own` exists
//! at all. An all-or-nothing completeness check passes the refusal
//! scenario above it and still lets three sampled inputs plus one
//! forgotten one through - which is the realistic mistake, because a
//! composition root that forgets does not forget everything.
//!
//! Row 4 is the mutant the first nine breakages never reached. `key_of`
//! matches on `Q::RECIPE` and two of its four arms produce an output;
//! every scenario that could have seen the `Recipe::Installation` arm
//! was keyed on a store path, including the whole-key one, so replacing
//! that arm outright left all thirteen GREEN. The second whole-key
//! literal is what closes it, and row 4 shows it closing nothing else -
//! which is the point of a whole-key literal.
//!
//! Row 5 is the control for row 1, and it is the one that stops the
//! refusal from meaning the wrong thing. A host with no `nix.conf`, no
//! experimental features and neither variable set is an ordinary host
//! and its facts must be keyable; what is refused is an installation
//! NOBODY LOOKED AT. Row 3 is why that distinction cannot live in the
//! digest: an unsampled input and a sampled-and-empty one are
//! byte-identical there, deliberately, so the guard had to be a type
//! and a refusal.
//!
//! # The third round: what obtaining took out of this file, and what it
//! put back
//!
//! Bead `xi-lyxl` gave `Facts::get` something to obtain, and three
//! scenarios here read their whole observation out of the error `get`
//! used to return unconditionally. They could not stay: calling `get`
//! from this crate would run Nix, and this suite's promise is that it
//! needs none. What happened to each is recorded where it happened -
//! `a_question_is_reached_through_its_type_and_not_through_a_name` and
//! `two_questions_with_different_answer_types_share_one_entry_point`
//! were rewritten to read a KEY and an [`Invocation`],
//! `open_carries_the_environment_it_was_given_and_samples_nothing` moved
//! to `src/obtaining.rs` as
//! `each_store_runs_the_binary_its_own_environment_named`, and
//! `the_key_follows_the_installation_and_not_the_env` lost its second
//! assertion to the same move.
//!
//! The rewrite had to be measured rather than assumed not to have lost a
//! guard, because "the scenario still passes" is exactly what a weakened
//! guard looks like. Two breakages of `src/facts.rs`, each applied
//! alone, the two crates' whole suites as the control at 110 green,
//! every restore verified by digest:
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | `family` dropped from the key | both rewritten scenarios, plus `two_families_asking_about_one_subject_do_not_share_a_key`, `the_key_stays_put_when_the_installation_does_not`, both whole-key ones and the component-order one | 103 |
//! | `recipe-output` dropped from the key | `a_question_is_reached_through_its_type_and_not_through_a_name`, both whole-key ones and the component-order one | 106 |
//!
//! THE SECOND ROW CORRECTS THIS FILE, and the correction is the only
//! reason that row is here. The table above says "the RECIPE-OUTPUT row
//! is still only held by the whole-key literal", which was true when it
//! was written and is now false: the rewritten dispatch scenario asserts
//! that the key CONTAINS
//! `recipe-output=49:/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello` as its
//! own spelling, so dropping the component reds a scenario that is not a
//! whole-key literal.
//!
//! What has NOT changed is the reason that row was weak. No pair of
//! questions can be built that the recipe-output component SEPARATES,
//! because for both keyable recipes the output duplicates another
//! component, and that stays true until `Recipe::FlakeSource` can be
//! keyed. A `contains` assertion on one component's spelling is a weaker
//! guard than two questions that must not collide; it is simply not
//! nothing, which is what the earlier sentence claimed.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

// The split this file now straddles, and the reason it moved with
// `Facts` rather than staying in `crates/nix-facts/tests`: the question
// VOCABULARY is in the representation and the entry point is in the
// store. A test that exercises the seam has to name both, which is what
// makes it the proof that the two halves still compose after bead
// `xi-c39m` separated them.
use nix_facts::{
  ConfigFile,
  Env,
  Installation,
  Invocation,
  NoAnswer,
  Question,
  Recipe,
};
use xi_fact_store::Facts;

/// The Lix binary the measurement found first on `PATH` in this tree.
///
/// A literal, because the whole point is that nothing here resolves a
/// binary: this is the value a composition root would have passed in.
/// Truncated store hashes, since the path is never opened.
const LIX: &str = "/nix/store/wlpcwrjl-lix-2.95.2/bin/nix";

/// What that binary answers `--version` with.
///
/// Verbatim from
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`,
/// which probed all three runtimes reachable in this devshell.
const LIX_VERSION: &str = "nix (Lix, like Nix) 2.95.2";

/// The `CppNix` binary `XI_NIX_BIN` points at inside xi's devshell.
///
/// Two runtimes rather than one, because
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`
/// measured three real runtimes reachable in one shell with `XI_NIX_BIN`
/// deciding which answers. A test that used a single path could not
/// tell a carried `Env` apart from a hard-coded one.
const CPPNIX: &str = "/nix/store/yr2bi0ih-nix-2.34.7/bin/nix";

/// What that one answers `--version` with.
const CPPNIX_VERSION: &str = "nix (Nix) 2.34.7";

/// The same runtime one release later, which is the upgrade the whole
/// recipe exists for.
///
/// A real pair rather than an invented one: the measurement found 2.34.7
/// and 2.34.8 both present on this machine, which is why an upgrade is
/// the case to test and not a hypothetical. The store path moves with
/// the version because a Nix build is content-addressed, so this is what
/// an upgrade actually looks like to a composition root.
const CPPNIX_NEXT: &str = "/nix/store/4kplm2qz-nix-2.34.8/bin/nix";

/// What the upgraded one answers.
const CPPNIX_NEXT_VERSION: &str = "nix (Nix) 2.34.8";

/// How the installation component is spelled in a composed key.
///
/// A literal here rather than an import, because importing the
/// composition's own spelling would assert the code against itself. The
/// length is `sha256` in lowercase hex, which is what
/// `nix_facts::Installation::key` documents it produces.
const INSTALLATION_TAG: &str = "installation=64:";

/// The digest `cppnix` keys to, written out rather than recomputed.
///
/// This constant is bead `xi-jaia`. The two whole-key scenarios below
/// used to build their expected value with
/// `expected.push_str(installation.key().as_str())`, recomputing the
/// component THE WAY THE CODE DOES - which is the one thing this
/// effort's test discipline forbids, in the two scenarios that read as
/// its strongest guards over a composed key. The cost was measured, not
/// supposed: feeding `NIX_CONFIG`'s value under the
/// `NIX_USER_CONF_FILES` tag and the other way round left all 76 key
/// scenarios across both crates green, because a digest that is WRONG
/// but still a function of its inputs satisfies every assertion of the
/// form "these two keys differ".
///
/// DERIVED and not transcribed. The byte stream was rebuilt in a second
/// language from the PROSE of `nix_facts`'s `tagged`, `tagged_option`
/// and `Installation::key`, its length checked by hand record by
/// record, and only then compared with what the implementation
/// produces. `FULLY_STATED_DIGEST` in
/// `crates/nix-facts/tests/bdd_installation.rs` is the same value over
/// the same six inputs; the two files spell the feature set in
/// different orders, so the pair holds the sort shut as well.
///
/// A red here is NOT a licence to paste a new value in. It means either
/// the recipe's encoding moved, in which case every stored fact in
/// every family has gone cold and that is a decision somebody has to
/// take, or the fixture `cppnix` builds moved, in which case the
/// fixture is what to look at.
const CPPNIX_DIGEST: &str =
  "64a3296df0ac9215a4036a58f4086c04de908ea9df3f0ff70beeda5e55004b54";

/// The host's `nix.conf`, which is the file
/// `crates/xi-core/src/nix_trust.rs` exists to read the host's own
/// answer out of rather than the invoking user's.
const ETC_NIX_CONF: &str = "/etc/nix/nix.conf";

/// What it says here. Short on purpose: `.rustfmt.toml` sets
/// `format_strings`, which wraps a long literal across a line
/// continuation without treating an escape as atomic.
const ETC_NIX_CONF_BODY: &[u8] = b"experimental-features = flakes\n";

/// The Lix installation, as a composition root THAT SAMPLED EVERY INPUT
/// would have handed it in.
///
/// Every one of the six inputs is stated, and that is the whole reason
/// these three helpers were rewritten. They read
/// `Installation::new(bin, ver)` and nothing else, documented "as a
/// composition root would have handed it in" - so all thirteen
/// scenarios keyed off an installation blind to four of its six inputs,
/// and NOTHING here would have gone red if the real composition root
/// had done the same. A fixture that models the bug is worse than no
/// fixture: it makes the gap self-reinforcing. `Facts::open` now
/// refuses such a value, so these helpers could not have stayed as they
/// were, which is the point - the invariant is held by the compiler and
/// by a refusal rather than by the sentence in that doc comment.
///
/// The three differ ONLY in binary and version, because every scenario
/// that compares two of them is comparing runtimes; varying the other
/// four as well would prove nothing and would make each comparison read
/// as though it might be about something else.
fn lix() -> Installation {
  sampled(Installation::new(LIX, LIX_VERSION))
}

/// The `CppNix` installation `XI_NIX_BIN` points at here.
fn cppnix() -> Installation {
  sampled(Installation::new(CPPNIX, CPPNIX_VERSION))
}

/// That same `CppNix`, one release on.
fn cppnix_next() -> Installation {
  sampled(Installation::new(CPPNIX_NEXT, CPPNIX_NEXT_VERSION))
}

/// State the four inputs beyond the binary and the version, as this
/// devshell has them.
///
/// Spelled once rather than three times so that the three fixtures above
/// are visibly identical apart from which runtime they are. Note what
/// this helper is NOT: it does not mean "and whatever else there is". A
/// `sampled_the_rest()` on `Installation` itself was considered and
/// refused for exactly that reason - a method that declares an input
/// sampled without anybody having sampled it is the forgotten builder
/// step wearing a shorter name, and it would be one token long. Here the
/// four statements are written out, in a test, where the values are
/// literals by construction.
fn sampled(installation: Installation) -> Installation {
  installation
    .experimental_features(["flakes", "nix-command"])
    .config_files([ConfigFile::present(ETC_NIX_CONF, ETC_NIX_CONF_BODY)])
    .nix_config_unset()
    .without_user_conf_files()
}

/// Open the facts, insisting the installation was fully sampled.
///
/// Every scenario below but the refusal ones goes through here, so a
/// reader sees the property each one is about rather than an `expect`
/// per `open`. The refusal is asserted directly, in
/// [`an_installation_that_was_never_fully_sampled_cannot_open_a_fact_store`].
fn open(env: Env, installation: &Installation) -> Facts {
  Facts::open(env, installation).expect("these fixtures state every input")
}

/// A question about one store path's size.
struct HowBigIsThisPath {
  path: &'static str,
}

/// A question about one store path's references, in the same family.
///
/// It exists to differ from [`HowBigIsThisPath`] in its `Answer` while
/// sharing its recipe. One enum-match entry point could not serve both
/// without widening its signature; a type-indexed one does so with no
/// interface change at all, which is the design's whole claim about how
/// a family gets added.
struct WhatDoesThisPathRefer {
  path: &'static str,
}

/// A question about the runtime itself, keyed by the runtime itself.
///
/// The one family whose recipe output IS its installation component, so
/// it is the case where the two slots of design.md section 2's tuple
/// coincide. It is here to keep the installation mixing from being
/// tested on `Recipe::StorePath` alone.
struct WhichVariantIsThis;

/// A question about what one Nix setting is set to.
///
/// Also keyed by the installation, and the reason it exists beside
/// [`WhichVariantIsThis`] is a hole the first draft of this file left: on
/// `Recipe::StorePath` the recipe output and the discriminant are the
/// SAME string, so dropping either component from the key is invisible,
/// and no store-path scenario can hold the discriminant component shut.
/// Here the two differ - the output is the installation key and the
/// discriminant is the setting's name - so this is the family that can.
struct WhichSettingIsSetTo {
  setting: &'static str,
}

/// A question about a flake's own source.
///
/// Unanswerable today and unKEYABLE today, which is the point: its
/// recipe output is `locked.narHash` and obtaining that is a subprocess.
struct WhatIsThisFlakeLockedTo {
  root: &'static str,
}

/// A question about a derivation.
///
/// The other recipe whose output has to be obtained before a key can
/// exist - the `.drv` path from `nix eval --raw`.
struct WhichDrvIsThis {
  attr: &'static str,
}

/// Why every question in this file refuses to decode.
///
/// These questions exist to be KEYED from outside the crate, which is
/// the property this file is here for (`Facts::key_of` is public for
/// exactly that reason). Obtaining is IO, so a scenario here cannot
/// exercise it without a Nix store - and the whole suite's promise is
/// that it needs none. So each `decode` below refuses, which makes it
/// impossible for a scenario in this file to come to depend on
/// obtaining by accident.
///
/// Where obtaining IS exercised: `src/obtaining.rs`, in-crate, against a
/// RECORDED reply. The seam that allows that is a parameter of a
/// `pub(crate)` function, so it is not a capability a consumer has, and
/// what is substituted is bytes rather than an answer - the recorded
/// reply still goes through the question's own decode and is still filed
/// under the key composed here.
const KEYED_HERE_NOT_OBTAINED: &str =
  "this question exists to be keyed, and keying needs no answer";

impl Question for HowBigIsThisPath {
  type Answer = u64;

  const FAMILY: &'static str = "test.store-path.size";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.path.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", "--json", self.path])
  }

  fn decode(&self, _: &[u8]) -> Result<u64, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

impl Question for WhatDoesThisPathRefer {
  type Answer = Vec<String>;

  const FAMILY: &'static str = "test.store-path.references";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.path.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", "--json", self.path])
  }

  fn decode(&self, _: &[u8]) -> Result<Vec<String>, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

impl Question for WhichVariantIsThis {
  type Answer = String;

  const FAMILY: &'static str = "test.installation.variant";
  const RECIPE: Recipe = Recipe::Installation;

  fn discriminant(&self) -> String {
    // One instance per installation, and the installation is already a
    // component of the key, so there is nothing left for this to say.
    String::new()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["--version"])
  }

  fn decode(&self, _: &[u8]) -> Result<String, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

impl Question for WhichSettingIsSetTo {
  type Answer = String;

  const FAMILY: &'static str = "test.installation.setting";
  const RECIPE: Recipe = Recipe::Installation;

  fn discriminant(&self) -> String {
    self.setting.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["config", "show", self.setting])
  }

  fn decode(&self, _: &[u8]) -> Result<String, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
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

  fn decode(&self, _: &[u8]) -> Result<String, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

impl Question for WhichDrvIsThis {
  type Answer = String;

  const FAMILY: &'static str = "test.derivation.drv-path";
  const RECIPE: Recipe = Recipe::Derivation;

  fn discriminant(&self) -> String {
    self.attr.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["eval", "--raw", self.attr])
  }

  fn decode(&self, _: &[u8]) -> Result<String, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

/// A family that has swallowed its neighbour's value, which is how a
/// boundary gets moved.
///
/// Contrived, and deliberately so. With the components concatenated
/// rather than length-prefixed, a key is
/// `1` `1` family output discriminant installation, and for
/// `Recipe::StorePath` the output and the discriminant are the same
/// string - so this family plus an EMPTY discriminant concatenates to
/// exactly the same bytes as [`BOUNDARY_FAMILY`] plus the discriminant
/// [`ABSORBED`], twice over. Two different questions, one key, one
/// shared answer. No plausible family is spelled like this; the point is
/// that nothing in the type system stops one, and that a discriminant
/// is built out of a subject xi did not choose the spelling of.
const ABSORBING: &str = "test.boundaryxyxy";

/// The family the absorbing one above is built from.
const BOUNDARY_FAMILY: &str = "test.boundary";

/// The discriminant that the family above absorbed two copies of.
const ABSORBED: &str = "xy";

/// The question whose family absorbed the boundary.
struct BoundaryInTheFamily;

/// The question it would collide with.
struct BoundaryInTheDiscriminant;

impl Question for BoundaryInTheFamily {
  type Answer = u64;

  const FAMILY: &'static str = ABSORBING;
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    String::new()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", "--json"])
  }

  fn decode(&self, _: &[u8]) -> Result<u64, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

impl Question for BoundaryInTheDiscriminant {
  type Answer = u64;

  const FAMILY: &'static str = BOUNDARY_FAMILY;
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    ABSORBED.to_owned()
  }

  fn ask(&self) -> Invocation {
    Invocation::new(["path-info", "--json"])
  }

  fn decode(&self, _: &[u8]) -> Result<u64, NoAnswer> {
    Err(NoAnswer::Unreadable(KEYED_HERE_NOT_OBTAINED.to_owned()))
  }
}

// WHAT WAS HERE AND IS NOT, because two helpers went with one error
// variant.
//
// `asked` read a question's family, recipe and discriminant out of the
// `Error` every `get` returned, and `runtime_in` read the binary out of
// the same variant. Both only worked because `Facts::get` had one body
// and it was `Err(Error::NoAnswerObtained)`: the error WAS the
// observation. Bead `xi-lyxl` made `get` obtain, so there is no error on
// the happy path to read anything out of, and the variant is deleted.
//
// The properties they served are not lost, they MOVED, and the direction
// they moved in is the finding worth keeping: once `get` obtains, the
// only thing that can observe which binary an `Env` carried is something
// that RUNS. So the binary-carrying and dispatch scenarios live in
// `src/obtaining.rs`, in-crate, where a recorded reply can stand in for
// running. What stays here is everything a key can show, which is what
// this file is for.

/// The key a question takes, insisting that it takes one at all.
fn key_of<Q: Question>(facts: &Facts, q: &Q) -> String {
  facts
    .key_of(q)
    .expect("this recipe's output is held on this side of the seam")
}

/// GIVEN a question declared as its own type
/// WHEN one `Facts` composes its key and reads the invocation it states
/// THEN the family, the recipe output and the discriminant in the key
///   are that question's own, and so is the argv
/// AND nothing here named a family, a recipe or a subcommand to get
///   them, so every one of the four was read off the TYPE
///
/// REWRITTEN with bead `xi-lyxl`, and the before is the point. This
/// scenario used to call `get` and read the family, recipe and
/// discriminant out of the error it unconditionally returned. `get` now
/// obtains, so calling it here would run Nix, which this suite must not.
/// What a key and an [`Invocation`] can show from outside the crate is
/// what it shows now; that dispatch reaches the DECODE by type as well
/// is asserted in `src/obtaining.rs`, where a recorded reply can stand
/// in for running.
#[test]
fn a_question_is_reached_through_its_type_and_not_through_a_name() {
  let facts = open(Env::new(LIX), &lix());
  let path = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello";
  let question = HowBigIsThisPath { path };

  let key = key_of(&facts, &question);
  let argv = question.ask().args().to_vec();

  for component in [
    "family=20:test.store-path.size",
    "recipe-output=49:/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello",
    "discriminant=49:/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello",
  ] {
    assert!(
      key.contains(component),
      "the key must carry `{component}`, read off this question's own type: \
       {key}"
    );
  }
  assert_eq!(
    argv,
    ["path-info", "--json", path],
    "and the invocation must be the one this type states"
  );
}

/// GIVEN two questions sharing one recipe and differing in `Answer`
/// WHEN both are keyed by one `Facts`
/// THEN each takes its own key through the same entry point
///
/// One enum-match entry point could not serve both without widening its
/// signature to the union of the two answer types; a type-indexed one
/// does it with no interface change at all, which is the design's whole
/// claim about how a family gets added. The two `Answer` types are
/// `u64` and `Vec<String>` and both are named nowhere in this scenario.
#[test]
fn two_questions_with_different_answer_types_share_one_entry_point() {
  let facts = open(Env::new(LIX), &lix());
  let path = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-coreutils";

  let size = key_of(&facts, &HowBigIsThisPath { path });
  let refs = key_of(&facts, &WhatDoesThisPathRefer { path });

  assert!(
    size.contains("family=20:test.store-path.size"),
    "the size question's key is its own: {size}"
  );
  assert!(
    refs.contains("family=26:test.store-path.references"),
    "and so is the references question's: {refs}"
  );
  assert_ne!(
    size, refs,
    "two questions about ONE path must not share a key, or one answer would \
     be served for both"
  );
}

/// GIVEN one question and two `Facts` differing only in the
///   installation they were opened with, one release apart
/// WHEN each composes the question's key
/// THEN the keys differ, so a Nix upgrade invalidates the fact
///
/// This is the clause design.md section 2 buys the whole recipe for: the
/// installation is mixed into every other key, so an upgrade turns an
/// unbounded correctness risk - Nix changing what an answer MEANS - into
/// a bounded cold-start cost. Nothing else about the question moved, so
/// a key that held still here would serve 2.34.7's answers as 2.34.8's.
#[test]
fn the_key_moves_when_the_installation_is_upgraded() {
  // GIVEN
  let before = open(Env::new(CPPNIX), &cppnix());
  let after = open(Env::new(CPPNIX_NEXT), &cppnix_next());
  let question = HowBigIsThisPath {
    path: "/nix/store/dddddddddddddddddddddddddddddddd-hello",
  };

  // WHEN
  let old = key_of(&before, &question);
  let new = key_of(&after, &question);

  // THEN
  assert_ne!(
    old, new,
    "an upgraded Nix must not be able to read the old Nix's answers"
  );
}

/// GIVEN one question and two `Facts` opened on two separately built
///   but equal installations
/// WHEN each composes the question's key
/// THEN the keys are identical, so a second process pays nothing
///
/// The other half of the pair, and the half that makes the first half
/// mean something. A key that moved on every construction would also
/// "move when the installation moves", and it would make every fact
/// cold forever - which is the failure the capability exists to remove
/// rather than the one it exists to prevent.
#[test]
fn the_key_stays_put_when_the_installation_does_not() {
  // GIVEN
  let one = open(Env::new(CPPNIX), &cppnix());
  let other = open(Env::new(CPPNIX), &cppnix());
  let question = HowBigIsThisPath {
    path: "/nix/store/ssssssssssssssssssssssssssssssss-hello",
  };

  // WHEN
  let first = key_of(&one, &question);
  let second = key_of(&other, &question);

  // THEN
  assert_eq!(
    first, second,
    "one installation asked twice is one key, or nothing is ever served"
  );
  assert!(
    first.contains("family=20:test.store-path.size"),
    "the key must carry the asking question's family: {first}"
  );
}

/// GIVEN one `Facts` and three questions in three families, across two
///   recipes
/// WHEN each composes its key
/// THEN all three carry the same installation component, and it is the
///   key of the installation `open` was handed
///
/// This is the "memoised once per process" half of the bead, as far as a
/// test can reach it. The rest is held by the TYPE rather than by this
/// scenario: `Facts` keeps an `InstallationKey` and not an
/// `Installation`, so after `open` there is nothing left in the struct
/// to re-sample or re-digest, and a sampler behind a `OnceLock` - the
/// shape that would make re-sampling observable - is the shape design.md
/// section 3 refuses by name, because a lazily filled installation has a
/// key that silently omits whatever it never sampled.
#[test]
fn one_installation_key_reaches_every_question_of_one_process() {
  // GIVEN
  let installation = cppnix();
  let facts = open(Env::new(CPPNIX), &installation);
  let path = "/nix/store/ffffffffffffffffffffffffffffffff-hello";

  // WHEN
  let keys = [
    key_of(&facts, &HowBigIsThisPath { path }),
    key_of(&facts, &WhatDoesThisPathRefer { path }),
    key_of(&facts, &WhichVariantIsThis),
  ];

  // THEN
  let expected = format!("{INSTALLATION_TAG}{}", installation.key().as_str());
  for key in &keys {
    assert!(
      key.ends_with(&expected),
      "every key must end in the one installation component: {key}"
    );
  }
}

/// GIVEN two questions in different families about one subject
/// WHEN each composes its key
/// THEN the keys differ, so the families cannot share an answer
///
/// `Question::FAMILY`'s own documentation promises this - "two questions
/// with the same discriminant and different families cannot collide" -
/// and until a key existed there was nowhere for the promise to be kept.
/// The two families here differ in their `Answer` type too, so a shared
/// key would be a `Vec<String>` served where a `u64` was asked for.
#[test]
fn two_families_asking_about_one_subject_do_not_share_a_key() {
  // GIVEN
  let facts = open(Env::new(LIX), &lix());
  let path = "/nix/store/gggggggggggggggggggggggggggggggg-coreutils";

  // WHEN
  let size = key_of(&facts, &HowBigIsThisPath { path });
  let refs = key_of(&facts, &WhatDoesThisPathRefer { path });

  // THEN
  assert_ne!(size, refs, "a family partitions facts or it is decoration");
}

/// GIVEN one family asked about two subjects
/// WHEN each composes its key
/// THEN the keys differ
///
/// MEASURED, and not what a reader would assume: this scenario is held
/// by the RECIPE-OUTPUT component and not by the discriminant one. On
/// `Recipe::StorePath` the two carry the same string, so dropping the
/// discriminant from the key leaves this green. The component that
/// separates two subjects here is whichever of the pair survives, which
/// is why `two_settings_of_one_installation_do_not_share_a_key` exists
/// as well.
#[test]
fn two_subjects_in_one_family_do_not_share_a_key() {
  // GIVEN
  let facts = open(Env::new(LIX), &lix());

  // WHEN
  let hello = key_of(&facts, &HowBigIsThisPath {
    path: "/nix/store/hhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhh-hello",
  });
  let bash = key_of(&facts, &HowBigIsThisPath {
    path: "/nix/store/iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii-bash",
  });

  // THEN
  assert_ne!(hello, bash, "one answer per subject, not per family");
}

/// GIVEN one installation-keyed family asked about two settings
/// WHEN each composes its key
/// THEN the keys differ
///
/// The scenario that holds the DISCRIMINANT component shut, and it has
/// to be an installation-keyed family rather than a store-path one. On
/// `Recipe::StorePath` the recipe output and the discriminant are the
/// same string, so a key missing either still carries the path and every
/// store-path scenario stays green - which is exactly what the mutation
/// run found, and why this scenario exists. Here the output is the
/// installation key and is identical for both questions, so the
/// discriminant is the only thing left that can separate them.
#[test]
fn two_settings_of_one_installation_do_not_share_a_key() {
  // GIVEN
  let facts = open(Env::new(CPPNIX), &cppnix());

  // WHEN
  let substituters = key_of(&facts, &WhichSettingIsSetTo {
    setting: "substituters",
  });
  let trusted = key_of(&facts, &WhichSettingIsSetTo {
    setting: "trusted-users",
  });

  // THEN
  assert_ne!(
    substituters, trusted,
    "the discriminant is what separates two asks in one family"
  );
}

/// GIVEN one fixed question and one fixed installation
/// WHEN the key is composed
/// THEN it equals a hand-written spelling of design.md section 2's
///   tuple, component by component
///
/// This is the scenario that makes a change to the encoding a DECISION.
/// `format` and `schema` have one value each today, so no scenario can
/// tell a right value from a wrong one; what this one can do is fail
/// when a component is dropped, renamed, reordered, or left unframed. A
/// key that changes shape without `KEY_FORMAT` moving with it would
/// leave every stored fact unreachable under a key that looks plausible,
/// so the intended way to make this scenario green again is to bump the
/// format and rewrite the literal in the same edit.
///
/// The expected value is assembled from literals in the order the tuple
/// is declared in, with the lengths written by hand beside the values
/// they count, rather than by calling the composition. EVERY component
/// including the installation digest, which is the correction bead
/// `xi-jaia` carries: this paragraph used to end "only the installation
/// digest comes from `nix_facts`, because it is the one component this
/// crate does not spell", and that one exception was the hole. See
/// `CPPNIX_DIGEST` for what survived in it and for how its value was
/// obtained.
#[test]
fn the_whole_key_is_spelled_out_so_a_change_to_it_is_deliberate() {
  // GIVEN
  let installation = cppnix();
  let facts = open(Env::new(CPPNIX), &installation);

  // WHEN
  let key = key_of(&facts, &HowBigIsThisPath {
    path: "/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello",
  });

  // THEN
  let mut expected = String::new();
  expected.push_str("format=1:1");
  expected.push_str("schema=1:1");
  expected.push_str("family=20:test.store-path.size");
  expected.push_str(
    "recipe-output=49:/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello",
  );
  expected.push_str(
    "discriminant=49:/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello",
  );
  expected.push_str(INSTALLATION_TAG);
  expected.push_str(CPPNIX_DIGEST);

  assert_eq!(key, expected, "the key's shape is part of the contract");
}

/// GIVEN two questions whose family and discriminant differ only in
///   where the boundary between them falls
/// WHEN each asks for a key
/// THEN neither gets one
///
/// This scenario used to assert the two KEYS differ, holding the
/// length-prefixed framing shut: under plain concatenation the pair
/// composed identical bytes, because on `Recipe::StorePath` the recipe
/// output doubles the discriminant and [`ABSORBING`]'s family swallowed
/// both copies of an EMPTY one. The xi-keum guard closed the
/// construction one step earlier - a discriminant that does not parse
/// as a store path takes no key at all, and the doubling means no
/// VALID pair of paths can reproduce the collision (the absorbed bytes
/// would have to appear once in the family and twice in the key). So
/// what is asserted now is the refusal itself, which is the stronger
/// property; the framing row of this module's mutation table is still
/// held by the whole-key literal and both installation scenarios.
#[test]
fn two_questions_cannot_collide_by_moving_a_boundary() {
  // GIVEN
  let facts = open(Env::new(LIX), &lix());

  // WHEN
  let in_family = facts.key_of(&BoundaryInTheFamily);
  let in_discriminant = facts.key_of(&BoundaryInTheDiscriminant);

  // THEN
  assert_eq!(
    in_family, None,
    "an empty discriminant is not a store path, so no immortal key"
  );
  assert_eq!(
    in_discriminant, None,
    "and neither is an absorbed fragment of one"
  );
}

/// GIVEN a question whose recipe output has to be obtained by running
///   Nix
/// WHEN a key is asked for
/// THEN there is none
///
/// A refusal and not a gap. `Recipe::FlakeSource`'s output is
/// `locked.narHash` and `Recipe::Derivation`'s is a `.drv` path, and
/// neither is held on this side of the seam yet. A key composed without
/// its recipe output would be a key BLIND to the one thing it exists to
/// track, and a flake fact filed under a key that cannot see the flake's
/// source is precisely the wrong-build failure the spec puts ahead of
/// the speed-up. Refusing instead means the bead that lands those two
/// recipes cannot forget the slot: it has to produce the output before
/// it can produce a key.
#[test]
fn a_recipe_whose_output_needs_a_subprocess_takes_no_key() {
  // GIVEN
  let facts = open(Env::new(LIX), &lix());

  // THEN
  assert!(
    facts
      .key_of(&WhatIsThisFlakeLockedTo { root: "/home/x/xi" })
      .is_none(),
    "a flake key without `locked.narHash` would be blind to the flake"
  );
  assert!(
    facts
      .key_of(&WhichDrvIsThis {
        attr: "packages.x86_64-linux.xi",
      })
      .is_none(),
    "a derivation key without the `.drv` path would be blind to the eval"
  );
}

/// GIVEN two `Facts` opened on one installation and two different
///   `Env`s
/// WHEN each composes one question's key
/// THEN the keys are identical, so the `Env` cannot move a key
///
/// THE OTHER HALF OF THIS SCENARIO MOVED, with bead `xi-lyxl`. It used
/// to also assert that the mismatched `Facts` reported the `Env`'s
/// runtime, by reading it out of the error `get` unconditionally
/// returned. `get` obtains now, so what the `Env` carries is only
/// observable by running something, and
/// `each_store_runs_the_binary_its_own_environment_named` in
/// `src/obtaining.rs` is where that half lives. The blind spot it
/// records is unchanged and is restated below.
///
/// The declared blind spot of `Facts::open`, pinned so that it is a
/// known shape rather than a surprise. The key follows the
/// `Installation`, which is the value that actually describes the
/// runtime; the `Env` decides what an error says. So a composition root
/// that pairs the two wrongly gets a misleading message and never a
/// stale fact - and the fix that would make the pairing impossible is
/// for `Env` to carry the `Installation`, which is a change to a type in
/// `crates/nix-facts` and was outside this bead's partition.
#[test]
fn the_key_follows_the_installation_and_not_the_env() {
  // GIVEN
  let honest = open(Env::new(CPPNIX), &cppnix());
  let mismatched = open(Env::new(LIX), &cppnix());
  let question = HowBigIsThisPath {
    path: "/nix/store/jjjjjjjjjjjjjjjjjjjjjjjjjjjjjjjj-hello",
  };

  // WHEN
  let from_honest = key_of(&honest, &question);
  let from_mismatched = key_of(&mismatched, &question);

  // THEN
  assert_eq!(
    from_honest, from_mismatched,
    "the key is the installation's, so the `Env` cannot move it"
  );
}

/// GIVEN an installation built from its binary and its version alone
/// WHEN a `Facts` is opened with it
/// THEN it is refused, and the refusal names every input nobody sampled
///
/// This scenario IS the refutation that reopened bead `xi-watm.2.3`,
/// turned into a guard. The claim it refutes was that an `Installation`
/// is "complete or absent, never half-sampled", and the probe that
/// killed it is two lines long: `Installation::new(binary, version)`
/// alone yielded a `key()`, and `Facts::open` took it without
/// complaint, so a composed key that LOOKED complete was built from a
/// runtime identity blind to four of its six inputs. A key that fails
/// to move while looking correct is the one failure class this whole
/// capability exists to prevent, so the fix had to be a refusal and not
/// a sentence.
#[test]
fn an_installation_that_was_never_fully_sampled_cannot_open_a_fact_store() {
  // GIVEN
  let half_sampled = Installation::new(CPPNIX, CPPNIX_VERSION);

  // WHEN
  // Destructured rather than `expect_err`, which would need `Facts`
  // itself to be `Debug` - a public commitment this file has no reason
  // to ask the facade for.
  let Err(refused) = Facts::open(Env::new(CPPNIX), &half_sampled) else {
    panic!("an installation blind to four inputs must not key a fact");
  };

  // THEN
  assert_eq!(
    refused.unsampled(),
    &[
      "experimental-features",
      "nix.conf files",
      "NIX_CONFIG",
      "NIX_USER_CONF_FILES",
    ][..],
    "the refusal has to name what to go and sample"
  );
}

/// GIVEN an installation whose four remaining inputs were sampled and
///   found empty or unset
/// WHEN a `Facts` is opened with it
/// THEN it opens
///
/// The CONTROL for the refusal above, and the scenario that makes it
/// mean the right thing. A refusal that demanded NON-EMPTY inputs would
/// also pass the scenario above and would be wrong: a host with no
/// `nix.conf`, no experimental features and neither variable set is an
/// ordinary host and its facts must be keyable. What is refused is an
/// installation NOBODY LOOKED AT, which is a different state from one
/// that was looked at and had nothing - and the difference cannot be
/// read off the digest, which is the next scenario.
#[test]
fn an_installation_sampled_and_found_empty_opens() {
  // GIVEN
  let empty = Installation::new(CPPNIX, CPPNIX_VERSION)
    .no_experimental_features()
    .no_config_files()
    .nix_config_unset()
    .user_conf_files_unset();

  // THEN
  assert!(
    empty.unsampled().is_empty(),
    "four statements of absence are four samplings"
  );
  assert!(
    Facts::open(Env::new(CPPNIX), &empty).is_ok(),
    "a host with nothing set is a host, not a half-sampled one"
  );
}

/// GIVEN an input never sampled, and the same input sampled and found
///   absent
/// WHEN each installation's own digest is taken
/// THEN the two digests are identical
///
/// The premise the refusal rests on, pinned so that it cannot be
/// "fixed" by accident. `Installation::key` is a digest over what it
/// was told, and "nobody looked" contributes exactly what "looked and
/// found nothing" contributes - no record at all - so the digest CANNOT
/// tell the two apart. That is why the guard had to move into the type
/// and into `Facts::open` rather than into the key.
///
/// It is pinned rather than merely noted because the tempting repair is
/// to digest the two differently. That would look like progress and
/// would be a silent invalidation of every fact stored under the old
/// spelling, for a distinction no stored key needs: a composed key can
/// only be built through a `Facts`, and a `Facts` can only be built
/// from an installation that was sampled in full, so no reachable key
/// has ever carried the unsampled form.
#[test]
fn never_sampled_and_sampled_as_absent_digest_identically() {
  // GIVEN
  let never = Installation::new(CPPNIX, CPPNIX_VERSION);
  let absent = Installation::new(CPPNIX, CPPNIX_VERSION)
    .no_experimental_features()
    .no_config_files()
    .nix_config_unset()
    .user_conf_files_unset();

  // THEN
  assert_eq!(
    never.key(),
    absent.key(),
    "the digest cannot see the difference, which is why the type must"
  );
}

/// GIVEN four installations, each with exactly one input left unsampled
/// WHEN each is asked what it was never told, and each is opened
/// THEN each names only its own missing input, and each is refused
///
/// The guard that makes the refusal per-input rather than all-or-
/// nothing. Without it, a check that only noticed the state
/// `Installation::new` leaves behind would pass the refusal scenario
/// above and still let three sampled inputs plus one forgotten one
/// through - which is the realistic mistake, because a composition root
/// that forgets does not forget everything.
#[test]
fn each_input_left_unsampled_is_named_on_its_own() {
  // GIVEN
  let bare = || Installation::new(CPPNIX, CPPNIX_VERSION);
  let cases = [
    (
      "experimental-features",
      bare()
        .no_config_files()
        .nix_config_unset()
        .user_conf_files_unset(),
    ),
    (
      "nix.conf files",
      bare()
        .no_experimental_features()
        .nix_config_unset()
        .user_conf_files_unset(),
    ),
    (
      "NIX_CONFIG",
      bare()
        .no_experimental_features()
        .no_config_files()
        .user_conf_files_unset(),
    ),
    (
      "NIX_USER_CONF_FILES",
      bare()
        .no_experimental_features()
        .no_config_files()
        .nix_config_unset(),
    ),
  ];

  // THEN
  for (missing, installation) in cases {
    assert_eq!(
      installation.unsampled(),
      vec![missing],
      "one forgotten input must be named, and only it"
    );
    assert!(
      Facts::open(Env::new(CPPNIX), &installation).is_err(),
      "one forgotten input is enough to stop a key: {missing}"
    );
  }
}

/// GIVEN a question keyed by `Recipe::Installation`
/// WHEN its key is composed
/// THEN it equals a hand-written spelling of design.md section 2's
///   tuple, component by component
///
/// The second whole-key literal, and it exists because the first one
/// left a MUTANT ALIVE. `key_of` matches on `Q::RECIPE` and only two of
/// its four arms produce an output; the earlier mutation run broke the
/// `Recipe::StorePath` arm and the five components around it, but
/// replacing the `Recipe::Installation` arm outright left all thirteen
/// scenarios green. Every scenario that could have seen it was keyed on
/// a store path, and the one whole-key assertion was too, so one of the
/// two live arms of the composition had no guard at all.
///
/// `Recipe::Installation`'s output is the installation key itself, so
/// this key carries that digest TWICE - once as the recipe output,
/// which is which runtime the fact is ABOUT, and once as the
/// installation component, which is which runtime ANSWERED. For this
/// one family they are the same runtime, and spelling both out is what
/// makes a mutation of either slot visible.
#[test]
fn the_whole_key_of_an_installation_question_is_spelled_out_too() {
  // GIVEN
  let installation = cppnix();
  let facts = open(Env::new(CPPNIX), &installation);

  // WHEN
  let key = key_of(&facts, &WhichSettingIsSetTo {
    setting: "substituters",
  });

  // THEN
  let mut expected = String::new();
  expected.push_str("format=1:1");
  expected.push_str("schema=1:1");
  expected.push_str("family=25:test.installation.setting");
  expected.push_str("recipe-output=64:");
  expected.push_str(CPPNIX_DIGEST);
  expected.push_str("discriminant=12:substituters");
  expected.push_str(INSTALLATION_TAG);
  expected.push_str(CPPNIX_DIGEST);

  assert_eq!(key, expected, "the key's shape is part of the contract");
}

/// The source of `Facts::key_of`, read for its own doc comment.
///
/// Scoped to ONE file on purpose, and the file is the one that EMITS the
/// order. This module's own caveat above records what a cross-file
/// source scan costs in this worktree: a guard that reads another file's
/// source flaps while somebody is editing that file, and a harness that
/// cannot tell a flap from a kill scores a no-op as a success.
const FACTS_SOURCE: &str = include_str!("../src/facts.rs");

/// What `Facts::key_of` labels its normative order with.
///
/// A marker rather than a line number, because a line number in this
/// worktree is stale within the day. It is spelled here and not imported
/// from the crate, since importing the thing under test's own spelling
/// is how a guard ends up asserting the code against itself.
const CANONICAL_MARKER: &str = "CANONICAL ORDER:";

/// The component sequence `src/facts.rs` DECLARES, read out of prose.
///
/// Everything that is not a name or a hyphen is dropped, which is what
/// lets the declaration carry backticks, line wraps and the slashes of a
/// doc comment while this reads six bare tags out of it.
fn declared_order(source: &str) -> Vec<String> {
  let (_, rest) = source
    .split_once(CANONICAL_MARKER)
    .expect("src/facts.rs declares the canonical component order");
  let (list, _) = rest
    .split_once('.')
    .expect("the canonical order is one sentence and ends in a full stop");
  list
    .split(',')
    .map(|name| {
      name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
    })
    .collect()
}

/// The component sequence a composed key ACTUALLY carries.
///
/// Walks the `tag=<len>:<value>` framing rather than splitting on a
/// separator, which is the only way a key can be read back: a value may
/// contain any punctuation this encoding uses, and that is precisely
/// what the length prefix exists for.
fn emitted_order(key: &str) -> Vec<String> {
  let mut rest = key;
  let mut tags = Vec::new();
  while !rest.is_empty() {
    let (tag, after) = rest.split_once('=').expect("a component has a tag");
    let (len, after) = after.split_once(':').expect("a tag has a length");
    let len: usize = len.parse().expect("the length is a number");
    tags.push(tag.to_owned());
    rest = &after[len..];
  }
  tags
}

/// GIVEN the component order `Facts::key_of`'s doc comment declares as
///   canonical
/// WHEN a key is composed and read back apart along its own framing
/// THEN the tags appear in exactly the declared order
///
/// Bead `xi-voza`, which was filed, fixed and reopened twice because
/// FOUR copies of the same sentence drifted apart one at a time. This is
/// the guard none of those copies had: the expected value is PROSE a
/// human wrote and the actual value is the key the code built, so
/// neither is recomputed the way the other is and the two cannot agree
/// by construction.
///
/// What it adds over the two whole-key literals above, which is the only
/// reason it is worth a scenario. Those pin the key and so they catch a
/// reordered or renamed `framed` call; what they cannot see is the
/// DOCUMENTATION going stale while the code stands still, which is the
/// defect that actually happened four times. MEASURED, each mutation
/// applied alone with the rest of this binary as the control and every
/// restore verified by digest:
///
/// | broken | went red |
/// | --- | --- |
/// | the `schema` and `family` `framed` calls transposed | this scenario and both whole-key ones |
/// | the `schema` tag renamed in its `framed` call | this scenario and both whole-key ones |
/// | the declared order in the doc comment transposed, code untouched | THIS SCENARIO ALONE |
/// | DECOY: a comment added inside `key_of` | nothing |
/// | DECOY: the local `key` in `key_of` renamed | nothing |
/// | DECOY: `KEY_FORMAT` and `DECODE_SCHEMA` declared in the other order | nothing |
///
/// The third row is why this exists and the three decoys are why the
/// first three are results rather than a scan that reds on any edit.
#[test]
fn the_documented_component_order_is_the_order_a_key_is_emitted_in() {
  // GIVEN
  let installation = cppnix();
  let facts = open(Env::new(CPPNIX), &installation);

  // WHEN
  let key = key_of(&facts, &HowBigIsThisPath {
    path: "/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello",
  });

  // THEN
  assert_eq!(
    emitted_order(&key),
    declared_order(FACTS_SOURCE),
    "the documented component order and the emitted one have drifted. \
     KEY_FORMAT's doc makes the order contractual, so one of the two is a lie \
     a reader will reconcile a future change against"
  );
}

/// This crate's facade source, read for its prose.
///
/// The SECOND file this scan can see, and `src/lib.rs` is in scope for a
/// reason the order guard above had no use for: it is this crate's front
/// door, so a stale copy of the sequence there is the one a reader meets
/// first. It carried the transposed spelling until bead `xi-voza`'s
/// fourth pass deleted it, and that deletion is only durable because the
/// scan below reds if a replacement is ever written.
const FACADE_SOURCE: &str = include_str!("../src/lib.rs");

/// Every wording each component of the key has been written in.
///
/// Six entries, and the order of the ENTRIES is not what gets asserted:
/// `the_documented_component_order_is_the_order_a_key_is_emitted_in`
/// above owns that claim. This table exists to RECOGNISE a statement of
/// the sequence whatever words it chose, so each component lists the
/// spellings the drifted copies actually carried. `recipe output` is
/// design.md's wording and `recipe-output` is the emitted tag; `question
/// discriminant` needs no entry of its own, because `discriminant` is a
/// substring of it.
const COMPONENT_SPELLINGS: [&[&str]; 6] = [
  &["format"],
  &["schema"],
  &["family"],
  &["recipe-output", "recipe output"],
  &["discriminant"],
  &["installation"],
];

/// How much connective text may sit between two named components.
///
/// MEASURED over the five statements of the order this worktree held
/// when bead `xi-voza` reached its fourth pass: the widest gap in any of
/// them was `, question ` at eleven bytes, and the narrowest was a bare
/// comma. Twenty-four is a little over double the widest, which is wide
/// enough to absorb a wording nobody has used yet and narrow enough that
/// two unrelated sentences cannot be stitched into one statement. Both
/// halves of that are asserted below rather than left as a number
/// somebody chose.
const MAX_CONNECTIVE: usize = 24;

/// Each run of doc-comment lines in `source`, flattened to one string.
///
/// PROSE ONLY, and that is the whole reason this reads doc comments
/// rather than the file: `Facts::key_of`'s BODY names all six components
/// in order, one `framed` call per line, and it is supposed to. The code
/// is what the order is read FROM, so a scan that could not tell it from
/// prose would report the emission itself as a restatement and would
/// have to be weakened until it saw nothing.
///
/// Flattening a RUN rather than a line is what a one-line `rg` cannot
/// do, and it is why four of the five copies this bead chased survived
/// three passes: every one of them wrapped across a doc-comment line
/// break, so no single line held the sequence.
fn doc_prose(source: &str) -> Vec<String> {
  let mut blocks = Vec::new();
  let mut block = String::new();
  for line in source.lines() {
    let trimmed = line.trim_start();
    let doc = trimmed
      .strip_prefix("///")
      .or_else(|| trimmed.strip_prefix("//!"));
    match doc {
      Some(text) => {
        if !block.is_empty() {
          block.push(' ');
        }
        block.push_str(text.trim());
      },
      None if !block.is_empty() => blocks.push(std::mem::take(&mut block)),
      None => {},
    }
  }
  if !block.is_empty() {
    blocks.push(block);
  }
  blocks
}

/// Where each named component appears in one flattened run of prose.
///
/// `(start, end, component)`, sorted by position, which is what lets the
/// walk below ask "is the next named component close enough" without
/// caring which spelling it was written in. Lowercasing is
/// `to_ascii_lowercase` and not `to_lowercase` on purpose: the first
/// preserves byte length, so an offset taken in the lowered copy still
/// slices the original, and `KEY_FORMAT` is matched the same as
/// `format`.
fn component_hits(prose: &str) -> Vec<(usize, usize, usize)> {
  let lowered = prose.to_ascii_lowercase();
  let mut hits = Vec::new();
  for (component, spellings) in COMPONENT_SPELLINGS.iter().enumerate() {
    for spelling in *spellings {
      let mut from = 0;
      while let Some(at) = lowered[from..].find(spelling) {
        let start = from + at;
        let end = start + spelling.len();
        hits.push((start, end, component));
        from = end;
      }
    }
  }
  hits.sort_unstable();
  hits
}

/// Where a statement starting at `hits[0]` ends, if it is one at all.
///
/// A statement is all six components with no component named twice and
/// no more than [`MAX_CONNECTIVE`] bytes of connective text between
/// neighbours. Stopping on a REPEAT rather than skipping past it is
/// deliberate: a paragraph that names `format` twice before reaching
/// `installation` is discussing the components, not listing them, and
/// the walk retries from the next hit anyway, so a stray mention in
/// front of a real statement does not hide it.
fn statement_end(hits: &[(usize, usize, usize)]) -> Option<usize> {
  let mut seen = [false; COMPONENT_SPELLINGS.len()];
  let mut named = 0_usize;
  let mut previous_end: Option<usize> = None;
  for &(start, end, component) in hits {
    if previous_end
      .is_some_and(|previous| start.saturating_sub(previous) > MAX_CONNECTIVE)
    {
      return None;
    }
    if seen[component] {
      return None;
    }
    seen[component] = true;
    named += 1;
    previous_end = Some(end);
    if named == COMPONENT_SPELLINGS.len() {
      return Some(end);
    }
  }
  None
}

/// One full statement of the key's component order, found in prose.
struct OrderStatement {
  /// The statement as written, from its first component word to its
  /// last.
  text:      String,
  /// Whether it is the canonical declaration rather than a restatement.
  ///
  /// True when the doc-comment run holding it also holds
  /// [`CANONICAL_MARKER`]. A restatement is told apart by WHERE it sits
  /// and not by what it says, because the defect this scan exists for is
  /// a copy that says the right thing on the day it is written and
  /// drifts afterwards.
  canonical: bool,
}

/// What each statement in `statements` says, for a panic to quote.
///
/// Spelled out rather than left to a derived [`Debug`]: a derived impl
/// is ignored by dead-code analysis, so `text` would read as an unused
/// field and `just cargo-check` denies warnings. Quoting the statements
/// is also the more useful failure, since the first thing a reader of
/// the panic wants is which copy was found.
fn texts(statements: &[OrderStatement]) -> Vec<&str> {
  statements
    .iter()
    .map(|statement| statement.text.as_str())
    .collect()
}

/// Every full statement of the component order in `source`'s prose.
fn order_statements(source: &str) -> Vec<OrderStatement> {
  let mut statements = Vec::new();
  for block in doc_prose(source) {
    let canonical = block.contains(CANONICAL_MARKER);
    let hits = component_hits(&block);
    let mut index = 0;
    while index < hits.len() {
      match statement_end(&hits[index..]) {
        Some(end) => {
          statements.push(OrderStatement {
            text: block[hits[index].0..end].to_owned(),
            canonical,
          });
          while index < hits.len() && hits[index].0 < end {
            index += 1;
          }
        },
        None => index += 1,
      }
    }
  }
  statements
}

/// GIVEN the prose of the two files in this crate this scan can read
/// WHEN every run of doc-comment lines is scanned for a full statement
///   of the key's component order
/// THEN exactly one exists, and it is the canonical declaration
///
/// Bead `xi-voza`, fourth pass. The three passes before it each fixed
/// the copies of this sentence they could reach, and each left the rest
/// to be rediscovered, so the bead was filed, fixed and reopened three
/// times over the same defect. The guard above stops the canonical
/// declaration from disagreeing with the code; this one stops a SECOND
/// declaration from existing, which is the half that turns "please do
/// not restate it" into something a build disagrees with.
///
/// Why the assertion is a COUNT and not a comparison. Comparing two
/// copies is what the first three passes did, and it cannot catch the
/// third copy: a reader fixing a disagreement between two statements has
/// no way to learn there is a fourth. A count of one has no such blind
/// spot, because every copy past the first fails it by existing.
///
/// # What this scan cannot see, declared rather than implied
///
/// It reads `src/facts.rs` and `src/lib.rs`, which are the files bead
/// `xi-voza`'s fourth pass was partitioned to write. MEASURED at the
/// time it landed, by the same flatten-then-window method this file
/// implements, run in Python over every `.rs` and `.md` file in the
/// worktree: five full statements existed, and the three outside this
/// scan were `crates/xi-fact-store/src/memo.rs`,
/// `crates/nix-facts/src/recipe/store_path.rs` and design.md section 2.
/// The first two are restatements to DELETE and the third is the one
/// deliberate copy, because a spec has to read standalone.
///
/// Widening it is one `include_str!` and one assertion per file once a
/// copy is deleted, and the reason `memo.rs` is not already there is not
/// oversight: it still holds its copy, so adding it today would land a
/// red test, and this module's own caveat above records what reading a
/// file a sibling is editing costs. A guard that cannot tell a flap from
/// a kill scores a no-op as a success.
///
/// # MEASURED
///
/// Each mutation applied ALONE against the rest of this crate's suite as
/// the control, restored by rewriting the text and calling
/// `os.utime(path, None)` rather than `cp -p`, because cargo
/// fingerprints by mtime and a preserved mtime scores the next mutant
/// against a stale binary. Every restore verified by SHA-256 against the
/// baseline, and every pattern's match count asserted before the run so
/// a pattern matching nothing could not be scored as a survival. The
/// control was 41 green before and after.
///
/// | broken | went red | green |
/// | --- | --- | --- |
/// | the deleted restatement put back into `src/lib.rs`' prose | THIS SCENARIO ALONE | 40 |
/// | a second statement planted in `src/facts.rs`, outside the canonical block | THIS SCENARIO ALONE | 40 |
/// | the declared order in the canonical line transposed, code untouched | the order guard above alone | 40 |
/// | `MAX_CONNECTIVE` dropped to zero, so the detector sees nothing | this scenario and its control | 39 |
/// | the doc-comment filter removed, so code reads as prose | the control alone | 40 |
/// | DECOY: two components named in `src/lib.rs`' prose, not six | nothing | 41 |
/// | DECOY: the local `index` in `order_statements` renamed | nothing | 41 |
/// | DECOY: the `schema` and `family` rows of `COMPONENT_SPELLINGS` swapped | nothing | 41 |
/// | DECOY: a comment planted inside `key_of`'s body | nothing | 41 |
///
/// The first row is the defect: the tuple in the wording the facade
/// carried, with `schema` and `family` transposed exactly as they were,
/// put back into the paragraph it was deleted from, and it now reds. The
/// sentence around it is reworded rather than byte-identical, which is
/// the stronger row of the two it could have been - a scan that only
/// caught the old bytes would pass on the next wording. Rows one and two
/// failing this scenario ALONE and row three
/// failing the order guard ALONE is what shows the two scenarios are
/// independent claims rather than one claim counted twice. The four
/// decoys are why the first five are results and not a scan that reds on
/// any edit; the third of them is a no-op BY DESIGN, since this
/// detector is deliberately blind to order and the scenario above owns
/// that half.
#[test]
fn the_component_order_is_stated_once_in_the_prose_this_scan_can_read() {
  // WHEN
  let declared = order_statements(FACTS_SOURCE);
  let restated = order_statements(FACADE_SOURCE);

  // THEN
  let found = texts(&declared);
  let copies = texts(&restated);

  assert_eq!(
    declared.len(),
    1,
    "src/facts.rs must state the component order exactly once. A second \
     statement is the defect bead xi-voza was filed, fixed and reopened three \
     times for: copies drift apart one at a time, and a reader reconciling a \
     future change against the wrong one reasons about a sequence key_of \
     never emitted. Found: {found:?}"
  );
  assert!(
    declared[0].canonical,
    "the one statement in src/facts.rs must be the canonical declaration, the \
     line the order guard above parses. A statement somewhere else in this \
     file is a copy that no scenario reads and nothing checks: {found:?}"
  );
  assert!(
    restated.is_empty(),
    "src/lib.rs must point at Facts::key_of rather than restate the component \
     order. This crate's front door carried a copy with schema and family \
     transposed for three passes of bead xi-voza, and a sentence that exists \
     once cannot disagree with itself: {copies:?}"
  );
}

/// GIVEN the wordings the component order has been written in, and
///   passages that merely discuss it
/// WHEN each is scanned for a full statement
/// THEN every wording is found and no passage is
///
/// The rows are not counted in this sentence on purpose, and it is the
/// same lesson as the rest of the bead: `src/lib.rs` said
/// `tests/bdd_seam.rs` "carries the eighteen scenarios" while it carried
/// nineteen, because a number in prose cannot change when the thing it
/// counts does. The loops below are the count.
///
/// The CONTROL for the scenario above, and it is not optional here: a
/// detector that matched nothing would report `src/lib.rs` clean whether
/// the facade restated the order or not, and this effort has already
/// shipped five guards that reported green while guarding nothing. These
/// rows are the half of the result that makes the other half mean
/// something.
///
/// The accepted wordings are the bytes that actually drifted, taken from
/// the copies this bead chased, except that each is TRANSPOSED against
/// the canonical order. That is deliberate twice over: a fixture
/// spelling the right order would be one more copy of the thing this
/// scenario exists to forbid, and a transposed fixture also shows the
/// scan recognising a statement by its SHAPE rather than by agreeing
/// with the code.
///
/// The rejected rows are the exception to that, and deliberately: they
/// quote code in the emission order, because a rejection has to look
/// like the real thing to show the scan passing over it. They are not
/// copies a reader could reconcile anything against - every one of them
/// is asserted to be IGNORED, so a stale one changes no verdict - and
/// the order guard above owns the order itself.
///
/// The rejected passages are the shapes a naive detector gets wrong, and
/// the emission is the one that matters most: all six components appear
/// in `key_of`'s body, in order, one per line, and they are supposed to.
/// Each rejected row names which property rejects it, because a negative
/// that two properties both reject cannot show either one working -
/// MEASURED, and it cost a mutant: with only the emission in this list,
/// reading every line as prose changed nothing, since the emission names
/// `format` a second time in `KEY_FORMAT` and the repeat rule rejects it
/// without the filter's help.
#[test]
fn the_scan_sees_a_wrapped_restatement_and_not_the_emission_it_describes() {
  for restatement in [
    // The facade's and the tier's shape: design.md's wording, wrapped
    // mid-tuple, with `, question ` as the widest gap any real copy had.
    vec![
      "//! tuple - `(format, family, schema, recipe output, question",
      "//! discriminant, installation)` - as length-framed records in a",
    ],
    // The `nix-facts` recipe's shape, which joins the last two with a
    // word instead of a comma.
    vec![
      "  /// key: design.md section 2 makes a key a tuple of format,",
      "  /// family, schema, recipe output, question discriminant and",
      "  /// installation, and the rest is mixed in at composition time.",
    ],
    // The emitted-tag spelling, backticked and indented, which is the
    // canonical line's own shape.
    vec![
      "  /// `format`, `family`, `schema`, `recipe-output`,",
      "  /// `discriminant`, `installation`.",
    ],
    // A wording no copy has used, so the scan is not pinned to the four
    // spellings above.
    vec![
      "//! format, then family, then schema, then recipe-output,",
      "//! then discriminant, then installation",
    ],
  ] {
    let prose = restatement.join("\n");
    assert_eq!(
      order_statements(&prose).len(),
      1,
      "a scan blind to this wording reports a restated order as absent, which \
       passes on a crate that states the order once and on one that restates \
       it in every file alike: {prose}"
    );
  }

  for discussion in [
    // THE EMISSION. Six components, in order, one line each, and the
    // file this scan reads is the file that contains it.
    vec![
      r#"    framed(&mut key, "format", KEY_FORMAT);"#,
      r#"    framed(&mut key, "schema", DECODE_SCHEMA);"#,
      r#"    framed(&mut key, "family", Q::FAMILY);"#,
      r#"    framed(&mut key, "recipe-output", &output);"#,
      r#"    framed(&mut key, "discriminant", &discriminant);"#,
      r#"    framed(&mut key, "installation", self.installation.as_str());"#,
    ],
    // A TAG TABLE, which is the row that makes the doc-comment filter
    // load-bearing rather than decorative. The emission above is
    // rejected twice over - it is code AND it names `format` again in
    // `KEY_FORMAT`, which the repeat rule catches - so with only that
    // row, reading every line as prose changes nothing and the filter
    // scores as dead weight. This names all six once, in matching
    // spellings, four bytes apart, and it is the shape a refactor of
    // `key_of` into a loop over its tags would actually take.
    vec![
      r#"const TAGS: [&str; 6] = ["format", "schema", "family","#,
      r#"  "recipe-output", "discriminant", "installation"];"#,
    ],
    // A whole-key literal, which states the order on purpose and is a
    // scenario's expected value rather than a claim about the contract.
    vec![
      r#"  expected.push_str("format=1:1");"#,
      r#"  expected.push_str("schema=1:1");"#,
      r#"  expected.push_str("family=20:test.store-path.size");"#,
      r#"  expected.push_str("recipe-output=49:/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello");"#,
      r#"  expected.push_str("discriminant=49:/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-hello");"#,
      r"  expected.push_str(INSTALLATION_TAG);",
    ],
    // Five of the six. A partial list is not a statement of the order,
    // and treating it as one would red every paragraph that names a few
    // components while explaining one of them.
    vec![
      "/// `format`, `schema`, `family`, `recipe-output` and",
      "/// `discriminant` are five of them.",
    ],
    // All six, with a sentence between two of them. This is the row that
    // makes MAX_CONNECTIVE a measurement rather than a preference.
    vec![
      "/// `format`, `schema`, `family`, `recipe-output` and",
      "/// `discriminant` are five of the six, and the sixth is the",
      "/// installation this `Facts` was opened with.",
    ],
    // Prose about the contract that names two components in passing,
    // which is what most of this crate's doc comments do.
    vec![
      "/// `KEY_FORMAT`'s doc says to bump it when `key_of` adds, drops",
      "/// or reorders a component, and the installation is mixed into",
      "/// every other key.",
    ],
  ] {
    let prose = discussion.join("\n");
    assert!(
      order_statements(&prose).is_empty(),
      "the scan must not read this as a statement of the order. A detector \
       that reds on the emission it describes, or on a paragraph discussing a \
       component, gets weakened until it sees nothing rather than obeyed: \
       {prose}"
    );
  }
}
