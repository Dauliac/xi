//! One committed JSON tree in, one argv out, with no store, no flake and
//! no network.
//!
//! # Why the fixture is a capture and not a literal
//!
//! Task 5.4 asks for "fixture-tested against a committed JSON tree". A
//! tree written by hand from the variant names in `nix-flake-output`
//! would assert that this crate agrees with whoever wrote the fixture.
//! `tests/fixtures/flake-show-all-systems.json` is the verbatim output
//! of `nix flake show --json --all-systems` on nix 2.34.7, over a flake
//! committed beside it; `tests/fixtures/PROVENANCE.md` records the
//! command and the six shapes the capture contradicted.
//!
//! [`the_fixture_is_the_shape_nix_actually_emits`] asserts those shapes
//! against the JSON itself. Without it every scenario below could pass
//! over a fixture that had quietly been edited into agreement.
//!
//! # The premise this file corrected
//!
//! Task 2.3: "filter to buildable outputs through
//! `FlakeOutputKind::Derivation`". MEASURED, `nix flake show` gives a
//! NixOS host `type: "nixos-configuration"`, so that filter applied
//! literally submits zero hosts - a category
//! `FlakeOutput::is_devour_handled` is true for, which is to say one the
//! aggregate builds today.
//! [`a_host_is_realised_through_its_toplevel_rather_than_as_itself`] is
//! the regression.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

use nix_flake_output::FlakeOutput;
use serde_json::Value;
use xi_build_plan::{
  Aggregate,
  Flags,
  InputOverride,
  Plan,
  Reason,
  Request,
  Shape,
  Systems,
  Tree,
  plan,
  realisation_suffix,
};

// ---------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------

fn fixture() -> Value {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures/flake-show-all-systems.json");
  let text = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
  serde_json::from_str(&text).expect("the capture is valid JSON")
}

/// The fragment `flake-mirror` would hand over, stood in for here.
///
/// This crate must not name that one (task 5.4), so the stand-in is the
/// argv contract task 5.2 states in prose: the attribute is `#default`
/// and the input is named `flake`. If the real crate's contract ever
/// diverges from this, the composition root's own test is where that is
/// caught - not here, which is exactly the point of the fragment being
/// opaque.
fn mirror_fragment(target: &str) -> Aggregate {
  Aggregate::new(vec![
    "/nix/store/0000000000000000000000000000000-xi-mirror#default".to_owned(),
    "--override-input".to_owned(),
    "flake".to_owned(),
    target.to_owned(),
  ])
}

fn everything(target: &str, systems: Systems) -> Request {
  Request {
    flake_ref: target.to_owned(),
    systems,
    shape: Shape::Everything {
      aggregate: mirror_fragment(target),
    },
    flags: Flags::submission(),
  }
}

fn attributes(plan: &Plan) -> Vec<String> {
  match *plan {
    Plan::Aggregate { ref expected, .. }
    | Plan::Installables {
      selected: ref expected,
      ..
    } => expected.iter().map(|b| b.attribute.clone()).collect(),
    Plan::FlakeCheck { .. } => vec![],
  }
}

// ---------------------------------------------------------------------
// The fixture is the shape nix actually emits
// ---------------------------------------------------------------------

/// Scenario: the committed tree still contradicts the category list.
///
/// GIVEN a tree captured from a real `nix flake show --json`
/// WHEN the six shapes `PROVENANCE.md` records are read back out of it
/// THEN every one is still there
///
/// The control for this whole file. Each assertion below is about a
/// walk producing the right answer on a surprising shape, and all of
/// them would pass over a fixture edited into agreement with the walk.
#[test]
fn the_fixture_is_the_shape_nix_actually_emits() {
  let json = fixture();

  // 1. `formatter.<system>` IS the leaf: no name level under it.
  assert_eq!(
    json["formatter"]["x86_64-linux"]["type"], "derivation",
    "the capture no longer has formatter's leaf directly under the system \
     key, which is the shape `walk_per_system` has a branch for"
  );

  // 2. `legacyPackages.<system>` is an empty object. Nix declines.
  assert_eq!(
    json["legacyPackages"]["x86_64-linux"],
    serde_json::json!({}),
    "the capture no longer shows nix refusing to descend into legacyPackages"
  );

  // 3 and 4. Flat categories nix could not force, darwin among them.
  for category in [
    "lib",
    "deploy",
    "homeConfigurations",
    "darwinConfigurations",
    "diskoConfigurations",
  ] {
    assert_eq!(
      json[category]["type"], "unknown",
      "{category} is no longer an unforced leaf in the capture"
    );
  }

  // 5. A host has its own type, which is not `derivation`.
  assert_eq!(
    json["nixosConfigurations"]["gary"]["type"],
    "nixos-configuration"
  );

  // 6. Two type strings the taxonomy's parser does not recognise.
  assert_eq!(json["nixosModules"]["default"]["type"], "nixos-module");
  assert_eq!(json["templates"]["default"]["type"], "template");

  // AND two systems, or a filter that ignored its argument would pass
  // [`asking_for_one_system_submits_only_that_systems_outputs`].
  for system in ["x86_64-linux", "aarch64-darwin"] {
    assert!(
      json["packages"].get(system).is_some(),
      "the capture lost {system}, so the system filter is untestable"
    );
  }
}

