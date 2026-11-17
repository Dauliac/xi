//! Remedies, their applicability, and the one case where nix's own
//! advice is a silent no-op. Test names are the specification's scenario
//! sentences.
//!
//! Task 8.6 of `xi-output-design-system`, bead `xi-l5pq.9.6`. The
//! requirements under test live in the `xi-output-diagnostics` delta: "A
//! suggestion states its applicability" and "A gitignored file gets the
//! remedy that actually works".
//!
//! There is no vendored capture for the gitignore case, and none is
//! invented: the corpus in `tests/corpus/` holds what nix actually
//! printed, and a fabricated capture would be a preference with a
//! fixture attached. The diff these tests make is between the two cases
//! instead. Nix gives one piece of advice for a source file it cannot
//! find, "add it to git", which is right for an untracked file and does
//! nothing for an excluded one, so the model is asserted to produce the
//! plain form for exactly one of them.
//!
//! Gated on the default-on `plain` feature for the reason
//! `bdd_view_models.rs` is: `--no-default-features` must still build.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use xi_view::{
  Applicability,
  Failure,
  FailureKind,
  IgnoreRule,
  Layer,
  MissingSource,
  PathKind,
  Plain,
  Remedies,
  Remedy,
  Renderer,
  View,
};

/// The rendered bytes of a failure carrying `remedies`, in order.
fn rendered(remedies: Vec<Remedy>) -> String {
  let failure = remedies.into_iter().fold(
    Failure::new(Layer::Flake, FailureKind::Rejected, "source file missing"),
    Failure::remedying,
  );
  Plain::new().render_to_string(&View::failure(failure))
}

// ---------------------------------------------------------------------
// Requirement: A suggestion states its applicability
// ---------------------------------------------------------------------

#[test]
fn a_machine_applicable_fix_is_tagged() {
  // The specification's own example: a mechanical edit, such as an
  // option rename. One correct outcome, no judgement in it.
  let rename = Remedy::machine(
    "xi fix --rename services.foo=services.bar",
    "rename the option to the spelling this nixpkgs uses",
  );

  assert_eq!(rename.applicability, Applicability::Machine);
  assert!(rename.applicability.is_machine_applicable());

  // "names the command that would apply it": the tag is on the remedy's
  // own command, so what xi would run is the line the operator read.
  assert_eq!(
    rename.apply_command(),
    Some("xi fix --rename services.foo=services.bar"),
  );

  let bytes = rendered(vec![rename]);
  assert!(
    bytes.contains("[machine-applicable]"),
    "the badge is printed:\n{bytes}"
  );
  assert!(
    bytes.contains("xi fix --rename services.foo=services.bar"),
    "beside the command it would run:\n{bytes}"
  );
}

#[test]
fn a_non_applicable_suggestion_is_advice_only() {
  // Judgement, in both shapes the model has for it: unconditional
  // advice, and advice whose condition xi cannot evaluate.
  let advice = Remedy::always(
    "xi update",
    "refresh the inputs, if a newer revision is what you want",
  );
  let conditional = Remedy::when(
    "xi build --impure",
    "evaluate with the environment visible",
    "the derivation really does need the environment",
  );

  for suggestion in [&advice, &conditional] {
    assert!(!suggestion.applicability.is_machine_applicable());
    assert_eq!(
      suggestion.apply_command(),
      None,
      "no apply command is offered for {}",
      suggestion.command
    );
  }

  let bytes = rendered(vec![advice, conditional]);
  assert!(
    !bytes.contains("machine-applicable"),
    "no badge is printed:\n{bytes}"
  );
  // Still printed, though. "Advice only" is not "withheld".
  assert!(bytes.contains("xi update"), "{bytes}");
  assert!(bytes.contains("xi build --impure"), "{bytes}");
}

#[test]
fn only_the_machine_applicable_ones_are_offered_for_application() {
  // The model answers "what may be run", so three surfaces cannot hold
  // three opinions about which applicabilities they trust.
  let remedies: Remedies = [
    Remedy::always("xi update", "refresh the inputs"),
    Remedy::machine("xi fix --rename a=b", "rename the option"),
    Remedy::when("xi build --impure", "evaluate impurely", "you meant to"),
  ]
  .into_iter()
  .collect();

  let runnable: Vec<&str> = remedies
    .machine_applicable()
    .map(|remedy| remedy.command.as_str())
    .collect();
  assert_eq!(runnable, vec!["xi fix --rename a=b"]);

  // The rest are not dropped. They are printed and never run.
  assert_eq!(remedies.entries().len(), 3);
}

// ---------------------------------------------------------------------
// Requirement: A gitignored file gets the remedy that actually works
// ---------------------------------------------------------------------

