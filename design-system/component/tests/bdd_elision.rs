//! Elision is mandatory on every truncating primitive.
//!
//! > "An omission the reader cannot see is a lie by volume."
//!
//! Three of these scenarios are about the *rendering*, which is the
//! half this crate owes: the facade already makes a silent cap
//! unrepresentable in the model, and a renderer holding an honest model
//! could still iterate `shown()` and never look at `elided()`. The
//! fourth is the structural guard that stops it.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Drawn, Line, Surface};
use xi_design_semantic::{AmbiguousPolicy, Measure, columns};
use xi_view::{
  Block,
  Elision,
  ElisionReason,
  HealthCheck,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Listing,
  Observation,
  Outcome,
  Renderer,
  Report,
  RowState,
  StatusList,
  StatusRow,
  Tree,
  TreeNode,
  View,
  ViewName,
};

fn render(report: Report) -> String {
  Line::plain().render_to_string(&View::report(ViewName::InventoryList, report))
}

/// Scenario: an omission is visible.
///
/// > "the count of omitted items is printed, because an omission the
/// > reader cannot see is a lie by volume"
#[test]
fn an_omission_is_visible() {
  // GIVEN a component that truncates
  let rows: Vec<StatusRow> = (0..StatusList::ROW_LIMIT + 7)
    .map(|n| {
      StatusRow::new(format!("check-{n}"), RowState::Settled(Outcome::Ok))
    })
    .collect();
  let list = StatusList::capped(rows);

  // WHEN it renders
  let bytes = render(Report::new().with(Block::StatusList(list)));

  // THEN the count of omitted items is printed
  assert!(bytes.contains("7 items elided"), "{bytes}");
}

/// Scenario: the reason is printed, not only the count.
///
/// "capped at 10", "all pending" and "`--all` shows them" are three
/// different instructions to the reader, and exactly one of them says
/// how to see the rest.
#[test]
fn an_omission_states_why_as_well_as_how_many() {
  let rows: Vec<StatusRow> = (0..=StatusList::ROW_LIMIT)
    .map(|n| {
      StatusRow::new(format!("check-{n}"), RowState::Settled(Outcome::Ok))
    })
    .collect();
  let capped =
    render(Report::new().with(Block::StatusList(StatusList::capped(rows))));
  assert!(capped.contains("capped at 10"), "{capped}");

  let hidden = render(
    Report::new().with(Block::Inventory(
      Inventory::new(vec![InventoryGroup::new("vms", "vms", vec![])])
        .hiding(3, "--all"),
    )),
  );
  assert!(hidden.contains("`--all` shows them"), "{hidden}");
}

/// Scenario: a collapsed subtree is a count, not five identical rows.
///
/// > "an all-waiting subtree and an all-queued host set follow the same
/// > rule"
#[test]
fn a_collapsed_subtree_is_a_count() {
  // GIVEN a set of items in one identical state
  let root = TreeNode {
    label:    "myapp".to_owned(),
    state:    RowState::Running,
    origin:   None,
    timing:   None,
    children: Listing::collapsed(24, "waiting"),
  };
  let bytes = render(Report::new().with(Block::Tree(Tree { root })));

  // THEN they collapse to a single counted line
  assert!(bytes.contains("24 derivations elided"), "{bytes}");
  assert!(bytes.contains("all waiting"), "{bytes}");
  // AND no individual row survives the collapse
  assert_eq!(bytes.matches("waiting").count(), 1, "{bytes}");
}

/// Scenario: a folded finding states how many instances it folded.
#[test]
fn a_folded_finding_states_what_it_folded() {
  let observations = (0..HealthCheck::FOLD_LIMIT + 3).map(|n| {
    Observation::new(
      "input-freshness",
      "flake inputs are stale",
      Outcome::Warn,
      format!("input-{n} is 94 days old"),
    )
  });
  let bytes = render(
    Report::new().with(Block::HealthCheck(HealthCheck::folded(observations))),
  );
  assert!(bytes.contains("3 items elided"), "{bytes}");
  assert!(bytes.contains("folded under this finding"), "{bytes}");
}

