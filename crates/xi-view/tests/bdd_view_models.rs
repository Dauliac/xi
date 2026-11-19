//! One test per specification scenario, where the scenario is expressible
//! at the model layer. Test names are the scenario sentences.
//!
//! Every one of these renders without a terminal, without an environment
//! variable and without a global, which is itself a scenario
//! (`xi-output-architecture`, "A test renders without a terminal").
//!
//! Gated on the default-on `plain` feature, because that is what carries
//! the reference renderer these scenarios render with. The gate is not
//! decoration: `--no-default-features` must still produce a crate that
//! builds, tests included, or the seam that lets `Plain` move out of the
//! facade later is a claim rather than a mechanism.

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

use core::{fmt, num::NonZeroU64, time::Duration};

use xi_view::{
  Absence,
  Band,
  Bar,
  Block,
  Board,
  Body,
  DeterminateBar,
  Elision,
  ElisionReason,
  Envelope,
  FlagEntry,
  FlagGroup,
  HealthCheck,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Json,
  KeyVal,
  Listing,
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
  SkipCause,
  Spelling,
  StatusList,
  StatusRow,
  Step,
  StepBoard,
  Subject,
  SubjectKind,
  Timing,
  Tree,
  TreeNode,
  Unit,
  UsageBlock,
  Value,
  Verdict,
  View,
  ViewName,
};

fn nz(n: u64) -> NonZeroU64 {
  NonZeroU64::new(n).unwrap_or(NonZeroU64::MIN)
}

fn spelling(s: &str) -> Spelling {
  Spelling::new(s).expect("a lowercase spelling is accepted")
}

fn plain(view: &View) -> String {
  Plain::new().render_to_string(view)
}

fn render_report(name: ViewName, report: Report) -> String {
  plain(&View::report(name, report))
}

/// A second renderer, written here rather than in the crate, to prove the
/// `Renderer` trait is closed over the view-model set: it needs nothing
/// from `xi-view` but [`Block`], and no consumer changes to gain it.
struct Sketch;

impl Renderer for Sketch {
  fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    const NONE: &[Block] = &[];
    write!(out, "{}", view.name)?;
    let blocks = match &view.body {
      Body::Report(report) => report.blocks.as_slice(),
      // A failure is not made of blocks: its parts are the seven facts
      // of the failure model, and the headline is one of them rather
      // than an eighteenth block.
      Body::Board(_) | Body::Failure(_) => NONE,
    };
    for block in blocks {
      let kind = match block {
        Block::Frame(_) => "frame",
        Block::Tree(_) => "tree",
        Block::StatusList(_) => "status",
        Block::Bar(_) => "bar",
        Block::KeyVal(_) => "keyval",
        Block::Summary(_) => "summary",
        Block::HealthCheck(_) => "health",
        Block::Inventory(_) => "inventory",
        Block::ResolvedPlan(_) => "plan",
        Block::ConfigLocation(_) => "config",
        Block::StepBoard(_) => "steps",
        Block::Usage(_) => "usage",
        Block::ReplTurn(_) => "repl",
        Block::Envelope(_) => "envelope",
        Block::HostBoard(_) => "host-board",
        Block::DependencyGraph(_) => "graph",
        Block::Diff(_) => "diff",
      };
      write!(out, " {kind}")?;
    }
    writeln!(out)
  }
}

// ---------------------------------------------------------------------
// xi-output-components: A Bar requires a measured total
// ---------------------------------------------------------------------

#[test]
fn no_total_yet_is_indeterminate_not_zero() {
  // GIVEN a transfer that has moved bytes but reported no total
  let nothing = Bar::reported(Unit::CompressedBytes, 512, None);
  let zero = Bar::reported(Unit::CompressedBytes, 512, Some(0));
  let measured = Bar::reported(Unit::CompressedBytes, 512, Some(1024));

  // THEN it is indeterminate, and a reported zero is converted rather
  // than propagated into a determinate bar with an empty fill.
  assert!(matches!(nothing, Bar::Indeterminate(_)));
  assert!(matches!(zero, Bar::Indeterminate(_)));
  assert!(matches!(measured, Bar::Determinate(_)));

  // AND it carries no proportion at all.
  let rendered =
    render_report(ViewName::BuildTty, Report::new().with(Block::Bar(nothing)));
  assert!(rendered.contains("indeterminate"), "{rendered}");
  assert!(rendered.contains("total not reported"), "{rendered}");
  assert!(!rendered.contains('%'), "{rendered}");
}

#[test]
fn a_transfer_keeps_its_bar() {
  // GIVEN a transfer whose byte total arrived on its own activity id
  let bar = Bar::measured(Unit::CompressedBytes, 512, nz(1024));

  // THEN a determinate fill is drawn against that total.
  let rendered =
    render_report(ViewName::CachePushTty, Report::new().with(Block::Bar(bar)));
  assert!(rendered.contains("512/1024"), "{rendered}");
  assert!(rendered.contains('#'), "{rendered}");
}

