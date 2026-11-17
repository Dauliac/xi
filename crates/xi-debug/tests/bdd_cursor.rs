//! The `(derivation, phase)` cursor, and the commands that move it.
//!
//! Task 11.2 of `openspec/changes/xi-output-design-system/tasks.md`,
//! bead `xi-l5pq.12.2`. The requirements are in the `xi-output-debug`
//! delta:
//!
//! > The cursor is a derivation and a phase, and both are steppable
//! > The session names the command that produced each step
//! > A non-idempotent phase warns before it is re-run
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # What these tests can and cannot establish
//!
//! They run no shell and read no environment, so none of them proves
//! that `unpackPhase` is undefined in a particular process. What they
//! establish is the half a model can: that there is no way to obtain a
//! command from this crate that does not carry its own sourcing, and no
//! way to obtain one at all from a cursor that was never told which
//! script to source. Saying which half is part of the requirement; a
//! guarantee read wider than it is, is the kind that fails quietly.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::collections::BTreeSet;

use xi_debug::{
  Cursor,
  DebugConfig,
  Fidelity,
  NoStep,
  Phase,
  Realise,
  Replay,
  Session,
  Standing,
};
use xi_view::{
  BuildContext,
  Failure,
  Layer,
  Origin,
  Outcome,
  PathRef,
  Plain,
  Renderer,
  View,
};

fn derivation() -> PathRef {
  PathRef::store("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello-2.12.drv")
}

fn next_derivation() -> PathRef {
  PathRef::store("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-world-1.0.drv")
}

fn script() -> PathRef {
  PathRef::store("/nix/store/cccccccccccccccccccccccccccccccc-stdenv/setup")
}

fn session(cursor: Cursor) -> Session {
  Session::over(
    cursor,
    Failure::rejected(Layer::Build, "builder for hello-2.12 exited 1"),
    vec!["error: nope".to_owned()],
    Fidelity::Kept(PathRef::worktree("/tmp/nix-build-hello-2.12.drv-0")),
    DebugConfig::default(),
  )
}

fn rendered(view: &View) -> String {
  Plain::new().render_to_string(view)
}

// ---------------------------------------------------------------------
// Requirement: the cursor is a derivation and a phase, both steppable
// ---------------------------------------------------------------------

#[test]
fn phases_are_callable_because_the_setup_script_defines_them() {
  // GIVEN a derivation environment with the stdenv setup script sourced
  let cursor = Cursor::sourced(derivation(), script());

  // WHEN the session starts
  assert_eq!(cursor.phase(), Some(Phase::FIRST));
  assert_eq!(cursor.script(), Some(&script()));

  // THEN each phase function is callable by name: every phase has a
  // name, the names are distinct, and each is the shell function
  // stdenv's setup script defines.
  let names: BTreeSet<&str> =
    Phase::ALL.iter().map(|phase| phase.function()).collect();
  assert_eq!(names.len(), Phase::ALL.len(), "two phases share a name");
  for phase in Phase::ALL {
    let name = phase.function();
    assert!(name.ends_with("Phase"), "{name} is not a phase function");
    assert!(
      name.chars().all(|c| c.is_ascii_alphanumeric()),
      "{name} is not callable as a shell function name"
    );
    assert_eq!(Phase::of_function(name), Some(phase), "{name}");
  }

  // AND that is what makes phase-level stepping possible at all: the
  // cursor reaches every one of them, in the order `genericBuild` runs
  // them, by stepping.
  let mut at = cursor;
  let mut walked = vec![at.phase().expect("a sourced cursor has a phase")];
  while let Ok(next) = at.stepped() {
    at = next;
    walked.push(at.phase().expect("a stepped cursor has a phase"));
  }
  assert_eq!(walked, Phase::ALL.to_vec());
}