/// Scenario: a capped inventory group says how many members it dropped.
#[test]
fn a_capped_group_states_its_cap() {
  let members: Vec<InventoryItem> = (0..InventoryGroup::MEMBER_LIMIT + 4)
    .map(|n| InventoryItem::bare(format!("check-{n}")))
    .collect();
  let bytes =
    render(Report::new().with(Block::Inventory(Inventory::new(vec![
      InventoryGroup::capped("checks", "checks", members),
    ]))));
  assert!(bytes.contains("4 items elided"), "{bytes}");
  assert!(bytes.contains("capped at 10"), "{bytes}");
}

/// Scenario: a renderer cannot be handed rows that have already lost
/// their omission.
///
/// The positive half of [`Drawn`]'s `compile_fail` doctest: the only
/// public constructor takes a `Listing` whole, so the omission travels
/// with the rows or the rows do not travel.
#[test]
fn a_drawn_sequence_carries_its_omission() {
  let listing = Listing::capped((0..12).collect::<Vec<u8>>(), 10);
  let drawn = Drawn::of(&listing);
  assert_eq!(drawn.shown().len(), 10);
  assert!(drawn.is_truncated());

  let whole = Listing::all((0..3).collect::<Vec<u8>>());
  assert!(!Drawn::of(&whole).is_truncated());
}

/// Scenario: an elision that elides nothing is not a value.
///
/// The facade's guarantee, restated here because this crate is the last
/// link in the chain and a guarantee is only as strong as its last
/// link.
#[test]
fn an_elision_of_nothing_cannot_be_built() {
  assert_eq!(Elision::of(0, ElisionReason::FoldedUnderFinding), None);
  assert!(Elision::of(1, ElisionReason::FoldedUnderFinding).is_some());
}

/// Scenario: an in-line omission is visible too.
///
/// The sequence half of this rule is `Drawn`; the in-line half is
/// `Fitted`, and a type nothing reaches for guarantees nothing. Every
/// place in this crate that puts caller-supplied text into a column -
/// an inventory item's description, a flag's description, a status
/// row's note - goes through `Pen::fitted`, so a value too wide for the
/// surface is cut to fit and **says so**, with the column-elision glyph
/// rather than the `...` that would claim a sequence was capped.
#[test]
fn a_column_that_was_cut_short_says_so() {
  let long = "the home-manager generation could not be activated because the \
              dconf service refused to start";
  let inventory =
    Inventory::new(vec![InventoryGroup::new("checks", "checks", vec![
      InventoryItem::described("treefmt", long),
    ])]);
  let bytes = Line::on(Surface::plain().measuring(Measure::columns(40)))
    .render_to_string(&View::report(
      ViewName::InventoryList,
      Report::new().with(Block::Inventory(inventory)),
    ));

  let row = bytes
    .lines()
    .find(|line| line.contains("treefmt"))
    .expect("the item drew");
  assert!(
    columns(row, AmbiguousPolicy::OneCell) <= 40,
    "{row:?} overhangs a 40-column surface"
  );
  assert!(
    row.contains('\u{22EE}'),
    "the cut is stated with the column-elision glyph: {row:?}"
  );
  assert!(
    !row.contains("refused to start"),
    "something really was dropped: {row:?}"
  );

  // AND the same item on a surface wide enough for it keeps every word
  // and draws no marker, so the glyph means "cut" and not "described".
  let wide = Line::on(Surface::plain().measuring(Measure::columns(200)))
    .render_to_string(&View::report(
      ViewName::InventoryList,
      Report::new().with(Block::Inventory(Inventory::new(vec![
        InventoryGroup::new("checks", "checks", vec![
          InventoryItem::described("treefmt", long),
        ]),
      ]))),
    ));
  let wide_row = wide
    .lines()
    .find(|line| line.contains("treefmt"))
    .expect("the item drew");
  assert!(wide_row.contains("refused to start"), "{wide_row:?}");
  assert!(!wide_row.contains('\u{22EE}'), "{wide_row:?}");
}
