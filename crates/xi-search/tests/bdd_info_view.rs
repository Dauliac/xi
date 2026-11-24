//! `xi info <pkg>`, and the four fields search had been throwing away.
//!
//! Tasks 2.7 and 2.8 of `openspec/changes/xi-package-verbs`. The
//! requirement these answer is in
//! `specs/xi-package-verbs/spec.md`:
//!
//! > Package search results MUST render the provided program names,
//! > outputs and licence identifiers that the search backend already
//! > returns, on the surfaces where they answer the operator's question.
//!
//! > **GIVEN** a package whose search result carries program names
//! > **WHEN** the operator runs `xi info <pkg>`
//! > **THEN** the provided program names are rendered
//!
//! `PackageSearchResult` has been deserialising `package_programs`,
//! `package_outputs`, `package_default_output` and
//! `package_license_set` on every single query and rendering none of
//! them. Nothing was broken, which is why it went unnoticed for so long:
//! the cost was paid on the wire and thrown away in the renderer.
//!
//! # Why these run without a network
//!
//! `info_view::view` is pure, and the selection that needs the backend
//! lives in `crate::info`. That split is what lets every scenario here
//! run inside `nix flake check`, which a test that queried
//! search.nixos.org could not.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_search::info_view;
use xi_view::{Plain, Renderer as _};

/// A package record as the backend hands one over.
///
/// Built field by field rather than from a captured JSON fixture,
/// because what is under test is which fields reach the reader, and a
/// fixture would make a dropped field look like a fixture that never had
/// it.
fn ripgrep() -> xi_search::types::PackageSearchResult {
  serde_json::from_str(
    r#"{
      "package_attr_name": "ripgrep",
      "package_attr_set": "No package set",
      "package_pname": "ripgrep",
      "package_pversion": "14.1.1",
      "package_platforms": ["x86_64-linux", "aarch64-darwin"],
      "package_outputs": ["out", "man"],
      "package_default_output": "out",
      "package_programs": ["rg"],
      "package_license_set": ["MIT", "Unlicense"],
      "package_description": "A utility that combines the usability of The Silver Searcher with the raw speed of grep",
      "package_longDescription": null,
      "package_hydra": null,
      "package_system": "x86_64-linux",
      "package_homepage": ["https://github.com/BurntSushi/ripgrep"],
      "package_position": "pkgs/by-name/ri/ripgrep/package.nix:120"
    }"#,
  )
  .expect("the fixture matches the backend's shape")
}

/// A library: no programs, no default output, no licence.
///
/// The absence case for all three, and a real one rather than a
/// contrived one. Most of nixpkgs is libraries, so a verb that only
/// reads well for a command-line tool reads badly for the majority of
/// what it is pointed at.
fn a_library() -> xi_search::types::PackageSearchResult {
  serde_json::from_str(
    r#"{
      "package_attr_name": "libfoo",
      "package_attr_set": "No package set",
      "package_pname": "libfoo",
      "package_pversion": "",
      "package_platforms": [],
      "package_outputs": ["out"],
      "package_default_output": null,
      "package_programs": [],
      "package_license_set": [],
      "package_description": null,
      "package_longDescription": null,
      "package_hydra": null,
      "package_system": "x86_64-linux",
      "package_homepage": [],
      "package_position": null
    }"#,
  )
  .expect("the fixture matches the backend's shape")
}

/// The report, as `Plain` draws it.
fn drawn(package: &xi_search::types::PackageSearchResult) -> String {
  Plain::bare().render_to_string(&info_view::view(package))
}

/// Scenario: the provided program names are rendered.
///
/// GIVEN a package whose search result carries program names
/// WHEN `xi info <pkg>` renders it
/// THEN the provided program names are rendered
///
/// The spec scenario, verbatim. It is the first row this verb exists for
/// because it is the one `xi search` cannot answer at all: a reader
/// deciding whether to install something wants to know what command
/// appears on `PATH`, and a package's attribute name is not reliably
/// that - `ripgrep` provides `rg`.
#[test]
fn the_provided_program_names_are_rendered() {
  let report = drawn(&ripgrep());

  assert!(
    report.contains("rg"),
    "the program this package provides is not in the report, which is the one \
     question its attribute name does not answer:\n{report}"
  );
}

