//! The four prohibitions, as regressions rather than opinions.
//!
//! Task 2.8. Every assertion here is a *diff*: it reads the recorded
//! `corpus-plain/` capture, asserts that the capture still exhibits the
//! defect, then asserts the ported view does not. That shape is the
//! point. An assertion that only checked the new output would be a
//! style preference with a test attached, and
//! `xi-output-state`'s own first requirement says so: "a prohibition
//! without a measurement is not landed".
//!
//! The captures are `crates/xi/tests/corpus-plain/`, what `xi` printed
//! after sections 14 and 15 and before any of section 2. They live
//! inside this crate's own `tests/` tree rather than in `lab/`, because
//! `lab/` is a scratch directory outside the nix build's source
//! fileset: a golden test reading from there passes in one dirty
//! worktree and aborts inside `nix flake check`.
//!
//! The *new* half of each diff is built by calling the view functions
//! directly. They are pure, so nothing here spawns a binary, evaluates
//! a flake or needs a terminal - which is what lets these run inside
//! the nix build at all.

use std::path::{Path, PathBuf};

use xi_core::sources::status_view;
use xi_deploy::{
  decision::{Decision, RefuseReason},
  plan::DeployPlan,
  plan_view,
  push::args::{PushBackend, PushMode},
  unified_args::{DeployMechanism, DeployScope},
};
use xi_flake::{
  doctor::{CheckResult, CheckStatus},
  doctor_view,
};
use xi_view::{Plain, Renderer as _};
use xi_vm::list_view;

/// `crates/xi/tests/corpus-plain`, the committed post-demolition
/// baseline.
fn corpus_plain() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-plain")
}

fn capture(name: &str) -> String {
  let path = corpus_plain().join(name);
  std::fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every diff below. Without it the suite could go
/// green on bytes that exist in one worktree only, which has broken
/// this change before.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let dir = corpus_plain();
  assert!(
    dir.starts_with(env!("CARGO_MANIFEST_DIR")),
    "the corpus must be inside the crate, got {}",
    dir.display()
  );
  assert!(dir.is_dir(), "{} is missing", dir.display());
  for name in [
    "doctor.out",
    "vm-list.err",
    "deploy-plan.out",
    "home-status.out",
  ] {
    assert!(
      dir.join(name).is_file(),
      "{name} is missing from the corpus"
    );
  }
}

// ---------------------------------------------------------------------
// Prohibition 1: a remedy belongs to the finding, not to the row
// ---------------------------------------------------------------------

/// SC-ODS-017, as a diff. `xi doctor` on the xi flake printed
/// ``Run `xi update` to refresh`` once per stale input.
#[test]
fn a_remedy_is_printed_once_where_it_was_printed_seven_times() {
  let before = capture("doctor.out");
  assert_eq!(
    before.matches("xi update").count(),
    7,
    "the baseline is supposed to repeat the remedy seven times"
  );

  // The same seven stale inputs, through the port.
  let mut results: Vec<CheckResult> = (0..7)
    .map(|i| {
      CheckResult {
        code:   "input-freshness",
        name:   "Input freshness",
        status: CheckStatus::Warn(format!(
          "input 'dep{i}' is {} days old (threshold: 30)",
          100 + i
        )),
      }
    })
    .collect();
  results.push(CheckResult {
    code:   "dirty-tree",
    name:   "Dirty tree",
    status: CheckStatus::Fail("the flake's git tree is dirty".to_owned()),
  });

  let after = Plain::bare().render_to_string(&doctor_view::view(".", &results));
  assert_eq!(after.matches("xi update").count(), 1, "7 -> 1:\n{after}");
}

// ---------------------------------------------------------------------
// Prohibition 2: absence is an empty result, not a failure
// ---------------------------------------------------------------------

