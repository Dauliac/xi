//! `xi ci` and `xi test` as a `pipeline.tty` / `pipeline.ci`.
//!
//! Task 12.1. [`view`] is pure: it takes the declared step sequence and
//! whatever is known about each step so far, and returns a [`View`]. It
//! consults no terminal, runs no step and shells out to nothing. `ci.rs`
//! keeps the half that actually runs them.
//!
//! # What this replaces, and why the old shape could not be patched
//!
//! `ci.rs::print_step_result` prints one step at a time, as that step
//! settles. A step that has not started yet has nothing to print, so it
//! is absent from the output entirely. That is the defect
//! `xi-output-views` names: "omitting a waiting step would understate the
//! work". The membership of the board is the fix, and membership is a
//! property of the whole sequence rather than of any one result, so it
//! cannot be expressed by a function that is handed one result at a time.
//!
//! [`declared`] is therefore the entry point: it returns every step in
//! the sequence, in declaration order, as `Pending`. Callers settle rows
//! as results arrive. A step can only vanish from the board by being
//! removed from `declared`, which is a visible edit.
//!
//! # Why there is no percentage here
//!
//! [`StepBoard::progress`] reports `done` and `total` and nothing else.
//! The steps of a pipeline are not commensurable: a lock check and a
//! build are both one step and are not the same quantity of work, so a
//! proportion computed over them describes nothing. This module never
//! divides the two, and `a_step_count_is_not_a_percentage` holds it to
//! that.
//!
//! # OPEN QUESTION: how a skipped step counts, which the spec does not say
//!
//! [`StepBoard::progress`] counts a row as done when
//! `RowState::outcome()` is `Some`, and that answers `Some` only for
//! `Settled`. A `Skipped` row is therefore NOT counted, and no scenario
//! in `xi-output-views` decides the case either way.
//!
//! That has a visible consequence here rather than in the abstract.
//! `ci.rs::step_health_check` returns `Skipped` for a remote flake, so a
//! run that succeeds completely still ends with the board reading `6 of
//! 7`. An operator reads that as unfinished work.
//!
//! Three ways out, and choosing between them is not this module's call:
//!
//! 1. Leave it. `done` means "produced an outcome", a skipped step produced
//!    none, and the renderer says `6 of 7, 1 skipped` so nothing is hidden.
//!    Costs an operator a double-take on every skip.
//! 2. Map a skipped step to `Settled(Outcome::Info)` here. The count reaches
//!    its total, but the row loses [`SkipCause`], which exists precisely to say
//!    WHY a step did not run.
//! 3. Change `StepBoard::progress` to count `Skipped` as settled. The honest
//!    fix if `done` means "will not change again", but it is a semantic change
//!    to a shared crate with other consumers.
//!
//! This module takes none of them: it maps states faithfully and leaves
//! the count as the model computes it. `a_step_count_is_not_a_percentage`
//! asserts the real behaviour so whichever way this is resolved, the test
//! moves with it deliberately rather than silently.
//!
//! # Why the build step carries a `Tree` rather than drawing one
//!
//! [`xi_view::Step::expands`] is `Option<Tree>`, documented as "the same
//! `Tree` a build draws; there is no second tree layout". So the build
//! step is a row whose sub-tree is the component `build.tty` already
//! uses. This module never constructs an alternative layout for it, and
//! `the_build_step_is_not_a_second_layout` asserts that the type on that
//! field is the shared one.

use xi_view::{
  Block,
  Outcome,
  Report,
  RowState,
  Step,
  StepBoard,
  Tree,
  View,
  ViewName,
};

/// Which rendering of the pipeline is wanted.
///
/// The two differ only in the view they name. Everything about the board
/// is identical, which is what makes them one view rendered twice rather
/// than two views: `xi-output-views` requires that a CI rendering carry
/// no opening rule, and an opening rule belongs to the live region, not
/// to this model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
  /// A terminal that holds the board still while the run proceeds.
  Tty,
  /// A pipe or a file. Append-only.
  Ci,
}

