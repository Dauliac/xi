//! Detection before evaluation.
//!
//! The specification requires `xi install` to determine whether a
//! candidate takes over a name "before any Nix evaluation or build is
//! started", and to state it in the plan it asks the operator to confirm.
//! nix cannot do that: it discovers a `buildEnv` collision by failing
//! after the build, then emits nine lines naming two store paths and
//! offering three remedies, two of which are magic integers.
//!
//! This file is the half that makes it possible - turning a profile that
//! has already been read into the colliding set the rule takes. The rule
//! itself is in `bdd_shadow.rs`, which needs no profile at all.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use xi_profile::{
  Element,
  ManifestKind,
  Priority,
  Profile,
  Provided,
  ShadowPlan,
  ShadowRequest,
  Unrecorded,
  shadow_for,
};

fn element(name: &str, priority: i64, provides: Vec<Provided>) -> Element {
  Element::unrecorded(name, Unrecorded::NixEnvManifest)
    .at_priority(Priority::of(priority))
    .providing(provides)
}

/// The measured arrangement: one declarative union holding `fd` and `rg`,
/// and nothing imperative.
fn declarative_only() -> Profile {
  Profile::of(
    "/home/someone/.local/state/nix/profiles/profile",
    ManifestKind::NixEnv,
    vec![element("home-manager-path", 5, vec![
      Provided::from_package("fd", "fd-10.4.2"),
      Provided::from_package("rg", "ripgrep-15.1.0"),
    ])],
  )
}

/// Scenario: a candidate that collides with nothing collides with
/// nothing.
#[test]
fn a_candidate_sharing_no_name_collides_with_nothing() {
  let colliding = declarative_only().colliding_with(&["jq"]);

  assert!(colliding.is_empty());
  assert_eq!(colliding.frontmost(), None);
  assert_eq!(colliding.hindmost(), None);
}

/// Scenario: a candidate whose binary is already inside the declarative
/// closure is detected.
///
/// The hazard the proposal gives its own paragraph to. Adding `fd` when
/// `fd` is already in the home-manager closure is a `buildEnv` conflict,
/// and this is the fact xi has that nix does not have until it has
/// already built.
#[test]
fn a_candidate_inside_the_declarative_closure_is_detected() {
  // GIVEN a profile whose only element is the declarative closure, which
  // ships `fd`
  let profile = declarative_only();

  // WHEN a candidate providing `fd` is checked
  let colliding = profile.colliding_with(&["fd"]);

  // THEN the collision is found before anything is evaluated
  assert_eq!(colliding.members().len(), 1);
  let collision = &colliding.members()[0];
  assert_eq!(collision.element, "home-manager-path");
  assert_eq!(collision.binary, "fd");

  // AND the package inside the closure is named, which is what an
  // operator recognises: nobody installed `home-manager-path`
  assert_eq!(collision.package.as_deref(), Some("fd-10.4.2"));
}

/// Scenario: the detection feeds the rule, and the rule takes the name.
///
/// End to end over the read-only half: profile in, plan out, no nix.
#[test]
fn the_detected_set_decides_the_plan_with_no_nix_involved() {
  let colliding = declarative_only().colliding_with(&["fd"]);

  let plan = shadow_for(&colliding, ShadowRequest::Default);

  assert_eq!(plan.priority(), Some(Priority::of(4)));
  assert!(plan.takes_the_name());
  assert!(matches!(plan, ShadowPlan::TakesTheName { .. }));
}

/// Scenario: a candidate with several binaries collides on each of them.
#[test]
fn every_name_a_candidate_ships_is_checked() {
  let colliding = declarative_only().colliding_with(&["fd", "rg", "jq"]);

  assert_eq!(colliding.binaries(), vec!["fd", "rg"]);
}

/// Scenario: two elements shipping one name are two collisions.
///
/// Because the decision is relative to all of them: the frontmost is
/// what has to be got in front of, and the hindmost is what has to be got
/// behind.
#[test]
fn two_elements_shipping_one_name_are_both_in_the_set() {
  let profile =
    Profile::of("/nix/var/nix/profiles/test", ManifestKind::Json, vec![
      element("home-manager-path", 5, vec![Provided::plain("fd")]),
      element("fd", 2, vec![Provided::plain("fd")]),
    ]);

  let colliding = profile.colliding_with(&["fd"]);

  assert_eq!(colliding.members().len(), 2);
  assert_eq!(colliding.frontmost(), Some(Priority::of(2)));
  assert_eq!(colliding.hindmost(), Some(Priority::of(5)));

  // AND one taken-over name, not two: the set has two members and the
  // operator is told about one binary.
  assert_eq!(colliding.binaries(), vec!["fd"]);
}

/// Scenario: an inactive element is not a collision.
///
/// It is not in the union, so adding a package that shares its names
/// takes nothing over. Counting it would make xi pass a `--priority` to
/// win a race that is not being run.
#[test]
fn an_inactive_element_is_not_a_collision() {
  let mut inactive = element("fd", 2, vec![Provided::plain("fd")]);
  inactive.active = false;
  let profile =
    Profile::of("/nix/var/nix/profiles/test", ManifestKind::Json, vec![
      inactive,
    ]);

  assert!(profile.colliding_with(&["fd"]).is_empty());
  assert_eq!(
    shadow_for(&profile.colliding_with(&["fd"]), ShadowRequest::Default),
    ShadowPlan::Unchallenged
  );
}

/// Scenario: an empty profile collides with nothing.
#[test]
fn an_empty_profile_collides_with_nothing() {
  let profile =
    Profile::of("/nix/var/nix/profiles/test", ManifestKind::Json, vec![]);

  assert!(profile.colliding_with(&["fd", "rg"]).is_empty());
}

/// Scenario: a candidate with no binaries at all collides with nothing.
///
/// A font, a man page, a set of shell completions. The rule is never
/// consulted, and nix is passed no priority, which is the right answer
/// rather than a degenerate one.
#[test]
fn a_candidate_that_ships_no_binaries_collides_with_nothing() {
  assert!(declarative_only().colliding_with(&[]).is_empty());
}