#[test]
fn ignored_not_merely_untracked() {
  let rule = IgnoreRule::new(".gitignore", 12, "*.nix");
  let missing = MissingSource::ignored("modules/secret.nix", rule.clone());

  // The ignoring rule is named, as a place the operator can go and
  // edit rather than as "something in your .gitignore".
  assert_eq!(missing.rule(), Some(&rule));
  assert_eq!(rule.to_string(), ".gitignore:12: *.nix");

  let remedy = missing.remedy();

  // The remedy is the forcing form, not the plain form.
  assert_eq!(remedy.command, "git add --force ./modules/secret.nix");
  assert_ne!(
    remedy.command, "git add ./modules/secret.nix",
    "the plain form exits zero and stages nothing here"
  );

  // Overriding a rule somebody wrote is a judgement, so it is not
  // offered for automatic application.
  assert_eq!(remedy.apply_command(), None);

  let bytes = rendered(vec![remedy]);
  assert!(
    bytes.contains("--force"),
    "the forcing form is what gets printed:\n{bytes}"
  );
  assert!(
    bytes.contains(".gitignore:12: *.nix"),
    "the ignoring rule is named in the diagnostic:\n{bytes}"
  );
}

#[test]
fn the_untracked_case_still_gets_nixs_advice() {
  // The other half of the diff. Nix is right about an untracked file,
  // so the correction is to the ignored case only; a model that gave
  // both the forcing form would be a second wrong answer.
  let missing = MissingSource::untracked("modules/new.nix");

  assert_eq!(missing.rule(), None);
  assert!(!missing.is_ignored());

  let remedy = missing.remedy();
  assert_eq!(remedy.command, "git add ./modules/new.nix");
  assert!(
    !remedy.command.contains("--force"),
    "nothing is being overridden"
  );
  assert_eq!(remedy.apply_command(), Some("git add ./modules/new.nix"));
}

#[test]
fn no_shape_of_ignored_file_gets_the_plain_add() {
  // The derivation is the guarantee: there is no constructor taking a
  // command, so this holds for every path and every rule rather than
  // for the one spelled in the test above.
  let cases = [
    ("secret.nix", IgnoreRule::new(".gitignore", 1, "secret.nix")),
    (
      "./deep/nested/key.nix",
      IgnoreRule::new(".git/info/exclude", 40, "*key*"),
    ),
    (
      "with space.nix",
      IgnoreRule::new("modules/.gitignore", 7, "with*"),
    ),
  ];

  for (path, rule) in cases {
    let missing = MissingSource::ignored(path, rule.clone());
    let remedy = missing.remedy();
    let spelled = missing.path().spelled();

    assert_ne!(
      remedy.command,
      format!("git add {spelled}"),
      "the no-op is never the remedy"
    );
    assert_eq!(remedy.command, format!("git add --force {spelled}"));
    assert!(
      remedy.what.contains(&rule.to_string()),
      "the rule travels with the remedy: {}",
      remedy.what
    );
  }
}

#[test]
fn the_rule_is_what_distinguishes_the_two_cases() {
  // Same file, two facts about it, two remedies. If the discriminator
  // were anything other than the rule, these would agree.
  let untracked = MissingSource::untracked("modules/thing.nix");
  let ignored = MissingSource::ignored(
    "modules/thing.nix",
    IgnoreRule::new(".gitignore", 3, "modules/*"),
  );

  assert_eq!(untracked.path(), ignored.path());
  assert_ne!(untracked.remedy().command, ignored.remedy().command);
  assert_ne!(
    untracked.remedy().applicability,
    ignored.remedy().applicability
  );
}

// ---------------------------------------------------------------------
// The leading `./` is the working tree's one rooting claim, and git
// takes it. A path arriving with the claim already on it must not grow
// a second one.
// ---------------------------------------------------------------------

#[test]
fn the_advice_is_spelled_in_exactly_one_place() {
  // The defect this task exists to remove is nix's advice being right
  // in one case and a no-op in the other. A second `git add` spelled
  // somewhere else in this crate is how that comes back, so the
  // derivation is asserted to be the only one.
  let semantics =
    std::fs::read_to_string(crate_root().join("src").join("semantics.rs"))
      .expect("this crate has its vocabulary module");

  let built = semantics.matches("format!(\"git add").count();
  let forcing = semantics.matches("format!(\"git add --force").count();
  assert_eq!(built, 2, "the advice is built in two places and no more");
  assert_eq!(forcing, 1, "and exactly one of them is the forcing form");

  for module in ["failure.rs", "components.rs", "renderers.rs", "views.rs"] {
    let text = std::fs::read_to_string(crate_root().join("src").join(module))
      .unwrap_or_else(|e| panic!("{module} is readable: {e}"));
    assert!(
      !text.contains("git add"),
      "{module} spells the advice a second time"
    );
  }
}

fn crate_root() -> std::path::PathBuf {
  std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn a_missing_source_is_always_a_working_tree_path() {
  for spelling in ["modules/a.nix", "./modules/a.nix", "././modules/a.nix"] {
    let missing = MissingSource::untracked(spelling);
    assert_eq!(missing.path().kind(), &PathKind::Worktree);
    assert_eq!(missing.path().spelled(), "./modules/a.nix");
    assert_eq!(missing.remedy().command, "git add ./modules/a.nix");
  }

  // The kind is settled by the constructor in both cases, so a renderer
  // never gets a store-kinded path out of a missing source and cannot
  // spell one with store ink.
  let ignored = MissingSource::ignored(
    "modules/a.nix",
    IgnoreRule::new(".gitignore", 1, "*.nix"),
  );
  assert_eq!(ignored.path().kind(), &PathKind::Worktree);
}