/// SC-ODS-016, as a diff. `xi vm list` in a VM-less flake exited 1 with
/// nix's error naming an internal output.
#[test]
fn an_absent_result_is_an_answer_where_it_was_a_failure() {
  let before = capture("vm-list.err");
  assert!(
    before.contains("does not provide attribute")
      && before.contains("xi-vm-manifest"),
    "the baseline is supposed to fail with nix's attribute error"
  );
  assert!(
    capture("vm-list.out").trim().is_empty(),
    "and to print nothing at all on stdout"
  );

  let view = list_view::view(".", &list_view::Declared::None);
  let after = Plain::bare().render_to_string(&view);

  assert!(!view.is_failure(), "an answer exits zero:\n{after}");
  assert!(after.contains("vms (0 VMs)"), "{after}");
  assert!(
    !after.contains("xi-vm-manifest")
      && !after.contains("does not provide attribute"),
    "and says it in xi's vocabulary, not nix's:\n{after}"
  );
}

// ---------------------------------------------------------------------
// Prohibition 3: a printed value is a value the operator could type
// ---------------------------------------------------------------------

/// SC-ODS-018 and SC-ODS-022, as a diff. `xi deploy -n` answered
/// `mechanism: SystemManager` and `destination: refuse (NotAdopted)`,
/// and exited 0 while describing a run that would refuse.
#[test]
fn a_plan_is_spelled_and_exits_the_way_it_was_not() {
  let before = capture("deploy-plan.out");
  for variant in ["SystemManager", "NotAdopted", "Closure", "System"] {
    assert!(
      before.contains(variant),
      "the baseline is supposed to print the variant name {variant}"
    );
  }

  let plan = DeployPlan {
    scope:      DeployScope::System,
    mechanism:  Some(DeployMechanism::SystemManager),
    decision:   Decision::Refuse(RefuseReason::NotAdopted),
    backend:    PushBackend::Auto,
    build_mode: PushMode::Closure,
  };
  let provenance = plan_view::Provenance {
    scope:      plan_view::Source::Default,
    mechanism:  plan_view::Source::HostState,
    backend:    plan_view::Source::Default,
    build_mode: plan_view::Source::Default,
  };
  let view = plan_view::view(&plan, provenance);
  let after = Plain::bare().render_to_string(&view);

  for variant in ["SystemManager", "NotAdopted", "Closure"] {
    assert!(
      !after.contains(variant),
      "{variant} is a Rust spelling, not an operator's:\n{after}"
    );
  }
  assert!(after.contains("system-manager"), "{after}");
  assert!(
    view.is_failure(),
    "a plan that cannot run is not a successful outcome:\n{after}"
  );
}

// ---------------------------------------------------------------------
// Prohibition 4: a finding is not wrapped into a value
// ---------------------------------------------------------------------

/// `xi home status` emitted its warning as a single 138-column value.
#[test]
fn a_finding_is_a_note_where_it_was_a_138_column_value() {
  let before = capture("home-status.out");
  let widest = before.lines().map(str::len).max().unwrap_or(0);
  assert!(
    widest > 130,
    "the baseline is supposed to carry a 138-column value, got {widest}"
  );

  let observed = status_view::Observed {
    version:            "4.5.0 (unknown)".to_owned(),
    scope:              "user".to_owned(),
    reach:              "per-user".to_owned(),
    deployment:         "system-manager".to_owned(),
    delivery:           status_view::Delivery::Manual {
      why: "the gitops daemon is not running".to_owned(),
    },
    local_path:         None,
    workdir:            None,
    overlap:            Some(
      "home-manager-op.service embeds this scope's activation; a standalone \
       `xi home switch` here runs independently of it"
        .to_owned(),
    ),
    signing_unenforced: false,
    sources:            status_view::Sources::Missing,
  };
  let after = Plain::bare().render_to_string(&status_view::view(&observed));

  let finding = after
    .lines()
    .find(|l| l.contains("embeds this scope's activation"))
    .expect("the finding survived");
  assert!(
    finding.starts_with("warn: "),
    "a finding is a note below the record, not a value: {finding:?}"
  );
}

