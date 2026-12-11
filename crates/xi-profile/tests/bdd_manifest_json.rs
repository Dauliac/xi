//! The provenance-carrying origin, read from committed manifests.
//!
//! The fixtures are files rather than string literals for one reason:
//! they are what nix writes, reproduced field for field including the
//! fields this crate ignores (`url`, `outputs`). A literal inside a test
//! is a shape the test's author believed in; a committed file is a shape
//! a reader can diff against `nix profile list --json` on their own
//! machine.
//!
//! The version 3 fixture carries the measured arrangement from
//! bd:xi-3xa9.5 deliberately: two imperative elements with full
//! provenance, and one `home-manager-path` element with none, which is
//! how a profile looks after `nix profile add` on a machine that also
//! deploys declaratively.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

use xi_profile::{
  Element,
  Priority,
  Provenance,
  Unreadable,
  Unrecorded,
  manifest::json,
};
use xi_view::{Absence, Value};

fn fixture(name: &str) -> (String, PathBuf) {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("fixtures")
    .join(name);
  let text = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
  (text, path)
}

fn named<'a>(elements: &'a [Element], name: &str) -> &'a Element {
  elements
    .iter()
    .find(|element| element.name == name)
    .unwrap_or_else(|| {
      panic!(
        "no element named `{name}` in {:?}",
        elements.iter().map(|e| &e.name).collect::<Vec<_>>()
      )
    })
}

/// Scenario: a version 3 manifest carries provenance per element.
#[test]
fn a_version_three_element_carries_its_flake_reference() {
  // GIVEN a manifest.json written by `nix profile add`
  let (text, path) = fixture("profile-v3-manifest.json");

  // WHEN it is read
  let elements = json::parse(&text, &path).expect("the fixture parses");

  // THEN the element's originalUrl and attrPath are both carried
  let ripgrep = named(&elements, "ripgrep");
  assert_eq!(ripgrep.provenance, Provenance::Recorded {
    original_url: "flake:nixpkgs".to_owned(),
    attr_path:    "legacyPackages.x86_64-linux.ripgrep".to_owned(),
  });

  // AND so are its store paths and its priority
  assert_eq!(ripgrep.store_paths, vec![
    "/nix/store/0b2cpv1h6c9zgzqqdcx5wr9vvs0h3w7k-ripgrep-14.1.1".to_owned()
  ]);
  assert_eq!(ripgrep.priority, Priority::of(4));
  assert!(ripgrep.active);
}

/// Scenario: the element name is the map key, not a derived string.
#[test]
fn a_version_three_element_is_named_by_its_key() {
  let (text, path) = fixture("profile-v3-manifest.json");
  let elements = json::parse(&text, &path).expect("the fixture parses");

  let names: Vec<&str> = elements.iter().map(|e| e.name.as_str()).collect();
  assert_eq!(names, vec!["fd", "home-manager-path", "ripgrep"]);
}

/// Scenario: a map has no order, so the adapter gives it one.
///
/// `xi list` over one unchanged profile must not reshuffle between two
/// invocations. A `serde_json::Map` is insertion-ordered only with the
/// `preserve_order` feature, which this workspace does not enable, so
/// without the sort the order is the hash map's.
#[test]
fn version_three_elements_come_back_in_one_order() {
  let (text, path) = fixture("profile-v3-manifest.json");
  let first = json::parse(&text, &path).expect("the fixture parses");
  let again = json::parse(&text, &path).expect("the fixture parses twice");
  assert_eq!(first, again);

  let mut sorted: Vec<&str> = first.iter().map(|e| e.name.as_str()).collect();
  let as_read = sorted.clone();
  sorted.sort_unstable();
  assert_eq!(as_read, sorted, "the order is the name order");
}

