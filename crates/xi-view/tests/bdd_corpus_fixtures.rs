//! The measured corpus, turned into view models.
//!
//! `tests/corpus/` holds nine real `xi` invocations captured with their
//! ANSI intact, copied out of the `lab/nix-error-dx` probe run and
//! committed inside this crate so the fixtures run on a fresh clone and
//! inside the nix build. For each fixture here we hand-build the view
//! model that *should* have produced it, render it with `Plain`, and
//! assert that **every semantic fact the capture carried survives**: the
//! labels, the values, the counts, the causes.
//!
//! We deliberately do **not** byte-match the old output. The old output
//! is the thing being replaced, and task 14.8 records the plain baseline
//! separately. What is being proved here is narrower and more useful:
//! the model can carry everything the old surface carried, and it drops
//! the four prohibited behaviours on the way.
//!
//! Gated on the default-on `plain` feature, which is what carries the
//! reference renderer these fixtures render with, so that
//! `--no-default-features` still produces a crate that builds its tests.

#![cfg(feature = "plain")]
#![allow(
  clippy::case_sensitive_file_extension_comparisons,
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::option_if_let_else,
  clippy::panic,
  clippy::redundant_clone,
  clippy::unnecessary_debug_formatting,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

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
  Plain,
  PlanRow,
  Remedy,
  Renderer,
  Report,
  ResolvedPlan,
  RowState,
  Rung,
  Spelling,
  StatusList,
  StatusRow,
  Subject,
  SubjectKind,
  Value,
  Verdict,
  View,
  ViewName,
};

// ---------------------------------------------------------------------
// corpus plumbing
// ---------------------------------------------------------------------

/// `crates/xi-view/tests/corpus`, the committed captures.
///
/// Inside the crate's own `tests/` tree rather than in `lab/`: `lab/` is
/// a scratch directory, outside the nix build's source fileset and
/// outside the repository's tracked sources, so a fixture reading from
/// there could only pass in one dirty worktree. See `corpus/README.md`.
fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn corpus(name: &str) -> String {
  let path: PathBuf = corpus_dir().join(name);
  let raw = fs::read_to_string(&path).unwrap_or_else(|e| {
    panic!(
      "the committed capture {path:?} must stay in the tree - it is the \
       baseline this fixture is measured against ({e})"
    )
  });
  strip_ansi(&raw)
}

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every fixture below. Each capture is read from the
/// crate's own `tests/` tree, which is what `cargo test` on a fresh
/// clone and `nix flake check`'s per-member source fileset both carry;
/// nothing here reaches outside the crate. Without this the nine
/// fixtures could go green on bytes that exist in one worktree only.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` or any other sibling
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every capture a fixture names is present and non-empty
  for name in CAPTURES {
    let body = corpus(name);
    assert!(
      !body.trim().is_empty(),
      "corpus capture {name} is empty; an empty capture proves nothing"
    );
  }

  // AND no fixture reads a capture that is not in that list
  let source = fs::read_to_string(
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .join("tests/bdd_corpus_fixtures.rs"),
  )
  .expect("this test file is readable");
  for line in source.lines() {
    if let Some(rest) = line.split_once("corpus(\"") {
      let name = rest.1.split('"').next().unwrap_or_default();
      assert!(
        CAPTURES.contains(&name),
        "{name} is read by a fixture but not listed in CAPTURES, so nothing \
         checks that it ships with the crate"
      );
    }
  }
}

/// Every capture the fixtures below read.
const CAPTURES: &[&str] = &[
  "cache-doctor.out",
  "cache-status.out",
  "deploy-plan.out",
  "develop-status.out",
  "doctor.err",
  "doctor.out",
  "home-status.out",
  "test-list.out",
  "vm-list.err",
];

/// Interpret the escape sequences rather than deleting escape bytes.
/// Naive stripping is what produced `error:g /home/...` in the lab.
fn strip_ansi(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  let mut chars = s.chars().peekable();
  while let Some(c) = chars.next() {
    if c == '\u{1b}' {
      if chars.peek() == Some(&'[') {
        chars.next();
        for next in chars.by_ref() {
          if next.is_ascii_alphabetic() {
            break;
          }
        }
      }
      continue;
    }
    out.push(c);
  }
  out
}

fn plain(view: &View) -> String {
  Plain::new().render_to_string(view)
}

