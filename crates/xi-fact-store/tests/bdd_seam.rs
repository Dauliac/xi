//! The seam, exercised the way a consumer will exercise it.
//!
//! `openspec/changes/xi-nix-fact-repository/design.md` section 3 fixes
//! the interface at one trait and one function, and three properties of
//! it are load-bearing. Two of the three are checkable from outside the
//! crate and are what this file checks:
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

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

// The split this file now straddles, and the reason it moved with
// `Facts` rather than staying in `crates/nix-facts/tests`: the question
// VOCABULARY is in the representation and the entry point is in the
// store. A test that exercises the seam has to name both, which is what
// makes it the proof that the two halves still compose after bead
// `xi-c39m` separated them.
use nix_facts::{Env, Error, Question, Recipe};
use xi_fact_store::Facts;

/// The Lix binary the measurement found first on `PATH` in this tree.
///
/// A literal, because the whole point is that nothing here resolves a
/// binary: this is the value a composition root would have passed in.
/// Truncated store hashes, since the path is never opened.
const LIX: &str = "/nix/store/wlpcwrjl-lix-2.95.2/bin/nix";

/// The `CppNix` binary `XI_NIX_BIN` points at inside xi's devshell.
///
/// Two runtimes rather than one, because
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`
/// measured three real runtimes reachable in one shell with `XI_NIX_BIN`
/// deciding which answers. A test that used a single path could not
/// tell a carried `Env` apart from a hard-coded one.
const CPPNIX: &str = "/nix/store/yr2bi0ih-nix-2.34.7/bin/nix";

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

impl Question for HowBigIsThisPath {
  type Answer = u64;

  const FAMILY: &'static str = "test.store-path.size";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.path.to_owned()
  }
}

impl Question for WhatDoesThisPathRefer {
  type Answer = Vec<String>;

  const FAMILY: &'static str = "test.store-path.references";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.path.to_owned()
  }
}

/// The three things only the asking question's own type and value can
/// supply.
///
/// Read out of the error rather than asserted in place, so each
/// scenario below reads as the property it checks rather than as a
/// match arm.
fn asked(err: &Error) -> (&'static str, Recipe, String) {
  match *err {
    Error::NoAnswerObtained {
      family,
      recipe,
      ref discriminant,
      ..
    } => (family, recipe, discriminant.clone()),
  }
}

/// Which runtime the answer would have been read against.
fn runtime_in(err: &Error) -> &Path {
  match *err {
    Error::NoAnswerObtained { ref nix, .. } => nix,
  }
}

/// GIVEN a question declared as its own type
/// WHEN `get` is called with it
/// THEN the family, recipe and discriminant reported back are that
///   question's own, so dispatch read the type rather than a name
#[test]
fn a_question_is_reached_through_its_type_and_not_through_a_name() {
  let facts = Facts::open(Env::new(LIX));

  let err = facts
    .get(&HowBigIsThisPath {
      path: "/nix/store/aaaa-hello",
    })
    .expect_err("no tier can answer yet, so this must be an error");

  assert_eq!(
    asked(&err),
    (
      "test.store-path.size",
      Recipe::StorePath,
      "/nix/store/aaaa-hello".to_owned()
    ),
    "get must report the asking question's own family, recipe and discriminant"
  );
}

/// GIVEN two questions sharing one recipe and differing in `Answer`
/// WHEN both are asked of one `Facts`
/// THEN each is reached separately through the same entry point
#[test]
fn two_questions_with_different_answer_types_share_one_entry_point() {
  let facts = Facts::open(Env::new(LIX));
  let path = "/nix/store/bbbb-coreutils";

  let size: Result<u64, Error> = facts.get(&HowBigIsThisPath { path });
  let refs: Result<Vec<String>, Error> =
    facts.get(&WhatDoesThisPathRefer { path });

  assert_eq!(
    asked(&size.expect_err("no tier answers")).0,
    "test.store-path.size"
  );
  assert_eq!(
    asked(&refs.expect_err("no tier answers")).0,
    "test.store-path.references"
  );
}

/// GIVEN two `Facts`, opened on environments naming different runtimes
/// WHEN each is asked the same question
/// THEN each reports its own runtime, so `open` carried the `Env` it
///   was handed and nothing sampled the process it runs in
#[test]
fn open_carries_the_environment_it_was_given_and_samples_nothing() {
  let question = HowBigIsThisPath {
    path: "/nix/store/cccc-bash",
  };

  let on_lix = Facts::open(Env::new(LIX))
    .get(&question)
    .expect_err("no tier answers");
  let on_cppnix = Facts::open(Env::new(CPPNIX))
    .get(&question)
    .expect_err("no tier answers");

  assert_eq!(runtime_in(&on_lix), Path::new(LIX));
  assert_eq!(runtime_in(&on_cppnix), Path::new(CPPNIX));
}