/// Scenario: an element with no recorded provenance states why.
///
/// The declarative blob inside an otherwise imperative profile. nix
/// writes it with a priority and store paths and no `originalUrl`,
/// because nothing installed it from a flake reference.
#[test]
fn an_element_with_no_provenance_says_why_as_an_absence() {
  // GIVEN a manifest.json whose home-manager element has no originalUrl
  let (text, path) = fixture("profile-v3-manifest.json");

  // WHEN it is read
  let elements = json::parse(&text, &path).expect("the fixture parses");
  let blob = named(&elements, "home-manager-path");

  // THEN the provenance is unrecorded, with the reason the format gives
  assert_eq!(
    blob.provenance,
    Provenance::Unrecorded(Unrecorded::InstalledFromAStorePath)
  );

  // AND it renders as an absence carrying that reason, which is what the
  // specification asks for instead of a blank cell
  assert_eq!(
    blob.provenance.value(),
    Value::Absent(Absence::new(
      "installed from a store path, so there is no flake reference to record"
    ))
  );

  // AND the element is still present with everything else about it
  assert_eq!(blob.priority, Priority::NIX_DEFAULT);
  assert_eq!(blob.store_paths.len(), 1);
}

/// Scenario: a recorded provenance renders as something nix accepts back.
#[test]
fn a_recorded_provenance_renders_as_a_flake_installable() {
  let (text, path) = fixture("profile-v3-manifest.json");
  let elements = json::parse(&text, &path).expect("the fixture parses");

  assert_eq!(
    named(&elements, "fd").provenance.value(),
    Value::text("flake:nixpkgs#legacyPackages.x86_64-linux.fd")
  );
}

/// Scenario: a version 2 manifest is an array, and is still read.
///
/// The case a reader that assumed version 3 would report as unreadable:
/// a profile with packages in it, written by an older nix and never
/// migrated.
#[test]
fn a_version_two_manifest_is_read_as_an_array() {
  // GIVEN a version 2 manifest, whose elements are an array
  let (text, path) = fixture("profile-v2-manifest.json");

  // WHEN it is read
  let elements = json::parse(&text, &path).expect("the fixture parses");

  // THEN both elements are there
  assert_eq!(elements.len(), 2);

  // AND the one with an attrPath is named by its last component, which
  // is what nix derives the version 3 key from
  let hello = named(&elements, "hello");
  assert_eq!(hello.provenance, Provenance::Recorded {
    original_url: "flake:nixpkgs".to_owned(),
    attr_path:    "legacyPackages.x86_64-linux.hello".to_owned(),
  });

  // AND the one with neither is named by its store path's package name
  let lix = named(&elements, "lix-2.95.2");
  assert_eq!(
    lix.provenance,
    Provenance::Unrecorded(Unrecorded::InstalledFromAStorePath)
  );
}

/// Scenario: an unsupported version is a refusal that names the number.
///
/// Separate from a malformed manifest because the actions differ. This
/// is a profile written by a nix this build does not know, and the
/// number is the thing worth printing.
#[test]
fn a_version_this_build_does_not_read_is_refused_by_number() {
  // GIVEN a manifest from a future nix
  let (_, path) = fixture("profile-v3-manifest.json");
  let text = r#"{"version":9,"elements":{}}"#;

  // WHEN it is read
  let refusal = json::parse(text, &path).expect_err("version 9 is refused");

  // THEN the refusal names the version rather than a parse error
  assert_eq!(refusal, Unreadable::UnsupportedVersion { path, version: 9 });
  assert!(
    refusal.to_string().contains("version 9"),
    "the message carries the number: {refusal}"
  );
}

/// Scenario: a manifest that is not JSON is a refusal that names the file.
#[test]
fn a_manifest_that_is_not_json_names_the_file_it_could_not_read() {
  let (_, path) = fixture("profile-v3-manifest.json");

  let refusal =
    json::parse("not json at all", &path).expect_err("prose is not a manifest");

  assert!(
    matches!(refusal, Unreadable::Malformed { .. }),
    "a parse failure is malformed, not an unsupported version: {refusal:?}"
  );
  assert!(
    refusal.to_string().contains("manifest.json"),
    "the message names the file: {refusal}"
  );
}

