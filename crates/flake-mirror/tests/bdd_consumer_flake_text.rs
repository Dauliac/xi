//! The consumer flake, and what is generated into it.
//!
//! # What these scenarios can and cannot see
//!
//! They read text. They do NOT evaluate it, and no test in this crate
//! does, because evaluating it needs Nix and a store and this crate is
//! the one in `design.md`'s table whose whole claim is "testable without
//! Nix and a store: asserts generated text and argv".
//!
//! So the evaluation was done by hand, once, and the result is recorded
//! here rather than asserted. MEASURED on nix 2.34.7, generating the
//! mirror and evaluating `packages.x86_64-linux.default.drvPath` against
//! a fixture flake declaring every category below plus `legacyPackages`,
//! `overlays`, `nixosModules`, `templates`, `lib` and a SECOND
//! `nixosConfigurations` entry whose toplevel is `aarch64-darwin`:
//!
//! - the aggregate came out with EIGHT `inputDrvs`: two packages, a devShell, a
//!   check, the formatter, the app's `program`, the native
//!   `nixosConfigurations` toplevel and the `homeConfigurations` activation
//!   package
//! - `legacyPackages.x86_64-linux.enormous` was NOT among them, which is the
//!   trap `generate::buildable` exists to avoid
//! - the foreign-system `nixosConfigurations` entry was NOT among them, which
//!   is the flat-category filter in `mirror.nix` working
//! - the mirror directory still held `flake.nix` and nothing else afterwards,
//!   so no lock file was written - the measurement `design.md` made on Lix
//!   2.95.2, reproduced on CPython-free nix
//! - the same evaluation from a read-only `nix store add-path` root gave the
//!   IDENTICAL derivation, and printed `warning: not writing modified lock file
//!   of flake 'path:/nix/store/…'`, which is the line task 5.5 filters
//!
//! Anyone changing `mirror.nix` should run that again. The scenarios
//! below are what catches the cheaper mistakes on the way there.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use flake_mirror::{
  Depth,
  Mirror,
  generate::{SKELETON, SPLICE_POINT, SYSTEMS, buildable, categories},
};
use nix_flake_output::FlakeOutput;

/// The generated flake, which is what a prepared mirror writes.
fn generated() -> String {
  Mirror::generated().flake_nix().to_owned()
}

#[test]
fn the_skeleton_holds_the_splice_point_exactly_once() {
  assert_eq!(
    SKELETON.matches(SPLICE_POINT).count(),
    1,
    "`generate.rs` asserts this at COMPILE time as well, and the duplication \
     is deliberate: the const assert fails the build for a developer, this \
     fails with a name a reader of the test output can act on"
  );
}

#[test]
fn the_generated_flake_holds_no_splice_point_any_more() {
  assert!(
    !generated().contains(SPLICE_POINT),
    "an un-spliced mirror is the silent failure: it parses, it evaluates, it \
     builds, and it depends on nothing at all"
  );
}

#[test]
fn the_generated_flake_declares_the_one_input_the_argv_overrides() {
  assert!(
    generated().contains("inputs.flake = { };"),
    "the argv contract aims `--override-input flake <target>` at this \
     declaration; neither half is any use without the other"
  );
}

#[test]
fn the_generated_flake_declares_no_input_with_a_url() {
  let text = generated();

  assert!(
    !text.contains("url ="),
    "MEASURED in `design.md`: an input declared with no url at all makes nix \
     write no lock file, and that absence is what lets the mirror live in a \
     read-only store path. One url and all of it comes back - a lock, a \
     writable directory, and staleness to track"
  );
  assert_eq!(
    text.matches("inputs.").count(),
    1,
    "ONE input declaration, and the scenario above says which. `nixpkgs` is \
     the one this flake would obviously want, for `runCommand`; the aggregate \
     is written against `derivation` and `builtins` so that it does not need \
     one"
  );
  assert!(!text.contains("inputs.nixpkgs"));
}

#[test]
fn the_generated_flake_builds_the_attribute_the_argv_aims_at() {
  assert!(
    generated().contains("${system}.default = aggregate system;"),
    "`#default` resolves through `packages.<currentSystem>`, so the mirror \
     has to put it there"
  );
}