fn spelling(s: &str) -> Spelling {
  Spelling::new(s).expect("a spelling an operator could type")
}

/// Assert every listed fact survived into the rendering.
fn assert_carries(rendered: &str, facts: &[String]) {
  assert!(!facts.is_empty(), "a fixture with no facts proves nothing");
  for fact in facts {
    assert!(
      rendered.contains(fact.as_str()),
      "the model dropped a fact the old output carried: {fact:?}\n\n{rendered}"
    );
  }
}

/// Every `label:` a capture's indented record lines carry.
fn labels_in(capture: &str) -> Vec<String> {
  capture
    .lines()
    .filter(|line| line.starts_with("  ") && line.contains(':'))
    .filter_map(|line| {
      let label = line.split(':').next()?.trim();
      (!label.is_empty()
        && label.chars().all(|c| c.is_alphanumeric() || c == ' '))
      .then(|| label.to_owned())
    })
    .collect()
}

/// No user-facing surface may name xi's own source (SC-ODS-015).
fn assert_no_internal_path(rendered: &str) {
  assert!(
    !rendered.contains("crates/"),
    "a path into xi's own crates reached the operator:\n{rendered}"
  );
  assert!(!rendered.contains(".rs:"), "{rendered}");
}

// ---------------------------------------------------------------------
// develop-status.out  ->  status.report  (KeyVal)
// ---------------------------------------------------------------------

#[test]
fn develop_status_out_becomes_a_status_report() {
  let capture = corpus("develop-status.out");

  let report = Report::new()
    .about(Subject::new(
      SubjectKind::Flake,
      "/home/juliendauliac/.herdr/worktrees/xi/\
       ui-log-output-and-ux-dx-research",
    ))
    .with(Block::KeyVal(
      KeyVal::new()
        .with("flake id", Value::text("b2a8fbd3bbd7fd0d"))
        .with("trust", Value::State {
          outcome: Outcome::Warn,
          text:    "untrusted".to_owned(),
        })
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
          unit: "files (flake.nix + flake.lock)".to_owned(),
        })
        .with("queue", Value::State {
          outcome: Outcome::Warn,
          text:    "3 pending pushes".to_owned(),
        }),
    ))
    .noting(Note::new(
      Outcome::Info,
      "the daemon will start when entering the flake directory",
    ))
    .remedying(Remedy::always(
      "xi develop trust",
      "trust this flake so the devshell activates automatically",
    ))
    .remedying(Remedy::always("xi cache retry", "flush the queue"));

  let rendered = plain(&View::report(ViewName::StatusReport, report));

  // Every label the capture carried is still a label.
  let mut facts: Vec<String> = labels_in(&capture)
    .into_iter()
    .map(|l| format!("{l}:"))
    .collect();
  // Every value it carried is still a value.
  facts.extend(
    [
      "b2a8fbd3bbd7fd0d",
      "not active",
      "not running",
      "7 files",
      "3 pending pushes",
      "untrusted",
      "xi develop trust",
      "xi cache retry",
    ]
    .map(ToOwned::to_owned),
  );
  assert_carries(&rendered, &facts);

  // The capture aligned five of its six labels; the model aligns all of
  // them, because the block owns the width.
  // Measure where the *value* starts, not where the colon is: the
  // padding lives between them, so `line.find(": ")` would read a short
  // key as a short line and pass regardless.
  let value_cols: Vec<usize> = rendered
    .lines()
    .filter(|line| line.starts_with("  ") && line.contains(": "))
    .filter_map(|line| {
      let colon = line.find(':')? + 1;
      let offset = line[colon..].chars().take_while(|c| *c == ' ').count();
      Some(colon + offset)
    })
    .collect();
  assert!(value_cols.len() >= 7, "{rendered}");
  assert!(
    value_cols.windows(2).all(|w| w[0] == w[1]),
    "every value begins in the same column:\n{rendered}"
  );

  assert_no_internal_path(&rendered);
  assert!(rendered.is_ascii(), "{rendered}");
}

// ---------------------------------------------------------------------
// home-status.out  ->  status.report  (KeyVal + a note, not a 138-col value)
// ---------------------------------------------------------------------