// ---------------------------------------------------------------------
// Requirement [BB-004]: the buildable set comes from the taxonomy
// ---------------------------------------------------------------------

/// Scenario: every realisable output is named, and nothing else is.
///
/// GIVEN a captured tree carrying four realisable categories and five
/// that are not derivations
/// WHEN the aggregate's expected set is resolved
/// THEN the realisable ones are named for both systems
/// AND an app, an overlay, a module and a template are not
#[test]
fn the_expected_set_is_every_realisable_output_and_only_those() {
  // GIVEN
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  // WHEN
  let plan = plan(&everything(".", Systems::All), &tree);
  let attrs = attributes(&plan);

  // THEN
  for wanted in [
    "checks.aarch64-darwin.clippy",
    "checks.aarch64-darwin.fmt",
    "checks.x86_64-linux.clippy",
    "checks.x86_64-linux.fmt",
    "devShells.aarch64-darwin.default",
    "devShells.x86_64-linux.default",
    "formatter.aarch64-darwin",
    "formatter.x86_64-linux",
    "packages.aarch64-darwin.default",
    "packages.aarch64-darwin.docs",
    "packages.x86_64-linux.default",
    "packages.x86_64-linux.docs",
  ] {
    assert!(
      attrs.iter().any(|a| a == wanted),
      "{wanted} missing: {attrs:#?}"
    );
  }

  // AND `[BB-004]`'s second scenario: a non-derivation is not submitted
  // and its presence does not fail the run.
  for unwanted in [
    "apps.x86_64-linux.default",
    "overlays.default",
    "nixosModules.default",
    "templates.default",
  ] {
    assert!(
      !attrs.iter().any(|a| a == unwanted),
      "{unwanted} was submitted for realisation: {attrs:#?}"
    );
  }

  // AND the taxonomy's hide list is honoured rather than re-derived.
  assert!(
    !attrs.iter().any(|a| a.starts_with("debug")),
    "a flake-parts internal was submitted: {attrs:#?}"
  );
}

/// Scenario: a host is realised through its `toplevel`.
///
/// GIVEN a flake declaring `nixosConfigurations.gary`
/// WHEN the expected set is resolved
/// THEN the attribute submitted is
/// `nixosConfigurations.gary.config.system.build.toplevel`
/// AND the bare `nixosConfigurations.gary` is not submitted
///
/// This is the corrected premise. Task 2.3 says to filter through
/// `FlakeOutputKind::Derivation`, and `nix flake show` reports
/// `type: "nixos-configuration"` here - so the stated filter submits
/// zero hosts while `FlakeOutput::is_devour_handled` says the aggregate
/// builds them. The suffix is not invented either:
/// `crates/xi-deploy/src/push/discover.rs:180` already spells it.
#[test]
fn a_host_is_realised_through_its_toplevel_rather_than_as_itself() {
  // GIVEN
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  // WHEN
  let attrs = attributes(&plan(&everything(".", Systems::All), &tree));

  // THEN
  assert!(
    attrs
      .iter()
      .any(|a| a == "nixosConfigurations.gary.config.system.build.toplevel"),
    "the host was dropped, which is what task 2.3's stated filter does: \
     {attrs:#?}"
  );

  // AND the bare attribute, which is not a derivation, is not submitted.
  assert!(
    !attrs.iter().any(|a| a == "nixosConfigurations.gary"),
    "the host was submitted as itself: {attrs:#?}"
  );
}

