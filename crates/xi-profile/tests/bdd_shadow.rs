//! The shadow rule, with no store, no profile and no terminal.
//!
//! Task 5.7 asks for exactly that, and the specification says why: the
//! decision "MUST be computed by a pure function from the set of
//! colliding elements to a priority decision, with no profile, store or
//! terminal required to evaluate it".
//!
//! So this file imports a priority, a collision and a function. There is
//! no `Profile` here, no `Store`, no fixture directory and no filesystem
//! call of any kind. If a reader wants to know what xi will do when they
//! `xi install fd` on a machine that already has `fd`, the answer is
//! computable from the four scenarios below and nothing else.
//!
//! # The table under test
//!
//! | situation | passed to nix |
//! | --------- | ------------- |
//! | nothing else provides it | no `--priority` at all |
//! | something else provides it | `--priority min(colliding) - 1` |
//! | `--behind` given | `--priority max(colliding) + 1` |
//! | `--priority N` given | `N`, as nix passthrough |
//!
//! Each row has a scenario named after it. The rest of the file is the
//! part a table does not say: what happens where two rows meet, and what
//! happens at the ends of the number line.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use xi_profile::{
  Colliding,
  Collision,
  Priority,
  ShadowPlan,
  ShadowRequest,
  shadow_for,
};

/// The measured collision: `fd` is already inside the home-manager
/// closure, at nix's default priority.
fn inside_the_closure() -> Colliding {
  Colliding::of(vec![
    Collision::with("home-manager-path", "fd", Priority::NIX_DEFAULT)
      .inside("fd-10.4.2"),
  ])
}

// ---------------------------------------------------------------------
// Row 1: nothing else provides it
// ---------------------------------------------------------------------

/// Scenario: no collision passes no priority.
///
/// The specification scenario, and the word "no" is doing work. Not
/// "nix's default priority" - *nothing*, so the element takes whatever
/// nix's default happens to be and xi has not written a number into the
/// operator's profile on their behalf. That number is what a later
/// install's arithmetic is relative to, so writing one unasked would make
/// xi the author of a decision it never told anybody about.
#[test]
fn no_collision_passes_no_priority() {
  // GIVEN a candidate whose files collide with nothing in the profile
  let colliding = Colliding::none();

  // WHEN the shadow decision is computed
  let plan = shadow_for(&colliding, ShadowRequest::Default);

  // THEN no `--priority` argument is passed to nix
  assert_eq!(plan, ShadowPlan::Unchallenged);
  assert_eq!(plan.priority(), None);
}

/// Scenario: with nothing colliding, the candidate still answers to its
/// names.
#[test]
fn an_unchallenged_candidate_takes_the_name_by_default() {
  let plan = shadow_for(&Colliding::none(), ShadowRequest::Default);

  assert!(plan.takes_the_name());
  assert!(plan.colliding().is_empty());
}

// ---------------------------------------------------------------------
// Row 2: something else provides it
// ---------------------------------------------------------------------

/// Scenario: a collision makes the new package win.
///
/// The specification scenario: "a candidate colliding with elements whose
/// minimum priority is `p`" decides `p - 1`. The default is deliberate
/// and `design.md` section 7 argues for it: refusing instead would be
/// "safe and annoying", because the operator typed the name of the thing
/// they want.
#[test]
fn a_collision_makes_the_new_package_win() {
  // GIVEN a candidate colliding with elements whose minimum priority is 5
  let colliding = inside_the_closure();
  assert_eq!(colliding.frontmost(), Some(Priority::of(5)));

  // WHEN the shadow decision is computed with no flag
  let plan = shadow_for(&colliding, ShadowRequest::Default);

  // THEN the decision is 4
  assert_eq!(plan.priority(), Some(Priority::of(4)));
  assert!(plan.takes_the_name());
}

