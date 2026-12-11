//! `xi doctor` as a `doctor.report`.
//!
//! The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-state/spec.md`.
//!
//! The fixture is the measured one: seven stale inputs, because that is
//! what `xi doctor` found on the xi flake when `cli_probe.sh` captured
//! `crates/xi/tests/corpus/doctor.out`, and seven is the number in the
//! requirement ("Seven stale inputs produce one remedy").

use xi_flake::{
  doctor::{CheckResult, CheckStatus},
  doctor_view::{remedy_for, view},
};
use xi_view::{Plain, Renderer as _};

/// The seven stale inputs the capture carried, by name.
const STALE: [&str; 7] = [
  "crane",
  "flake-parts",
  "import-tree",
  "nix-auth",
  "nix-lib",
  "nixpkgs",
  "treefmt-nix",
];

fn stale(name: &str, days: u64) -> CheckResult {
  CheckResult {
    code:   "input-freshness",
    name:   "Input freshness",
    status: CheckStatus::Warn(format!(
      "input '{name}' is {days} days old (threshold: 30)"
    )),
  }
}

fn dirty_tree() -> CheckResult {
  CheckResult {
    code:   "dirty-tree",
    name:   "Dirty tree",
    status: CheckStatus::Fail("the flake's git tree is dirty".to_owned()),
  }
}

fn formatter_ok() -> CheckResult {
  CheckResult {
    code:   "formatter",
    name:   "Formatter",
    status: CheckStatus::Ok("declared".to_owned()),
  }
}

/// The capture's shape: seven stale inputs, one failure, one pass.
fn measured() -> Vec<CheckResult> {
  let mut results = vec![formatter_ok()];
  for (i, name) in STALE.iter().enumerate() {
    results.push(stale(name, 100 + i as u64));
  }
  results.push(dirty_tree());
  results
}

fn render(results: &[CheckResult]) -> String {
  Plain::bare().render_to_string(&view(".", results))
}

// ---------------------------------------------------------------------
// Requirement: A remedy belongs to the finding, not to the row
// ---------------------------------------------------------------------

/// Scenario: Seven stale inputs produce one remedy.
///
/// "the finding is one row, the seven instances fold beneath it, and
/// `xi update` is printed exactly once. AND today the remedy is printed
/// seven times, once per input." This is SC-ODS-017.
#[test]
fn seven_stale_inputs_produce_one_remedy() {
  let rendered = render(&measured());

  assert_eq!(
    rendered.matches("xi update").count(),
    1,
    "a remedy belongs to the finding, not the row:\n{rendered}"
  );
}

/// The other half of the same scenario: the seven are one finding, not
/// seven. A remedy printed once over seven separate findings would pass
/// the count assertion above while losing the fold entirely.
#[test]
fn the_seven_instances_fold_under_one_finding() {
  let rendered = render(&measured());

  assert_eq!(
    rendered.matches("input-freshness").count(),
    1,
    "the seven stale inputs are one finding:\n{rendered}"
  );

  // Every input is still named: folding is not dropping.
  let shown = STALE
    .iter()
    .filter(|name| rendered.contains(&format!("input '{name}'")))
    .count();
  let elided = 7 - shown;
  assert!(shown > 0, "the instances survived:\n{rendered}");
  assert!(
    rendered.contains(&format!("... {elided} more")),
    "the {elided} folded instances must be counted, not dropped:\n{rendered}"
  );
}

/// Scenario: Instances are folded, never silently dropped.
///
/// "the omitted count is stated, because a silent cap is forbidden
/// everywhere in this design".
#[test]
fn instances_are_folded_never_silently_dropped() {
  let rendered = render(&measured());

  // The component's own threshold decides how many show; what is
  // asserted is that whatever it hides, it counts.
  let shown = rendered.matches("input '").count();
  assert!(shown < 7, "the fixture must exceed the fold limit");
  assert!(
    rendered.contains(&format!("... {} more", 7 - shown)),
    "the omitted count must be stated:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Ordering and the tally
// ---------------------------------------------------------------------

/// Worst first, tally last, per task 2.2.
#[test]
fn findings_are_worst_first_and_the_tally_is_last() {
  let rendered = render(&measured());

  let fail_at = rendered.find("dirty-tree").expect("the failure");
  let warn_at = rendered.find("input-freshness").expect("the warning");
  let ok_at = rendered.find("formatter").expect("the pass");
  assert!(
    fail_at < warn_at && warn_at < ok_at,
    "worst first, and the pass last:\n{rendered}"
  );

  let summary_at = rendered.find("summary:").expect("the tally");
  assert!(
    summary_at > ok_at,
    "the tally comes after the findings:\n{rendered}"
  );
  assert!(
    rendered.contains("1 failing"),
    "the tally carries every severity:\n{rendered}"
  );
  assert!(rendered.contains("7 warnings"), "{rendered}");
  assert!(rendered.contains("1 passing"), "{rendered}");
}

/// A failing check is still a non-zero exit, and the view is what says
/// so - `run` no longer keeps a second count that could disagree with
/// the tally the operator reads.
#[test]
fn a_failing_check_is_a_failing_view() {
  assert!(view(".", &measured()).is_failure());
  assert!(
    !view(".", &[formatter_ok()]).is_failure(),
    "a clean flake is not a failure"
  );
}

// ---------------------------------------------------------------------
// Requirement: A user-facing failure never names xi's own source
// ---------------------------------------------------------------------

/// SC-ODS-015. `corpus/doctor.err` leaked
/// `crates/xi-flake/src/doctor.rs:1504`; the model has nowhere to put
/// one.
#[test]
fn no_rendering_names_xis_own_source() {
  let rendered = render(&measured());
  assert!(
    !rendered.contains("crates/"),
    "a user-facing surface must not name xi's own source:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// The remedy table
// ---------------------------------------------------------------------

/// The remedy is keyed on the stable `[doctor.rules]` code, so a
/// reworded message cannot silently drop it.
#[test]
fn the_remedy_is_keyed_on_the_check_code() {
  assert!(remedy_for("input-freshness").is_some());
  assert!(remedy_for("dirty-tree").is_none());
  assert!(remedy_for("no-such-check").is_none());

  // The spelling is the one an operator types.
  let remedy = remedy_for("input-freshness").expect("the freshness remedy");
  assert_eq!(remedy.command, "xi update");
}

/// The regression that made this port necessary: the remedy must not be
/// a sentence inside an instance's message, because seven instances
/// then carry seven copies of it and no fold can remove them.
#[test]
fn no_instance_message_carries_its_own_remedy() {
  let rendered = render(&measured());

  for line in rendered
    .lines()
    .filter(|l| l.trim_start().starts_with("- "))
  {
    assert!(
      !line.contains("xi update"),
      "an instance must not carry the remedy: {line:?}"
    );
  }
}
