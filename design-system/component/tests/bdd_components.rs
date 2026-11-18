//! The eight components, and the block arithmetic that keeps both
//! inventories closed.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Component, Drawable, Line, Pen, Primitive, Surface};
use xi_design_semantic::Indent;
use xi_view::{
  Block,
  ConfigLocation,
  Envelope,
  Example,
  FlagEntry,
  FlagGroup,
  HealthCheck,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Json,
  Listing,
  Observation,
  Outcome,
  PlanRow,
  Remedy,
  ReplTurn,
  Report,
  ResolvedPlan,
  RowState,
  Rung,
  Spelling,
  Step,
  StepBoard,
  Tree,
  TreeNode,
  TurnResult,
  UsageBlock,
  Verdict,
  View,
  ViewName,
};

fn render(name: ViewName, report: Report) -> String {
  use xi_view::Renderer as _;
  Line::plain().render_to_string(&View::report(name, report))
}

/// Scenario: the component inventory grows by exactly eight.
#[test]
fn the_components_are_eight() {
  assert_eq!(Component::NAMES, [
    "HealthCheck",
    "InventoryGroup",
    "ResolvedPlan",
    "ConfigLocation",
    "StepBoard",
    "UsageBlock",
    "ReplTurn",
    "Envelope",
  ]);
}

/// Scenario: the seventeen blocks are six primitives, eight components,
/// two streaming surfaces and a diff, with nothing over.
///
/// `Drawable::of` is a wildcard-free match over every `Block` variant, so
/// this is checked by the compiler as well as counted here; an
/// eighteenth block would fail to build before it failed this test.
///
/// The streaming two are counted apart rather than folded in.
/// `xi-output-components` says the inventory "grows by exactly eight for
/// the state and reference surfaces"; a deploy board and a build graph
/// both redraw, so counting them as components would report ten and
/// quietly redefine what the sentence is about.
#[test]
fn every_block_is_a_primitive_or_a_component() {
  let blocks = every_block();
  assert_eq!(
    blocks.len(),
    17,
    "the block inventory is closed at seventeen"
  );

  let mut primitives = Vec::new();
  let mut components = Vec::new();
  let mut streaming: Vec<&str> = Vec::new();
  let mut other: Vec<&str> = Vec::new();
  for block in &blocks {
    match Drawable::of(block) {
      Drawable::Primitive(primitive) => primitives.push(primitive.name()),
      Drawable::Component(component) => components.push(component.name()),
      Drawable::HostBoard(_) => streaming.push("HostBoard"),
      Drawable::DependencyGraph(_) => streaming.push("DependencyGraph"),
      // Neither streaming nor one of the eight. See `Drawable::Diff`:
      // a diff is a comparison produced on demand, and counting it as
      // a ninth component would falsify the sentence the eight are
      // the inventory for.
      Drawable::Diff(_) => other.push("Diff"),
    }
  }
  streaming.sort_unstable();
  assert_eq!(streaming, ["DependencyGraph", "HostBoard"]);
  assert_eq!(other, ["Diff"]);
  primitives.sort_unstable();
  components.sort_unstable();
  let mut expected_primitives = Primitive::NAMES;
  expected_primitives.sort_unstable();
  let mut expected_components = Component::NAMES;
  expected_components.sort_unstable();
  assert_eq!(primitives, expected_primitives);
  assert_eq!(components, expected_components);
}

/// Scenario: every block draws something.
///
/// A component that silently rendered nothing would pass every
/// semantic assertion in this file while printing an empty screen.
#[test]
fn every_block_draws_at_least_one_line() {
  for block in every_block() {
    let mut out = String::new();
    let mut pen = Pen::new(&mut out, Surface::plain());
    Drawable::of(&block)
      .write(&mut pen, Indent::NONE)
      .expect("writing into a String cannot fail");
    assert!(
      !out.trim().is_empty(),
      "{} drew nothing",
      Drawable::of(&block).name()
    );
  }
}

/// Scenario: `xi doctor` prints `xi update` exactly once (SC-ODS-017).
///
/// Against seven times in the lab capture. The fold is the facade's;
/// printing the remedy once is this crate's, and the way to get it
/// wrong is to print the finding's remedy beside the finding *and*
/// again in the report's remedy list.
#[test]
fn a_remedy_is_printed_once_however_many_instances_there_are() {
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
  assert_eq!(
    bytes.matches("xi update").count(),
    1,
    "the remedy belongs to the finding, not to the row:\n{bytes}"
  );
  // AND the finding is still stated once, with its tally last.
  assert_eq!(
    bytes.matches("flake inputs are stale").count(),
    1,
    "{bytes}"
  );
  assert!(
    bytes.trim_end().ends_with("refresh the flake inputs"),
    "{bytes}"
  );
}

