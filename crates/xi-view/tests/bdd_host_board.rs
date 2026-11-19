//! The deploy board: one row per host, both phases as columns.
//!
//! Task 9.4. The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-views/spec.md`,
//! under "A host board shows each host exactly once" and "No percentage
//! is averaged across phases".

#![cfg(feature = "plain")]
// This file renders through `Plain`, so it only exists when the feature
// that provides it does. Without the gate, `cargo check -p xi-view
// --no-default-features --all-targets` failed on an unresolved
// `xi_view::Plain` - which falsified `bdd_view_models.rs`'s own
// assertion that "--no-default-features must still produce a crate that
// builds, tests included, or the seam that lets `Plain` move out of the
// facade later is a claim rather than a mechanism". Nothing ran that
// command, which is why the claim went false unnoticed. Bead xi-c1tr.

use xi_view::{
  Band,
  Block,
  Board,
  HostBoard,
  HostRow,
  Outcome,
  Plain,
  Renderer as _,
  RowState,
  UnitProgress,
  View,
  ViewName,
};

fn settled(outcome: Outcome) -> RowState {
  RowState::Settled(outcome)
}

/// A fleet mid-rollout: one done, one activating, one still copying.
fn mid_rollout() -> HostBoard {
  HostBoard::new("gen-42", vec![
    HostRow::new("web1", settled(Outcome::Ok), settled(Outcome::Ok), "gen-42"),
    HostRow::new("web2", settled(Outcome::Ok), RowState::Running, "gen-41"),
    HostRow::new("db1", RowState::Running, RowState::Pending, "gen-41"),
  ])
}

fn render(board: HostBoard) -> String {
  let view = View::board(ViewName::DeployTty, Board {
    bands: vec![Band {
      label:  "hosts".to_owned(),
      blocks: vec![Block::HostBoard(board)],
    }],
  });
  Plain::bare().render_to_string(&view)
}

// ---------------------------------------------------------------------
// Requirement: A host board shows each host exactly once
// ---------------------------------------------------------------------

/// Scenario: A host past copying is not listed twice.
///
/// "each host occupies exactly one row carrying both phases."
#[test]
fn a_host_past_copying_is_not_listed_twice() {
  let rendered = render(mid_rollout());

  for host in ["web1", "web2", "db1"] {
    assert_eq!(
      rendered.matches(host).count(),
      1,
      "{host} must occupy exactly one row:\n{rendered}"
    );
  }

  // And the one row carries both phases.
  let web2 = rendered
    .lines()
    .find(|l| l.contains("web2"))
    .expect("web2's row");
  assert!(web2.contains("copy"), "{web2}");
  assert!(web2.contains("activate"), "{web2}");
}

/// The structural half: a host has one `HostRow`, and both phases are
/// fields on it. Two rows for one host is not a value that can be built
/// without duplicating the host name, which the test above catches.
#[test]
fn both_phases_are_columns_of_one_row() {
  let row =
    HostRow::new("web1", settled(Outcome::Ok), RowState::Running, "gen-41");
  assert_eq!(row.copy.word(), "ok");
  assert_eq!(row.activate.word(), "running");
}

/// Scenario: The generation column is the progress measure.
///
/// "each row states that host's current generation, the target
/// generation is stated once on the seam, and no row repeats the
/// target."
#[test]
fn the_generation_column_is_the_progress_measure() {
  let rendered = render(mid_rollout());

  // Stated once, not once per row. web1 has arrived, so the string
  // appears on its row too; what must not happen is every row carrying
  // it as a separate "target" column.
  assert_eq!(
    rendered.matches("target").count(),
    1,
    "the target is stated once, on the seam:\n{rendered}"
  );

  // Every host states where it is now.
  for (host, generation) in
    [("web1", "gen-42"), ("web2", "gen-41"), ("db1", "gen-41")]
  {
    let row = rendered
      .lines()
      .find(|l| l.contains(host))
      .unwrap_or_else(|| panic!("{host}'s row:\n{rendered}"));
    assert!(
      row.contains(generation),
      "{host} must state its current generation, got {row:?}"
    );
  }
}

/// Scenario: A mid-restart host is distinguishable.
///
/// "the unit count shows progress rather than a final value."
#[test]
fn a_mid_restart_host_is_distinguishable() {
  let board = HostBoard::new("gen-42", vec![
    HostRow::new("web1", settled(Outcome::Ok), RowState::Running, "gen-42")
      .restarting(3, 8),
  ]);
  let rendered = render(board);

  assert!(
    rendered.contains("restarting 3 of 8"),
    "a mid-restart host shows its progress:\n{rendered}"
  );
}

