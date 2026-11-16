//! `xi deploy --dry` as a `plan.dry`.
//!
//! The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-state/spec.md`.

use xi_deploy::{
  decision::{Decision, LocalReason, RefuseReason},
  plan::DeployPlan,
  plan_view::{Provenance, Source, spelling, view, would_refuse},
  push::args::{PushBackend, PushMode},
  unified_args::{DeployMechanism, DeployScope},
};
use xi_view::{Plain, Renderer as _};

fn provenance() -> Provenance {
  Provenance {
    scope:      Source::Flag("--scope"),
    mechanism:  Source::HostState,
    backend:    Source::Default,
    build_mode: Source::Default,
  }
}

fn plan(decision: Decision) -> DeployPlan {
  DeployPlan {
    scope: DeployScope::System,
    mechanism: Some(DeployMechanism::SystemManager),
    decision,
    backend: PushBackend::Auto,
    build_mode: PushMode::Closure,
  }
}

fn refusing() -> DeployPlan {
  plan(Decision::Refuse(RefuseReason::NotAdopted))
}

fn running() -> DeployPlan {
  plan(Decision::ActivateLocal(LocalReason::NothingToFanOutTo))
}

fn render(plan: &DeployPlan) -> String {
  Plain::bare().render_to_string(&view(plan, provenance()))
}

// ---------------------------------------------------------------------
// Requirement: A printed value is a value the operator could type
// ---------------------------------------------------------------------

/// Scenario: A resolved plan uses flag spellings.
///
/// "it reads `system-manager`, matching `--mechanism system-manager`.
/// AND today it reads `SystemManager`, a Rust enum variant rendered
/// through `Debug`." This is SC-ODS-018.
#[test]
fn a_resolved_plan_uses_flag_spellings() {
  let rendered = render(&running());

  assert!(
    rendered.contains("system-manager"),
    "the mechanism is spelled the way --mechanism spells it:\n{rendered}"
  );
  for variant in ["SystemManager", "System", "Closure", "NothingToFanOutTo"] {
    assert!(
      !rendered.contains(variant),
      "{variant} is a Rust spelling, not an operator's:\n{rendered}"
    );
  }
}

/// The spelling is clap's own, not a second table that could drift from
/// it. If a variant is renamed or added, this is the one place that
/// already knows.
#[test]
fn the_spelling_is_the_one_clap_parses() {
  assert_eq!(spelling(&DeployMechanism::SystemManager), "system-manager");
  assert_eq!(spelling(&DeployMechanism::Nixos), "nixos");
  assert_eq!(spelling(&DeployScope::System), "system");
  assert_eq!(spelling(&PushMode::Closure), "closure");
  assert_eq!(spelling(&PushMode::TargetPull), "target-pull");
}

/// Scenario: A refusal is stated as an outcome, not as a variant name.
///
/// "the first line states that it would refuse and why, in words. AND
/// today it reads `destination: refuse (NotAdopted)`."
#[test]
fn a_refusal_is_stated_as_an_outcome_not_a_variant_name() {
  let rendered = render(&refusing());

  assert!(
    !rendered.contains("NotAdopted"),
    "the reason must be in words:\n{rendered}"
  );
  assert!(
    rendered.contains("adopted no config remote"),
    "the refusal says why, in words:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Requirement: A dry run states its verdict first and its provenance always
// ---------------------------------------------------------------------

/// Scenario: The verdict precedes the detail.
///
/// "the refusal and its reason are the first line, because the rest is
/// moot."
#[test]
fn the_verdict_precedes_the_detail() {
  let rendered = render(&refusing());

  let verdict_at = rendered.find("would refuse").expect("the verdict");
  let first_row = rendered.find("scope").expect("the first row");
  assert!(
    verdict_at < first_row,
    "the verdict leads, because the rest is moot:\n{rendered}"
  );
}

/// Scenario: Every row names the rung that answered.
///
/// "each row carries the rung that supplied its value [...] so the
/// operator knows which file to edit."
#[test]
fn every_row_names_the_rung_that_answered() {
  let rendered = render(&running());

  let rows: Vec<&str> = rendered
    .lines()
    .filter(|line| {
      ["scope", "mechanism", "backend", "build strategy"]
        .iter()
        .any(|k| line.trim_start().starts_with(&format!("{k}:")))
    })
    .collect();

  assert_eq!(rows.len(), 4, "every resolved row is present:\n{rendered}");
  for row in rows {
    assert!(
      row.contains("from "),
      "a value with no provenance is a value nobody can change: {row:?}"
    );
  }
}

/// The rung is the one that actually answered, not a constant. A flag
/// and a host probe are different things to go and edit.
#[test]
fn the_rung_distinguishes_a_flag_from_a_probe() {
  let rendered = render(&running());

  let scope = rendered
    .lines()
    .find(|l| l.trim_start().starts_with("scope:"))
    .expect("the scope row");
  let mechanism = rendered
    .lines()
    .find(|l| l.trim_start().starts_with("mechanism:"))
    .expect("the mechanism row");

  assert!(scope.contains("--scope"), "got {scope:?}");
  assert!(mechanism.contains("host state"), "got {mechanism:?}");
}

// ---------------------------------------------------------------------
// Requirement: a dry run exits non-zero when the real run would refuse
// ---------------------------------------------------------------------

/// Scenario: A dry run exits non-zero when the real run would refuse.
///
/// "the exit code is non-zero, because a plan that cannot run is not a
/// successful outcome. AND today it exits 0." This is SC-ODS-022.
#[test]
fn a_dry_run_exits_non_zero_when_the_real_run_would_refuse() {
  assert!(would_refuse(&refusing()), "a refusal is a failure");
  assert!(
    view(&refusing(), provenance()).is_failure(),
    "and the view says so, which is what the caller exits on"
  );

  assert!(
    !would_refuse(&running()),
    "a runnable plan is not a failure"
  );
  assert!(!view(&running(), provenance()).is_failure());
}

/// The refusal carries the remedy that would make the plan runnable,
/// once, below the record rather than spliced into a row.
#[test]
fn a_refusal_carries_its_remedy() {
  let rendered = render(&refusing());
  assert_eq!(
    rendered.matches("--adopt").count(),
    1,
    "the remedy is printed once:\n{rendered}"
  );

  // And a runnable plan does not carry it at all.
  assert!(!render(&running()).contains("--adopt"));
}

// ---------------------------------------------------------------------
// Requirement: A user-facing failure never names xi's own source
// ---------------------------------------------------------------------

/// SC-ODS-015, on both branches.
#[test]
fn no_rendering_names_xis_own_source() {
  for plan in [running(), refusing()] {
    let rendered = render(&plan);
    assert!(!rendered.contains("crates/"), "{rendered}");
  }
}

/// A mechanism that host detection could not resolve is stated as such,
/// in words, rather than as `None` or an empty cell.
#[test]
fn an_undetected_mechanism_is_stated_in_words() {
  let mut plan = running();
  plan.mechanism = None;
  let rendered = render(&plan);

  assert!(rendered.contains("none detected"), "{rendered}");
  assert!(!rendered.contains("None"), "{rendered}");
}