#[test]
fn a_fill_never_decreases_and_never_fills_early() {
  // GIVEN a determinate bar close to done
  let mut bar = DeterminateBar::new(Unit::CompressedBytes, 900, nz(1000));
  assert_eq!(bar.permille(), 900);

  // THEN the last cell is not filled until the work is complete
  assert_eq!(bar.filled_cells(10), 9);
  assert!(!bar.is_complete());

  // WHEN the denominator is revised upward mid-transfer
  bar.revise_total(nz(2000));

  // THEN the drawn fraction does not decrease (it would otherwise halve)
  assert_eq!(bar.permille(), 900);

  // AND the last cell fills only once the work is actually complete
  bar.advance(2000);
  assert!(bar.is_complete());
  assert_eq!(bar.filled_cells(10), 10);
}

#[test]
fn a_huge_total_still_reports_the_fraction_it_actually_is() {
  // GIVEN a transfer whose total is larger than `u64::MAX / 1000`, which
  // is what a `StoreBytes` denominator can reach
  let total = nz(2_000_000_000_000_000_000);
  let Bar::Determinate(half) =
    Bar::measured(Unit::StoreBytes, 1_000_000_000_000_000_000, total)
  else {
    panic!("a measured total is determinate");
  };

  // THEN the drawn fraction is the fraction it actually is, rather than
  // collapsing because `done * 1000` saturated before the division
  assert_eq!(half.permille(), 500, "half of a huge total is half");
  assert_eq!(half.filled_cells(10), 5);

  // AND the ends still behave
  let Bar::Determinate(none) = Bar::measured(Unit::StoreBytes, 0, total) else {
    panic!("a measured total is determinate");
  };
  assert_eq!(none.permille(), 0);
  let Bar::Determinate(all) =
    Bar::measured(Unit::StoreBytes, 2_000_000_000_000_000_000, total)
  else {
    panic!("a measured total is determinate");
  };
  assert_eq!(all.permille(), 1000);
  assert!(all.is_complete());

  // AND the largest total a `u64` can hold still divides rather than
  // saturating: half of `u64::MAX` is 499 permille by truncation, not 1
  let Bar::Determinate(widest) =
    Bar::measured(Unit::StoreBytes, u64::MAX / 2, nz(u64::MAX))
  else {
    panic!("a measured total is determinate");
  };
  assert_eq!(widest.permille(), 499);
}

/// Every block of a view, flattened across the bodies that have any.
fn blocks_of(view: &View) -> Vec<&Block> {
  match &view.body {
    Body::Report(report) => report.blocks.iter().collect(),
    Body::Board(board) => {
      board.bands.iter().flat_map(|b| b.blocks.iter()).collect()
    },
    Body::Failure(_) => Vec::new(),
  }
}

#[test]
fn a_build_gets_no_bar() {
  // GIVEN a build view of a running derivation: nix reports no progress
  // inside a build, so the elapsed and expected durations are shown side
  // by side rather than as a fill
  let running = TreeNode {
    label:    "hello-2.12.1".to_owned(),
    state:    RowState::Running,
    origin:   None,
    timing:   Some(Timing::Measured(Duration::from_secs(41))),
    children: Listing::all(vec![]),
  };
  let expected = TreeNode {
    label:    "hello-2.12.1".to_owned(),
    state:    RowState::Running,
    origin:   None,
    timing:   Some(Timing::Predicted(Duration::from_secs(90))),
    children: Listing::all(vec![]),
  };
  let view = View::board(ViewName::BuildTty, Board {
    bands: vec![Band {
      label:  "building".to_owned(),
      blocks: vec![
        Block::Tree(Tree { root: running }),
        Block::Tree(Tree { root: expected }),
      ],
    }],
  });

  // WHEN it is assembled and rendered
  let rendered = Plain::new().render_to_string(&view);

  // THEN no block of it is a bar
  assert!(
    !blocks_of(&view)
      .iter()
      .any(|block| matches!(block, Block::Bar(_))),
    "a build view must carry no bar: {view:?}"
  );
  // AND the rendering draws no fill
  assert!(
    !rendered.contains('['),
    "a build draws no bar brackets: {rendered}"
  );
  assert!(
    !rendered.contains('%'),
    "a build draws no percentage: {rendered}"
  );
  // AND both durations are carried instead, the prediction marked as one
  assert!(rendered.contains("41"), "the elapsed duration: {rendered}");
  assert!(
    rendered.contains('~'),
    "the expected duration is spelled as a prediction: {rendered}"
  );

  // AND no unit a bar could be built against is a duration in the first
  // place, so "show a duration as a fill" has no constructor either
  for unit in [
    Unit::CompressedBytes,
    Unit::StoreBytes,
    Unit::Paths,
    Unit::Derivations,
    Unit::Steps,
    Unit::Items,
  ] {
    assert!(!unit.word().contains("second"), "{unit:?}");
    assert!(!unit.word().contains("duration"), "{unit:?}");
  }
}

// ---------------------------------------------------------------------
// xi-output-views: a view's failure is what the exit code is made of
// ---------------------------------------------------------------------