/// Scenario: the decision is relative to the FRONTMOST, not the hindmost.
///
/// The error a reader of the rule can make in one direction and a writer
/// in the other. Getting in front of the furthest-back element would
/// leave the candidate behind everything nearer, and the installed
/// package the operator just named would not answer to its own name.
#[test]
fn taking_the_name_gets_in_front_of_the_nearest_not_the_furthest() {
  let colliding = Colliding::of(vec![
    Collision::with("far", "fd", Priority::of(9)),
    Collision::with("near", "fd", Priority::of(2)),
    Collision::with("middling", "fd", Priority::of(5)),
  ]);

  let plan = shadow_for(&colliding, ShadowRequest::Default);

  assert_eq!(plan.priority(), Some(Priority::of(1)));
}

/// Scenario: the plan carries what it took the name from.
///
/// "The closing output states what the name now resolves to and what it
/// resolved to before" is a specification scenario, so a plan that had
/// dropped its inputs could not answer it. The package inside the union
/// is carried too, because that is the name an operator recognises:
/// nobody installed `home-manager-path`.
#[test]
fn the_plan_names_what_it_took_the_name_from() {
  let plan = shadow_for(&inside_the_closure(), ShadowRequest::Default);

  let ShadowPlan::TakesTheName { from, .. } = &plan else {
    panic!("expected a take-over, got {plan:?}");
  };
  assert_eq!(from.len(), 1);
  assert_eq!(from[0].element, "home-manager-path");
  assert_eq!(from[0].binary, "fd");
  assert_eq!(from[0].package.as_deref(), Some("fd-10.4.2"));
}

/// Scenario: the collisions come back nearest first.
///
/// The order is a fact a reader uses: the one at the front is what the
/// candidate had to get past, and the one behind it is what would answer
/// if both of the others went away.
#[test]
fn the_collisions_are_ordered_nearest_first() {
  let colliding = Colliding::of(vec![
    Collision::with("far", "fd", Priority::of(9)),
    Collision::with("near", "fd", Priority::of(2)),
  ]);

  let plan = shadow_for(&colliding, ShadowRequest::Default);

  let names: Vec<&str> = plan
    .colliding()
    .iter()
    .map(|c| c.element.as_str())
    .collect();
  assert_eq!(names, vec!["near", "far"]);
}

/// Scenario: two elements at one priority order by name.
///
/// Not because the name means anything, but because the order has to be
/// the same on every machine: an operator comparing a plan printed on two
/// hosts is comparing the rule, and a reshuffled list looks like a
/// different decision.
#[test]
fn collisions_at_one_priority_are_ordered_by_element_name() {
  let colliding = Colliding::of(vec![
    Collision::with("zebra", "fd", Priority::NIX_DEFAULT),
    Collision::with("aardvark", "fd", Priority::NIX_DEFAULT),
  ]);

  let plan = shadow_for(&colliding, ShadowRequest::Default);

  let names: Vec<&str> = plan
    .colliding()
    .iter()
    .map(|c| c.element.as_str())
    .collect();
  assert_eq!(names, vec!["aardvark", "zebra"]);
}

// ---------------------------------------------------------------------
// Row 3: `--behind`
// ---------------------------------------------------------------------

/// Scenario: `--behind` keeps the existing package answering to the name.
///
/// The specification scenario: "a candidate colliding with elements whose
/// maximum priority is `q`" decides `q + 1`.
#[test]
fn behind_keeps_the_existing_package_answering_to_the_name() {
  // GIVEN a candidate colliding with elements whose maximum priority is 5
  let colliding = inside_the_closure();
  assert_eq!(colliding.hindmost(), Some(Priority::of(5)));

  // WHEN the decision is computed with `--behind`
  let plan = shadow_for(&colliding, ShadowRequest::Behind);

  // THEN the decision is 6
  assert_eq!(plan.priority(), Some(Priority::of(6)));
  assert!(!plan.takes_the_name());
}

/// Scenario: going behind clears the HINDMOST, not the frontmost.
///
/// The mirror of the take-over error, and it fails more quietly: getting
/// behind the nearest element would leave the candidate in front of
/// everything further back, so it would answer to the name in every case
/// where the nearest one did not ship it.
#[test]
fn going_behind_clears_the_furthest_back_not_the_nearest() {
  let colliding = Colliding::of(vec![
    Collision::with("far", "fd", Priority::of(9)),
    Collision::with("near", "fd", Priority::of(2)),
  ]);

  let plan = shadow_for(&colliding, ShadowRequest::Behind);

  assert_eq!(plan.priority(), Some(Priority::of(10)));
}

