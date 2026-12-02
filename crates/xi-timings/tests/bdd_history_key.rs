//! Task 7.1, the key half: `(pname, system, builder)`, never a store
//! path.
//!
//! The three `#[test]` names in the first half of this file are the
//! scenario names of the `xi-output-timings` requirement "History is
//! keyed by name, system and builder, never by derivation path",
//! verbatim. The rest assert the extraction rules the first three rest
//! on, and are named for what they forbid.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::collections::HashMap;

use xi_timings::{HistoryKey, Pname, System};
use xi_view::Origin;

/// One package, two builds, two different store hashes.
///
/// Both hashes are 32 characters of nix base32 (the alphabet omits `e`,
/// `o`, `u` and `t`), so they are the shape a real rebuild produces.
const BEFORE: &str =
  "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv";
const AFTER: &str =
  "/nix/store/zyxwvsrqpnmlkjihgfdcba9876543210-hello-2.12.1.drv";

fn system() -> System {
  System::new("x86_64-linux").expect("a system double is one word")
}

fn key(path: &str, builder: Origin) -> HistoryKey {
  HistoryKey::of_derivation(path, system(), builder)
    .expect("a store path carries a package name")
}

/// Scenario: A store path is not a usable key.
///
/// Both keyings are built here and both are measured, because the
/// requirement is a claim about a *hit rate*, and a test that only
/// asserted the triple works would not have said anything about the
/// alternative it replaced.
#[test]
fn a_store_path_is_not_a_usable_key() {
  // GIVEN a derivation rebuilt after an edit to one of its inputs: the
  // same package, system and builder, and a different `.drv` hash.
  assert_ne!(BEFORE, AFTER, "a rebuild changes the hash");

  // WHEN history is looked up by store path
  let by_path: HashMap<&str, &str> = HashMap::from([(BEFORE, "1m04s")]);

  // THEN there is no hit, which is why the store path is not the key:
  // its hit rate equals the rate at which the comparison was not needed.
  assert_eq!(by_path.get(AFTER), None);

  // AND the triple hits, because the hash is the only thing that moved.
  let before = key(BEFORE, Origin::Local);
  let after = key(AFTER, Origin::Local);
  let by_key: HashMap<HistoryKey, &str> =
    HashMap::from([(before.clone(), "1m04s")]);

  assert_eq!(before, after);
  assert_eq!(by_key.get(&after), Some(&"1m04s"));
  assert_eq!(before.pname().as_str(), "hello");
}

/// Scenario: The builder is part of the key.
#[test]
fn the_builder_is_part_of_the_key() {
  // GIVEN the same derivation built locally and on a remote builder
  let here = key(BEFORE, Origin::Local);
  let there = key(BEFORE, Origin::Remote("builder-01".to_owned()));

  // WHEN history is recorded
  let mut history: HashMap<HistoryKey, &str> = HashMap::new();
  history.insert(here.clone(), "1m04s");
  history.insert(there.clone(), "11s");

  // THEN the two are separate entries, because comparing a laptop
  // against a large remote builder produces a delta that is entirely
  // about hardware.
  assert_ne!(here, there);
  assert_eq!(history.len(), 2);
  assert_eq!(history.get(&here), Some(&"1m04s"));
  assert_eq!(history.get(&there), Some(&"11s"));

  // AND two different builders are not one "remote" bucket either.
  let elsewhere = key(BEFORE, Origin::Remote("builder-02".to_owned()));
  assert_ne!(there, elsewhere);
}

/// Scenario: The builder comes from the event.
///
/// # What this test can and cannot see
///
/// "`fields[1]` is the machine, and the empty string means local" is
/// asserted in `xi-nixlog`'s own `bdd_build_origin.rs`, which is the
/// only place that rule exists. This crate is a consumer and cannot
/// name `xi-nixlog` in any dependency table, so what it asserts is the
/// other half: the builder component *is* the [`Origin`] the event
/// produced, carried verbatim, and this crate does not re-derive it.
///
/// The second half of the test is what makes that non-tautological.
/// `Remote("")` is a value the activity model never emits, because it
/// applies the empty-string rule at the event. If this crate applied
/// that rule a second time, `Remote("")` and `Local` would collapse
/// into one key. They do not, which is how we know the rule is not
/// implemented twice and therefore cannot drift.
#[test]
fn the_builder_comes_from_the_event() {
  // GIVEN a build start activity, whose machine field has already
  // become an `Origin`
  let from_the_event = Origin::Remote("builder-01".to_owned());

  // WHEN the builder component of the key is determined
  let keyed = key(BEFORE, from_the_event.clone());

  // THEN it is read from the activity's machine field, not inferred
  // from flags: the name arrives verbatim and is not interpreted.
  assert_eq!(keyed.builder(), &from_the_event);
  assert_eq!(keyed.builder(), &Origin::Remote("builder-01".to_owned()));

  // AND this crate holds no second copy of the empty-string rule.
  let never_emitted = key(BEFORE, Origin::Remote(String::new()));
  assert_ne!(never_emitted, key(BEFORE, Origin::Local));
}

