//! "When I type `fd`, what runs."
//!
//! Every scenario is a profile stated as a table and a question asked of
//! it. No store, no filesystem, no nix: a profile is elements and
//! elements carry what they provide, so the answer is arithmetic over two
//! fields.
//!
//! The arithmetic is one sentence and everything here depends on it: a
//! Nix profile priority is a precedence where the **lower** number wins.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use xi_profile::{
  Answering,
  Element,
  Executable,
  ManifestKind,
  Priority,
  Profile,
  Provided,
  Provision,
  Store,
  Unrecorded,
};

/// An element at `priority` providing `names`, with no provenance.
fn element(name: &str, priority: i64, provides: Vec<Provided>) -> Element {
  Element::unrecorded(name, Unrecorded::NixEnvManifest)
    .at_priority(Priority::of(priority))
    .providing(provides)
}

fn profile(elements: Vec<Element>) -> Profile {
  Profile::of("/nix/var/nix/profiles/test", ManifestKind::NixEnv, elements)
}

/// Scenario: nothing provides the name.
///
/// The answer `xi search` needs in order to say "not installed" and mean
/// it, which until this crate existed it could not.
#[test]
fn a_name_nothing_ships_is_provided_by_nothing() {
  let profile = profile(vec![element("fd", 5, vec![Provided::plain("fd")])]);

  assert_eq!(profile.provides("rg"), Provision::Nothing);
  assert!(!profile.provides("rg").is_provided());
}

/// Scenario: one element provides the name.
#[test]
fn a_name_one_element_ships_is_answered_by_that_element() {
  let profile = profile(vec![element("fd", 5, vec![Provided::plain("fd")])]);

  assert_eq!(profile.provides("fd"), Provision::Answered {
    answers: Answering {
      element:  "fd".to_owned(),
      package:  None,
      priority: Priority::of(5),
    },
    behind:  vec![],
  });
}

/// Scenario: the lower priority answers, and the other is behind it.
///
/// The take-over, read from an existing profile rather than computed for
/// a new one. `fd-10.2.0` was added at priority 4, so it is in front of
/// the declarative closure at 5.
#[test]
fn the_lower_priority_answers_and_the_rest_are_behind_it() {
  // GIVEN two elements shipping `fd`, one in front of the other
  let profile = profile(vec![
    element("home-manager-path", 5, vec![Provided::from_package(
      "fd",
      "fd-10.4.2",
    )]),
    element("fd", 4, vec![Provided::plain("fd")]),
  ]);

  // WHEN the profile is asked what `fd` runs
  let provision = profile.provides("fd");

  // THEN the lower priority answers
  assert_eq!(provision.answers().map(|a| a.element.as_str()), Some("fd"));

  // AND the other is reported behind it rather than dropped
  let behind: Vec<&str> = provision
    .behind()
    .iter()
    .map(|a| a.element.as_str())
    .collect();
  assert_eq!(behind, vec!["home-manager-path"]);
}

/// Scenario: the element behind names the package inside it.
///
/// Which is the fact an operator acts on. "`fd` answers to the element
/// `fd` and not to `home-manager-path`" is accurate and unhelpful;
/// "and not to `fd-10.4.2` inside your home-manager closure" is the
/// sentence that tells them they have two.
#[test]
fn an_element_behind_carries_the_package_it_would_have_run() {
  let profile = profile(vec![
    element("home-manager-path", 5, vec![Provided::from_package(
      "fd",
      "fd-10.4.2",
    )]),
    element("fd", 4, vec![Provided::plain("fd")]),
  ]);

  assert_eq!(profile.provides("fd").behind(), &[Answering {
    element:  "home-manager-path".to_owned(),
    package:  Some("fd-10.4.2".to_owned()),
    priority: Priority::of(5),
  }]);
}

/// Scenario: three elements order nearest first.
///
/// The order is a fact a reader uses: the one at the front of `behind`
/// is the one that would answer if the winner were removed.
#[test]
fn everything_behind_is_ordered_nearest_first() {
  let profile = profile(vec![
    element("far", 9, vec![Provided::plain("fd")]),
    element("winner", 1, vec![Provided::plain("fd")]),
    element("near", 3, vec![Provided::plain("fd")]),
  ]);

  let provision = profile.provides("fd");
  assert_eq!(
    provision.answers().map(|a| a.element.as_str()),
    Some("winner")
  );
  let behind: Vec<&str> = provision
    .behind()
    .iter()
    .map(|a| a.element.as_str())
    .collect();
  assert_eq!(behind, vec!["near", "far"]);
}

/// Scenario: a tie is reported as a tie, not resolved by guesswork.
///
/// What it means is worth knowing: nix's `buildEnv` refuses a union with
/// a file collision at equal priority, so a profile in this state is one
/// nix would decline to rebuild. Picking a winner here would be a
/// confident answer to a question the profile does not record, which is
/// the one kind of wrong this crate must not produce.
#[test]
fn two_elements_at_one_priority_are_a_tie_rather_than_a_winner() {
  // GIVEN two elements shipping `fd` at the same priority
  let profile = profile(vec![
    element("one", 5, vec![Provided::plain("fd")]),
    element("two", 5, vec![Provided::plain("fd")]),
  ]);

  // WHEN the profile is asked
  let provision = profile.provides("fd");

  // THEN neither is named as the winner
  assert!(provision.answers().is_none());

  // AND both are reported, because the name IS installed
  assert!(provision.is_provided(), "a tie is still installed");
  let Provision::Tied(tied) = &provision else {
    panic!("expected a tie, got {provision:?}");
  };
  let names: Vec<&str> = tied.iter().map(|a| a.element.as_str()).collect();
  assert_eq!(names, vec!["one", "two"]);
}