#[test]
fn every_system_xi_builds_for_reaches_the_generated_text() {
  let text = generated();

  for system in SYSTEMS {
    assert!(
      text.contains(&format!("\"{system}\"")),
      "{system} is missing, so `#default` would not resolve for anyone on it"
    );
  }
  assert_eq!(SYSTEMS.len(), 4);
}

#[test]
fn a_buildable_category_reaches_the_generated_list() {
  let text = generated();

  for output in [
    FlakeOutput::Packages,
    FlakeOutput::DevShells,
    FlakeOutput::Checks,
    FlakeOutput::Apps,
    FlakeOutput::Formatter,
    FlakeOutput::NixosConfigurations,
    FlakeOutput::DarwinConfigurations,
    FlakeOutput::HomeConfigurations,
  ] {
    assert!(
      buildable(output).is_some(),
      "{output} is buildable and the mapping says otherwise"
    );
    assert!(
      text.contains(&format!("name = \"{output}\";")),
      "{output} is buildable and the generated list does not name it"
    );
  }
}

#[test]
fn legacy_packages_is_not_in_the_generated_list() {
  // THE scenario this file exists for. `legacyPackages`'s inferred kind
  // is `Derivation`, so every rule derived from the KIND includes it,
  // and `legacyPackages.<system>` is nixpkgs: an aggregate over its
  // entries submits a hundred thousand derivations for a user who typed
  // `xi ci`.
  assert_eq!(
    FlakeOutput::LegacyPackages.inferred_kind(),
    Some(nix_flake_output::FlakeOutputKind::Derivation),
    "if this ever stops being `Derivation`, the comment above and the \
     exhaustive match it justifies both need rereading"
  );
  assert!(buildable(FlakeOutput::LegacyPackages).is_none());
  assert!(
    !generated().contains("name = \"legacyPackages\";"),
    "and the generated text is where it would do the damage"
  );
}

#[test]
fn a_category_with_nothing_to_build_is_not_in_the_generated_list() {
  let text = generated();

  for output in [
    FlakeOutput::Overlays,
    FlakeOutput::NixosModules,
    FlakeOutput::HomeModules,
    FlakeOutput::DarwinModules,
    FlakeOutput::Templates,
    FlakeOutput::Lib,
    // Moved here from the unmeasured list on measurement:
    // `diskoConfigurations.<name>` is a disko module, an attrset whose
    // keys are `[ "disko" ]`, with no derivation beneath it.
    FlakeOutput::DiskoConfigurations,
  ] {
    assert!(
      buildable(output).is_none(),
      "an overlay is a function, a module is options, a template is a \
       directory and `lib` is values: {output} has no derivation in it"
    );
    assert!(!text.contains(&format!("name = \"{output}\";")), "{output}");
  }
}

/// Scenario: a category whose shape is unmeasured stays out.
///
/// This list shrank twice on measurement, for two different reasons:
///
/// * `DiskoConfigurations` left because it is a disko MODULE, so it belongs
///   with the overlays and modules above rather than here.
/// * `SystemConfigs` left because it was never actually unmeasured.
///   `crates/xi-deploy/src/push/discover.rs` and `crates/xi/src/system/mod.rs`
///   both already treated `systemConfigs.<name>` as the toplevel derivation;
///   only this crate called it unknown. Real-flake evaluation agreed with them.
///
/// The message no longer claims a wrong path "throws inside the
/// aggregate". `mirror.nix`'s `reach` guards every hop with
/// `isAttrs value && value ? ${attr}`, so a wrong path yields the empty
/// list and the output is SKIPPED. That is the honest hazard, and it is
/// quieter: a category listed here that silently contributes nothing.
#[test]
fn a_category_whose_shape_is_unmeasured_is_left_out_rather_than_guessed() {
  for output in [FlakeOutput::Deploy, FlakeOutput::ColmenaHive] {
    assert!(
      buildable(output).is_none(),
      "{output}'s shape is not settled, and a wrong attribute path here is \
       SKIPPED rather than fatal, so the failure mode is a category that is \
       listed and contributes nothing. `deploy` additionally cannot be \
       expressed at all: `nodes.<n>.profiles.<p>.path` needs two dynamic \
       levels and `Depth::Set` gives one"
    );
  }
}

