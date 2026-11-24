//! One call, two origins, one element list.
//!
//! `manifest::read` is the seam `design.md` section 2 argues for, and
//! this file is the argument's test: a caller hands over a profile
//! directory and never names an adapter, and the difference between the
//! two origins arrives in the *values* rather than in the control flow.
//!
//! The fixture directories are committed rather than built, so each one
//! is a profile a reader can `ls`. `profile-imperative/manifest.json` and
//! `profile-declarative/manifest.nix` are the same two manifests the
//! adapter suites read, placed where a real profile puts them.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::path::PathBuf;

use xi_profile::{ManifestKind, Provenance, Unreadable, Unrecorded, manifest};
use xi_view::Value;

fn profile(name: &str) -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("fixtures")
    .join(name)
}

/// Scenario: a caller reads a profile without choosing an adapter.
#[test]
fn reading_an_imperative_profile_names_no_adapter() {
  // GIVEN a profile directory carrying manifest.json
  let path = profile("profile-imperative");

  // WHEN it is read
  let (kind, elements) = manifest::read(&path).expect("the profile reads");

  // THEN the kind says which origin it was, and the elements carry
  // provenance
  assert_eq!(kind, ManifestKind::Json);
  let ripgrep = elements
    .iter()
    .find(|e| e.name == "ripgrep")
    .expect("ripgrep is in the fixture");
  assert!(matches!(ripgrep.provenance, Provenance::Recorded { .. }));
}

/// Scenario: the other origin goes through the same call.
#[test]
fn reading_a_declarative_profile_names_no_adapter_either() {
  // GIVEN a profile directory carrying manifest.nix
  let path = profile("profile-declarative");

  // WHEN it is read, through the same function
  let (kind, elements) = manifest::read(&path).expect("the profile reads");

  // THEN the kind says which origin it was, and every element states why
  // it has no provenance
  assert_eq!(kind, ManifestKind::NixEnv);
  assert_eq!(elements.len(), 1);
  assert_eq!(
    elements[0].provenance,
    Provenance::Unrecorded(Unrecorded::NixEnvManifest)
  );
}

/// Scenario: the difference between the origins is in the values.
///
/// The claim the seam is for. Both reads go through one function and
/// return one type; what differs is whether the provenance is a value or
/// an absence. A reader comparing the two does not have to know an
/// adapter ran.
#[test]
fn the_two_origins_differ_in_their_values_and_not_in_their_types() {
  let (_, imperative) =
    manifest::read(&profile("profile-imperative")).expect("one reads");
  let (_, declarative) =
    manifest::read(&profile("profile-declarative")).expect("the other reads");

  let recorded = imperative
    .iter()
    .find(|e| e.name == "fd")
    .expect("fd is in the imperative fixture")
    .provenance
    .value();
  let unrecorded = declarative[0].provenance.value();

  assert!(
    matches!(recorded, Value::Text(_)),
    "a recorded provenance is a value: {recorded:?}"
  );
  assert!(
    matches!(unrecorded, Value::Absent(_)),
    "an unrecorded one is an absence: {unrecorded:?}"
  );
}

/// Scenario: a directory that is not a profile refuses by name.
///
/// What a mistyped `--profile` lands on. The refusal names the directory,
/// because a machine with a system profile, a user profile and a
/// home-manager profile has at least three candidates and "not a profile"
/// is not actionable without knowing which.
#[test]
fn a_directory_that_is_not_a_profile_is_refused_by_name() {
  let path = profile("profile-not-a-profile");

  let refusal = manifest::read(&path).expect_err("it is not a profile");

  assert!(
    refusal.to_string().contains("profile-not-a-profile"),
    "the refusal names the directory: {refusal}"
  );
  assert_eq!(refusal, Unreadable::NoManifest { profile: path });
}

/// Scenario: the kind is a fact about the profile, not about an element.
///
/// Returned beside the elements because `xi doctor` needs the difference:
/// "every element here has no provenance" is a finding about a profile
/// and "this element has none" is a finding about an element, and only
/// the first can be answered from the kind.
#[test]
fn the_kind_is_returned_beside_the_elements() {
  let (kind, elements) =
    manifest::read(&profile("profile-declarative")).expect("it reads");

  assert_eq!(kind.file_name(), "manifest.nix");
  assert!(
    elements
      .iter()
      .all(|e| matches!(e.provenance, Provenance::Unrecorded(_))),
    "a nix-env profile has no element with provenance, which is the fact the \
     kind carries"
  );
}