/// Scenario: a formatter is one attribute per system.
///
/// GIVEN `formatter.<system>` whose value is the derivation leaf itself
/// WHEN the expected set is resolved
/// THEN `formatter.<system>` is submitted
/// AND nothing below it is
#[test]
fn a_formatter_is_one_attribute_per_system_not_one_per_name() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  let attrs = attributes(&plan(&everything(".", Systems::All), &tree));

  assert!(
    attrs.iter().any(|a| a == "formatter.x86_64-linux"),
    "{attrs:#?}"
  );

  // A walk that always descended one more level would emit
  // `formatter.x86_64-linux.type` or nothing at all.
  assert!(
    !attrs
      .iter()
      .any(|a| a.starts_with("formatter.x86_64-linux.")),
    "the walk descended past the formatter's own leaf: {attrs:#?}"
  );
}

// ---------------------------------------------------------------------
// "Nix did not look" is not "there is nothing there"
// ---------------------------------------------------------------------

/// Scenario: a subtree Nix declined to walk is reported as such.
///
/// GIVEN a tree in which Nix left five categories unforced and refused
/// to descend into `legacyPackages`
/// WHEN the plan is resolved
/// THEN each is reported as unenumerated, with which of the two it was
/// AND none of them appears in the expected set
///
/// The distinction is the whole scenario: a caller that read an
/// unenumerated category as an empty one would report an operator's
/// hosts as having built when nothing was submitted for them.
#[test]
fn a_subtree_nix_declined_to_walk_is_not_reported_as_empty() {
  // GIVEN
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  // WHEN
  let plan = plan(&everything(".", Systems::All), &tree);
  let Plan::Aggregate {
    ref unenumerated, ..
  } = plan
  else {
    panic!("--all resolves to the aggregate, per task 2.13: {plan:#?}");
  };

  // THEN
  let seen: Vec<(&str, Reason)> = unenumerated
    .iter()
    .map(|u| (u.path.as_str(), u.reason))
    .collect();

  for category in [
    "lib",
    "deploy",
    "homeConfigurations",
    "darwinConfigurations",
    "diskoConfigurations",
  ] {
    assert!(
      seen.contains(&(category, Reason::NotForced)),
      "{category} was not reported as unforced: {seen:#?}"
    );
  }

  for system in ["x86_64-linux", "aarch64-darwin"] {
    let path = format!("legacyPackages.{system}");
    assert!(
      seen.contains(&(path.as_str(), Reason::NotDescended)),
      "{path} was not reported as undescended: {seen:#?}"
    );
  }

  // AND none of them is claimed as submitted.
  let attrs = attributes(&plan);
  for category in ["lib", "deploy", "homeConfigurations", "legacyPackages"] {
    assert!(
      !attrs.iter().any(|a| a.starts_with(category)),
      "{category} was submitted although nix never enumerated it: {attrs:#?}"
    );
  }
}

// ---------------------------------------------------------------------
// The system filter
// ---------------------------------------------------------------------

/// Scenario: asking for one system submits only that system's outputs.
///
/// GIVEN a tree carrying two systems
/// WHEN only one is requested
/// THEN no attribute names the other
/// AND requesting both names both, which is what stops this passing on
/// a filter that dropped everything
#[test]
fn asking_for_one_system_submits_only_that_systems_outputs() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  // WHEN
  let one = everything(".", Systems::Only(vec!["x86_64-linux".to_owned()]));
  let attrs = attributes(&plan(&one, &tree));

  // THEN
  assert!(
    !attrs.iter().any(|a| a.contains("aarch64-darwin")),
    "the filter was ignored: {attrs:#?}"
  );
  assert!(
    attrs.iter().any(|a| a == "packages.x86_64-linux.default"),
    "the filter dropped everything: {attrs:#?}"
  );

  // The positive control.
  let both = attributes(&plan(&everything(".", Systems::All), &tree));
  assert!(both.len() > attrs.len(), "{both:#?} vs {attrs:#?}");
  assert!(both.iter().any(|a| a.contains("aarch64-darwin")));

  // AND a flat category is not system-filtered away: a host belongs to
  // no system key in the tree.
  assert!(
    attrs
      .iter()
      .any(|a| a.starts_with("nixosConfigurations.gary")),
    "the system filter swallowed a flat category: {attrs:#?}"
  );
}

// ---------------------------------------------------------------------
// Requirement [BB-003]: one invocation, and xi composes no contract it
// was handed
// ---------------------------------------------------------------------