/// Scenario: the category measurement promoted reaches the generated
/// text.
///
/// The other half of the scenario above, and the half that would
/// otherwise rot. Moving a category out of the unmeasured list is only
/// half a change: if it never reached the generated Nix, the aggregate
/// would still not fold it in and the move would be cosmetic.
#[test]
fn a_category_promoted_on_measurement_reaches_the_generated_text() {
  let text = generated();

  assert!(
    buildable(FlakeOutput::SystemConfigs).is_some(),
    "systemConfigs was promoted on measurement; see `buildable`'s own comment \
     for the evidence, including the two xi call sites that already knew the \
     answer"
  );
  assert!(
    text.contains(&format!("name = \"{}\";", FlakeOutput::SystemConfigs)),
    "promoted but absent from the generated block, so the aggregate would \
     still never build it"
  );
}

#[test]
fn whether_a_category_is_per_system_comes_from_the_taxonomy() {
  for category in categories() {
    assert_eq!(
      category.per_system(),
      category.output.is_per_system(),
      "{} must not carry a second opinion about nesting; the taxonomy is the \
       one source and this crate reads it",
      category.name()
    );
  }
}

#[test]
fn the_formatter_is_the_one_category_that_is_an_entry_and_not_a_set() {
  let entries: Vec<_> = categories()
    .into_iter()
    .filter(|category| category.depth == Depth::Entry)
    .map(flake_mirror::Category::name)
    .collect();

  assert_eq!(
    entries,
    vec!["formatter"],
    "`formatter.<system>` IS the derivation; every other category has a set \
     of entries under that level. This is the one thing the taxonomy does not \
     know and the generator has to supply"
  );
}

#[test]
fn a_configuration_carries_the_path_from_an_entry_to_a_derivation() {
  let reach = |output| buildable(output).map(|category| category.path.to_vec());
  let toplevel = vec!["config", "system", "build", "toplevel"];

  assert_eq!(
    reach(FlakeOutput::NixosConfigurations),
    Some(toplevel.clone())
  );
  assert_eq!(reach(FlakeOutput::DarwinConfigurations), Some(toplevel));
  assert_eq!(
    reach(FlakeOutput::HomeConfigurations),
    Some(vec!["activationPackage"]),
    "home-manager's entry point is its own, and conflating the two would \
     throw inside the aggregate rather than skip an output"
  );
  assert_eq!(
    reach(FlakeOutput::Apps),
    Some(vec!["program"]),
    "`program` is a STRING, and that is enough: it is a string with context, \
     and context is the dependency edge"
  );
  assert_eq!(
    reach(FlakeOutput::Packages),
    Some(Vec::new()),
    "a package entry is already the derivation"
  );
}

#[test]
fn the_generated_list_follows_the_taxonomys_own_display_order() {
  let generated_order: Vec<_> =
    categories().into_iter().map(|c| c.output).collect();
  let taxonomy_order: Vec<_> = FlakeOutput::DISPLAY_ORDER
    .iter()
    .copied()
    .filter(|output| buildable(*output).is_some())
    .collect();

  assert_eq!(
    generated_order, taxonomy_order,
    "the order is the taxonomy's so that this crate has no list of its own to \
     drift, and so that a category added there appears here without an edit"
  );
}

#[test]
fn the_generated_text_names_every_buildable_category_and_no_other() {
  let text = generated();
  // Matched at the generated block's own indentation rather than
  // anywhere, because the skeleton has a `name = "flake-mirror";` of its
  // own on the aggregate derivation and that one is not a category.
  let named = text.matches("            name = \"").count();

  assert_eq!(
    named,
    categories().len(),
    "one category record per buildable category and not one more: {text}"
  );
}

/// The aggregate's name is the one `xi-timings` refuses to file.
///
/// The aggregate is built like any other node, so it reaches the
/// duration history as a build of its own, and `XI_AGGREGATE` in
/// `crates/xi-timings/src/key.rs` is a second copy of this string that
/// drops it. The copy is not avoidable: that crate's manifest gate
/// allows `xi-view` and nothing else in any table, and this crate's gate
/// forbids everything spelled `xi-*`, so neither can read the other's
/// constant. This assertion is what makes a rename here fail loudly
/// instead of going quiet there.
#[test]
fn the_aggregate_is_named_what_xi_timings_refuses_to_file() {
  assert!(
    SKELETON.contains("name = \"flake-mirror\";"),
    "renaming the aggregate means renaming `XI_AGGREGATE` in \
     `crates/xi-timings/src/key.rs` in the same commit, or xi's own \
     scaffolding starts accumulating a timing history"
  );
}