#[test]
fn sourcing_is_required_not_implied_by_a_dev_shell() {
  // GIVEN a dev shell entered without sourcing the setup script
  let cursor = Cursor::on(derivation());
  assert_eq!(cursor.standing(), &Standing::BeforeSourcing);

  // WHEN a phase function is called
  // THEN it is undefined: there is no phase coordinate to call one
  // from, so the session has no command to print and says so rather
  // than printing one that would not run.
  assert_eq!(cursor.phase(), None);
  assert_eq!(cursor.script(), None);
  assert_eq!(cursor.step(), None);
  assert_eq!(cursor.replay(), None);
  assert_eq!(cursor.stepped().unwrap_err(), NoStep::NotSourced);
  assert_eq!(cursor.backed().unwrap_err(), NoStep::NotSourced);

  // AND the session states the absence rather than dropping the row.
  let page = rendered(&session(cursor).state());
  assert!(page.contains("phase:"), "the row is missing:\n{page}");
  assert!(page.contains(NoStep::NotSourced.describe()), "{page}");
  assert!(!page.contains("runs:"), "a command was printed:\n{page}");

  // AND the session MUST source the script rather than assume the
  // shell provides the phases: every command it can produce sources
  // first. The last assertion is the control, because a `command()`
  // that returned the bare function name would satisfy the other two.
  for phase in Phase::ALL {
    let step = Cursor::sourced(derivation(), script())
      .at(phase)
      .step()
      .expect("a sourced cursor has a step");
    let command = step.command();
    assert!(
      command.starts_with(&format!(". {}", script().spelled())),
      "{command} does not source the script"
    );
    assert!(command.ends_with(phase.function()), "{command}");
    assert_ne!(command, phase.function(), "the sourcing was dropped");
  }
}

#[test]
fn one_derivation_can_be_realised_alone() {
  // GIVEN a cursor on a single derivation
  let entry = session(Cursor::sourced(derivation(), script())).enter();
  let mut prompt = entry.into_prompt();
  assert_eq!(prompt.cursor().derivation(), &derivation());
  assert!(prompt.what_runs().is_some(), "the cursor starts sourced");

  // WHEN the operator continues to the next derivation
  let realise: Realise = prompt.continue_to(next_derivation());

  // THEN exactly that derivation is realised, not the whole closure.
  // The value holds one derivation, and the command selects that
  // derivation's own outputs rather than whatever the path aliases.
  assert_eq!(realise.derivation(), &next_derivation());
  assert_eq!(
    realise.command(),
    format!("nix build {}^*", next_derivation().spelled())
  );

  // AND it is the one being continued to, not the one being left. The
  // control: a `continuing` that realised the old derivation would
  // satisfy "exactly one derivation" and be wrong.
  assert!(!realise.command().contains(derivation().path()));

  // AND the cursor moved with it, losing the phase coordinate: the
  // phase functions that were sourced belong to the derivation being
  // left, so carrying them across would be a cursor whose command
  // builds the wrong thing.
  assert_eq!(prompt.cursor().derivation(), &next_derivation());
  assert_eq!(prompt.cursor().phase(), None);
  assert_eq!(prompt.what_runs(), None);
}

#[test]
fn the_two_coordinates_step_independently() {
  // "both are steppable", read as the requirement states it: moving one
  // coordinate is not moving the other.
  let entry = session(Cursor::sourced(derivation(), script())).enter();
  let mut prompt = entry.into_prompt();

  // The phase coordinate moves while the derivation stays.
  assert_eq!(prompt.step(), Ok(Phase::Patch));
  assert_eq!(prompt.step(), Ok(Phase::Configure));
  assert_eq!(prompt.back(), Ok(Phase::Patch));
  assert_eq!(prompt.cursor().derivation(), &derivation());

  // The derivation coordinate moves without being told a phase.
  let _ = prompt.continue_to(next_derivation());
  assert_eq!(prompt.cursor().derivation(), &next_derivation());

  // And sourcing puts the phase coordinate back, at the first phase.
  assert_eq!(prompt.source(script()), Phase::FIRST);
  assert_eq!(prompt.cursor().phase(), Some(Phase::FIRST));
}