/// Scenario: the aggregate's argv splices the mirror's fragment.
///
/// GIVEN a fragment a mirror produced
/// WHEN the aggregate's argv is built
/// THEN the fragment appears in it verbatim, directly after `build`
/// AND the override contract is not declared a second time
///
/// Task 5.2 puts "the argv contract (the attribute is `#default`, the
/// input is named `flake`)" inside `flake-mirror`, and task 5.4 forbids
/// an edge to that crate. Splicing is how both hold at once.
#[test]
fn the_aggregate_splices_the_mirrors_fragment_and_does_not_rebuild_it() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  let argv = plan(&everything("path:/tmp/flake", Systems::All), &tree).argv();

  assert_eq!(argv.first().map(String::as_str), Some("build"), "{argv:?}");
  assert_eq!(
    &argv[1..5],
    mirror_fragment("path:/tmp/flake").fragment(),
    "the fragment was not spliced verbatim: {argv:?}"
  );

  assert_eq!(
    argv.iter().filter(|a| *a == "--override-input").count(),
    1,
    "the override contract was declared twice: {argv:?}"
  );
}

/// Scenario: the submission carries the three flags task 2.4 names.
///
/// GIVEN a realisation submission
/// WHEN its argv is built
/// THEN `--keep-going`, `--no-link` and `--log-format internal-json`
/// are all present
/// AND no `--dry-run`, because this one is not a dry run
#[test]
fn a_submission_carries_keep_going_no_link_and_the_structured_log_format() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  let argv = plan(&everything(".", Systems::All), &tree).argv();

  assert!(argv.iter().any(|a| a == "--keep-going"), "{argv:?}");
  assert!(argv.iter().any(|a| a == "--no-link"), "{argv:?}");

  let format = argv.windows(2).find(|w| w[0] == "--log-format");
  assert_eq!(
    format.map(|w| w[1].as_str()),
    Some("internal-json"),
    "`[BB-005]` reads outcomes from the structured stream: {argv:?}"
  );

  assert!(!argv.iter().any(|a| a == "--dry-run"), "{argv:?}");
}

/// Scenario: one invocation, however many outputs.
///
/// GIVEN two trees whose realisable sets differ in size
/// WHEN each is planned as an aggregate
/// THEN both produce one argv of the same length
///
/// `[BB-003]`: "the number of build processes xi starts does not grow
/// with the number of outputs". A planner cannot start a process, so
/// what it can be held to is that the submission does not grow either.
#[test]
fn the_submission_does_not_grow_with_the_number_of_outputs() {
  let full = fixture();
  let tree = Tree::read(&full).expect("the capture is an object");
  let many = plan(&everything(".", Systems::All), &tree);

  let mut trimmed = full.clone();
  let object = trimmed.as_object_mut().expect("an object");
  object.retain(|key, _| key == "packages");
  let small_tree = Tree::read(&trimmed).expect("still an object");
  let few = plan(&everything(".", Systems::All), &small_tree);

  assert!(
    attributes(&many).len() > attributes(&few).len(),
    "the two trees have the same realisable set, so this proves nothing"
  );
  assert_eq!(
    many.argv().len(),
    few.argv().len(),
    "the submission grew with the output count:\n{:?}\n{:?}",
    many.argv(),
    few.argv()
  );
}

// ---------------------------------------------------------------------
// The other two shapes
// ---------------------------------------------------------------------

/// Scenario: an explicit request submits exactly what was named.
///
/// GIVEN a user who named two attributes, one of which the tree does not
/// show as realisable
/// WHEN the request is planned
/// THEN both are submitted, in the order they were named
/// AND the one the tree did not know is reported as unknown rather than
/// refused
///
/// Not refused because the tree is one evaluation's view and is
/// incomplete by construction: `legacyPackages` alone is enough, since
/// nix declines to descend into it.
#[test]
fn an_explicit_request_submits_what_was_named_and_flags_what_it_cannot_see() {
  // GIVEN
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  let request = Request {
    flake_ref: ".".to_owned(),
    systems:   Systems::All,
    shape:     Shape::Explicit {
      attributes: vec![
        "packages.x86_64-linux.docs".to_owned(),
        "legacyPackages.x86_64-linux.hello".to_owned(),
      ],
      overrides:  vec![InputOverride {
        input:     "nixpkgs".to_owned(),
        flake_ref: "github:NixOS/nixpkgs/nixos-unstable".to_owned(),
      }],
    },
    flags:     Flags::submission(),
  };

  // WHEN
  let plan = plan(&request, &tree);
  let Plan::Installables {
    ref installables,
    ref unknown,
    ref selected,
    ..
  } = plan
  else {
    panic!("an explicit query is not an aggregate: {plan:#?}");
  };

  // THEN
  assert_eq!(installables, &[
    ".#packages.x86_64-linux.docs".to_owned(),
    ".#legacyPackages.x86_64-linux.hello".to_owned(),
  ]);

  // AND
  assert_eq!(unknown, &["legacyPackages.x86_64-linux.hello".to_owned()]);
  assert_eq!(selected.len(), 1, "{selected:#?}");
  assert_eq!(selected[0].attribute, "packages.x86_64-linux.docs");

  // AND the override is passed through, unrewritten: the `flake/`
  // prefix belongs to the aggregate and to `flake-mirror`, and an
  // explicit query overrides the user's own flake.
  let argv = plan.argv();
  assert!(
    argv.windows(3).any(|w| {
      w == [
        "--override-input",
        "nixpkgs",
        "github:NixOS/nixpkgs/nixos-unstable",
      ]
    }),
    "{argv:?}"
  );
}