impl Surface {
  /// The view this surface names.
  const fn view_name(self) -> ViewName {
    match self {
      Self::Tty => ViewName::PipelineTty,
      Self::Ci => ViewName::PipelineCi,
    }
  }
}

/// Every declared step, pending.
///
/// The starting state of the board: the whole sequence, visible, none of
/// it started. Callers replace rows as results arrive.
#[must_use]
pub fn declared(names: &[&str]) -> Vec<Step> {
  names
    .iter()
    .map(|name| Step::new(*name, RowState::Pending))
    .collect()
}

/// Settle one step by name, leaving every other row untouched.
///
/// Returns `false` when no row carries that name, so a caller whose
/// declared names drift from the names it settles with finds out rather
/// than silently losing the row's state. That drift is not theoretical:
/// the first version of this module declared `"lock check"` while
/// `ci.rs` settles `"Lock check"`, which would have left every row
/// `Pending` for a whole run with nothing failing.
pub fn settle(steps: &mut [Step], name: &str, state: RowState) -> bool {
  for step in steps.iter_mut() {
    if step.name == name {
      step.state = state;
      return true;
    }
  }
  false
}

/// Attach the build tree to a named step.
///
/// The same [`Tree`] `build.tty` draws. Returns `false` when no row
/// carries that name.
///
/// Takes the name rather than hardcoding one. The build step's name is
/// decided at runtime by the resolved backend, so it is
/// `"Build all (devour-flake)"` or `"Build all (nix-fast-build)"` and
/// never a fixed word. An earlier version matched on `"build"`, which
/// matches neither and would have silently attached the tree to nothing.
pub fn expand(steps: &mut [Step], name: &str, tree: Tree) -> bool {
  for step in steps.iter_mut() {
    if step.name == name {
      step.expands = Some(tree);
      return true;
    }
  }
  false
}

/// The pipeline as a view.
///
/// Pure. The board is the whole declared sequence, whatever state each
/// row is in.
#[must_use]
pub fn view(steps: Vec<Step>, surface: Surface) -> View {
  let board = StepBoard::new(steps);
  View::report(
    surface.view_name(),
    Report::new().with(Block::StepBoard(board)),
  )
}

/// A settled row from an outcome, for the common case.
#[must_use]
pub const fn settled(outcome: Outcome) -> RowState {
  RowState::Settled(outcome)
}

#[cfg(test)]
#[allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::unreachable,
  clippy::missing_panics_doc
)]
mod tests {
  use xi_view::{Listing, SkipCause, TreeNode};

  use super::*;

  /// The step names `ci.rs` actually uses.
  ///
  /// Deliberately local to the tests. The first version of this module
  /// published a `CI_STEPS` constant and got every spelling wrong:
  /// `ci.rs` writes `"Lock check"`, not `"lock check"`, and two of the
  /// seven names are decided at runtime (`"Eval all systems"` versus
  /// `"Eval current system"` by the flag, and the build label by the
  /// resolved backend). `settle` matches on the name, so a published
  /// catalogue that disagreed with the real spellings made the board a
  /// silent no-op: every row stayed `Pending` for a whole run and
  /// nothing failed.
  ///
  /// The authoritative list is now built in `ci.rs` from the same
  /// expressions the `StepResult`s use, so the two cannot disagree. This
  /// copy exists only to give these tests a realistic seven-row board,
  /// and it takes the all-systems and devour-flake spellings.
  const CI_STEPS: &[&str] = &[
    "Lock check",
    "Health check",
    "Eval all systems",
    "Eval tests",
    "Eval lib",
    "Build all (devour-flake)",
    "Extra outputs",
  ];

  fn board_of(view: &View) -> &StepBoard {
    let xi_view::Body::Report(report) = &view.body else {
      panic!("a pipeline view is a report");
    };
    for block in &report.blocks {
      if let Block::StepBoard(board) = block {
        return board;
      }
    }
    panic!("a pipeline view carries a StepBoard");
  }