#[test]
fn a_streaming_view_fails_when_its_board_carries_a_failure() {
  // GIVEN the identical failing block, composed once into a settled
  // report and once into a streaming board
  let failing = || {
    Block::StatusList(StatusList::all(vec![StatusRow::new(
      "build",
      RowState::Settled(Outcome::Fail),
    )]))
  };
  let report =
    View::report(ViewName::StatusReport, Report::new().with(failing()));
  let board = View::board(ViewName::BuildTty, Board {
    bands: vec![Band {
      label:  "building".to_owned(),
      blocks: vec![failing()],
    }],
  });

  // WHEN each is asked whether the invocation should exit non-zero
  // THEN both say yes: a board holds the same blocks a report does
  assert!(report.is_failure(), "a failing report is a failure");
  assert!(
    board.is_failure(),
    "SC-ODS-022: a streaming view whose board carries a failure must make the \
     invocation exit non-zero"
  );

  // AND a board with nothing failing in it still exits zero
  let healthy = View::board(ViewName::BuildTty, Board {
    bands: vec![Band {
      label:  "building".to_owned(),
      blocks: vec![Block::StatusList(StatusList::all(vec![StatusRow::new(
        "build",
        RowState::Settled(Outcome::Ok),
      )]))],
    }],
  });
  assert!(!healthy.is_failure(), "a succeeding board is not a failure");
}

#[test]
fn a_tree_whose_failing_node_is_a_child_is_a_failure() {
  // GIVEN a build tree whose root is fine and whose leaf derivation failed
  let tree = Tree {
    root: TreeNode {
      label:    "hello".to_owned(),
      state:    RowState::Settled(Outcome::Ok),
      origin:   None,
      timing:   None,
      children: Listing::all(vec![TreeNode {
        label:    "glibc".to_owned(),
        state:    RowState::Settled(Outcome::Ok),
        origin:   None,
        timing:   None,
        children: Listing::all(vec![TreeNode::leaf(
          "openssl",
          RowState::Settled(Outcome::Fail),
        )]),
      }]),
    },
  };

  // WHEN the view it sits in is asked for its verdict
  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::Tree(tree)),
  );

  // THEN the failure is found wherever in the hierarchy it is
  assert!(
    view.is_failure(),
    "a build whose only failure is a leaf derivation must still exit \
     non-zero: {view:?}"
  );

  // AND a tree with no failure anywhere is not a failure
  let clean = Tree {
    root: TreeNode {
      label:    "hello".to_owned(),
      state:    RowState::Settled(Outcome::Ok),
      origin:   None,
      timing:   None,
      children: Listing::all(vec![TreeNode::leaf(
        "glibc",
        RowState::Settled(Outcome::Ok),
      )]),
    },
  };
  assert!(
    !View::report(
      ViewName::StatusReport,
      Report::new().with(Block::Tree(clean))
    )
    .is_failure()
  );
}

// ---------------------------------------------------------------------
// xi-output-components: A StatusList row that did not run says why
// ---------------------------------------------------------------------

#[test]
fn a_skipped_phase_names_its_cause() {
  // GIVEN a phase that never ran because an earlier phase failed
  let list = StatusList::all(vec![
    StatusRow::new("build", RowState::Settled(Outcome::Fail)),
    StatusRow::new(
      "test",
      RowState::Skipped(SkipCause::EarlierStepFailed {
        step: "build".to_owned(),
      }),
    ),
  ]);

  // THEN its row reads as skipped AND names the phase that failed.
  let rendered = render_report(
    ViewName::PipelineCi,
    Report::new().with(Block::StatusList(list)),
  );
  assert!(
    rendered.contains("skipped(earlier step `build` failed) test"),
    "{rendered}"
  );
}

#[test]
fn a_skipped_row_cannot_be_built_without_a_cause() {
  // Every SkipCause variant carries a non-optional field. There is no
  // unit variant and no Option to leave None, so this is a total mapping
  // rather than a convention.
  let causes = [
    SkipCause::EarlierStepFailed {
      step: "build".to_owned(),
    },
    SkipCause::DependencyUnavailable {
      what: "the daemon".to_owned(),
    },
    SkipCause::NotApplicable {
      because: "not NixOS".to_owned(),
    },
    SkipCause::Cancelled {
      because: "SIGINT".to_owned(),
    },
    SkipCause::FilteredOut {
      flag: "--all".to_owned(),
    },
  ];
  for cause in causes {
    let described = cause.describe();
    assert!(!described.is_empty(), "{cause:?}");
    assert!(
      RowState::Skipped(cause.clone()).word().contains(&described),
      "{cause:?}"
    );
  }
}

// ---------------------------------------------------------------------
// xi-output-components: Every truncating component owns an Elision
// ---------------------------------------------------------------------

#[test]
fn an_omission_is_visible() {
  // GIVEN a component that truncates
  let limit = InventoryGroup::MEMBER_LIMIT;
  let total = limit + 7;
  let items: Vec<InventoryItem> = (0..total)
    .map(|n| InventoryItem::bare(format!("check-{n}")))
    .collect();
  let group = InventoryGroup::capped("checks", "checks", items);

  // THEN the count of omitted items is printed.
  assert_eq!(group.members.shown().len(), limit);
  assert_eq!(group.count(), total);
  let elision = group.members.elided().expect("a cap produces an elision");
  assert_eq!(elision.omitted(), 7);

  let rendered = render_report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(Inventory::new(vec![group]))),
  );
  assert!(
    rendered.contains(&format!("... 7 more (capped at {limit})")),
    "{rendered}"
  );
}

// ---------------------------------------------------------------------
// xi-output-components: A collapse threshold lives in one place
// ---------------------------------------------------------------------

