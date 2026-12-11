//! The declarative blob, expanded.
//!
//! Every scenario here runs with no store. The [`Store`] trait is one
//! method wide for that reason: a directory read has no decision in it,
//! and everything that does - which name wins, which package is named,
//! what order the answers come back in - is in `expand`, which these
//! scenarios drive against a table.
//!
//! The table is the measured one. On the host this change was designed
//! against, `home-manager-path/bin` holds 350 entries,
//! `home-manager-path/sbin` holds 9, two names are in both, and `bin/rg`
//! links into `ripgrep-15.1.0`. The fixture below is that arrangement at
//! a size a reader can hold.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::collections::BTreeMap;

use xi_profile::{Element, Executable, Provided, Store, Unrecorded, expand};

/// A store that answers out of a table.
#[derive(Debug, Default)]
struct Tabled {
  by_path: BTreeMap<String, Vec<Executable>>,
}

impl Tabled {
  fn with(mut self, store_path: &str, executables: Vec<Executable>) -> Self {
    self.by_path.insert(store_path.to_owned(), executables);
    self
  }
}

impl Store for Tabled {
  fn executables(&self, store_path: &str) -> Vec<Executable> {
    self.by_path.get(store_path).cloned().unwrap_or_default()
  }
}

const UNION: &str =
  "/nix/store/7yl7m843cabknidrmz43sv2295wjn6xm-home-manager-path";
const RIPGREP: &str =
  "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0";

fn declarative_closure() -> Element {
  Element::unrecorded("home-manager-path", Unrecorded::NixEnvManifest)
    .installing(vec![UNION.to_owned()])
}

/// A union whose `bin` carries one real binary and whose `sbin` repeats
/// one of its names, which is the measured shape.
fn measured_store() -> Tabled {
  Tabled::default().with(UNION, vec![
    Executable::linking("rg", format!("{RIPGREP}/bin/rg")),
    Executable::linking("apropos", "/nix/store/aaaa-man-db-2.13.0/bin/apropos"),
    Executable::linking("fd", "/nix/store/bbbb-fd-10.2.0/bin/fd"),
    // `sbin` comes second and repeats a name `bin` already answered.
    Executable::linking(
      "apropos",
      "/nix/store/aaaa-man-db-2.13.0/sbin/apropos",
    ),
  ])
}

/// Scenario: a declaratively installed binary is reported as present.
///
/// The specification scenario, with the measured element in it: `rg` is
/// provided by `home-manager-path` and by no imperative element, and the
/// hit must be marked as installed with the element it came from named.
#[test]
fn a_binary_inside_the_declarative_closure_is_found() {
  // GIVEN the closure as one opaque element
  let mut elements = vec![declarative_closure()];
  assert!(
    elements[0].provides.is_empty(),
    "before expansion the element answers nothing, which is the defect"
  );

  // WHEN it is expanded
  expand(&mut elements, &measured_store());

  // THEN typing `rg` is answered, and the element that answers is named
  assert!(elements[0].provides_binary("rg"));
  assert_eq!(elements[0].name, "home-manager-path");
}

/// Scenario: the package inside the union is named too.
///
/// "The hit is marked as installed, and the element it came from is
/// named." Inside a union those are two different names, and the inner
/// one is what an operator recognises: nobody installed
/// `home-manager-path`, they installed `ripgrep`.
#[test]
fn the_package_a_name_resolves_into_is_named() {
  let mut elements = vec![declarative_closure()];
  expand(&mut elements, &measured_store());

  assert_eq!(
    elements[0].provided("rg"),
    Some(&Provided::from_package("rg", "ripgrep-15.1.0"))
  );
}

/// Scenario: a name in both `bin` and `sbin` is reported once.
///
/// MEASURED: `apropos` and `accessdb` are in both directories of the
/// home-manager union. Without the deduplication `xi list` would show
/// `apropos` twice and a count of provided names would be wrong by the
/// size of `sbin`.
#[test]
fn a_name_in_two_directories_is_one_answer() {
  let mut elements = vec![declarative_closure()];
  expand(&mut elements, &measured_store());

  let apropos: Vec<&Provided> = elements[0]
    .provides
    .iter()
    .filter(|provided| provided.name == "apropos")
    .collect();
  assert_eq!(apropos.len(), 1, "one answer, not two: {apropos:?}");

  // AND the first spelling is the one kept, which is `bin`'s
  assert_eq!(
    apropos[0],
    &Provided::from_package("apropos", "man-db-2.13.0")
  );
}

/// Scenario: the expansion comes back in one order.
///
/// A directory read has no order. `xi list` over one unchanged profile
/// must not reshuffle between two invocations, and a count that changed
/// order between runs would make a diff of two listings unreadable.
#[test]
fn the_provided_names_come_back_sorted() {
  let mut elements = vec![declarative_closure()];
  expand(&mut elements, &measured_store());

  let names: Vec<&str> = elements[0]
    .provides
    .iter()
    .map(|provided| provided.name.as_str())
    .collect();
  assert_eq!(names, vec!["apropos", "fd", "rg"]);
}