/// Scenario: a check plan does not borrow `nix build`'s spelling.
///
/// GIVEN a check request that is a dry run
/// WHEN its argv is built
/// THEN the subcommand is `flake check`
/// AND the dry run is spelled `--no-build`
/// AND `--no-link`, which `nix flake check` does not accept, is absent
///
/// MEASURED on nix 2.34.7's own `--help` and exit codes, recorded in
/// `src/plan.rs`. Emitting `nix build`'s spelling here turns a plan into
/// an unrecognised-flag error.
#[test]
fn a_check_plan_uses_flake_checks_own_flag_spellings() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  let request = Request {
    flake_ref: "path:/tmp/flake".to_owned(),
    systems:   Systems::All,
    shape:     Shape::Check { overrides: vec![] },
    flags:     Flags {
      dry: true,
      ..Flags::submission()
    },
  };

  let argv = plan(&request, &tree).argv();

  assert_eq!(
    &argv[..3],
    ["flake", "check", "path:/tmp/flake"],
    "{argv:?}"
  );
  assert!(argv.iter().any(|a| a == "--no-build"), "{argv:?}");
  assert!(!argv.iter().any(|a| a == "--dry-run"), "{argv:?}");
  assert!(!argv.iter().any(|a| a == "--no-link"), "{argv:?}");
}

// ---------------------------------------------------------------------
// No IO
// ---------------------------------------------------------------------

/// Scenario: a tree that is not an object is refused, not guessed at.
///
/// GIVEN a `nix flake show --json` result that is not an object
/// WHEN it is read
/// THEN there is no tree
///
/// The only malformation this crate can detect without evaluating
/// anything, and the same one `xi-flake`'s show walk reports.
#[test]
fn a_tree_that_is_not_an_object_is_refused() {
  assert!(Tree::read(&Value::Null).is_none());
  assert!(Tree::read(&serde_json::json!([1, 2])).is_none());
  assert!(Tree::read(&serde_json::json!({})).is_some());
}

// ---------------------------------------------------------------------
// systemConfigs: nix will not force it, and it is realised bare
// ---------------------------------------------------------------------

/// Scenario: `systemConfigs` is unforceable, and carries no suffix.
///
/// GIVEN the verbatim `nix flake show --json` reply for a flake whose
/// `systemConfigs.default` is a plain `builtins.derivation`
/// WHEN the plan is resolved
/// THEN the category is reported unenumerated and never expected
/// AND its realisation suffix is empty rather than NixOS-shaped
///
/// Both halves are measured on bead `xi-9lgm`, and each contradicts
/// something this workspace asserted.
///
/// Nix reports the whole category as `{"type":"unknown"}` and never
/// recurses, because it is not a standard flake output. That is why
/// `flake-mirror`'s aggregate can depend on `systemConfigs.<name>`
/// (its arm landed in 1537fd0) while `expected` stays silent about
/// it: a real gap, pinned here so the next reader finds it stated
/// rather than inferred.
///
/// And `realisation_suffix` used to answer `.config.system.build.
/// toplevel` here, which THROWS: that attrset is EMPTY on
/// system-manager, and both `xi-deploy`'s discovery and `xi system
/// switch` already used the bare attribute.
#[test]
fn system_configs_is_unforceable_and_realised_bare() {
  // GIVEN the probe's reply, verbatim.
  let json = serde_json::json!({
    "packages": {
      "x86_64-linux": { "hello": { "name": "hello", "type": "derivation" } }
    },
    "systemConfigs": { "type": "unknown" }
  });
  let tree = Tree::read(&json).expect("the probe reply is an object");

  // WHEN
  let plan = plan(&everything(".", Systems::All), &tree);
  let Plan::Aggregate {
    ref unenumerated, ..
  } = plan
  else {
    panic!("--all resolves to the aggregate: {plan:#?}");
  };

  // THEN
  assert!(
    unenumerated
      .iter()
      .any(|u| u.path == "systemConfigs" && u.reason == Reason::NotForced),
    "nix left systemConfigs unforced and the walk did not say so: \
     {unenumerated:#?}"
  );

  let attrs = attributes(&plan);
  assert!(
    !attrs.iter().any(|a| a.starts_with("systemConfigs")),
    "systemConfigs was expected although nix never enumerated it: {attrs:#?}"
  );
  // The control: the walk did find something, so the assertion above
  // is not passing on an empty set.
  assert!(attrs.iter().any(|a| a == "packages.x86_64-linux.hello"));

  // AND
  assert_eq!(
    realisation_suffix(FlakeOutput::SystemConfigs),
    "",
    "a systemConfigs entry IS the derivation; config.system.build is empty on \
     system-manager, so any suffix here throws"
  );
  // The control for THAT: the NixOS-shaped categories still carry it.
  assert_eq!(
    realisation_suffix(FlakeOutput::NixosConfigurations),
    ".config.system.build.toplevel"
  );
}