#[test]
fn a_collapse_threshold_is_read_from_the_component_not_restated() {
  // GIVEN six surfaces that fold the same health findings
  let surfaces = [
    ViewName::DoctorReport,
    ViewName::StatusReport,
    ViewName::BuildTty,
    ViewName::DeployTty,
    ViewName::PipelineTty,
    ViewName::CachePushTty,
  ];
  let observations = || {
    (0..HealthCheck::FOLD_LIMIT + 4).map(|n| {
      Observation::new(
        "input-freshness",
        "Input freshness",
        Outcome::Warn,
        format!("input-{n} is stale"),
      )
    })
  };

  // WHEN each one builds the component
  let renderings: Vec<String> = surfaces
    .iter()
    .map(|name| {
      render_report(
        *name,
        Report::new()
          .with(Block::HealthCheck(HealthCheck::folded(observations()))),
      )
    })
    .collect();

  // THEN none of them could state a threshold: the constructor takes no
  // limit, so all six collapse at the component's own number
  for rendered in &renderings {
    assert!(
      rendered.contains("... 4 more (folded under this finding)"),
      "every surface must collapse at HealthCheck::FOLD_LIMIT: {rendered}"
    );
  }

  // AND the same holds for the other two truncating components
  let items: Vec<InventoryItem> = (0..InventoryGroup::MEMBER_LIMIT + 4)
    .map(|n| InventoryItem::bare(format!("check-{n}")))
    .collect();
  let group = InventoryGroup::capped("checks", "checks", items);
  assert_eq!(
    group.members.shown().len(),
    InventoryGroup::MEMBER_LIMIT,
    "an inventory group reads its cap from the component"
  );

  let rows: Vec<StatusRow> = (0..StatusList::ROW_LIMIT + 4)
    .map(|n| StatusRow::new(format!("step-{n}"), RowState::Pending))
    .collect();
  let list = StatusList::capped(rows);
  assert_eq!(
    list.rows().len(),
    StatusList::ROW_LIMIT,
    "a status list reads its cap from the component"
  );
  assert_eq!(
    list.elided().expect("a cap produces an elision").omitted(),
    4
  );
}

#[test]
fn an_elision_that_elides_nothing_cannot_be_built() {
  assert!(Elision::of(0, ElisionReason::FoldedUnderFinding).is_none());
  assert!(Elision::of(1, ElisionReason::FoldedUnderFinding).is_some());
  let untouched: Listing<u8> = Listing::capped(vec![1, 2, 3], 5);
  assert!(untouched.elided().is_none());
  assert_eq!(untouched.total(), 3);
}

#[test]
fn a_collapsed_subtree_is_a_count_not_five_identical_rows() {
  // GIVEN a set of items in one identical state
  let mut root = TreeNode::leaf("xi", RowState::Running);
  root.children = Listing::collapsed(5, "waiting");

  // THEN they collapse to a single counted line.
  let rendered = render_report(
    ViewName::BuildTty,
    Report::new().with(Block::Tree(Tree { root })),
  );
  assert!(rendered.contains("... 5 more (all waiting)"), "{rendered}");
  assert_eq!(rendered.matches("waiting").count(), 1, "{rendered}");
}

// ---------------------------------------------------------------------
// xi-output-components: A KeyVal block aligns within itself, never across
// ---------------------------------------------------------------------

/// The zero-based column at which `needle` begins on the line containing it.
fn value_column(rendered: &str, needle: &str) -> usize {
  rendered
    .lines()
    .find_map(|line| line.find(needle))
    .unwrap_or_else(|| panic!("{needle} not found in:\n{rendered}"))
}

#[test]
fn short_keys_stay_near_their_values() {
  // GIVEN two KeyVal blocks in one report with very different key lengths
  let narrow = KeyVal::new()
    .with("id", Value::text("NARROW-ONE"))
    .with("ok", Value::text("NARROW-TWO"));
  let wide = KeyVal::new()
    .with("a very long label indeed", Value::text("WIDE-ONE"))
    .with("x", Value::text("WIDE-TWO"));

  let rendered = render_report(
    ViewName::StatusReport,
    Report::new()
      .with(Block::KeyVal(narrow))
      .with(Block::KeyVal(wide)),
  );

  // THEN each pads to its own widest key: the two blocks have different
  // value columns, and within a block they agree.
  let narrow_one = value_column(&rendered, "NARROW-ONE");
  let narrow_two = value_column(&rendered, "NARROW-TWO");
  let wide_one = value_column(&rendered, "WIDE-ONE");
  let wide_two = value_column(&rendered, "WIDE-TWO");

  assert_eq!(
    narrow_one, narrow_two,
    "within a block, one column\n{rendered}"
  );
  assert_eq!(wide_one, wide_two, "within a block, one column\n{rendered}");
  assert!(
    narrow_one < wide_one,
    "a short key in one block must not be pushed away from its value by a \
     long key in another:\n{rendered}"
  );

  // AND the width a block pads to is a function of its own rows alone.
  assert_eq!(narrow_one, 2 + 2 + 2);
  assert_eq!(wide_one, "a very long label indeed".len() + 4);
}