/// Scenario: all four discarded fields reach the reader.
///
/// GIVEN a package record carrying programs, outputs, a default output
/// and a licence set
/// WHEN `xi info <pkg>` renders it
/// THEN all four are in the report
///
/// One scenario over four fields rather than four scenarios, because the
/// finding was about all four at once: they are deserialised together on
/// every query and were dropped together. Splitting it would let three
/// stay green while one regressed and read as a narrower loss than it
/// is.
#[test]
fn every_field_the_backend_already_fetched_reaches_the_reader() {
  let report = drawn(&ripgrep());

  for (field, needle) in [
    ("package_programs", "rg"),
    ("package_outputs", "man"),
    ("package_default_output", "default output"),
    ("package_license_set", "Unlicense"),
  ] {
    assert!(
      report.contains(needle),
      "{field} was fetched and dropped again:\n{report}"
    );
  }
}

/// Scenario: a package with no programs says so, and says what that
/// means.
///
/// GIVEN a library: no programs, no default output, no licence
/// WHEN `xi info <pkg>` renders it
/// THEN each is an absence carrying its reason, not a blank and not a
/// dropped row
///
/// A blank after `programs:` and a missing `programs:` row are the same
/// bytes to a reader who does not know the schema, and neither says the
/// thing that is actually true: installing this adds no command. The
/// default-output absence carries more than an apology - it says what
/// nix will do instead, which is the only part of that row a reader can
/// act on.
#[test]
fn a_package_with_no_programs_says_what_that_means() {
  let report = drawn(&a_library());

  for needle in [
    "no executables on PATH",
    "nix installs the first one it declares",
    "no `meta.license`",
  ] {
    assert!(
      report.contains(needle),
      "an absent field reached the reader without its reason, or was dropped \
       entirely. Expected {needle:?}:\n{report}"
    );
  }
  assert!(
    !report.contains("programs:\n"),
    "the programs row is empty after its colon, which is the dangling \
     separator every other row in this workspace states a reason instead \
     of:\n{report}"
  );
}

/// Scenario: the report names the package it is about.
///
/// GIVEN a package record
/// WHEN `xi info <pkg>` renders it
/// THEN the subject is the package, named as a package
///
/// `SubjectKind::Package` was added for this. `Flake` was the nearest
/// incumbent and is the wrong claim: the flake a package came from is
/// not the thing being reported on, and `flake: ripgrep` tells a reader
/// something untrue.
#[test]
fn the_report_names_the_package_it_is_about() {
  let report = drawn(&ripgrep());

  assert!(
    report.contains("package ripgrep"),
    "the report does not say which package it is about, which matters most \
     when the name asked for was not an exact match:\n{report}"
  );
}

/// Scenario: the summary counts what the reader is getting.
///
/// GIVEN a package providing one program, two outputs and two licences
/// WHEN `xi info <pkg>` renders it
/// THEN the summary states each count
///
/// The `Summary` half of the composition task 2.7 asks for, and the
/// reason the withdrawn `Card` component was unnecessary: a `KeyVal` and
/// a `Summary` in one `Report` is a three-line call site.
///
/// The counts are not a severity. A package with no programs is not a
/// failing package - a library is the normal case - so every tally is
/// `Outcome::Info` and the block states rather than warns.
#[test]
fn the_summary_counts_what_the_reader_is_getting() {
  let report = drawn(&ripgrep());
  let summary = report
    .lines()
    .find(|line| line.trim_start().starts_with("summary:"))
    .unwrap_or_else(|| panic!("no summary block was drawn:\n{report}"));

  // The count and the noun are asserted separately and the two are NOT
  // joined into `"1 programs"`. `Tally` does not inflect its noun, so
  // that is literally what this renderer writes today - and an assertion
  // spelling it out would make the gate fail the day somebody fixes the
  // plural, which is the wrong way round for a ratchet. See bd:xi-iyfv.
  for needle in ["1", "2", "programs", "outputs", "licences"] {
    assert!(
      summary.contains(needle),
      "the summary does not state {needle:?}, so the block is composed but \
       says nothing:\n{summary}"
    );
  }
}