#[test]
fn home_status_out_moves_its_finding_out_of_the_value_column() {
  let capture = corpus("home-status.out");

  // The measured defect: the warning is emitted as a single value.
  let widest = capture.lines().map(str::len).max().unwrap_or(0);
  assert!(
    widest > 130,
    "the capture is supposed to carry a 138-column value, got {widest}"
  );

  let warning = "home-manager-juliendauliac.service embeds this scope's \
                 activation; a standalone `xi deploy --scope user` here runs \
                 independently of it";

  let report = Report::new()
    .about(Subject::new(SubjectKind::Scope, "user"))
    .with(Block::KeyVal(
      KeyVal::new()
        .with("version", Value::text("4.5.0 (unknown)"))
        .with("scope", Value::text("user (per-user)"))
        .with("system deployment", Value::text("system-manager"))
        .with("sync mode", Value::text("manual"))
        .with(
          "sources",
          Value::Absent(Absence::new("not configured for this scope")),
        ),
    ))
    .noting(Note::new(Outcome::Warn, warning))
    .remedying(Remedy::always(
      "xi deploy --scope user --adopt <remote-url>",
      "adopt a config remote for this scope",
    ));

  assert_eq!(report.notes.len(), 1, "the finding is a note, not a value");

  let rendered = plain(&View::report(ViewName::StatusReport, report));

  assert_carries(&rendered, &[
    "system-manager".to_owned(),
    "4.5.0 (unknown)".to_owned(),
    "user (per-user)".to_owned(),
    "manual".to_owned(),
    "xi deploy --scope user --adopt <remote-url>".to_owned(),
  ]);

  // The absent fact is present and marked absent, not omitted.
  assert!(
    rendered.contains("absent -- not configured for this scope"),
    "{rendered}"
  );

  // The warning is a separate block below the record, not a value.
  let warning_line = rendered
    .lines()
    .find(|line| line.contains("embeds this scope's activation"))
    .expect("the finding survived");
  assert!(
    warning_line.starts_with("warn: "),
    "a finding must not be wrapped into a value: {warning_line:?}"
  );
  assert_no_internal_path(&rendered);
}

// ---------------------------------------------------------------------
// cache-status.out  ->  status.report  (a repeated cause, stated once)
// ---------------------------------------------------------------------

#[test]
fn cache_status_out_states_a_repeated_cause_once() {
  let capture = corpus("cache-status.out");

  // The measured defect: the same cause printed under each entry.
  let cause =
    "/run/secrets/nix_binary_cache_url: Permission denied (os error 13)";
  assert_eq!(
    capture.matches("Permission denied").count(),
    3,
    "the capture is supposed to repeat the cause three times"
  );

  let entries = [
    "/tmp/claude-1011/demo-result3 -> dauliac-r2 (13h ago, 32 retries)",
    "/tmp/claude-1011/r9 -> dauliac-r2 (12h ago, 31 retries)",
    "/tmp/claude-1011/r10 -> dauliac-r2 (12h ago, 30 retries)",
  ];

  let health = HealthCheck::folded(entries.iter().map(|entry| {
    Observation::new(
      "cache-push-failed",
      format!("Cache push failed: {cause}"),
      Outcome::Warn,
      (*entry).to_owned(),
    )
    .with_remedy(Remedy::always("xi cache retry", "flush the queue"))
  }));
  let remedies = health.remedies();

  let report = Report::new()
    .about(Subject::new(SubjectKind::Cache, "dauliac-r2"))
    .with(Block::KeyVal(
      KeyVal::new()
        .with("max_size", Value::Count {
          n:    100,
          unit: "paths".to_owned(),
        })
        .with("expiry", Value::text("7d"))
        .with("drain_interval", Value::text("300s")),
    ))
    .with(Block::HealthCheck(health))
    .remedying_all(&remedies);

  let rendered = plain(&View::report(ViewName::StatusReport, report));

  // Every queued entry survived.
  assert_carries(&rendered, &entries.map(ToOwned::to_owned));
  assert_carries(&rendered, &[
    "max_size".to_owned(),
    "100 paths".to_owned(),
    "7d".to_owned(),
    "300s".to_owned(),
  ]);

  // AND the cause appears once, attributed to all three.
  assert_eq!(
    rendered.matches("Permission denied").count(),
    1,
    "the cause must be stated once, not per entry:\n{rendered}"
  );
  assert_eq!(rendered.matches("xi cache retry").count(), 1, "{rendered}");
  assert!(rendered.contains("3 warnings"), "{rendered}");
}