  /// Scenario: A step that has not started is shown, not omitted.
  ///
  /// GIVEN a pipeline whose later steps are still waiting
  /// WHEN it is rendered
  /// THEN every declared step has a row carrying its state
  #[test]
  fn a_step_that_has_not_started_is_shown_not_omitted() {
    let mut steps = declared(CI_STEPS);
    // Only the first two have run. The rest are still waiting.
    assert!(settle(&mut steps, "Lock check", settled(Outcome::Ok)));
    assert!(settle(&mut steps, "Health check", settled(Outcome::Warn)));

    let view = view(steps, Surface::Tty);
    let board = board_of(&view);

    assert_eq!(
      board.steps.len(),
      CI_STEPS.len(),
      "every declared step keeps a row, including the ones still waiting"
    );
    for (row, name) in board.steps.iter().zip(CI_STEPS) {
      assert_eq!(&row.name, name, "rows stay in declaration order");
    }

    let waiting: Vec<&str> = board
      .steps
      .iter()
      .filter(|s| s.state == RowState::Pending)
      .map(|s| s.name.as_str())
      .collect();
    assert_eq!(
      waiting,
      vec![
        "Eval all systems",
        "Eval tests",
        "Eval lib",
        "Build all (devour-flake)",
        "Extra outputs"
      ],
      "a waiting step carries Pending rather than being absent"
    );
  }

  /// The control for the scenario above.
  ///
  /// An assertion that every declared step is present passes trivially if
  /// `declared` returns the whole set and nothing can remove a row. This
  /// shows the board really does reflect what it was handed, so the test
  /// above is measuring membership rather than restating a constant.
  #[test]
  fn the_board_reflects_the_steps_it_was_handed() {
    let view = view(declared(&["only one"]), Surface::Tty);
    assert_eq!(board_of(&view).steps.len(), 1);
    assert_eq!(board_of(&view).steps[0].name, "only one");
  }

  /// The call site in `ci.rs` is not a silent no-op.
  ///
  /// `ci.rs` renders this board through `Plain::bare()`. If `Plain` did
  /// not handle `Block::StepBoard`, that call would emit an empty string
  /// and `xi ci` would print nothing extra, while every test above kept
  /// passing: they assert over the MODEL, not over the bytes. So the
  /// renderer is exercised here, and the output is required to name
  /// every declared step.
  #[test]
  fn the_board_renders_to_text_that_names_every_step() {
    use xi_view::{Plain, Renderer as _};

    let view = view(declared(CI_STEPS), Surface::Ci);
    let text = Plain::bare().render_to_string(&view);

    assert!(
      !text.trim().is_empty(),
      "Plain must render a StepBoard; an empty string here means the ci.rs \
       call site prints nothing"
    );
    for name in CI_STEPS {
      assert!(
        text.contains(name),
        "the rendered board names `{name}`:\n{text}"
      );
    }
    // AND a waiting step says so in the text, which is the whole point
    // of showing it before it starts.
    assert!(
      text.contains("pending"),
      "a waiting row states its state:\n{text}"
    );
  }

  /// An undeclared step is not a waiting step.
  ///
  /// The scenario's claim is about the DECLARED set. `xi ci --no-eval`
  /// never spawns the eval step, so a row for it would overstate the
  /// work in the same way that omitting a waiting step understates it.
  #[test]
  fn a_step_this_invocation_disabled_has_no_row() {
    // What `ci.rs` hands over when `--no-eval` and no extra-outputs are
    // configured: it filters the list before building the board, so an
    // undeclared step never becomes a row at all.
    let plan: Vec<&str> = CI_STEPS
      .iter()
      .copied()
      .filter(|n| *n != "Eval all systems" && *n != "Extra outputs")
      .collect();
    let steps = declared(&plan);
    let names: Vec<&str> = steps.iter().map(|s| s.name.as_str()).collect();

    assert_eq!(names, vec![
      "Lock check",
      "Health check",
      "Eval tests",
      "Eval lib",
      "Build all (devour-flake)",
    ]);
    assert!(
      !names.contains(&"Eval all systems"),
      "a disabled step is absent, not Pending forever"
    );
  }