/// The other half of the same scenario, made structural: a *final*
/// value cannot be built. `UnitProgress::of` returns `None` once the
/// restart has finished, so `8 of 8` is unrepresentable.
///
/// Rendering a finished restart as progress would apply the warning
/// intention - the state an operator must not walk away from - to a
/// settled fact.
#[test]
fn a_finished_restart_is_not_progress() {
  assert!(UnitProgress::of(3, 8).is_some());
  assert!(
    UnitProgress::of(8, 8).is_none(),
    "a finished restart is not progress"
  );
  assert!(
    UnitProgress::of(9, 8).is_none(),
    "more done than exist is not a state"
  );
  assert!(
    UnitProgress::of(0, 0).is_none(),
    "no units to restart is nothing to show"
  );

  // And a host built with a finished restart simply carries no count.
  let row =
    HostRow::new("web1", settled(Outcome::Ok), settled(Outcome::Ok), "gen-42")
      .restarting(8, 8);
  assert!(row.units.is_none());
}

/// Scenario: A failed host keeps its row and its reason.
///
/// "its row remains with its reason, it is never dropped, and the
/// remaining hosts proceed."
#[test]
fn a_failed_host_keeps_its_row_and_its_reason() {
  let board = HostBoard::new("gen-42", vec![
    HostRow::new("web1", settled(Outcome::Ok), settled(Outcome::Ok), "gen-42"),
    HostRow::new("web2", settled(Outcome::Fail), RowState::Pending, "gen-41")
      .failed_because("ssh: connection refused"),
    HostRow::new("db1", RowState::Running, RowState::Pending, "gen-41"),
  ]);
  let rendered = render(board);

  let web2 = rendered
    .lines()
    .find(|l| l.contains("web2"))
    .expect("the failed host keeps its row");
  assert!(
    web2.contains("ssh: connection refused"),
    "and its reason, on the row: {web2:?}"
  );

  // The remaining hosts proceed: they are still on the board.
  assert!(rendered.contains("web1"), "{rendered}");
  assert!(rendered.contains("db1"), "{rendered}");

  // And the board knows it failed, which is what decides the exit code.
  assert!(
    View::board(ViewName::DeployTty, Board {
      bands: vec![Band {
        label:  "hosts".to_owned(),
        blocks: vec![Block::HostBoard(HostBoard::new("gen-42", vec![
          HostRow::new(
            "web2",
            settled(Outcome::Fail),
            RowState::Pending,
            "gen-41",
          ),
        ]))],
      }],
    })
    .is_failure()
  );
}

// ---------------------------------------------------------------------
// Requirement: No percentage is averaged across phases
// ---------------------------------------------------------------------

/// "A count may overlap, a bar may not."
///
/// The board reports arrivals as a count, never as a fraction across
/// phases whose units differ.
#[test]
fn progress_is_a_count_never_a_percentage() {
  let board = mid_rollout();
  assert_eq!(board.arrived(), 1, "one of three has reached the target");

  let rendered = render(mid_rollout());
  assert!(rendered.contains("1 of 3"), "{rendered}");
  assert!(
    !rendered.contains('%'),
    "no percentage anywhere:\n{rendered}"
  );
}

/// No host row carries a build fraction: the derivations are shared
/// across hosts, and such a fraction would imply per-host building that
/// is not happening.
#[test]
fn no_host_row_carries_a_fraction() {
  let rendered = render(mid_rollout());

  for line in rendered.lines().filter(|l| l.contains("copy")) {
    assert!(
      !line.contains('%'),
      "a host row carries no fraction: {line:?}"
    );
  }
}

// ---------------------------------------------------------------------
// The board is not a ninth component
// ---------------------------------------------------------------------

/// `xi-output-components` says the inventory "grows by exactly eight for
/// the state and reference surfaces", and names all eight. `deploy.tty`
/// streams, so a host board is not one of them.
///
/// Filing it as a ninth would falsify that count and the test in
/// `xi-design-component` that holds it. It is a `Block`, and
/// `xi-design-component` draws it as a third `Drawable` arm beside the six
/// primitives and the eight components.
///
/// This test guards the half that lives here: the board is reachable as
/// a `Block` and answers for its own failure, without being routed
/// through any component.
#[test]
fn the_host_board_is_a_block_in_its_own_right() {
  let failing = Block::HostBoard(HostBoard::new("gen-42", vec![HostRow::new(
    "web2",
    settled(Outcome::Fail),
    RowState::Pending,
    "gen-41",
  )]));
  assert!(failing.is_failure(), "a block answers for its own failure");

  let passing = Block::HostBoard(HostBoard::new("gen-42", vec![HostRow::new(
    "web1",
    settled(Outcome::Ok),
    settled(Outcome::Ok),
    "gen-42",
  )]));
  assert!(!passing.is_failure());
}
