//! The cursor: a derivation and a phase, and the commands that move it.
//!
//! # Why the phase coordinate is a variant and not an `Option`
//!
//! > **GIVEN** a dev shell entered without sourcing the setup script
//! > **WHEN** a phase function is called
//! > **THEN** it is undefined, so the session MUST source the script
//! > rather than assume a dev shell provides the phases
//!
//! A phase is callable *because* the setup script defined a function of
//! that name. A cursor standing on a phase is therefore a cursor that
//! knows which script defined it, and [`Standing::At`] carries both. An
//! `Option<Phase>` beside an `Option<PathRef>` would let the two be set
//! independently, which is a phase nothing defines, which is the
//! scenario above written down as a value.
//!
//! It is also why [`Step::command`] always spells the sourcing. A line
//! reading `unpackPhase` on its own is a line that does not run in a
//! shell the script was not sourced into, and a printed command that
//! does not run is the defect this change exists to remove.
//!
//! # What this cannot claim
//!
//! That `unpackPhase` is undefined in any particular shell. This crate
//! runs nothing and reads no environment. What it guarantees is the
//! half a model can: there is no way to obtain a command from it that
//! does not carry its own sourcing, and no way to obtain one at all
//! from a cursor that has not been told which script to source.

use xi_view::{Note, Outcome, PathRef};

use crate::phase::Phase;

/// Where the cursor stands within a derivation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Standing {
  /// The setup script at this path was sourced, and the cursor is on
  /// this phase.
  At {
    /// The script whose sourcing defined the phase functions.
    script: PathRef,
    /// The phase the cursor is on.
    phase:  Phase,
  },
  /// The setup script has not been sourced. There is no phase
  /// coordinate, because nothing has defined one.
  BeforeSourcing,
}

/// Why a step did not happen.
///
/// Never a bare refusal: every variant names the reason, the same way
/// [`SkipCause`](xi_view::SkipCause) does for a row that did not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoStep {
  /// The setup script has not been sourced, so there is no phase to
  /// step from.
  NotSourced,
  /// The cursor is on the first phase and was asked to go back.
  AtFirstPhase,
  /// The cursor is on the last phase and was asked to go on.
  AtLastPhase,
}

impl NoStep {
  /// The reason as a sentence fragment an operator can act on.
  #[must_use]
  pub const fn describe(self) -> &'static str {
    match self {
      Self::NotSourced => {
        "the setup script has not been sourced, so no phase is defined"
      },
      Self::AtFirstPhase => "already on the first phase",
      Self::AtLastPhase => "already on the last phase",
    }
  }
}

/// What runs at the cursor, spelled so it can be pasted or audited.
///
/// There is no constructor taking a phase alone. The script is not
/// decoration on the command; it is what makes the phase function exist,
/// so a step that had lost it would be a step whose command does not
/// run.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Step {
  script: PathRef,
  phase:  Phase,
}

impl Step {
  /// The phase this step runs.
  #[must_use]
  pub const fn phase(&self) -> Phase {
    self.phase
  }

  /// The script the command sources.
  #[must_use]
  pub const fn script(&self) -> &PathRef {
    &self.script
  }

  /// The command, as the operator would type it.
  ///
  /// `.` rather than `source`, because `.` is POSIX and the builder's
  /// shell is not guaranteed to be bash; and both halves in one line,
  /// because a shell function defined by the first half only exists for
  /// the second.
  #[must_use]
  pub fn command(&self) -> String {
    format!(". {} && {}", self.script.spelled(), self.phase.function())
  }
}

/// What asking to re-run the phase at the cursor produces.
///
/// Two cases and no third, because the question has two answers. A
/// surface that wanted to re-run a risky phase without showing the
/// warning would have to find a [`Step`] in the risky case, and the
/// only one there is behind [`RiskyReplay::confirmed`], which consumes
/// the warning to hand it over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replay {
  /// The phase can be re-run on an existing tree.
  Safe(Step),
  /// It cannot. The warning comes first.
  Risky(RiskyReplay),
}

impl Replay {
  /// The warning, when there is one.
  ///
  /// Readable without confirming anything, which is what "a warning is
  /// shown first" needs: a surface can print this and has no way to
  /// reach the step without taking the next, explicit action.
  #[must_use]
  pub const fn warning(&self) -> Option<&Note> {
    match self {
      Self::Safe(_) => None,
      Self::Risky(risky) => Some(&risky.warning),
    }
  }

  /// The step, when running it needs no confirmation.
  ///
  /// `None` for the risky case, and that is the point: the step is not
  /// absent from the value, it is unreachable without
  /// [`RiskyReplay::confirmed`].
  #[must_use]
  pub const fn step(&self) -> Option<&Step> {
    match self {
      Self::Safe(step) => Some(step),
      Self::Risky(_) => None,
    }
  }
}

