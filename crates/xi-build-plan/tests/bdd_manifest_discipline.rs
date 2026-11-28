//! BDD: this crate's promise is the shortness of its dependency list.
//!
//! The rule is not "few dependencies". It is that `xi-build-plan` may not
//! name an `xi-*` crate at all, because consumers name the plan and never
//! the reverse (`docs/adr/0001-three-crates-for-nix-state.md`). It may not
//! name `flake-mirror` either: the two are siblings, and an edge would let
//! the planner learn how a mirror is materialised.
//!
//! The manifest is read as TOML rather than as text, which is the lesson
//! `crates/nix-facts/tests/bdd_manifest_discipline.rs` paid for: eleven TOML
//! spellings got past a `std`-only guard, each measured at exit 0 with the
//! forbidden crate present in `cargo tree`.

#![expect(
  clippy::expect_used,
  clippy::panic,
  reason = "A test reports by panicking; these are assertions, not production \
            error handling."
)]

use toml_edit::DocumentMut;

/// Every dependency this crate may declare, paired with the table it is
/// declared in. A name in the wrong table is as much a finding as a name
/// that is not here at all: a dev-only entry argued for in `[dependencies]`
/// would ship.
const ALLOWED: &[(&str, &str)] = &[
  // The input is `nix flake show --json`, so the input type is Nix's own
  // output rather than a paraphrase of it.
  ("dependencies", "serde_json"),
  // Reads this very manifest, for the guard below.
  ("dev-dependencies", "toml_edit"),
];

fn manifest() -> DocumentMut {
  let path =
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
  std::fs::read_to_string(&path)
    .expect("this crate's own manifest is readable")
    .parse::<DocumentMut>()
    .expect("this crate's own manifest is valid TOML")
}

fn declared(doc: &DocumentMut, table: &str) -> Vec<String> {
  doc
    .get(table)
    .and_then(|t| t.as_table())
    .map(|t| t.iter().map(|(name, _)| name.to_owned()).collect())
    .unwrap_or_default()
}

#[test]
fn the_plan_names_no_xi_crate() {
  for table in ["dependencies", "dev-dependencies", "build-dependencies"] {
    for name in declared(&manifest(), table) {
      assert!(
        !name.starts_with("xi-") && name != "xi",
        "`{name}` in [{table}] is an xi crate. Consumers name the plan; the \
         plan names no consumer. See \
         docs/adr/0001-three-crates-for-nix-state.md"
      );
    }
  }
}

#[test]
fn the_plan_does_not_name_its_sibling() {
  for table in ["dependencies", "dev-dependencies", "build-dependencies"] {
    assert!(
      !declared(&manifest(), table)
        .iter()
        .any(|n| n == "flake-mirror"),
      "`flake-mirror` in [{table}]. Plan::Aggregate is data and the \
       composition root hands it over; an edge here would couple the planner \
       to how a mirror is materialised."
    );
  }
}

#[test]
fn every_edge_is_argued_for_in_the_table_it_is_declared_in() {
  let doc = manifest();
  for table in ["dependencies", "dev-dependencies", "build-dependencies"] {
    for name in declared(&doc, table) {
      assert!(
        ALLOWED.contains(&(table, name.as_str())),
        "`{name}` in [{table}] is not in ALLOWED. Add it there with the \
         reason it ships, or drop it."
      );
    }
  }
}

#[test]
fn an_allowed_entry_that_the_manifest_dropped_is_a_finding_too() {
  let doc = manifest();
  for (table, name) in ALLOWED {
    assert!(
      declared(&doc, table).iter().any(|n| n == name),
      "ALLOWED argues for `{name}` in [{table}] and the manifest does not \
       declare it. An entry that is still unused when the types land should \
       be deleted rather than kept warm."
    );
  }
}

#[test]
fn the_crate_is_publishable_on_its_own() {
  let doc = manifest();
  let publish = doc
    .get("package")
    .and_then(|p| p.as_table())
    .and_then(|p| p.get("publish"))
    .and_then(toml_edit::Item::as_bool);
  assert_eq!(
    publish,
    Some(true),
    "the inversion this crate exists for is only real if it can be published \
     without the rest of the workspace"
  );
}