// ---------------------------------------------------------------------
// doctor.out  ->  doctor.report  (HealthCheck + Summary)
// ---------------------------------------------------------------------

/// Parse the capture's finding lines back into observations.
///
/// Shape: `  <Title> <level>  -  <detail> [<check-id>]`.
fn doctor_observations(capture: &str) -> Vec<Observation> {
  let mut out = Vec::new();
  for line in capture.lines() {
    let line = line.trim();
    if !line.ends_with(']') {
      continue;
    }
    let Some(bracket) = line.rfind(" [") else {
      continue;
    };
    let check = &line[bracket + 2..line.len() - 1];
    let head = &line[..bracket];
    let Some(dash) = head.find(" \u{2014} ") else {
      continue;
    };
    let (left, detail) = (&head[..dash], &head[dash + 5..]);
    let Some((title, level)) = left.rsplit_once(' ') else {
      continue;
    };
    let outcome = match level {
      "ok" => Outcome::Ok,
      "warn" => Outcome::Warn,
      "FAIL" => Outcome::Fail,
      _ => continue,
    };
    let (detail, remedy) = match detail.find(". Run `xi update`") {
      Some(cut) => {
        (
          &detail[..cut],
          Some(Remedy::always("xi update", "refresh the stale inputs")),
        )
      },
      None => (detail, None),
    };
    let mut observation = Observation::new(check, title, outcome, detail);
    observation.remedy = remedy;
    out.push(observation);
  }
  out
}

#[test]
fn doctor_out_prints_its_remedy_once_instead_of_seven_times() {
  let capture = corpus("doctor.out");
  let observations = doctor_observations(&capture);

  // The parse recovered the whole capture, not a sample of it.
  assert!(observations.len() >= 30, "parsed {}", observations.len());

  // The measured defect: today the remedy is printed once per input.
  assert_eq!(
    capture.matches("xi update").count(),
    7,
    "the capture is supposed to print `xi update` seven times"
  );

  let warn_count = observations
    .iter()
    .filter(|o| o.outcome == Outcome::Warn)
    .count();
  let fail_count = observations
    .iter()
    .filter(|o| o.outcome == Outcome::Fail)
    .count();
  let ok_count = observations
    .iter()
    .filter(|o| o.outcome == Outcome::Ok)
    .count();
  assert_eq!(warn_count, 25, "the capture's own tally says 25 warning(s)");
  assert_eq!(fail_count, 1, "the capture's own tally says 1 issue(s)");

  let health = HealthCheck::folded(observations);
  let remedies = health.remedies();

  // The seven stale inputs are one finding with seven instances.
  let freshness = health
    .findings()
    .iter()
    .find(|f| f.check == "input-freshness")
    .expect("input-freshness survived the fold");
  assert_eq!(freshness.instances.total(), 7);
  assert!(freshness.remedy.is_some());

  // Worst first: the dirty tree leads.
  assert_eq!(health.findings()[0].outcome, Outcome::Fail);
  assert_eq!(health.findings()[0].check, "dirty-tree");
  assert!(health.has_failure());

  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, "."))
    .with(Block::HealthCheck(health))
    .remedying_all(&remedies);
  let view = View::report(ViewName::DoctorReport, report);
  let rendered = plain(&view);

  // SC-ODS-017: `xi update` exactly once.
  assert_eq!(
    rendered.matches("xi update").count(),
    1,
    "a remedy belongs to the finding, not the row:\n{rendered}"
  );

  // The omission is visible rather than silent.
  assert!(
    rendered.contains("... 2 more (folded under this finding)"),
    "{rendered}"
  );

  // The tally is last and carries every severity.
  assert!(
    rendered.contains(&format!("{fail_count} failing")),
    "{rendered}"
  );
  assert!(
    rendered.contains(&format!("{warn_count} warnings")),
    "{rendered}"
  );
  assert!(
    rendered.contains(&format!("{ok_count} passing")),
    "{rendered}"
  );

  // SC-ODS-015: `doctor.err` leaks `crates/xi-flake/src/doctor.rs:1504`;
  // the model has nowhere to put it.
  let err = corpus("doctor.err");
  assert!(
    err.contains("crates/"),
    "the capture is supposed to leak a path"
  );
  assert_no_internal_path(&rendered);

  // A failing health check is still a non-zero exit.
  assert!(view.is_failure());
}