  /// Scenario: The build step is not a second layout.
  ///
  /// GIVEN a pipeline that reaches its build step
  /// WHEN it is rendered
  /// THEN the build step expands into the same Tree as `build.tty`, and
  ///      no second tree layout exists
  #[test]
  fn the_build_step_is_not_a_second_layout() {
    let mut steps = declared(CI_STEPS);
    assert!(settle(
      &mut steps,
      "Build all (devour-flake)",
      RowState::Running
    ));
    let tree = Tree {
      root: TreeNode {
        label:    "hello".to_owned(),
        state:    RowState::Running,
        origin:   None,
        timing:   None,
        children: Listing::all(Vec::new()),
      },
    };
    assert!(
      expand(&mut steps, "Build all (devour-flake)", tree),
      "the declared sequence has a build row to expand"
    );

    let view = view(steps, Surface::Tty);
    let board = board_of(&view);

    let build = board
      .steps
      .iter()
      .find(|s| s.name == "Build all (devour-flake)")
      .expect("the build row");

    // The field is `Option<Tree>`, so what it holds is the shared
    // component by construction. The assertion worth making is that this
    // module puts the tree THERE rather than rendering one beside the
    // board: a second layout would have to live somewhere else in the
    // report, and there is nowhere else.
    assert!(build.expands.is_some(), "the build step carries its tree");
    assert_eq!(
      board.steps.iter().filter(|s| s.expands.is_some()).count(),
      1,
      "exactly one row expands, and it is the build row"
    );

    let xi_view::Body::Report(report) = &view.body else {
      unreachable!()
    };
    assert_eq!(
      report.blocks.len(),
      1,
      "the board is the whole body; a second tree would need a second block \
       and there is none"
    );
  }

  /// Scenario: A step count is not a percentage.
  ///
  /// GIVEN a pipeline of four steps of unequal duration
  /// WHEN progress is shown
  /// THEN it is shown as `n of m`, never as a bar or a percentage
  #[test]
  fn a_step_count_is_not_a_percentage() {
    let names = ["quick", "slow", "slower", "slowest"];
    let mut steps = declared(&names);
    assert!(settle(&mut steps, "quick", settled(Outcome::Ok)));
    assert!(settle(&mut steps, "slow", settled(Outcome::Fail)));
    assert!(settle(
      &mut steps,
      "slower",
      RowState::Skipped(SkipCause::EarlierStepFailed {
        step: "slow".to_owned(),
      })
    ));

    let view = view(steps, Surface::Tty);
    let progress = board_of(&view).progress();

    // TWO of four, not three. A skipped step is NOT counted as done,
    // because `StepBoard::progress` counts rows whose `RowState::outcome`
    // is `Some`, and `outcome()` answers `Some` only for `Settled`. This
    // test asserts the model's actual behaviour rather than the author's
    // first assumption; see the open question in this module's docs.
    assert_eq!(progress.done, 2);
    assert_eq!(progress.total, 4);

    // The model exposes two integers and no third quantity. There is no
    // ratio, no fraction and no percentage to read, which is the point:
    // the four steps are of unequal duration, so a proportion over them
    // would describe nothing.
    assert_ne!(
      progress.done, progress.total,
      "the fixture is mid-run, so a renderer tempted to divide has a \
       non-trivial ratio available and must still not produce one"
    );
  }

  /// The two surfaces name two views and are otherwise one model.
  #[test]
  fn the_two_surfaces_differ_only_in_the_view_they_name() {
    let tty = view(declared(CI_STEPS), Surface::Tty);
    let ci = view(declared(CI_STEPS), Surface::Ci);

    assert_eq!(tty.name, ViewName::PipelineTty);
    assert_eq!(ci.name, ViewName::PipelineCi);
    assert_eq!(
      board_of(&tty).steps,
      board_of(&ci).steps,
      "the board is identical; the opening rule is the live region's \
       business, not this model's"
    );
  }

  /// A renamed step in `ci.rs` must not silently lose its row.
  #[test]
  fn settling_an_unknown_step_reports_failure_rather_than_passing() {
    let mut steps = declared(CI_STEPS);
    assert!(
      !settle(&mut steps, "no such step", settled(Outcome::Ok)),
      "settle reports when it matched nothing"
    );
    assert!(
      steps.iter().all(|s| s.state == RowState::Pending),
      "and changes nothing"
    );
  }
}