/// Scenario: `elements` of the wrong shape is refused with the shape it was.
///
/// The case `#[serde(untagged)]` would have swallowed: an empty array and
/// an empty object both fit a two-arm untagged enum, so the arm that wins
/// is whichever is written first. Here the version decides and the shape
/// is reported.
#[test]
fn elements_that_are_neither_an_array_nor_an_object_are_refused() {
  let (_, path) = fixture("profile-v3-manifest.json");

  let refusal = json::parse(r#"{"version":3,"elements":7}"#, &path)
    .expect_err("a number is not an element list");

  let message = refusal.to_string();
  assert!(
    message.contains("a number"),
    "the refusal names the shape it met: {message}"
  );
}

/// Scenario: a half-recorded reference is an absence, not a broken value.
///
/// nix writes `originalUrl` and `attrPath` out of one flake reference and
/// its fragment, so one without the other is a manifest xi did not write.
/// Rendering it as `flake:nixpkgs#` would read as a value an operator
/// retypes, and nix refuses that string.
#[test]
fn half_a_flake_reference_is_an_absence_rather_than_half_a_value() {
  let (_, path) = fixture("profile-v3-manifest.json");
  let text =
    r#"{"version":3,"elements":{"fd":{"originalUrl":"flake:nixpkgs"}}}"#;

  let elements = json::parse(text, &path).expect("the entry still parses");

  assert_eq!(
    elements[0].provenance,
    Provenance::Unrecorded(Unrecorded::HalfRecorded)
  );
  let Value::Absent(absence) = elements[0].provenance.value() else {
    panic!("half a reference renders as an absence");
  };
  assert!(
    !absence.because.contains('#'),
    "the reason is prose, not the broken reference: {}",
    absence.because
  );
}

/// Scenario: an entry with no priority gets nix's default and not zero.
///
/// The arithmetic in the shadow rule is relative to the colliding set, so
/// a default of 0 where nix means 5 computes a decision that disagrees
/// with the one nix would make.
#[test]
fn an_entry_with_no_priority_takes_nix_s_default() {
  let (_, path) = fixture("profile-v3-manifest.json");
  let text = r#"{"version":3,"elements":{"fd":{"storePaths":[]}}}"#;

  let elements = json::parse(text, &path).expect("the entry parses");

  assert_eq!(elements[0].priority, Priority::NIX_DEFAULT);
  assert_eq!(Priority::NIX_DEFAULT.as_nix_argument(), 5);
}

/// Scenario: an entry with no `active` field is active.
///
/// Reading `false` there would hide a package that is installed, which
/// is the failure direction this crate exists to remove.
#[test]
fn an_entry_with_no_active_field_is_active() {
  let (_, path) = fixture("profile-v3-manifest.json");
  let text = r#"{"version":3,"elements":{"fd":{}}}"#;

  let elements = json::parse(text, &path).expect("the entry parses");

  assert!(elements[0].active);
}

/// Scenario: a version 1 manifest's absence has its own reason.
///
/// The format predates both provenance fields, so "installed from a
/// store path" would be a guess. The distinction is what a reader does
/// next: a version 1 element might have come from a flake and the
/// manifest simply cannot say.
#[test]
fn a_version_one_element_says_the_format_predates_the_fields() {
  let (_, path) = fixture("profile-v3-manifest.json");
  let text = r#"{"version":1,"elements":[{"storePaths":["/nix/store/aaaa-hello-2.12"]}]}"#;

  let elements = json::parse(text, &path).expect("version 1 is read");

  assert_eq!(elements.len(), 1);
  assert_eq!(elements[0].name, "hello-2.12");
  assert_eq!(
    elements[0].provenance,
    Provenance::Unrecorded(Unrecorded::ManifestPredatesTheFields)
  );
}

/// Scenario: the file reader and the byte reader agree.
///
/// [`json::read`] is the production entry point and [`json::parse`] is
/// what every scenario above exercises. A suite that only tested the
/// second would not have noticed the first reading a different file.
#[test]
fn reading_the_file_gives_what_reading_its_bytes_gives() {
  let (text, path) = fixture("profile-v3-manifest.json");

  assert_eq!(
    json::read(&path).expect("the file reads"),
    json::parse(&text, &path).expect("the bytes parse")
  );
}

/// Scenario: a profile that is not there names itself in the refusal.
#[test]
fn a_missing_manifest_is_an_io_refusal_naming_the_path() {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("fixtures")
    .join("there-is-no-such-manifest.json");

  let refusal = json::read(&path).expect_err("a missing file refuses");

  assert!(
    matches!(refusal, Unreadable::Io { .. }),
    "a missing file is an io refusal: {refusal:?}"
  );
  assert!(
    refusal
      .to_string()
      .contains("there-is-no-such-manifest.json"),
    "the message names the path: {refusal}"
  );
}