/// Scenario: a tie at the front does not hide a third element behind it.
///
/// The tie is about which of the level ones answers. An element at a
/// higher number is behind all of them and is not part of the tie, so
/// reporting it among the tied would be a second wrong answer inside the
/// first.
#[test]
fn a_tie_reports_only_the_elements_that_are_level() {
  let profile = profile(vec![
    element("one", 5, vec![Provided::plain("fd")]),
    element("two", 5, vec![Provided::plain("fd")]),
    element("behind-both", 7, vec![Provided::plain("fd")]),
  ]);

  let Provision::Tied(tied) = profile.provides("fd") else {
    panic!("expected a tie");
  };
  let names: Vec<&str> = tied.iter().map(|a| a.element.as_str()).collect();
  assert_eq!(names, vec!["one", "two"]);
}

/// Scenario: an inactive element answers to nothing.
///
/// nix builds the union out of the active elements, so an element that
/// is in the manifest and not in the union does not answer. Reporting it
/// as the winner would be a confident wrong answer about what is on
/// `PATH` right now.
#[test]
fn an_inactive_element_does_not_answer_to_its_names() {
  let mut inactive = element("fd", 1, vec![Provided::plain("fd")]);
  inactive.active = false;
  let profile = profile(vec![
    inactive,
    element("home-manager-path", 5, vec![Provided::plain("fd")]),
  ]);

  assert_eq!(
    profile.provides("fd").answers().map(|a| a.element.as_str()),
    Some("home-manager-path"),
    "the active element answers even though the inactive one is in front"
  );
}

/// Scenario: an inactive element is the only one, so nothing answers.
#[test]
fn an_inactive_element_alone_provides_nothing() {
  let mut inactive = element("fd", 1, vec![Provided::plain("fd")]);
  inactive.active = false;

  assert_eq!(profile(vec![inactive]).provides("fd"), Provision::Nothing);
}

/// Scenario: a negative priority is in front of everything.
///
/// nix accepts one, and `--priority` passthrough can produce one. The
/// comparison is signed, so this is a test of the type rather than of a
/// branch - which is why it is here: an unsigned priority would have
/// compiled and been wrong in exactly this case.
#[test]
fn a_negative_priority_is_in_front() {
  let profile = profile(vec![
    element("ahead", -3, vec![Provided::plain("fd")]),
    element("behind", 0, vec![Provided::plain("fd")]),
  ]);

  assert_eq!(
    profile.provides("fd").answers().map(|a| a.element.as_str()),
    Some("ahead")
  );
}

/// Scenario: the names of a profile are every name, once, sorted.
#[test]
fn the_profile_lists_each_name_it_provides_once() {
  let profile = profile(vec![
    element("home-manager-path", 5, vec![
      Provided::plain("rg"),
      Provided::plain("fd"),
    ]),
    element("fd", 4, vec![Provided::plain("fd")]),
  ]);

  assert_eq!(profile.names(), vec!["fd", "rg"]);
}

/// Scenario: an inactive element contributes no names.
#[test]
fn an_inactive_element_contributes_no_names() {
  let mut inactive = element("ripgrep", 5, vec![Provided::plain("rg")]);
  inactive.active = false;

  assert!(profile(vec![inactive]).names().is_empty());
}

/// A store that answers for one store path and nothing else.
struct OneUnion;

impl Store for OneUnion {
  fn executables(&self, store_path: &str) -> Vec<Executable> {
    if store_path.ends_with("-home-manager-path") {
      vec![Executable::linking(
        "rg",
        "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg",
      )]
    } else {
      Vec::new()
    }
  }
}

fn declarative_fixture() -> std::path::PathBuf {
  std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("fixtures")
    .join("profile-declarative")
}

/// Scenario: a profile read off the disk answers the same questions.
///
/// The scenarios above state a profile as a table, which is what makes
/// them readable. This one goes through the whole pipeline - read the
/// manifest, expand it, ask it - against the committed declarative
/// fixture, so the table and the real path cannot drift apart unnoticed.
///
/// `open_with` and not `open`, deliberately. The fixture names the store
/// path measured on one particular machine, and on that machine
/// `Profile::open` answers `ripgrep-15.1.0` for `rg` - which is the whole
/// reconciliation working end to end, and is also a test that passes for
/// a reason no other machine shares. The store is supplied here so the
/// scenario asserts the pipeline rather than the host.
#[test]
fn a_profile_opened_from_disk_answers_for_what_is_inside_its_union() {
  let path = declarative_fixture();

  let profile =
    Profile::open_with(&path, &OneUnion).expect("the fixture opens");

  assert_eq!(profile.kind(), ManifestKind::NixEnv);
  assert_eq!(profile.path(), path);
  assert_eq!(profile.elements().len(), 1);
  assert_eq!(profile.elements()[0].name, "home-manager-path");
  assert_eq!(profile.provides("rg"), Provision::Answered {
    answers: Answering {
      element:  "home-manager-path".to_owned(),
      package:  Some("ripgrep-15.1.0".to_owned()),
      priority: Priority::NIX_DEFAULT,
    },
    behind:  vec![],
  });
}

/// Scenario: the machine's own store is what `open` reads.
///
/// Whatever is in it. The assertions are the host-independent half -
/// the manifest was read and the element is there - because what an
/// element provides depends on which store paths this machine has, and a
/// suite that asserted a package name here would pass on one machine and
/// fail everywhere else.
#[test]
fn opening_against_this_machine_reads_the_manifest_either_way() {
  let path = declarative_fixture();

  let profile = Profile::open(&path).expect("the fixture opens");

  assert_eq!(profile.kind(), ManifestKind::NixEnv);
  assert_eq!(profile.elements().len(), 1);
  assert_eq!(profile.elements()[0].name, "home-manager-path");
}