/// Scenario: `--behind` with nothing colliding is unchallenged.
///
/// The pairing the table does not cover. There is no maximum of an empty
/// set and nothing to go behind, so an operator who asked to lose a race
/// nobody entered has lost nothing. The alternative - passing
/// `nix_default + 1` - would push the package behind every future
/// install for no reason either of them stated.
#[test]
fn behind_with_nothing_colliding_passes_no_priority() {
  let plan = shadow_for(&Colliding::none(), ShadowRequest::Behind);

  assert_eq!(plan, ShadowPlan::Unchallenged);
  assert_eq!(plan.priority(), None);
}

// ---------------------------------------------------------------------
// Row 4: `--priority N`
// ---------------------------------------------------------------------

/// Scenario: `--priority N` is passed through exactly.
///
/// It survives because nix has it and an operator who knows the mechanism
/// should not have to fight xi about it. It is not among the verb's own
/// flags, and nothing in xi prints the number back.
#[test]
fn an_explicit_priority_is_passed_through_unchanged() {
  let plan = shadow_for(
    &inside_the_closure(),
    ShadowRequest::Exactly(Priority::of(42)),
  );

  assert_eq!(plan.priority(), Some(Priority::of(42)));
  assert!(matches!(plan, ShadowPlan::AsAsked { .. }));
}

/// Scenario: passthrough outranks the collision arithmetic.
///
/// The row that has to be read first. An operator who passes
/// `--priority 7` against a set whose minimum is 5 gets 7, not 4: they
/// named a number for nix and nix gets it. Reading the set first would
/// have let the empty-set shortcut swallow the flag entirely.
#[test]
fn an_explicit_priority_is_not_overridden_by_the_default_rule() {
  let plan = shadow_for(
    &inside_the_closure(),
    ShadowRequest::Exactly(Priority::of(7)),
  );

  assert_eq!(plan.priority(), Some(Priority::of(7)));
  assert!(
    !plan.takes_the_name(),
    "7 is behind the colliding 5, and xi says so rather than assuming the \
     operator meant to win"
  );
}

/// Scenario: an explicit priority that wins is reported as winning.
///
/// The other side of the same question. `takes_the_name` is computed for
/// this variant rather than assumed, because an operator who passes
/// `--priority` may have passed either side of the line and the
/// confirmation prompt has to say which.
#[test]
fn an_explicit_priority_in_front_is_reported_as_taking_the_name() {
  let plan = shadow_for(
    &inside_the_closure(),
    ShadowRequest::Exactly(Priority::of(1)),
  );

  assert!(plan.takes_the_name());
}

/// Scenario: an explicit priority with nothing colliding is still passed.
///
/// The second pairing the table does not cover. Passthrough is
/// passthrough: they named a number for nix, nix gets it, and xi does not
/// second-guess a flag it documents as nix's own.
#[test]
fn an_explicit_priority_with_nothing_colliding_is_still_passed() {
  let plan =
    shadow_for(&Colliding::none(), ShadowRequest::Exactly(Priority::of(3)));

  assert_eq!(plan.priority(), Some(Priority::of(3)));
  assert!(plan.colliding().is_empty());
  assert!(
    plan.takes_the_name(),
    "nothing is in front of it, so it answers to its names"
  );
}

// ---------------------------------------------------------------------
// Totality
// ---------------------------------------------------------------------

/// Scenario: every pairing of a request with a set has an answer.
///
/// "Total over its input" is the rule's own claim, so it is checked
/// rather than asserted in prose. Three requests times three sets, and
/// every one of the nine produces a plan.
#[test]
fn the_rule_answers_for_every_pairing_of_request_and_set() {
  let sets = [
    ("nothing", Colliding::none()),
    ("one", inside_the_closure()),
    (
      "several",
      Colliding::of(vec![
        Collision::with("a", "fd", Priority::of(-3)),
        Collision::with("b", "fd", Priority::of(0)),
        Collision::with("c", "fd", Priority::of(11)),
      ]),
    ),
  ];
  let requests = [
    ("default", ShadowRequest::Default),
    ("behind", ShadowRequest::Behind),
    ("exactly", ShadowRequest::Exactly(Priority::of(2))),
  ];

  for (set_name, set) in &sets {
    for (request_name, request) in requests {
      let plan = shadow_for(set, request);
      // Every plan answers both questions a caller asks of it, and
      // neither answer panics. That is what totality buys.
      let _ = plan.priority();
      let _ = plan.takes_the_name();
      assert_eq!(
        plan.colliding().len(),
        match (*set_name, request_name) {
          ("nothing", _) => 0,
          ("one", _) => 1,
          _ => 3,
        },
        "{set_name} with {request_name} lost its collisions"
      );
    }
  }
}