// ---------------------------------------------------------------------
// xi-output-state: A remedy belongs to the finding, not to the row
// ---------------------------------------------------------------------

#[test]
fn seven_stale_inputs_produce_one_remedy() {
  // GIVEN a flake with seven inputs past the freshness threshold
  let update = Remedy::always("xi update", "refresh the flake inputs");
  let observations = [
    "crane",
    "flake-parts",
    "import-tree",
    "nix-auth",
    "nix-lib",
    "nixpkgs",
    "treefmt-nix",
  ]
  .into_iter()
  .map(|input| {
    Observation::new(
      "input-freshness",
      "Input freshness",
      Outcome::Warn,
      format!("input '{input}' is past the 30 day threshold"),
    )
    .with_remedy(update.clone())
  });

  let health = HealthCheck::folded(observations);

  // THEN the finding is one row and the seven instances fold beneath it
  assert_eq!(health.findings().len(), 1);
  assert_eq!(health.findings()[0].instances.total(), 7);

  let report = Report::new()
    .with(Block::HealthCheck(health.clone()))
    .remedying_all(&health.remedies());
  let rendered = render_report(ViewName::DoctorReport, report);

  // AND `xi update` is printed exactly once.
  assert_eq!(
    rendered.matches("xi update").count(),
    1,
    "a remedy belongs to the finding, not the row:\n{rendered}"
  );
}

#[test]
fn instances_are_folded_never_silently_dropped() {
  let dropped = 5;
  let observations = (0..HealthCheck::FOLD_LIMIT + dropped).map(|n| {
    Observation::new(
      "per-system-output-gap",
      "Per-system output gap",
      Outcome::Warn,
      format!("checks.system-{n} is missing"),
    )
  });
  let health = HealthCheck::folded(observations);
  let rendered = render_report(
    ViewName::DoctorReport,
    Report::new().with(Block::HealthCheck(health)),
  );
  assert!(
    rendered
      .contains(&format!("... {dropped} more (folded under this finding)")),
    "{rendered}"
  );
}

#[test]
fn findings_are_ordered_worst_first() {
  let health = HealthCheck::folded([
    Observation::new("formatter", "Formatter", Outcome::Ok, "declared"),
    Observation::new("dirty-tree", "Dirty tree", Outcome::Fail, "dirty"),
    Observation::new(
      "nixpkgs-branch",
      "Nixpkgs branch",
      Outcome::Warn,
      "no ref",
    ),
  ]);
  let kinds: Vec<Outcome> =
    health.findings().iter().map(|f| f.outcome).collect();
  assert_eq!(kinds, vec![Outcome::Fail, Outcome::Warn, Outcome::Ok]);
  assert!(health.has_failure());
}

// ---------------------------------------------------------------------
// xi-output-state: A printed value is a value the operator could type
// ---------------------------------------------------------------------

#[test]
fn a_resolved_plan_uses_flag_spellings() {
  // A Rust enum variant rendered through Debug is rejected at the only
  // door into a plan row.
  assert!(Spelling::new("SystemManager").is_err());
  assert!(Spelling::new("NotAdopted").is_err());
  assert!(Spelling::new("Closure").is_err());
  assert!(Spelling::new("System").is_err());

  // What the operator could type is accepted.
  assert!(Spelling::new("system-manager").is_ok());
  assert!(Spelling::new("closure").is_ok());
  assert!(Spelling::new("auto").is_ok());
  assert!(Spelling::new("x86_64-linux").is_ok());

  // Including the operator-typable values that carry a capital. A plan
  // resolves flake refs, attribute paths, hostnames and paths; rejecting
  // these would force every porting site into `.expect()` - a panic in
  // output code - or into lowercasing real data.
  for typable in [
    "github:NixOS/nixpkgs",
    "nixosConfigurations.laptop",
    "homeConfigurations",
    "Juliens-MacBook-Pro",
    "/etc/NixOS/flake.nix",
    "git+ssh://git@github.com/Dauliac/xi",
    "nixpkgs/nixos-24.11",
  ] {
    assert!(
      Spelling::new(typable).is_ok(),
      "{typable} is a spelling an operator could type"
    );
  }
}

#[test]
fn a_refusal_is_stated_as_an_outcome_not_as_a_variant_name() {
  let plan = ResolvedPlan {
    verdict: Verdict::would_refuse(
      "would refuse: no config remote has been adopted for this scope",
    ),
    rows:    vec![PlanRow::new(
      "destination",
      spelling("refuse"),
      Rung::named("adoption state"),
    )],
  };
  let rendered = render_report(
    ViewName::PlanDry,
    Report::new().with(Block::ResolvedPlan(plan)),
  );

  // THEN the refusal and its reason are the first line of the plan.
  let body: Vec<&str> = rendered.lines().collect();
  assert!(body[1].contains("verdict:"), "{rendered}");
  assert!(body[1].contains("would refuse"), "{rendered}");
  assert!(!rendered.contains("NotAdopted"), "{rendered}");
}

