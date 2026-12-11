//! Real captures, rendered through this crate rather than described.
//!
//! Each scenario takes one of the vendored `xi` captures, builds the
//! view model that *should* have produced it, renders it with [`Line`],
//! and asserts two things: that every semantic fact the capture carried
//! survives, and that the specific defect the capture demonstrates is
//! gone.
//!
//! The captures themselves are read only to pin what the defect was.
//! They are output from before this change, so a test that asserted the
//! rendering *matched* one would be pinning the bug.
//!
//! # Why these files are copies
//!
//! They are vendored from `crates/xi-view/tests/corpus/`, which
//! vendored them from `lab/nix-error-dx/`. `lab/` is untracked and
//! outside the nix build's source fileset; a crate reading a sibling
//! crate's `tests/` directory is reading a stub inside
//! `nix flake check`. Both failure modes are silent, and both have
//! happened in this change.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

use xi_design_component::Line;
use xi_design_semantic::{AmbiguousPolicy, Measure, columns};
use xi_view::{
  Absence,
  Block,
  HealthCheck,
  Inventory,
  InventoryGroup,
  InventoryItem,
  KeyVal,
  Note,
  Observation,
  Outcome,
  PlanRow,
  Remedy,
  Renderer,
  Report,
  ResolvedPlan,
  Rung,
  Spelling,
  Subject,
  SubjectKind,
  Value,
  Verdict,
  View,
  ViewName,
};

fn capture(name: &str) -> String {
  fs::read_to_string(
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .join("tests/corpus")
      .join(name),
  )
  .unwrap_or_else(|_| panic!("corpus capture {name} is present"))
}

fn render(name: ViewName, report: Report) -> String {
  Line::plain().render_to_string(&View::report(name, report))
}

/// Scenario: `xi develop status`'s labels all align.
///
/// The capture has five of six aligned: `last eval:` is one column
/// wider than the rest and pushes nothing, so its value starts one
/// column late. A block that computes its column from its own widest
/// key cannot do that.
#[test]
fn develop_status_aligns_every_label() {
  let before = capture("develop-status.out");
  assert!(
    before.contains("last eval:"),
    "the capture has the long label"
  );

  let report = Report::new().with(Block::KeyVal(
    KeyVal::new()
      .with("flake id", Value::text("b2a8fbd3bbd7fd0d"))
      .with("session", Value::State {
        outcome: Outcome::Warn,
        text:    "not active".to_owned(),
      })
      .with("daemon", Value::State {
        outcome: Outcome::Warn,
        text:    "not running".to_owned(),
      })
      .with(
        "last eval",
        Value::Absent(Absence::new("nothing evaluated yet")),
      )
      .with("watched", Value::Count {
        n:    7,
        unit: "files".to_owned(),
      })
      .with("queue", Value::Count {
        n:    3,
        unit: "pending pushes".to_owned(),
      }),
  ));
  let bytes = render(ViewName::StatusReport, report);

  let value_columns: Vec<usize> = bytes
    .lines()
    .filter(|line| line.contains(':'))
    .map(|line| {
      let after_colon = line.find(':').expect("a label") + 1;
      let rest = &line[after_colon..];
      after_colon + (rest.len() - rest.trim_start().len())
    })
    .collect();
  assert_eq!(value_columns.len(), 6, "{bytes}");
  assert!(
    value_columns.windows(2).all(|pair| pair[0] == pair[1]),
    "six of six, not five: {value_columns:?}\n{bytes}"
  );
}

/// Scenario: `xi home status`'s 138-column warning is wrapped.
#[test]
fn home_status_wraps_its_warning() {
  let before = capture("home-status.out");
  let widest = before
    .lines()
    .map(|line| columns(line, AmbiguousPolicy::OneCell))
    .max()
    .expect("the capture has lines");
  assert!(widest > 130, "the capture really does run wide: {widest}");

  let warning = "home-manager-juliendauliac.service embeds this scope's \
                 activation; a standalone `xi deploy --scope user` here runs \
                 independently of it";
  let bytes = render(
    ViewName::StatusReport,
    Report::new()
      .about(Subject::new(SubjectKind::Scope, "user"))
      .noting(Note::new(Outcome::Warn, warning)),
  );
  for line in bytes.lines() {
    assert!(
      columns(line, AmbiguousPolicy::OneCell)
        <= usize::from(Measure::PROSE.get()),
      "{line:?} is wider than the prose measure"
    );
  }
  // Nothing was lost in the wrapping.
  let joined: String = bytes
    .lines()
    .skip(1)
    .map(str::trim)
    .collect::<Vec<_>>()
    .join(" ");
  assert!(joined.ends_with("independently of it"), "{bytes}");
}