/// Scenario: an element that is its own package names no inner one.
///
/// What `nix profile add nixpkgs#ripgrep` leaves behind. The element's
/// store path is ripgrep's, so `bin/rg` is inside it and there is nothing
/// further to name. A `Some("ripgrep-15.1.0")` here would be true and
/// useless: it would repeat the element's own identity in a column whose
/// whole job is to say what is hidden inside a union.
#[test]
fn an_imperative_element_names_no_package_inside_itself() {
  let mut elements = vec![
    Element::unrecorded("ripgrep", Unrecorded::InstalledFromAStorePath)
      .installing(vec![RIPGREP.to_owned()]),
  ];
  let store = Tabled::default().with(RIPGREP, vec![Executable::file("rg")]);

  expand(&mut elements, &store);

  assert_eq!(elements[0].provided("rg"), Some(&Provided::plain("rg")));
}

/// Scenario: an element that ships no executables is still an element.
///
/// A profile holds fonts, man pages and shell completions. Reporting a
/// refusal here would make `xi list` fail on a profile that is perfectly
/// well formed.
#[test]
fn an_element_with_no_executables_provides_nothing_and_does_not_fail() {
  let mut elements = vec![
    Element::unrecorded("noto-fonts", Unrecorded::NixEnvManifest)
      .installing(vec!["/nix/store/cccc-noto-fonts-25.1".to_owned()]),
  ];

  expand(&mut elements, &Tabled::default());

  assert!(elements[0].provides.is_empty());
  assert!(!elements[0].provides_binary("rg"));
}

/// Scenario: a multiple-output element is expanded across every output.
///
/// The reason `manifest::nix_env` keeps every `outPath` rather than the
/// element's own. A package whose binaries live in its `-bin` output
/// provides nothing at all if only the first path is read.
#[test]
fn every_store_path_of_an_element_is_expanded() {
  const OUT: &str = "/nix/store/aaaa-zstd-1.5.7";
  const BIN: &str = "/nix/store/bbbb-zstd-1.5.7-bin";

  let mut elements = vec![
    Element::unrecorded("zstd-1.5.7", Unrecorded::NixEnvManifest)
      .installing(vec![OUT.to_owned(), BIN.to_owned()]),
  ];
  let store = Tabled::default()
    .with(OUT, vec![])
    .with(BIN, vec![Executable::file("zstd")]);

  expand(&mut elements, &store);

  assert!(elements[0].provides_binary("zstd"));
}

/// Scenario: expanding twice gives the same answer.
///
/// `expand` overwrites rather than appends. Appending would double every
/// name on a second call, and a profile re-read after an install is the
/// normal case.
#[test]
fn expanding_twice_does_not_double_the_answers() {
  let mut elements = vec![declarative_closure()];
  let store = measured_store();

  expand(&mut elements, &store);
  let once = elements[0].provides.clone();
  expand(&mut elements, &store);

  assert_eq!(elements[0].provides, once);
}

/// Scenario: a wrapper's own executable is not a name an operator types.
///
/// MEASURED. The first run of this expansion against the host's real
/// profile answered 425 names for `home-manager-path`, against the 350 in
/// `bin` that `ls` shows. The difference is dotfiles, which `ls` hides
/// and `read_dir` does not: `makeWrapper` writes the real executable as
/// `.rg-wrapped` beside a shell script called `rg`. Counting both gives
/// two answers for one command and inflates the element's contribution by
/// a fifth.
#[test]
fn a_wrapper_s_own_executable_is_not_reported_as_provided() {
  let mut elements = vec![declarative_closure()];
  let store = Tabled::default().with(UNION, vec![
    Executable::linking("bat", "/nix/store/dddd-bat-0.25.0/bin/bat"),
    Executable::file(".bat-wrapped"),
    Executable::file("..blueman-applet-wrapped-wrapped"),
  ]);

  expand(&mut elements, &store);

  let names: Vec<&str> = elements[0]
    .provides
    .iter()
    .map(|provided| provided.name.as_str())
    .collect();
  assert_eq!(names, vec!["bat"], "only the name a person types");
}

/// Scenario: a link that is not an absolute store path is not guessed at.
///
/// A union's links are absolute store paths. Anything else is a link xi
/// did not expect, and inventing a package name from it would put a
/// wrong answer in the column that says where a binary came from.
#[test]
fn a_link_that_is_not_a_store_path_names_no_package() {
  let mut elements = vec![declarative_closure()];
  let store = Tabled::default().with(UNION, vec![
    Executable::linking("rg", "../ripgrep/bin/rg"),
    Executable::linking("fd", "/usr/bin/fd"),
  ]);

  expand(&mut elements, &store);

  assert_eq!(elements[0].provided("rg"), Some(&Provided::plain("rg")));
  assert_eq!(elements[0].provided("fd"), Some(&Provided::plain("fd")));
}