/// A replay the session will not perform without being told again.
///
/// The step is private and there is no accessor. The only way to it is
/// [`Self::confirmed`], which takes `self` by value, so the warning is
/// spent in the act of going past it.
///
/// ```compile_fail
/// use xi_debug::{Cursor, Phase, Replay};
/// use xi_view::PathRef;
/// let cursor = Cursor::sourced(
///   PathRef::store("/nix/store/aaa-hello.drv"),
///   PathRef::store("/nix/store/bbb-stdenv/setup"),
/// )
/// .at(Phase::Unpack);
/// let Replay::Risky(risky) = cursor.replay().unwrap() else { panic!() };
/// // The field is private: a risky replay cannot be run around.
/// let _ = risky.step;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskyReplay {
  warning: Note,
  step:    Step,
}

impl RiskyReplay {
  /// What the operator is being warned about.
  #[must_use]
  pub const fn warning(&self) -> &Note {
    &self.warning
  }

  /// Proceed anyway.
  #[must_use]
  pub fn confirmed(self) -> Step {
    self.step
  }
}

/// What continuing to the next derivation asks nix to realise.
///
/// # One derivation, never a closure
///
/// > **GIVEN** a cursor on a single derivation
/// > **WHEN** the operator continues to the next derivation
/// > **THEN** exactly that derivation is realised, not the whole closure
///
/// The value holds one [`PathRef`] in a private, non-optional field.
/// There is no `Vec`, no second derivation and no flag that widens it,
/// so "realise everything that is left" has nothing to say itself with:
///
/// ```compile_fail
/// use xi_debug::Realise;
/// use xi_view::PathRef;
/// // There is no list of derivations to add to.
/// let mut realise = Realise::of(PathRef::store("/nix/store/aaa-a.drv"));
/// realise.derivations.push(PathRef::store("/nix/store/bbb-b.drv"));
/// ```
///
/// The command says the same thing. `^*` is a selector on *that*
/// derivation's own outputs; without it `nix build` is handed a path and
/// realises whatever the path happens to be an alias for.
///
/// What it does not claim is that nothing else gets built. A derivation
/// cannot be realised without its inputs, and nix will fetch or build
/// any that are missing. The claim is narrower and is the one the
/// scenario makes: the work asked for is one derivation's, not the
/// original target's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Realise {
  derivation: PathRef,
}

impl Realise {
  /// Realise exactly `derivation`.
  #[must_use]
  pub const fn of(derivation: PathRef) -> Self {
    Self { derivation }
  }

  /// The derivation, always present.
  #[must_use]
  pub const fn derivation(&self) -> &PathRef {
    &self.derivation
  }

  /// The command, as the operator would type it.
  #[must_use]
  pub fn command(&self) -> String {
    format!("nix build {}^*", self.derivation.spelled())
  }
}

/// A derivation, and where the session stands inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cursor {
  derivation: PathRef,
  standing:   Standing,
}

impl Cursor {
  /// A cursor on `derivation`, before the setup script has been
  /// sourced.
  ///
  /// This is what entering a dev shell gives you, and the phase
  /// coordinate is deliberately absent rather than defaulted: a cursor
  /// that claimed to be on `unpackPhase` in a shell where
  /// `unpackPhase` is undefined is the whole of the scenario this
  /// crate is answering.
  #[must_use]
  pub const fn on(derivation: PathRef) -> Self {
    Self {
      derivation,
      standing: Standing::BeforeSourcing,
    }
  }

  /// A cursor on `derivation` with `script` sourced, standing on the
  /// first phase.
  #[must_use]
  pub const fn sourced(derivation: PathRef, script: PathRef) -> Self {
    Self {
      derivation,
      standing: Standing::At {
        script,
        phase: Phase::FIRST,
      },
    }
  }

  /// The same cursor, moved to `phase`.
  ///
  /// Only meaningful once the script is sourced, and a cursor that is
  /// not sourced is returned unchanged rather than acquiring a phase:
  /// there is no script for the step's command to name, so a phase
  /// here would be a phase with no way to run it. That refusal is
  /// silent on purpose. It is not an error an operator made; it is the
  /// model declining to hold a coordinate nothing defines, and
  /// `tests/bdd_cursor.rs` states it rather than leaving it to be
  /// discovered.
  #[must_use]
  pub fn at(mut self, phase: Phase) -> Self {
    if let Standing::At { script, .. } = self.standing {
      self.standing = Standing::At { script, phase };
    }
    self
  }