/// Scenario: an empty inventory is an answer (SC-ODS-016).
///
/// `xi vm list` in a VM-less flake prints an inventory with a zero
/// count, says so in words, and is not a failure.
#[test]
fn an_empty_group_is_stated_rather_than_dropped() {
  let inventory =
    Inventory::new(vec![InventoryGroup::new("vms", "vms", vec![])]);
  let report = Report::new().with(Block::Inventory(inventory));
  assert!(!report.is_failure(), "an empty inventory is not a failure");
  let bytes = render(ViewName::InventoryList, report);
  assert!(bytes.contains("vms (0 vms)"), "{bytes}");
  assert!(bytes.contains("none"), "{bytes}");
}

/// Scenario: a plan carries provenance on every row, and no row is
/// spelled the way a Rust variant is (SC-ODS-018).
#[test]
fn every_plan_row_names_the_rung_that_decided_it() {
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
    ],
  };
  let bytes = render(
    ViewName::PlanDry,
    Report::new().with(Block::ResolvedPlan(plan)),
  );

  for row in ["scope", "mechanism"] {
    let line = bytes
      .lines()
      .find(|line| line.trim_start().starts_with(row))
      .unwrap_or_else(|| panic!("{row} has a row:\n{bytes}"));
    assert!(line.contains("from "), "{line:?} has no provenance column");
  }
  assert!(bytes.contains("etc/config.toml"), "{bytes}");
  // The verdict is first, and it is a failure, so the dry run exits
  // non-zero.
  assert!(bytes.lines().next().unwrap().contains("refuse"), "{bytes}");

  // And a `Debug`-spelled value never got into the model to be drawn.
  assert!(Spelling::new("SystemManager").is_err());
  assert!(Spelling::new("NotAdopted").is_err());
}

/// Scenario: a config location carries a rung where a frame carries a
/// store path, plus the next rung down.
#[test]
fn a_config_location_shows_its_rung_and_what_it_shadows() {
  let location = ConfigLocation {
    key:      "cache.url".to_owned(),
    value:    "s3://xi-cache".to_owned(),
    rung:     Rung::from_file("project config", "etc/config.toml"),
    shadowed: Some(Rung::from_file("user config", "~/.config/xi/config.toml")),
  };
  let bytes = render(
    ViewName::StatusReport,
    Report::new().with(Block::ConfigLocation(location)),
  );
  assert!(bytes.contains("cache.url = s3://xi-cache"), "{bytes}");
  assert!(
    bytes.contains("--> project config (etc/config.toml)"),
    "{bytes}"
  );
  assert!(bytes.contains("shadowing user config"), "{bytes}");
}

/// Scenario: a usage block puts its examples above its flags, and its
/// group labels are unbracketed and carry a colon.
#[test]
fn a_usage_block_leads_with_examples_and_labels_its_groups() {
  let usage = UsageBlock {
    synopsis: "xi deploy [OPTIONS] [HOST]".to_owned(),
    about:    "Build and activate a configuration.".to_owned(),
    examples: vec![Example {
      command: "xi deploy --scope system".to_owned(),
      what:    "activate this host's system scope".to_owned(),
    }],
    groups:   vec![FlagGroup {
      label: "selection".to_owned(),
      flags: Listing::all(vec![FlagEntry {
        spelling: "--scope <SCOPE>".to_owned(),
        what:     "which scope to deploy".to_owned(),
      }]),
    }],
    hidden:   None,
  };
  let bytes =
    render(ViewName::HelpUsage, Report::new().with(Block::Usage(usage)));

  let example_at = bytes.find("xi deploy --scope system").expect("an example");
  let flags_at = bytes.find("--scope <SCOPE>").expect("a flag");
  assert!(example_at < flags_at, "examples come first:\n{bytes}");
  assert!(bytes.contains("selection:"), "{bytes}");
  assert!(
    !bytes.contains("[selection]"),
    "a label is unbracketed: {bytes}"
  );
}

/// Scenario: a repl turn pairs an expression with a typed value.
#[test]
fn a_repl_turn_names_the_type_as_a_word() {
  let turn = ReplTurn {
    input:  "1 + 1".to_owned(),
    result: TurnResult::Value {
      type_name: "int".to_owned(),
      rendered:  "2".to_owned(),
    },
  };
  let bytes = render(
    ViewName::SessionRepl,
    Report::new().with(Block::ReplTurn(turn)),
  );
  assert!(bytes.contains("1 + 1"), "{bytes}");
  assert!(bytes.contains("int: 2"), "{bytes}");
}