#[test]
fn a_step_does_not_wrap_at_either_end() {
  // A cursor that returned to the first phase after the last would be
  // the session inventing a step the build does not have, and the
  // refusal names its reason rather than being a bare `None`.
  let first = Cursor::sourced(derivation(), script()).at(Phase::FIRST);
  assert_eq!(first.backed().unwrap_err(), NoStep::AtFirstPhase);

  let last = Cursor::sourced(derivation(), script())
    .at(*Phase::ALL.last().expect("the table is not empty"));
  assert_eq!(last.stepped().unwrap_err(), NoStep::AtLastPhase);

  // The control: in the middle, both directions move.
  let middle = Cursor::sourced(derivation(), script()).at(Phase::Build);
  assert_eq!(middle.stepped().unwrap().phase(), Some(Phase::Check));
  assert_eq!(middle.backed().unwrap().phase(), Some(Phase::Configure));
}

// ---------------------------------------------------------------------
// Requirement: the session names the command that produced each step
// ---------------------------------------------------------------------

#[test]
fn a_phases_own_command_is_shown() {
  // GIVEN a cursor on a phase
  let cursor = Cursor::sourced(derivation(), script()).at(Phase::Build);
  let entry = session(cursor).enter();
  let prompt = entry.prompt();

  // WHEN the operator asks what runs
  let step = prompt.what_runs().expect("a sourced cursor has a step");

  // THEN the command for that phase is printed, so it can be run or
  // audited by hand.
  assert_eq!(step.phase(), Phase::Build);
  assert_eq!(
    step.command(),
    format!(". {} && buildPhase", script().spelled())
  );

  // AND it is on the page, not merely in the model.
  let page = rendered(&prompt.state());
  assert!(page.contains("runs:"), "the row is missing:\n{page}");
  assert!(page.contains(&step.command()), "{page}");

  // AND it is the command for the phase at the cursor rather than a
  // fixed one: the control is that moving the cursor changes it.
  let mut moved =
    session(Cursor::sourced(derivation(), script()).at(Phase::Build))
      .enter()
      .into_prompt();
  assert_eq!(moved.step(), Ok(Phase::Check));
  let after = moved.what_runs().expect("a sourced cursor has a step");
  assert_ne!(after.command(), step.command());
  assert!(after.command().ends_with("checkPhase"));
}

// ---------------------------------------------------------------------
// Requirement: a non-idempotent phase warns before it is re-run
// ---------------------------------------------------------------------

#[test]
fn a_warning_precedes_a_risky_replay() {
  for phase in Phase::ALL.into_iter().filter(|p| !p.is_replayable()) {
    // GIVEN a phase known not to be idempotent
    let cursor = Cursor::sourced(derivation(), script()).at(phase);

    // WHEN the operator replays it
    let replay = cursor.replay().expect("a sourced cursor can replay");

    // THEN a warning is shown first: it is readable off the replay
    // without doing anything else, and it names the phase and what a
    // second run would do.
    let warning = replay
      .warning()
      .unwrap_or_else(|| panic!("{phase} replayed without a warning"));
    assert_eq!(warning.outcome, Outcome::Warn);
    assert!(warning.text.contains(phase.function()), "{warning:?}");
    let risk = phase.replay_risk().expect("a risky phase states its risk");
    assert!(warning.text.contains(risk), "{warning:?}");

    // AND the replay proceeds only on confirmation: there is no step to
    // be had from the replay itself, and the only way to one consumes
    // the warning.
    assert_eq!(replay.step(), None);
    let Replay::Risky(risky) = replay else {
      panic!("{phase} is risky but was not handed over as risky");
    };
    assert_eq!(risky.warning().outcome, Outcome::Warn);
    let step = risky.confirmed();
    assert_eq!(step.phase(), phase);
    assert!(step.command().ends_with(phase.function()));
  }
}