  /// Place the cursor on the phase nix reported, when it named one
  /// this table knows.
  ///
  /// Nix's `setPhase` action carries `$curPhase`, which is the name of
  /// the shell function stdenv defined, so [`Phase::of_function`] is
  /// the whole of the mapping between what nix says and what the cursor
  /// steps. There is deliberately not a second table: a crate that kept
  /// its own spelling of "the build phase" beside
  /// [`BuildContext::phase`](xi_view::BuildContext::phase) would have
  /// two answers to one question, and two answers is how they drift.
  ///
  /// A derivation that overrode `phases` can report a name this table
  /// does not know. The cursor stays where it was rather than inventing
  /// a coordinate for a phase it cannot step away from.
  #[must_use]
  pub fn at_reported(self, reported: &str) -> Self {
    match Phase::of_function(reported) {
      Some(phase) => self.at(phase),
      None => self,
    }
  }

  /// Source `script`, which is what makes the phase functions exist.
  #[must_use]
  pub fn sourcing(mut self, script: PathRef) -> Self {
    let phase = self.phase().unwrap_or(Phase::FIRST);
    self.standing = Standing::At { script, phase };
    self
  }

  /// The derivation coordinate.
  #[must_use]
  pub const fn derivation(&self) -> &PathRef {
    &self.derivation
  }

  /// Where the cursor stands inside it.
  #[must_use]
  pub const fn standing(&self) -> &Standing {
    &self.standing
  }

  /// The phase coordinate, when there is one.
  #[must_use]
  pub const fn phase(&self) -> Option<Phase> {
    match &self.standing {
      Standing::At { phase, .. } => Some(*phase),
      Standing::BeforeSourcing => None,
    }
  }

  /// The script that was sourced, when one was.
  #[must_use]
  pub const fn script(&self) -> Option<&PathRef> {
    match &self.standing {
      Standing::At { script, .. } => Some(script),
      Standing::BeforeSourcing => None,
    }
  }

  /// What runs at the cursor.
  ///
  /// `None` before sourcing, which is the model declining to print a
  /// command that would not run.
  #[must_use]
  pub fn step(&self) -> Option<Step> {
    match &self.standing {
      Standing::At { script, phase } => {
        Some(Step {
          script: script.clone(),
          phase:  *phase,
        })
      },
      Standing::BeforeSourcing => None,
    }
  }

  /// Re-run the phase at the cursor, warning first when that is not
  /// safe.
  #[must_use]
  pub fn replay(&self) -> Option<Replay> {
    let step = self.step()?;
    Some(match step.phase.replay_risk() {
      None => Replay::Safe(step),
      Some(risk) => {
        Replay::Risky(RiskyReplay {
          warning: Note::new(
            Outcome::Warn,
            format!(
              "`{}` is not safe to re-run on this tree: {risk}",
              step.phase.function()
            ),
          ),
          step,
        })
      },
    })
  }

  /// The cursor one phase on.
  ///
  /// # Errors
  ///
  /// [`NoStep::NotSourced`] when there is no phase coordinate, and
  /// [`NoStep::AtLastPhase`] at the end of the sequence.
  pub fn stepped(&self) -> Result<Self, NoStep> {
    let phase = self.phase().ok_or(NoStep::NotSourced)?;
    let next = phase.next().ok_or(NoStep::AtLastPhase)?;
    Ok(self.clone().at(next))
  }

  /// The cursor one phase back.
  ///
  /// # Errors
  ///
  /// [`NoStep::NotSourced`] when there is no phase coordinate, and
  /// [`NoStep::AtFirstPhase`] at the start of the sequence.
  pub fn backed(&self) -> Result<Self, NoStep> {
    let phase = self.phase().ok_or(NoStep::NotSourced)?;
    let previous = phase.previous().ok_or(NoStep::AtFirstPhase)?;
    Ok(self.clone().at(previous))
  }

  /// Move the derivation coordinate to `derivation`, and say what has
  /// to be realised to get there.
  ///
  /// The new cursor is [`Standing::BeforeSourcing`], because the script
  /// that was sourced belongs to the derivation being left: its
  /// `unpackPhase` is the old derivation's `unpackPhase`, and carrying
  /// it across would be a cursor whose phase function builds the wrong
  /// thing. Moving one coordinate resets the other rather than
  /// pretending it still applies, which is also why the two coordinates
  /// are steppable independently but not interchangeably.
  #[must_use]
  pub fn continuing(&self, derivation: PathRef) -> (Self, Realise) {
    let realise = Realise::of(derivation.clone());
    (Self::on(derivation), realise)
  }
}