#[test]
fn every_row_names_the_rung_that_answered() {
  let plan = ResolvedPlan {
    verdict: Verdict::would_run("would activate the system profile"),
    rows:    vec![
      PlanRow::new("scope", spelling("system"), Rung::named("--scope")),
      PlanRow::new(
        "mechanism",
        spelling("system-manager"),
        Rung::from_file("host config", "/etc/xi/config.toml"),
      ),
    ],
  };
  let rendered = render_report(
    ViewName::PlanDry,
    Report::new().with(Block::ResolvedPlan(plan)),
  );
  for line in rendered
    .lines()
    .filter(|l| l.contains(':') && l.contains('['))
  {
    assert!(line.contains("[from "), "{line}");
  }
  assert!(rendered.contains("/etc/xi/config.toml"), "{rendered}");
}

#[test]
fn a_dry_run_exits_non_zero_when_the_real_run_would_refuse() {
  let refusing = View::report(
    ViewName::PlanDry,
    Report::new().with(Block::ResolvedPlan(ResolvedPlan {
      verdict: Verdict::would_refuse("would refuse: no remote adopted"),
      rows:    Vec::new(),
    })),
  );
  let running = View::report(
    ViewName::PlanDry,
    Report::new().with(Block::ResolvedPlan(ResolvedPlan {
      verdict: Verdict::would_run("would activate"),
      rows:    Vec::new(),
    })),
  );
  assert!(
    refusing.is_failure(),
    "a plan that cannot run is not a success"
  );
  assert!(!running.is_failure());
}

// ---------------------------------------------------------------------
// xi-output-state: Absence is an empty result, not a failure
// ---------------------------------------------------------------------

#[test]
fn no_vms_declared_is_an_empty_inventory() {
  // GIVEN `xi vm list` in a flake that declares no VMs
  let inventory =
    Inventory::new(vec![InventoryGroup::new("vms", "vms", vec![])]);
  assert!(inventory.is_empty());

  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, "."))
    .with(Block::Inventory(inventory))
    .noting(xi_view::Note::new(
      Outcome::Info,
      "this flake declares no VMs",
    ));
  let view = View::report(ViewName::InventoryList, report);

  // THEN it prints an empty inventory stating that this flake declares
  // none, and it is not a failure, so the composition root exits 0.
  assert!(!view.is_failure());
  let rendered = plain(&view);
  assert!(rendered.contains("vms (0 vms) -- empty"), "{rendered}");
  assert!(rendered.contains("declares no VMs"), "{rendered}");
}

#[test]
fn an_empty_group_is_stated_not_dropped() {
  let inventory = Inventory::new(vec![
    InventoryGroup::new("runTests", "tests", vec![]),
    InventoryGroup::new("checks", "checks", vec![InventoryItem::bare(
      "treefmt",
    )]),
  ]);
  let rendered = render_report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(inventory)),
  );
  assert!(rendered.contains("runTests (0 tests)"), "{rendered}");
  assert!(rendered.contains("checks (1 checks)"), "{rendered}");
}

#[test]
fn a_missing_optional_fact_is_rendered_absent() {
  let block = KeyVal::new().with("scope", Value::text("user")).with(
    "sources",
    Value::Absent(Absence::new("not configured for this scope")),
  );
  let rendered = render_report(
    ViewName::StatusReport,
    Report::new().with(Block::KeyVal(block)),
  );

  // THEN the sources row is present and marked absent, not omitted.
  assert!(rendered.contains("sources:"), "{rendered}");
  assert!(
    rendered.contains("absent -- not configured for this scope"),
    "{rendered}"
  );
}

// ---------------------------------------------------------------------
// xi-output-state: An inventory states what it hid
// ---------------------------------------------------------------------

#[test]
fn hidden_groups_are_counted_and_the_flag_is_named() {
  let inventory =
    Inventory::new(vec![InventoryGroup::new("checks", "checks", vec![])])
      .hiding(2, "--all");
  let rendered = render_report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(inventory)),
  );
  assert!(rendered.contains("... 2 group(s) hidden"), "{rendered}");
  assert!(rendered.contains("`--all` shows them"), "{rendered}");
}

#[test]
fn an_absent_description_is_not_a_dangling_separator() {
  let inventory =
    Inventory::new(vec![InventoryGroup::new("packages", "packages", vec![
      InventoryItem::bare("nix-lib-docs"),
      InventoryItem::described("xi", "a nix cli helper"),
    ])]);
  let rendered = render_report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(inventory)),
  );
  assert!(rendered.contains("- nix-lib-docs\n"), "{rendered}");
  assert!(!rendered.contains("nix-lib-docs -- "), "{rendered}");
  for line in rendered.lines() {
    assert!(!line.ends_with("- "), "dangling separator: {line:?}");
    assert!(!line.ends_with(" --"), "dangling separator: {line:?}");
  }
  assert!(rendered.contains("- xi -- a nix cli helper"), "{rendered}");
}

// ---------------------------------------------------------------------
// xi-output-views: a pipeline's step count is not a percentage
// ---------------------------------------------------------------------

#[test]
fn a_step_count_is_not_a_percentage() {
  let board = StepBoard::new(vec![
    Step::new("lint", RowState::Settled(Outcome::Ok)),
    Step::new("build", RowState::Settled(Outcome::Ok)),
    Step::new("test", RowState::Running),
    Step::new("publish", RowState::Pending),
  ]);
  assert_eq!(board.progress().done, 2);
  assert_eq!(board.progress().total, 4);

  let rendered = render_report(
    ViewName::PipelineTty,
    Report::new().with(Block::StepBoard(board)),
  );
  assert!(rendered.contains("steps: 2 of 4"), "{rendered}");
  assert!(!rendered.contains('%'), "{rendered}");
}