/// Scenario: `xi deploy -n`'s plan stops printing `Debug` output
/// (SC-ODS-018) and gains a provenance column.
///
/// The capture's five rows are `System`, `SystemManager`,
/// `refuse (NotAdopted)`, `auto` and `Closure`: three variant names, no
/// provenance anywhere, and a refusal that exits zero.
#[test]
fn deploy_plan_stops_printing_variant_names() {
  let before = capture("deploy-plan.out");
  for variant in ["System", "SystemManager", "NotAdopted", "Closure"] {
    assert!(
      before.contains(variant),
      "the capture really does print `{variant}`"
    );
    // And the facade refuses to carry it, which is why the rendering
    // below cannot reproduce it.
    assert!(
      Spelling::new(variant).is_err(),
      "`{variant}` is a variant name and not a spelling"
    );
  }

  let plan = ResolvedPlan {
    verdict: Verdict::would_refuse("refuse: this scope has not been adopted"),
    rows:    vec![
      PlanRow::new(
        "scope",
        Spelling::new("system").unwrap(),
        Rung::named("--scope"),
      ),
      PlanRow::new(
        "mechanism",
        Spelling::new("system-manager").unwrap(),
        Rung::from_file("project config", "etc/config.toml"),
      ),
      PlanRow::new(
        "build strategy",
        Spelling::new("closure").unwrap(),
        Rung::named("default"),
      ),
    ],
  };
  let report = Report::new().with(Block::ResolvedPlan(plan));

  // SC-ODS-022: a plan that would refuse exits non-zero.
  assert!(report.is_failure(), "a refusal is a failure");

  let bytes = render(ViewName::PlanDry, report);
  for variant in ["SystemManager", "NotAdopted", "Closure"] {
    assert!(!bytes.contains(variant), "{variant} survived: {bytes}");
  }
  assert_eq!(
    bytes.lines().filter(|l| l.contains("from ")).count(),
    3,
    "every row carries provenance: {bytes}"
  );
}

/// Scenario: `xi test --list` keeps its empty group.
///
/// The capture prints `runTests (0 tests)` and then nothing, which is
/// right; what it does not do is say so in words. An empty group that
/// is merely counted reads as a group whose members were dropped.
#[test]
fn test_list_states_its_empty_group() {
  let before = capture("test-list.out");
  assert!(
    before.contains("(0 tests)"),
    "the capture has an empty group"
  );

  let inventory = Inventory::new(vec![
    InventoryGroup::new("runTests", "tests", vec![]),
    InventoryGroup::capped(
      "checks",
      "checks",
      (0..11)
        .map(|n| InventoryItem::bare(format!("check-{n}")))
        .collect(),
    ),
  ]);
  let report = Report::new().with(Block::Inventory(inventory));
  assert!(!report.is_failure(), "an empty inventory exits zero");

  let bytes = render(ViewName::InventoryList, report);
  assert!(bytes.contains("runTests (0 tests)"), "{bytes}");
  assert!(bytes.contains("none"), "the emptiness is stated: {bytes}");
  assert!(bytes.contains("checks (11 checks)"), "{bytes}");
  assert!(
    bytes.contains("1 items elided"),
    "the cap is stated: {bytes}"
  );
}

/// Scenario: a failure report never prints a path into xi's own crates
/// (SC-ODS-015).
///
/// The capture ends with `Location: crates/xi-vm/src/manifest.rs:106`,
/// which is where `xi` is, not where the operator's problem is. There
/// is no field in the view model that path could be put in: a
/// `Location` carries a `PathRef`, and a renderer draws what it is
/// given.
#[test]
fn a_failure_never_locates_xis_own_source() {
  let before = capture("vm-list.err");
  assert!(
    before.contains("crates/xi-vm/src/manifest.rs"),
    "the capture really does print xi's own source"
  );

  let report = Report::new()
    .noting(Note::new(
      Outcome::Fail,
      "flake 'git+file:///home/j/xi' does not provide attribute \
       'packages.x86_64-linux.xi-vm-manifest'",
    ))
    .remedying(Remedy::always(
      "xi vm list --all",
      "list every VM the flake declares",
    ));
  let bytes = render(ViewName::ReportFailure, report);

  assert!(report_is_failure(&bytes), "{bytes}");
  for fragment in ["crates/xi-", "src/manifest.rs", "Location:"] {
    assert!(!bytes.contains(fragment), "{fragment} survived: {bytes}");
  }
}

fn report_is_failure(bytes: &str) -> bool {
  bytes.contains("fail")
}

/// Scenario: `xi doctor` says `xi update` once (SC-ODS-017).
///
/// The capture says it seven times, once per stale input.
#[test]
fn doctor_says_its_remedy_once() {
  let before = capture("doctor.out");
  assert!(
    before.matches("xi update").count() > 1,
    "the capture really does repeat the remedy"
  );

  let remedy = Remedy::always("xi update", "refresh the flake inputs");
  let observations = (0..7).map(|n| {
    Observation::new(
      "input-freshness",
      "flake inputs are stale",
      Outcome::Warn,
      format!("input-{n} is 94 days old"),
    )
    .with_remedy(remedy.clone())
  });
  let bytes = render(
    ViewName::DoctorReport,
    Report::new().with(Block::HealthCheck(HealthCheck::folded(observations))),
  );
  assert_eq!(bytes.matches("xi update").count(), 1, "{bytes}");
}