#[test]
fn a_replayable_phase_is_handed_over_without_a_warning() {
  // The positive control. Every assertion above is about the presence
  // of a warning, and a `replay()` that warned about everything would
  // pass all of them while making the warning worthless.
  let replayable: Vec<Phase> = Phase::ALL
    .into_iter()
    .filter(|phase| phase.is_replayable())
    .collect();
  assert!(!replayable.is_empty(), "every phase warns, so none informs");
  assert!(
    replayable.len() < Phase::ALL.len(),
    "no phase warns, so the warning is unreachable"
  );

  for phase in replayable {
    let replay = Cursor::sourced(derivation(), script())
      .at(phase)
      .replay()
      .expect("a sourced cursor can replay");
    assert_eq!(replay.warning(), None, "{phase} warned");
    let step = replay.step().unwrap_or_else(|| panic!("{phase}"));
    assert_eq!(step.phase(), phase);
    assert!(matches!(replay, Replay::Safe(_)));
  }
}

#[test]
fn a_verdict_and_the_sentence_behind_it_cannot_disagree() {
  // `is_replayable` is derived from `replay_risk`, so a phase that
  // acquired a risk without losing its verdict is not representable.
  // Asserted here as well, because "derived" is a property of today's
  // implementation and this is the property that matters.
  for phase in Phase::ALL {
    assert_eq!(
      phase.is_replayable(),
      phase.replay_risk().is_none(),
      "{phase} says one thing and its reason says another"
    );
  }
}

// ---------------------------------------------------------------------
// One vocabulary for "which phase"
// ---------------------------------------------------------------------

#[test]
fn the_phase_nix_reports_is_the_phase_the_cursor_steps() {
  // `xi-view` holds the phase nix named as a string, because nix can
  // name a phase this table does not know. This crate holds the nine
  // stdenv phases as a table, because a cursor needs a successor and a
  // string has none. Those are two questions, not two vocabularies,
  // and this is the one mapping between them: nix's `setPhase` action
  // carries `$curPhase`, which is the shell function's name.
  for phase in Phase::ALL {
    let context = BuildContext::new(derivation().path(), Origin::Local)
      .in_phase(phase.function());
    let reported = context.phase().expect("the context names a phase");
    assert_eq!(Phase::of_function(reported), Some(phase));
    assert_eq!(
      Cursor::sourced(derivation(), script())
        .at_reported(reported)
        .phase(),
      Some(phase)
    );
  }

  // AND a phase this table does not know leaves the cursor where it
  // was, rather than inventing a coordinate it could not step away
  // from. A derivation that overrode `phases` reaches exactly this.
  let cursor = Cursor::sourced(derivation(), script()).at(Phase::Build);
  assert_eq!(
    cursor.at_reported("frobnicatePhase").phase(),
    Some(Phase::Build)
  );
  assert_eq!(Phase::of_function("frobnicatePhase"), None);
}

#[test]
fn a_phase_cannot_be_set_before_the_script_is_sourced() {
  // The silent half of `at`, stated rather than left to be discovered.
  // A cursor that took the phase here would be holding a coordinate
  // with no script to run it from, which is the scenario this crate
  // exists to make unrepresentable.
  let before = Cursor::on(derivation()).at(Phase::Install);
  assert_eq!(before.phase(), None);
  assert_eq!(before.standing(), &Standing::BeforeSourcing);

  let before = Cursor::on(derivation()).at_reported("installPhase");
  assert_eq!(before.phase(), None);

  // The control: once sourced, both of them land.
  let after = Cursor::sourced(derivation(), script()).at(Phase::Install);
  assert_eq!(after.phase(), Some(Phase::Install));
  assert_eq!(
    Cursor::sourced(derivation(), script())
      .at_reported("installPhase")
      .phase(),
    Some(Phase::Install)
  );
}