// ---------------------------------------------------------------------
// The flake nix is aimed at is not the flake the plan is about
// ---------------------------------------------------------------------

/// Scenario: the aggregate's installable cannot tell two targets apart,
/// and `target` is the only thing that can.
///
/// GIVEN two unrelated flakes, each resolved to the aggregate
/// WHEN the two plans are compared
/// THEN they record different targets
/// AND the installable nix is handed is the same word for both
///
/// A guard for a crate that is not written yet, which is why it is
/// worded as the hazard rather than as a property. Bead `xi-7xin`: a Nix
/// fact is keyed on `locked.narHash` of a flake
/// (`crates/nix-facts/src/recipe.rs`, `Recipe::FlakeSource`), and under
/// the aggregate the flake nix is INVOKED on is xi's packaged wrapper,
/// whose hash ships inside xi and is identical on every project. A key
/// taken from what was submitted is therefore one key for every flake on
/// the machine, and the symptom is one project being served another's
/// answer rather than any kind of error.
///
/// `target` is the field that spans that gap, and it has no production
/// reader today, which is exactly why it needs a scenario: a tidying
/// pass deletes an unread field, and the bead that then has to key a
/// `FlakeSource` fact finds nothing left but the argv. Deleting it fails
/// this file to COMPILE, which is the loudest a guard gets.
///
/// LIMIT, because this file may not name `flake-mirror` (task 5.4): the
/// identical installable is `mirror_fragment`'s and not the real
/// mirror's. What makes the stand-in faithful is that the packaged
/// mirror is one store path per xi build, so it cannot vary with a
/// target it does not know about. The helper's own doc is where that
/// contract is argued.
#[test]
fn the_aggregates_installable_cannot_tell_two_targets_apart() {
  let json = fixture();
  let tree = Tree::read(&json).expect("the capture is an object");

  // GIVEN two unrelated projects.
  let first = plan(&everything("path:/tmp/project-a", Systems::All), &tree);
  let second = plan(&everything("path:/tmp/project-b", Systems::All), &tree);

  let Plan::Aggregate { target: ref a, .. } = first else {
    panic!("--all resolves to the aggregate, per task 2.13: {first:#?}");
  };
  let Plan::Aggregate { target: ref b, .. } = second else {
    panic!("--all resolves to the aggregate, per task 2.13: {second:#?}");
  };

  // THEN the plan keeps them apart.
  assert_eq!(a, "path:/tmp/project-a");
  assert_eq!(b, "path:/tmp/project-b");

  // AND what nix is aimed at does not. `argv[0]` is the subcommand and
  // `argv[1]` is the installable; the override and the flags follow it.
  let (one, two) = (first.argv(), second.argv());
  assert_eq!(one[0], "build", "{one:?}");
  assert_eq!(
    one[1], two[1],
    "the installable varied with the target, so the premise this guard exists \
     for has changed and `Recipe::FlakeSource`'s contract has to be re-read \
     before anything keys on it: {one:?} vs {two:?}"
  );
  assert!(
    !one[1].contains("project-a"),
    "the installable names the target after all: {one:?}"
  );
}
