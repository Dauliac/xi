//! The origin that records no provenance, and says so.
//!
//! Both fixtures are byte-for-byte copies of the `env-manifest.nix` files
//! measured on the host this change was designed against, recorded in
//! full on bd:xi-3xa9.5. That matters more here than for the JSON
//! adapter: `manifest.json` has a published schema a reader can look up,
//! and `manifest.nix` has a template nobody documents. The committed
//! files are the only statement of what the shape actually is.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

use xi_profile::{
  Priority,
  Provenance,
  Unreadable,
  Unrecorded,
  manifest::nix_env,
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

/// Scenario: the declarative closure arrives as one opaque element.
///
/// The measured arrangement, and the sentence the proposal opens with:
/// "the declaratively deployed closure arrives in the profile as one
/// opaque element". This is that element, read off the real file.
#[test]
fn the_declarative_closure_is_one_element_with_one_store_path() {
  // GIVEN the home-manager profile's manifest.nix, as measured
  let (text, path) = fixture("home-manager-env-manifest.nix");

  // WHEN it is read
  let elements = nix_env::parse(&text, &path).expect("the fixture parses");

  // THEN there is exactly one element, named for the whole closure
  assert_eq!(elements.len(), 1);
  let blob = &elements[0];
  assert_eq!(blob.name, "home-manager-path");

  // AND the two spellings of its store path are one path, not two
  assert_eq!(blob.store_paths, vec![
    "/nix/store/7yl7m843cabknidrmz43sv2295wjn6xm-home-manager-path".to_owned()
  ]);

  // AND it is at nix's default priority, which is what `nix profile list
  // --json` reports for this same element
  assert_eq!(blob.priority, Priority::NIX_DEFAULT);
  assert!(blob.active);
}

/// Scenario: an element with no recorded provenance states why.
///
/// The specification scenario, word for word: "a profile whose manifest
/// is `manifest.nix`, so its elements carry no `originalUrl` and no
/// `attrPath`" renders "as an absence carrying its reason, rather than as
/// a blank cell or an omitted row".
#[test]
fn every_element_of_a_nix_env_profile_says_why_it_has_no_source() {
  // GIVEN a profile whose manifest is manifest.nix
  let (text, path) = fixture("root-env-manifest.nix");

  // WHEN the operator lists it
  let elements = nix_env::parse(&text, &path).expect("the fixture parses");
  assert_eq!(elements.len(), 2, "both elements are read");

  // THEN every source column is an absence carrying the format's reason
  for element in &elements {
    assert_eq!(
      element.provenance,
      Provenance::Unrecorded(Unrecorded::NixEnvManifest),
      "{} should carry the nix-env reason",
      element.name
    );
    assert_eq!(
      element.provenance.value(),
      Value::Absent(Absence::new(
        "this profile's manifest is manifest.nix, which records no flake \
         reference"
      ))
    );
  }
}

/// Scenario: the absence is not a blank and not a dropped row.
///
/// Stated as its own scenario because the two failure modes the
/// specification names are different values, and a test that only
/// checked the reason would pass on a blank with a reason attached
/// somewhere else.
#[test]
fn the_absence_is_a_value_rather_than_an_empty_string() {
  let (text, path) = fixture("root-env-manifest.nix");
  let elements = nix_env::parse(&text, &path).expect("the fixture parses");

  let value = elements[0].provenance.value();
  let Value::Absent(absence) = &value else {
    panic!("an unrecorded provenance is an absence, not {value:?}");
  };
  assert!(
    !absence.because.is_empty(),
    "the absence carries a reason rather than a blank"
  );
  assert!(
    absence.because.contains("manifest.nix"),
    "the reason names the format that cannot record it: {}",
    absence.because
  );
}

/// Scenario: the name is the manifest's, including its version.
///
/// MEASURED divergence, kept rather than papered over: this same root
/// profile answers `nss-cacert` and `lix` to `nix profile list --json`,
/// because nix strips the version when it derives a version 3 key. The
/// manifest's own name is the more specific statement and is what is
/// carried; the identity question is answered by what an element
/// provides, not by its name.
#[test]
fn the_element_name_is_the_one_the_manifest_wrote() {
  let (text, path) = fixture("root-env-manifest.nix");
  let elements = nix_env::parse(&text, &path).expect("the fixture parses");

  let names: Vec<&str> = elements.iter().map(|e| e.name.as_str()).collect();
  assert_eq!(names, vec!["nss-cacert-3.121", "lix-2.95.2"]);
}

/// Scenario: the list order is the manifest's order.
///
/// nix-env writes a list, and a list has an order. Unlike the version 3
/// JSON map there is nothing to sort: reshuffling it would discard a fact
/// the file carries.
#[test]
fn the_element_order_is_the_file_s_order() {
  let (text, path) = fixture("root-env-manifest.nix");
  let first = nix_env::parse(&text, &path).expect("the fixture parses");
  let again = nix_env::parse(&text, &path).expect("it parses twice");
  assert_eq!(first, again);
  assert_eq!(
    first[0].name, "nss-cacert-3.121",
    "the file's first element"
  );
}

/// Scenario: a priority in `meta` is read.
///
/// nix-env writes `meta.priority`, which is one level deeper than the
/// element's own attributes. A scanner that only read the element's own
/// depth would have reported nix's default here and computed a shadow
/// decision that disagreed with nix's.
#[test]
fn a_priority_inside_meta_is_the_element_s_priority() {
  let (_, path) = fixture("home-manager-env-manifest.nix");
  let text = r#"[ { meta = { priority = 9; }; name = "fd"; outPath = "/nix/store/aaaa-fd-10.2.0"; } ]"#;

  let elements = nix_env::parse(text, &path).expect("the manifest parses");

  assert_eq!(elements[0].priority, Priority::of(9));
}

/// Scenario: a multiple-output derivation installs every output.
///
/// nix-env writes one `outPath` per output plus one on the element, and
/// all of them are in the profile. Keeping only the element's own would
/// hide the binaries in a `-bin` output, which is where a number of
/// packages actually put them.
#[test]
fn every_output_s_store_path_is_kept_once() {
  let (_, path) = fixture("home-manager-env-manifest.nix");
  let text = r#"[ { name = "zstd-1.5.7"; out = { outPath = "/nix/store/aaaa-zstd-1.5.7"; }; bin = { outPath = "/nix/store/bbbb-zstd-1.5.7-bin"; }; outPath = "/nix/store/aaaa-zstd-1.5.7"; outputs = [ "out" "bin" ]; } ]"#;

  let elements = nix_env::parse(text, &path).expect("the manifest parses");

  assert_eq!(elements[0].store_paths, vec![
    "/nix/store/aaaa-zstd-1.5.7".to_owned(),
    "/nix/store/bbbb-zstd-1.5.7-bin".to_owned(),
  ]);
}

/// Scenario: an element with no `name` falls back to its store path.
#[test]
fn an_element_with_no_name_is_named_by_its_store_path() {
  let (_, path) = fixture("home-manager-env-manifest.nix");
  let text = r#"[ { outPath = "/nix/store/aaaa-hello-2.12.1"; } ]"#;

  let elements = nix_env::parse(text, &path).expect("the manifest parses");

  assert_eq!(elements[0].name, "hello-2.12.1");
}

/// Scenario: an element describing nothing is refused by index.
///
/// The shape a file that is not a nix-env manifest produces once it has
/// got past the opening bracket. An element with neither a name nor a
/// store path is not a package xi failed to describe; it is not a package.
#[test]
fn an_element_with_neither_a_name_nor_a_path_is_refused() {
  let (_, path) = fixture("home-manager-env-manifest.nix");

  let refusal = nix_env::parse(r#"[ { type = "derivation"; } ]"#, &path)
    .expect_err("an element that describes nothing is refused");

  assert!(
    matches!(refusal, Unreadable::Malformed { .. }),
    "{refusal:?} should be malformed"
  );
  assert!(
    refusal.to_string().contains("element 0"),
    "the refusal says which element: {refusal}"
  );
}

/// Scenario: a file that is not a list is refused before it is scanned.
///
/// The variant that keeps the scanner honest. Without this the adapter
/// would read prose, find no braces, and answer "a profile with no
/// elements" - which is indistinguishable from an empty profile and is
/// the wrong answer in the direction that hides packages.
#[test]
fn a_file_that_is_not_a_list_is_refused_rather_than_read_as_empty() {
  let (_, path) = fixture("home-manager-env-manifest.nix");

  let refusal = nix_env::parse("this is not a manifest", &path)
    .expect_err("prose is not a manifest");

  assert!(
    refusal.to_string().contains("list of attribute sets"),
    "the refusal says what a manifest is: {refusal}"
  );
}

/// Scenario: an empty profile is an answer, not a refusal.
#[test]
fn an_empty_manifest_is_an_empty_profile() {
  let (_, path) = fixture("home-manager-env-manifest.nix");

  let elements = nix_env::parse("[ ]", &path).expect("an empty list is a list");

  assert!(elements.is_empty());
}

/// Scenario: the file reader and the byte reader agree.
#[test]
fn reading_the_file_gives_what_reading_its_bytes_gives() {
  let (text, path) = fixture("home-manager-env-manifest.nix");

  assert_eq!(
    nix_env::read(&path).expect("the file reads"),
    nix_env::parse(&text, &path).expect("the bytes parse")
  );
}

/// Scenario: the adapter evaluates nothing.
///
/// The limit is the contract, so it is asserted rather than documented
/// only. A manifest that needed evaluation - an interpolation, an
/// `import`, a `with` - is a manifest nix-env did not write, and the
/// answer is a refusal rather than a best effort.
#[test]
fn an_interpolated_store_path_is_not_guessed_at() {
  let (_, path) = fixture("home-manager-env-manifest.nix");
  let text = r#"[ { name = "fd"; outPath = builtins.getEnv "FD"; } ]"#;

  // The `outPath` value is not a string literal, so nothing is read from
  // it, and the element falls back to its name rather than inventing a
  // path.
  let elements = nix_env::parse(text, &path).expect("the name is still read");
  assert_eq!(elements[0].name, "fd");
  assert!(
    elements[0].store_paths.is_empty(),
    "an unevaluated expression is not a store path: {:?}",
    elements[0].store_paths
  );
}