#[test]
fn a_step_that_has_not_started_is_shown_not_omitted() {
  let board = StepBoard::new(vec![
    Step::new("lint", RowState::Settled(Outcome::Ok)),
    Step::new("publish", RowState::Pending),
  ]);
  let rendered = render_report(
    ViewName::PipelineTty,
    Report::new().with(Block::StepBoard(board)),
  );
  assert!(rendered.contains("pending publish"), "{rendered}");
}

// ---------------------------------------------------------------------
// xi-output-tokens: stripping colour loses nothing
// ---------------------------------------------------------------------

#[test]
fn stripping_colour_loses_nothing() {
  // GIVEN a diagnostic rendered at Tier 0, with no colour at all
  let list = StatusList::all(vec![
    StatusRow::new("treefmt", RowState::Settled(Outcome::Ok)),
    StatusRow::new("vale", RowState::Settled(Outcome::Warn)),
    StatusRow::new("clippy", RowState::Settled(Outcome::Fail)),
  ]);
  let rendered = render_report(
    ViewName::PipelineCi,
    Report::new().with(Block::StatusList(list)),
  );

  // THEN the severity is still stated by its word.
  assert!(rendered.contains("ok treefmt"), "{rendered}");
  assert!(rendered.contains("warn vale"), "{rendered}");
  assert!(rendered.contains("fail clippy"), "{rendered}");

  // AND the reference renderer emits no escape and nothing non-ASCII, so
  // the word is genuinely the only channel in play.
  assert!(rendered.is_ascii(), "{rendered:?}");
  assert!(!rendered.contains('\u{1b}'), "{rendered:?}");
}

// ---------------------------------------------------------------------
// xi-output-architecture / xi-design-component: the same outcome renders many
// ways ---------------------------------------------------------------------

#[test]
fn the_same_outcome_renders_two_ways_with_no_consumer_change() {
  // GIVEN one view model produced by a consumer: this expression is the
  // whole of the consumer, and it names no renderer.
  let view = View::report(
    ViewName::StatusReport,
    Report::new()
      .about(Subject::new(SubjectKind::Scope, "user"))
      .with(Block::KeyVal(
        KeyVal::new().with("scope", Value::text("user")),
      ))
      .with(Block::Summary(xi_view::Summary::new(vec![
        xi_view::Tally::new(Outcome::Ok, 1, "scope"),
      ]))),
  );

  // WHEN it is rendered by two different implementations
  let by_plain = Plain::new().render_to_string(&view);
  let by_sketch = Sketch.render_to_string(&view);

  // THEN both succeed, and the consumer above was not touched to gain the
  // second one.
  assert!(by_plain.contains("scope: user"), "{by_plain}");
  assert_eq!(by_sketch, "status.report keyval summary\n");

  // AND the choice can be made at run time, which is what the composition
  // root needs: the trait is object safe.
  let renderers: Vec<Box<dyn Renderer>> =
    vec![Box::new(Plain::new()), Box::new(Sketch)];
  for renderer in &renderers {
    assert!(!renderer.render_to_string(&view).is_empty());
  }
}

#[test]
fn rendering_the_same_model_twice_is_byte_identical() {
  let view = View::report(
    ViewName::DoctorReport,
    Report::new()
      .about(Subject::new(SubjectKind::Flake, "."))
      .with(Block::HealthCheck(HealthCheck::folded((0..7).map(|n| {
        Observation::new(
          "input-freshness",
          "Input freshness",
          Outcome::Warn,
          format!("input-{n} is stale"),
        )
        .with_remedy(Remedy::always("xi update", "refresh"))
      })))),
  );
  let first = Plain::new().render_to_string(&view);
  let second = Plain::new().render_to_string(&view);
  let third = Plain::new().render_to_string(&view.clone());
  assert_eq!(first, second);
  assert_eq!(second, third);
}

// ---------------------------------------------------------------------
// xi-output-components / xi-output-views: the Envelope
// ---------------------------------------------------------------------