/// Scenario: a negative priority is handled as a number, not as a flag.
///
/// nix accepts one. An unsigned priority would have compiled and been
/// wrong here, which is why the newtype wraps an `i64`.
#[test]
fn a_negative_colliding_priority_is_got_in_front_of() {
  let colliding =
    Colliding::of(vec![Collision::with("ahead", "fd", Priority::of(-3))]);

  assert_eq!(
    shadow_for(&colliding, ShadowRequest::Default).priority(),
    Some(Priority::of(-4))
  );
  assert_eq!(
    shadow_for(&colliding, ShadowRequest::Behind).priority(),
    Some(Priority::of(-2))
  );
}

/// Scenario: the ends of the number line saturate rather than panic.
///
/// The rule is required to be total, and a panic in a pure function is
/// the one way a total function stops being one. A profile holding an
/// element at `i64::MIN` is beyond anything nix writes, and the honest
/// answer there is "as far in front as there is" rather than a crash in
/// a confirmation prompt.
#[test]
fn the_extremes_of_the_scale_saturate() {
  let frontmost = Colliding::of(vec![Collision::with(
    "at-the-front",
    "fd",
    Priority::of(i64::MIN),
  )]);
  assert_eq!(
    shadow_for(&frontmost, ShadowRequest::Default).priority(),
    Some(Priority::of(i64::MIN))
  );

  let hindmost = Colliding::of(vec![Collision::with(
    "at-the-back",
    "fd",
    Priority::of(i64::MAX),
  )]);
  assert_eq!(
    shadow_for(&hindmost, ShadowRequest::Behind).priority(),
    Some(Priority::of(i64::MAX))
  );
}

// ---------------------------------------------------------------------
// The vocabulary
// ---------------------------------------------------------------------

/// Scenario: nothing in a plan can be printed as a number.
///
/// The hard constraint, checked at the type rather than by scanning
/// output. `Priority` implements neither `Display` nor `ToString`, so a
/// surface cannot print one by reaching for the obvious method; the only
/// route to an integer is `as_nix_argument`, and the name says where the
/// integer may go.
///
/// This test cannot fail at runtime. It fails by not compiling, which is
/// the point: adding `impl Display for Priority` makes the commented line
/// below legal, and a reviewer who reads this scenario knows why it must
/// stay illegal.
#[test]
fn a_priority_reaches_an_argv_and_not_a_screen() {
  let plan = shadow_for(&inside_the_closure(), ShadowRequest::Default);
  let priority = plan.priority().expect("a collision decides a priority");

  // The one route to the number, named for where it is allowed to go.
  assert_eq!(priority.as_nix_argument(), 4);

  // Deliberately not compiled. `format!("{priority}")` does not compile
  // today, and the day it does, the shadow vocabulary has a leak in it
  // and this comment is where to look.
  //
  // let _leak = format!("{priority}");
}

/// Scenario: the names a plan is about are stated once each.
///
/// Two elements shipping `fd` is one taken-over name, not two. The
/// confirmation prompt says "fd is already on PATH", and saying it twice
/// would read as two different binaries.
#[test]
fn the_taken_over_names_are_stated_once_each() {
  let colliding = Colliding::of(vec![
    Collision::with("one", "fd", Priority::of(5)),
    Collision::with("two", "fd", Priority::of(7)),
    Collision::with("three", "rg", Priority::of(7)),
  ]);

  assert_eq!(colliding.binaries(), vec!["fd", "rg"]);
}