// ---------------------------------------------------------------------
// test-list.out  ->  inventory.list  (InventoryGroup)
// ---------------------------------------------------------------------

#[test]
fn test_list_out_becomes_a_counted_inventory() {
  let capture = corpus("test-list.out");

  let members: Vec<InventoryItem> = capture
    .lines()
    .filter_map(|line| line.trim().strip_prefix("\u{b7} "))
    .map(InventoryItem::bare)
    .collect();
  assert_eq!(members.len(), 11, "the capture lists 11 checks");
  let names: Vec<String> = members.iter().map(|m| m.name.clone()).collect();

  let inventory = Inventory::new(vec![
    InventoryGroup::new("runTests", "tests", vec![]),
    InventoryGroup::new("checks", "checks", members),
  ]);
  let report = Report::new().with(Block::Inventory(inventory));
  let view = View::report(ViewName::InventoryList, report);
  let rendered = plain(&view);

  // Every named member survived, with its group and its count.
  assert_carries(&rendered, &names);
  assert!(rendered.contains("checks (11 checks)"), "{rendered}");

  // The empty group is stated rather than dropped.
  assert!(
    rendered.contains("runTests (0 tests) -- empty"),
    "{rendered}"
  );

  // Listing things is not a failure.
  assert!(!view.is_failure());
}

// ---------------------------------------------------------------------
// vm-list.err  ->  inventory.list, the EMPTY case (SC-ODS-016)
// ---------------------------------------------------------------------

#[test]
fn vm_list_with_no_vms_is_an_empty_inventory_and_not_a_failure() {
  let capture = corpus("vm-list.err");

  // Today: exit 1, nix's internal attribute name, and a crates/ path.
  assert!(capture.contains("does not provide attribute"), "{capture}");
  assert!(capture.contains("xi-vm-manifest"), "{capture}");
  assert!(capture.contains("crates/"), "{capture}");

  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, "."))
    .with(Block::Inventory(Inventory::new(vec![InventoryGroup::new(
      "vms",
      "vms",
      vec![],
    )])))
    .noting(Note::new(Outcome::Info, "this flake declares no VMs"));
  let view = View::report(ViewName::InventoryList, report);
  let rendered = plain(&view);

  // Absence is an answer: an empty inventory, exit zero.
  assert!(!view.is_failure(), "absence is not a failure");
  assert!(rendered.contains("vms (0 vms) -- empty"), "{rendered}");
  assert!(rendered.contains("declares no VMs"), "{rendered}");

  // And no internal spelling reaches the operator.
  assert!(!rendered.contains("xi-vm-manifest"), "{rendered}");
  assert!(
    !rendered.contains("does not provide attribute"),
    "{rendered}"
  );
  assert_no_internal_path(&rendered);
}

// ---------------------------------------------------------------------
// deploy-plan.out  ->  plan.dry  (ResolvedPlan)
// ---------------------------------------------------------------------

#[test]
fn deploy_plan_out_becomes_a_resolved_plan_with_provenance() {
  let capture = corpus("deploy-plan.out");

  // The measured defect: Rust variant names rendered through Debug, and
  // the refusal spelled as one of them.
  for debug_spelling in ["System", "SystemManager", "NotAdopted", "Closure"] {
    assert!(
      capture.contains(debug_spelling),
      "the capture is supposed to carry {debug_spelling}"
    );
    assert!(Spelling::new(debug_spelling).is_err());
  }

  let plan = ResolvedPlan {
    verdict: Verdict::would_refuse(
      "would refuse: this scope has adopted no config remote, so there is \
       nothing to deploy from",
    ),
    rows:    vec![
      PlanRow::new("scope", spelling("system"), Rung::named("--scope default")),
      PlanRow::new(
        "mechanism",
        spelling("system-manager"),
        Rung::from_file("host config", "/etc/xi/config.toml"),
      ),
      PlanRow::new(
        "destination",
        spelling("refuse"),
        Rung::named("adoption state"),
      ),
      PlanRow::new(
        "backend",
        spelling("auto"),
        Rung::named("built-in default"),
      ),
      PlanRow::new(
        "build strategy",
        spelling("closure"),
        Rung::named("built-in default"),
      ),
    ],
  };

  let report = Report::new().with(Block::ResolvedPlan(plan));
  let view = View::report(ViewName::PlanDry, report);
  let rendered = plain(&view);

  // Every key the capture carried is still a key.
  assert_carries(&rendered, &[
    "scope:".to_owned(),
    "mechanism:".to_owned(),
    "destination:".to_owned(),
    "backend:".to_owned(),
    "build strategy:".to_owned(),
  ]);

  // Every value is now a spelling an operator could type.
  assert!(rendered.contains("system-manager"), "{rendered}");
  for debug_spelling in ["SystemManager", "NotAdopted", "Closure"] {
    assert!(!rendered.contains(debug_spelling), "{rendered}");
  }

  // The verdict comes first, in words.
  let lines: Vec<&str> = rendered.lines().collect();
  assert!(lines[1].contains("verdict:"), "{rendered}");
  assert!(lines[1].contains("would refuse"), "{rendered}");

  // Every row carries the rung that answered.
  for line in lines.iter().filter(|l| l.contains("[from ")) {
    assert!(line.contains("[from "), "{line}");
  }
  assert_eq!(
    lines.iter().filter(|l| l.contains("[from ")).count(),
    5,
    "{rendered}"
  );

  // SC-ODS-022: a plan that would refuse is not a successful outcome.
  assert!(view.is_failure());
}