#[test]
fn an_envelope_does_not_consult_the_tier_at_all() {
  let view = View::report(
    ViewName::MachineJson,
    Report::new().with(Block::Envelope(Envelope::ok(
      "agent.context",
      "2026-11-17T00:00:00Z",
      12,
      Json::obj([
        ("ok", Json::Bool(true)),
        ("count", Json::Uint(2)),
        ("note", Json::str("a \"quoted\"\nline")),
      ]),
    ))),
  );

  // Rendering reads nothing: no tty, no TERM, no NO_COLOR, no width. The
  // same call therefore produces the same bytes however it is asked.
  let once = Plain::bare().render_to_string(&view);
  let twice = Plain::bare().render_to_string(&view);
  assert_eq!(once, twice);
  assert!(
    once.contains(r#"{"ok":true,"count":2,"note":"a \"quoted\"\nline"}"#),
    "{once}"
  );
}

#[test]
fn a_view_made_of_one_component_is_still_a_view() {
  let report = Report::new().with(Block::Envelope(Envelope::ok(
    "agent.context",
    "2026-11-17T00:00:00Z",
    12,
    Json::Null,
  )));
  assert_eq!(report.blocks.len(), 1);
  let view = View::report(ViewName::MachineJson, report);
  assert_eq!(view.name.as_str(), "machine.json");
  assert!(!plain(&view).is_empty());
}

// ---------------------------------------------------------------------
// xi-output-views: the set is closed, and names describe invocations
// ---------------------------------------------------------------------

#[test]
fn the_set_is_closed_at_seventeen() {
  assert_eq!(ViewName::ALL.len(), 17);

  let mut names: Vec<&str> = ViewName::ALL.iter().map(|v| v.as_str()).collect();
  names.sort_unstable();
  let unique = {
    let mut n = names.clone();
    n.dedup();
    n
  };
  assert_eq!(names, unique, "view names must be unique");

  // Every name is `<command>.<condition>`, never a description of a
  // layout: a view called "the wide tree layout" invites a second one.
  for name in ViewName::ALL {
    let spelled = name.as_str();
    assert!(spelled.contains('.'), "{spelled}");
    assert!(!spelled.contains(' '), "{spelled}");
    assert_eq!(spelled.to_lowercase(), spelled, "{spelled}");
  }

  // Four of them are the CI rendering of another four.
  let ci = ViewName::ALL
    .iter()
    .filter(|v| v.as_str().ends_with(".ci"))
    .count();
  assert_eq!(ci, 4);
}

/// Scenario: a flag states its cascade, its fallback and its demand.
///
/// The three were facts clap already held and this type had nowhere to
/// put, so the terminal help page stated none of them while the man page
/// spelled all three by hand as bracketed roff. The assertion is on the
/// *presence of each fact*, not on the brackets: the delimiter is the
/// renderer's, and this renderer's is a parenthesis.
#[test]
fn a_flags_env_cascade_default_and_demand_all_reach_a_renderer() {
  let usage = UsageBlock {
    synopsis: "xi build [OPTIONS] <INSTALLABLE>".to_owned(),
    about:    "build an installable".to_owned(),
    examples: Vec::new(),
    groups:   vec![FlagGroup {
      label: "selection".to_owned(),
      flags: Listing::all(vec![
        // Five variables, in cascade order, which is the case that made
        // `env` a `Vec`: `clap::Arg::env` holds one.
        FlagEntry::new("<INSTALLABLE>", "which installable to use")
          .reading_env([
            "XI_FLAKE",
            "XI_OS_FLAKE",
            "XI_HOME_FLAKE",
            "XI_DARWIN_FLAKE",
            "XI_SYSTEM_FLAKE",
          ])
          .demanded(),
        FlagEntry::new("--scope <SCOPE>", "which scope to build")
          .defaulting_to("system"),
      ]),
    }],
    hidden:   None,
  };
  let bytes =
    render_report(ViewName::HelpUsage, Report::new().with(Block::Usage(usage)));

  assert!(
    bytes.contains(
      "(env: XI_FLAKE, XI_OS_FLAKE, XI_HOME_FLAKE, XI_DARWIN_FLAKE, \
       XI_SYSTEM_FLAKE)"
    ),
    "the whole cascade, in the order it is consulted:\n{bytes}"
  );
  assert!(bytes.contains("(required)"), "{bytes}");
  assert!(bytes.contains("(default: system)"), "{bytes}");
  // The demanded flag has no default and the defaulted one is not
  // required: neither annotation leaks onto the other row.
  let required_line = bytes
    .lines()
    .find(|l| l.contains("<INSTALLABLE>"))
    .expect("the installable row");
  assert!(!required_line.contains("default:"), "{required_line}");
  let scope_line = bytes
    .lines()
    .find(|l| l.contains("--scope"))
    .expect("the scope row");
  assert!(!scope_line.contains("required"), "{scope_line}");
}

/// Scenario: an unannotated flag draws no empty annotation group.
///
/// The `nix-lib-docs - ` defect, pointed at a label instead of at a
/// description: a call site that opened a delimiter unconditionally left
/// one on screen with nothing inside it.
#[test]
fn a_flag_with_no_annotations_renders_no_delimiter_at_all() {
  let flag = FlagEntry::new("--quiet", "say less");
  assert!(!flag.is_annotated());

  let usage = UsageBlock {
    synopsis: "xi build".to_owned(),
    about:    "build".to_owned(),
    examples: Vec::new(),
    groups:   vec![FlagGroup {
      label: "output".to_owned(),
      flags: Listing::all(vec![flag]),
    }],
    hidden:   None,
  };
  let bytes =
    render_report(ViewName::HelpUsage, Report::new().with(Block::Usage(usage)));

  let line = bytes
    .lines()
    .find(|l| l.contains("--quiet"))
    .expect("the quiet row");
  assert!(line.trim_end().ends_with("say less"), "{line}");
  assert!(!line.contains('('), "{line}");
}

#[test]
fn a_variant_is_not_a_view() {
  let view = View::report(
    ViewName::ReportFailure,
    Report::new().with(Block::KeyVal(KeyVal::new())),
  )
  .as_variant("usage");
  assert_eq!(view.name, ViewName::ReportFailure);
  assert!(plain(&view).starts_with("view: report.failure (usage)\n"));
}