/// A version is not part of the name, split nix's own way.
///
/// `parseDrvName` cuts at the first `-` whose next character is not a
/// letter. Dropping that rule and cutting at the first `-` would file
/// `firefox-unwrapped-115.0` under `firefox`, and every Python package
/// in the tree under `python3.11`.
#[test]
fn a_version_is_not_part_of_the_name() {
  const HASH: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-";

  for (path, expected) in [
    (format!("{HASH}hello-2.12.1.drv"), "hello"),
    (
      format!("{HASH}firefox-unwrapped-115.0.drv"),
      "firefox-unwrapped",
    ),
    (
      format!("{HASH}python3.11-requests-2.31.0.drv"),
      "python3.11-requests",
    ),
    (format!("{HASH}hello.drv"), "hello"),
    (format!("{HASH}hello-2.12.1"), "hello"),
  ] {
    let pname = Pname::of_derivation(&path).expect("every case carries a name");
    assert_eq!(pname.as_str(), expected, "{path}");
  }
}

/// A path with no store hash yields no key.
///
/// The tempting fallback is to use the name component as written. It is
/// the failure nobody would see: the key would still be built, it would
/// still look right, and it would contain a hash, so every lookup would
/// miss and the display would go quiet with no way to tell that from a
/// first run.
#[test]
fn a_path_with_no_store_hash_yields_no_key() {
  for path in [
    "",
    "hello-2.12.1.drv",
    "/tmp/hello-2.12.1.drv",
    // 31 characters, one short of a hash.
    "/nix/store/0123456789abcdfghijklmnpqrsvwxy-hello.drv",
    // 32 characters, but `e`, `o`, `u` and `t` are not nix base32.
    "/nix/store/euto123456789abcdfghijklmnpqrsv-hello.drv",
    // A hash with no `-` after it.
    "/nix/store/0123456789abcdfghijklmnpqrsvwxyz.drv",
    // A hash and nothing else.
    "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-.drv",
  ] {
    assert_eq!(Pname::of_derivation(path), None, "{path:?}");
    assert_eq!(
      HistoryKey::of_derivation(path, system(), Origin::Local),
      None,
      "{path:?}",
    );
  }
}

/// xi's own aggregate derivation is not a package, so it is not filed.
///
/// `Plan::Aggregate` submits one derivation that depends on every
/// buildable output, and nix builds that derivation too: a measured ten
/// leaves produced eleven `actBuild` events. The eleventh is xi's
/// scaffolding, so filing it would add a row the operator has to learn
/// to ignore, under a pname that means nothing, with a duration that is
/// always near zero and therefore drags any statistic over the whole
/// history down.
///
/// The versioned case is asserted beside it because the refusal is
/// deliberately the exact unversioned spelling `mirror.nix` declares,
/// and not a prefix: a real third-party package is not xi's to hide.
#[test]
fn the_aggregate_derivation_is_not_filed_and_a_package_still_is() {
  const HASH: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-";

  for aggregate in [
    format!("{HASH}flake-mirror.drv"),
    format!("{HASH}flake-mirror"),
  ] {
    assert_eq!(Pname::of_derivation(&aggregate), None, "{aggregate}");
    assert_eq!(
      HistoryKey::of_derivation(&aggregate, system(), Origin::Local),
      None,
      "{aggregate}",
    );
  }

  for (path, expected) in [
    (format!("{HASH}flake-mirror-1.0.drv"), "flake-mirror"),
    (format!("{HASH}hello-2.12.1.drv"), "hello"),
  ] {
    let pname = Pname::of_derivation(&path).expect("a package keeps its name");
    assert_eq!(pname.as_str(), expected, "{path}");
  }
}

/// A system that is not one word is not a system.
#[test]
fn a_system_is_one_word_or_nothing() {
  assert_eq!(
    System::new("  x86_64-linux  ").map(|s| s.as_str().to_owned()),
    Some("x86_64-linux".to_owned()),
  );
  for refused in ["", "   ", "x86_64 linux", "x86_64-linux aarch64-linux"] {
    assert_eq!(System::new(refused), None, "{refused:?}");
  }
}

/// The system is part of the key.
///
/// An aarch64 build is not a comparison for an `x86_64` one.
#[test]
fn a_system_separates_two_otherwise_identical_builds() {
  let here = HistoryKey::of_derivation(BEFORE, system(), Origin::Local);
  let other = HistoryKey::of_derivation(
    BEFORE,
    System::new("aarch64-linux").expect("a system double is one word"),
    Origin::Local,
  );
  assert_ne!(here, other);
}

/// A key component is one filing component, or nothing.
///
/// Found by the verify pass. Both components become a directory or a
/// file name as soon as task 7.2 persists a sample, and `..` is not a
/// hypothetical: `<hash>-...drv` is a syntactically valid store path
/// whose name component is exactly two dots, and it produced
/// `Pname("..")`. Refusing it here is cheaper than establishing the
/// invariant again in the crate that writes.
#[test]
fn a_key_component_is_one_filing_component_or_nothing() {
  const HASH: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-";

  // A name component of `..`, reachable from a well-formed store path.
  assert_eq!(Pname::of_derivation(&format!("{HASH}...drv")), None);
  assert_eq!(Pname::of_derivation(&format!("{HASH}..")), None);
  assert_eq!(Pname::of_derivation(&format!("{HASH}.")), None);
  assert_eq!(Pname::of_derivation(&format!("{HASH}a/b")), None);

  for refused in ["..", ".", "a/b", "a\\b", "x86_64-linux/../.."] {
    assert_eq!(System::new(refused), None, "{refused:?}");
  }

  // The real values are untouched by the rule.
  assert!(System::new("x86_64-linux").is_some());
  assert!(System::new("aarch64-darwin").is_some());
  assert_eq!(
    Pname::of_derivation(&format!("{HASH}hello-2.12.1.drv"))
      .map(|p| p.as_str().to_owned()),
    Some("hello".to_owned()),
  );
}