/// Scenario: a step board shows a membership known before the run, and
/// expands its build step into the same `Tree` a build draws.
#[test]
fn a_step_board_shows_what_has_not_started() {
  let board = StepBoard::new(vec![
    Step {
      name:    "build".to_owned(),
      state:   RowState::Settled(Outcome::Ok),
      expands: Some(Tree {
        root: TreeNode::leaf("myapp", RowState::Settled(Outcome::Ok)),
      }),
    },
    Step::new("test", RowState::Pending),
  ]);
  let bytes = render(
    ViewName::PipelineTty,
    Report::new().with(Block::StepBoard(board)),
  );
  assert!(bytes.contains("1 of 2 steps"), "{bytes}");
  assert!(bytes.contains("test"), "a pending step is shown: {bytes}");
  assert!(bytes.contains("pending"), "{bytes}");
  assert!(bytes.contains("myapp"), "the build step expands: {bytes}");
}

/// Every block variant, once each, with enough in it to draw.
fn every_block() -> Vec<Block> {
  use xi_view::{
    Bar,
    DependencyGraph,
    Diff,
    DiffMode,
    DiffRow,
    Frame,
    GraphNode,
    HostBoard,
    HostRow,
    KeyVal,
    SourceLine,
    StatusList,
    StatusRow,
    StoreRewrite,
    Summary,
    Tally,
    Transfers,
    Unit,
    Value,
  };
  vec![
    Block::Frame(
      Frame::at(StoreRewrite::local_tree("/home/op/host").locate(
        "/nix/store/0rw4-source/flake.nix",
        12,
        Some(5),
      ))
      .showing(Listing::all(vec![SourceLine {
        number: 12,
        text:   "  foo = bar;".to_owned(),
      }]))
      .noting("a note".to_owned()),
    ),
    Block::Tree(Tree {
      root: TreeNode::leaf("myapp", RowState::Settled(Outcome::Ok)),
    }),
    Block::StatusList(StatusList::all(vec![StatusRow::new(
      "build",
      RowState::Settled(Outcome::Ok),
    )])),
    Block::Bar(Bar::reported(Unit::Paths, 3, Some(9))),
    Block::KeyVal(KeyVal::new().with("rev", Value::text("7551caf"))),
    Block::Summary(Summary::new(vec![Tally::new(Outcome::Ok, 1, "passing")])),
    Block::HealthCheck(HealthCheck::folded([Observation::new(
      "check",
      "a title",
      Outcome::Ok,
      "an instance",
    )])),
    Block::Inventory(Inventory::new(vec![InventoryGroup::new(
      "checks",
      "checks",
      vec![InventoryItem::described("treefmt", "formats the tree")],
    )])),
    Block::ResolvedPlan(ResolvedPlan {
      verdict: Verdict::would_run("deploy this host"),
      rows:    vec![PlanRow::new(
        "scope",
        Spelling::new("system").unwrap(),
        Rung::named("--scope"),
      )],
    }),
    Block::ConfigLocation(ConfigLocation {
      key:      "cache.url".to_owned(),
      value:    "s3://xi-cache".to_owned(),
      rung:     Rung::named("default"),
      shadowed: None,
    }),
    Block::StepBoard(StepBoard::new(vec![Step::new(
      "build",
      RowState::Pending,
    )])),
    Block::Usage(UsageBlock {
      synopsis: "xi deploy".to_owned(),
      about:    "deploy".to_owned(),
      examples: vec![],
      groups:   vec![],
      hidden:   None,
    }),
    Block::ReplTurn(ReplTurn {
      input:  "1".to_owned(),
      result: TurnResult::Failed {
        summary: "undefined variable".to_owned(),
      },
    }),
    Block::Envelope(Envelope::ok(
      "agent.context",
      "2026-11-17T00:00:00Z",
      12,
      Json::obj([("ok", Json::Bool(true))]),
    )),
    // The two that stream. Both were absent until the graph arrived,
    // which made `Drawable::HostBoard` a dead arm here and left
    // `every_block_draws_at_least_one_line` with nothing to say about
    // either of them.
    Block::HostBoard(HostBoard::new("gen-42", vec![HostRow::new(
      "web1",
      RowState::Settled(Outcome::Ok),
      RowState::Settled(Outcome::Ok),
      "gen-42",
    )])),
    Block::DependencyGraph(DependencyGraph {
      nodes:     Listing::all(vec![GraphNode {
        name:      "myapp".to_owned(),
        rev:       Some("7551caf".to_owned()),
        dirty:     false,
        state:     RowState::Running,
        elapsed:   Some(core::time::Duration::from_secs(12)),
        predicted: None,
        depth:     0,
      }]),
      transfers: Transfers { pull: 3, push: 0 },
      summary:   Summary::new(vec![Tally::new(Outcome::Ok, 1, "built")]),
    }),
    Block::Diff(Diff {
      mode: DiffMode::Data,
      rows: Listing::all(vec![DiffRow::changed("cargo", "1.94.0", "1.95.0")]),
    }),
  ]
}