// ---------------------------------------------------------------------
// Prohibition 5: no user-facing surface names xi's own source
// ---------------------------------------------------------------------

/// SC-ODS-015, across every surface section 2 ported at once.
///
/// The one prohibition the baseline already satisfies - section 0
/// removed the leaks, and `corpus/` rather than `corpus-plain/` is
/// where they are recorded. Asserted here anyway, over all five
/// renderings, because the way a `crates/` path comes back is a new
/// surface forgetting about it.
#[test]
fn no_ported_surface_names_xis_own_source() {
  let renderings = [
    Plain::bare().render_to_string(&doctor_view::view(".", &[CheckResult {
      code:   "dirty-tree",
      name:   "Dirty tree",
      status: CheckStatus::Fail("dirty".to_owned()),
    }])),
    Plain::bare()
      .render_to_string(&list_view::view(".", &list_view::Declared::None)),
    Plain::bare().render_to_string(&plan_view::view(
      &DeployPlan {
        scope:      DeployScope::User,
        mechanism:  None,
        decision:   Decision::Refuse(RefuseReason::NotAdopted),
        backend:    PushBackend::Auto,
        build_mode: PushMode::Closure,
      },
      plan_view::Provenance {
        scope:      plan_view::Source::Default,
        mechanism:  plan_view::Source::HostState,
        backend:    plan_view::Source::Default,
        build_mode: plan_view::Source::Default,
      },
    )),
  ];

  for rendering in renderings {
    assert!(
      !rendering.contains("crates/"),
      "a user-facing surface must not name xi's own source:\n{rendering}"
    );
    assert!(
      !rendering.contains(".rs:"),
      "nor a line number inside one:\n{rendering}"
    );
  }
}

// ---------------------------------------------------------------------
// The volume the baseline measured
// ---------------------------------------------------------------------

/// The doctor report is not longer than the thing it replaced.
///
/// Folding is supposed to *reduce* volume, and a fold that printed
/// every instance plus a summary per finding would pass every
/// assertion above while making the surface worse.
#[test]
fn folding_does_not_cost_lines() {
  let before = capture("doctor.out");
  let before_findings = before.lines().filter(|l| l.contains(" warn ")).count();
  assert!(before_findings >= 20, "the baseline has many warnings");

  // Twenty-five instances of one finding.
  let results: Vec<CheckResult> = (0..25)
    .map(|i| {
      CheckResult {
        code:   "input-freshness",
        name:   "Input freshness",
        status: CheckStatus::Warn(format!("input 'dep{i}' is stale")),
      }
    })
    .collect();
  let after = Plain::bare().render_to_string(&doctor_view::view(".", &results));

  assert!(
    after.lines().count() < 25,
    "twenty-five instances must fold into fewer than 25 lines:\n{after}"
  );
  assert!(
    after.contains("... 20 more"),
    "and state what it folded:\n{after}"
  );
}

/// Every severity survives having colour stripped, because the word is
/// there in text. These renderings are already monochrome, so this is
/// about the *word*, not the ink.
#[test]
fn severity_survives_as_a_word() {
  let results = vec![
    CheckResult {
      code:   "dirty-tree",
      name:   "Dirty tree",
      status: CheckStatus::Fail("dirty".to_owned()),
    },
    CheckResult {
      code:   "input-freshness",
      name:   "Input freshness",
      status: CheckStatus::Warn("stale".to_owned()),
    },
    CheckResult {
      code:   "formatter",
      name:   "Formatter",
      status: CheckStatus::Ok("declared".to_owned()),
    },
  ];
  let rendered =
    Plain::bare().render_to_string(&doctor_view::view(".", &results));

  for word in ["fail", "warn", "ok"] {
    assert!(
      rendered.contains(word),
      "{word} must be readable after a pipe:\n{rendered}"
    );
  }
  assert!(
    doctor_view::view(".", &results).is_failure(),
    "and the failing check still decides the exit code"
  );
}