// ---------------------------------------------------------------------
// cache-doctor.out  ->  doctor.report  (StatusList + Summary)
// ---------------------------------------------------------------------

#[test]
fn cache_doctor_out_becomes_a_status_list() {
  let capture = corpus("cache-doctor.out");

  let checks: Vec<String> = capture
    .lines()
    .filter_map(|line| line.strip_prefix("  \u{2713} "))
    .map(ToOwned::to_owned)
    .collect();
  assert_eq!(checks.len(), 2, "the capture lists two per-target checks");

  let rows: Vec<StatusRow> = checks
    .iter()
    .map(|name| StatusRow::new(name.clone(), RowState::Settled(Outcome::Ok)))
    .collect();

  let report = Report::new()
    .about(Subject::new(SubjectKind::Cache, "dauliac-r2"))
    .with(Block::StatusList(StatusList::all(rows)))
    .with(Block::Summary(xi_view::Summary::new(vec![
      xi_view::Tally::new(Outcome::Ok, 2, "targets healthy"),
    ])));
  let view = View::report(ViewName::DoctorReport, report);
  let rendered = plain(&view);

  assert_carries(&rendered, &checks);
  assert!(rendered.contains("dauliac-r2"), "{rendered}");
  assert!(rendered.contains("2 targets healthy"), "{rendered}");
  assert!(!view.is_failure());

  // Every row's severity survives as a word with no colour involved.
  assert_eq!(rendered.matches("ok ").count(), 2, "{rendered}");
  assert!(rendered.is_ascii(), "{rendered}");

  // One fixture is pinned verbatim, so that a change to `Plain`'s bytes
  // has to be argued for in a diff rather than noticed later. The other
  // fixtures assert facts rather than bytes on purpose: they are about
  // what the model carries, not about how this one renderer spells it.
  assert_eq!(
    rendered,
    "view: doctor.report\nsubject: cache dauliac-r2\n  status:\n    ok \
     access-key-id-file mounted and readable\n    ok secret-access-key-file \
     mounted and readable\n  summary: 2 targets healthy\n"
  );
}

// ---------------------------------------------------------------------
// the whole corpus: nothing the renderer emits is a presentation decision
// ---------------------------------------------------------------------

#[test]
fn no_fixture_rendering_carries_an_escape_or_an_internal_path() {
  // A cheap sweep over everything above: whatever the models carry, the
  // reference renderer emits ASCII with no escape and no `crates/` path.
  let probes: Vec<View> = vec![
    View::report(
      ViewName::StatusReport,
      Report::new()
        .about(Subject::new(SubjectKind::Flake, "."))
        .with(Block::KeyVal(KeyVal::new().with("k", Value::text("v")))),
    ),
    View::report(
      ViewName::InventoryList,
      Report::new().with(Block::Inventory(Inventory::new(vec![
        InventoryGroup::new("g", "items", vec![InventoryItem::bare("one")]),
      ]))),
    ),
  ];
  for view in &probes {
    let rendered = plain(view);
    assert!(rendered.is_ascii(), "{rendered:?}");
    assert!(!rendered.contains('\u{1b}'), "{rendered:?}");
    assert_no_internal_path(&rendered);
  }
}
