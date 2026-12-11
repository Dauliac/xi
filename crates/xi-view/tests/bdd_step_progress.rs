//! The step board's `n of m`: it measures settledness, not
//! outcome-production.
//!
//! Bead xi-kudt. The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-views/spec.md`,
//! under "A skipped step counts as done".

#![expect(clippy::expect_used, reason = "Fine in tests")]

use xi_view::{Outcome, RowState, SkipCause, Step, StepBoard};

/// Scenario: A skipped step counts as done.
///
/// The routine shape of `xi ci` on a remote flake: every step succeeds
/// and the health check skips. An `n of m` that never reaches `m` on a
/// successful run reads as unfinished work, which is what this count
/// previously did by counting rows with an outcome rather than rows
/// that will not change again.
#[test]
fn a_skipped_step_counts_as_done() {
  let board = StepBoard::new(vec![
    Step::new("lint", RowState::Settled(Outcome::Ok)),
    Step::new("build", RowState::Settled(Outcome::Ok)),
    Step::new(
      "health-check",
      RowState::Skipped(SkipCause::NotApplicable {
        because: "remote flake".to_owned(),
      }),
    ),
  ]);

  let progress = board.progress();
  assert_eq!(
    (progress.done, progress.total),
    (3, 3),
    "a successful run with a skip must read m of m, not stall at n"
  );
}

/// The counterpart that keeps the count honest: rows that CAN still
/// change stay outstanding, so the fix cannot have been "count every
/// row".
#[test]
fn pending_and_running_rows_stay_outstanding() {
  let board = StepBoard::new(vec![
    Step::new("lint", RowState::Settled(Outcome::Ok)),
    Step::new("build", RowState::Running),
    Step::new("health-check", RowState::Pending),
  ]);

  let progress = board.progress();
  assert_eq!(
    (progress.done, progress.total),
    (1, 3),
    "a row that can still change is not done"
  );
}

/// The skip cause survives the counting change: reaching the total
/// conceals nothing the board does not still say.
#[test]
fn the_skipped_row_keeps_its_cause() {
  let state = RowState::Skipped(SkipCause::NotApplicable {
    because: "remote flake".to_owned(),
  });
  assert!(state.is_final(), "a skipped row is final");
  assert!(
    state.word().contains("remote flake"),
    "the cause still renders: {}",
    state.word()
  );
}
