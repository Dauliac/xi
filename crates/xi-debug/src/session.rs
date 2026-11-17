//! Entering a session, and what the operator sees before they can type.
//!
//! The ordering requirement is the awkward one to hold with a test,
//! because "first" is a claim about a sequence nobody has to produce in
//! any particular order. So it is not held with a test: [`Session::enter`]
//! is the only way to a [`Prompt`], it returns an [`Entry`], and the
//! entry's first view is the recap. A caller that wanted a prompt without
//! a recap would have to construct one, and there is no constructor.

use xi_view::{
  Absence,
  Block,
  Failure,
  KeyVal,
  PathRef,
  Report,
  Value,
  View,
  ViewName,
};

use crate::{
  config::DebugConfig,
  cursor::{Cursor, NoStep, Realise, Replay, Step},
  fidelity::Fidelity,
  inject::{Injections, PathMode, ShellPath},
  phase::Phase,
  recap::Recap,
  resolve::{Catalogue, Unresolved},
};

/// A debug session over one failed derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
  cursor:     Cursor,
  recap:      Recap,
  fidelity:   Fidelity,
  injections: Injections,
  build_path: Vec<PathRef>,
  catalogue:  Catalogue,
  config:     DebugConfig,
}

impl Session {
  /// Open a session over the build that failed.
  ///
  /// The recap is cut here, from the configured budget, so a session
  /// cannot exist without one.
  #[must_use]
  pub fn over(
    cursor: Cursor,
    cause: Failure,
    log: Vec<String>,
    fidelity: Fidelity,
    config: DebugConfig,
  ) -> Self {
    let recap = Recap::of(cause, cursor.derivation(), log, config.recap_lines);
    let catalogue = Catalogue::of(vec![cursor.derivation().clone()]);
    Self {
      cursor,
      recap,
      fidelity,
      injections: Injections::new(),
      build_path: Vec::new(),
      catalogue,
      config,
    }
  }

  /// Record what the session injected.
  ///
  /// A builder rather than a parameter of [`Self::over`], which is
  /// already at five: a sixth and a seventh would be two more
  /// positions to get the wrong way round, and both of these have an
  /// honest empty value.
  #[must_use]
  pub fn injecting(mut self, injections: Injections) -> Self {
    self.injections = injections;
    self
  }

  /// Record the `PATH` the build itself had, in its own order.
  #[must_use]
  pub fn over_build_path(mut self, entries: Vec<PathRef>) -> Self {
    self.build_path = entries;
    self
  }

  /// Record the derivations a reference may resolve against.
  ///
  /// A session that was not told starts with the one derivation it is
  /// standing on, which is honest: a prefix that matches nothing says
  /// how many derivations it was matched against, so an operator can
  /// tell "no such derivation" from "this session has not been handed
  /// the graph".
  #[must_use]
  pub fn over_catalogue(mut self, catalogue: Catalogue) -> Self {
    self.catalogue = catalogue;
    self
  }

  /// What a reference resolves against.
  #[must_use]
  pub const fn catalogue(&self) -> &Catalogue {
    &self.catalogue
  }

  /// Resolve `reference` to exactly one derivation, or refuse.
  ///
  /// # Errors
  ///
  /// [`Unresolved`], which never carries a derivation.
  pub fn resolve(&self, reference: &str) -> Result<PathRef, Unresolved> {
    self
      .catalogue
      .resolve(reference, self.config.min_reference_chars)
  }

  /// Everything the session injected, every one of them.
  #[must_use]
  pub const fn injections(&self) -> &Injections {
    &self.injections
  }

  /// The `PATH` the session stands in.
  ///
  /// Assembled on the way out rather than stored, so a session whose
  /// mode or injections changed cannot be showing a path that was
  /// assembled from the old ones.
  #[must_use]
  pub fn shell_path(&self) -> ShellPath {
    self
      .injections
      .path(self.config.path_mode, self.build_path.clone())
  }

  /// Where the session's `PATH` comes from.
  #[must_use]
  pub const fn path_mode(&self) -> PathMode {
    self.config.path_mode
  }

  /// Where the session stands: a derivation, and a phase once the setup
  /// script has been sourced.
  #[must_use]
  pub const fn cursor(&self) -> &Cursor {
    &self.cursor
  }

  /// The derivation the session is over.
  ///
  /// Read off the cursor rather than held beside it, so the coordinate
  /// the session shows and the coordinate a step moves cannot differ.
  #[must_use]
  pub const fn derivation(&self) -> &PathRef {
    self.cursor.derivation()
  }

  /// The recap of the failure that put the operator here.
  #[must_use]
  pub const fn recap(&self) -> &Recap {
    &self.recap
  }

  /// What the session can still reach of the build.
  #[must_use]
  pub const fn fidelity(&self) -> &Fidelity {
    &self.fidelity
  }

  /// How the session was configured.
  #[must_use]
  pub const fn config(&self) -> &DebugConfig {
    &self.config
  }

  /// What the session is, as a record.
  ///
  /// `session.debug`, which is one of the seventeen named views and the
  /// only name this can carry. The derivation is a row rather than the
  /// report's subject because the session is about to acquire a second
  /// coordinate, and a subject line that named half a cursor would have
  /// to be read alongside the row holding the other half.
  #[must_use]
  pub fn state(&self) -> View {
    let mut record = KeyVal::new()
      .with("derivation", Value::Path(self.derivation().clone()))
      .with(
        "phase",
        self.cursor.phase().map_or_else(
          || Value::Absent(Absence::new(NoStep::NotSourced.describe())),
          |phase| Value::text(phase.function()),
        ),
      )
      .with("tree", self.fidelity.value())
      .with("recap", Value::Count {
        n:    u64::try_from(self.recap.shown()).unwrap_or(u64::MAX),
        unit: "lines".to_owned(),
      });
    if self.recap.cut() > 0 {
      record = record.with("log", Value::Count {
        n:    u64::try_from(self.recap.total()).unwrap_or(u64::MAX),
        unit: "lines".to_owned(),
      });
    }
    // The command behind the step at the cursor, so it can be run or
    // audited by hand. Absent before sourcing rather than guessed: a
    // phase function nothing has defined has no command.
    if let Some(step) = self.cursor.step() {
      record = record.with("runs", Value::text(step.command()));
    }

    // How the environment differs from the build's own. The mode first,
    // because it is what decides whether the rows below it are on the
    // path or only on disk; then every injection, with no cap and no
    // elision, because a debug environment that cannot be characterised
    // is not a debug environment.
    record = record.with("path mode", Value::text(self.config.path_mode.key()));
    for injection in self.injections.entries() {
      record =
        record.with(injection.label(), Value::Path(injection.from().clone()));
    }
    let path = self.shell_path();
    if !path.entries().is_empty() {
      record = record.with("path", Value::text(path.spelled()));
    }

    let mut report = Report::new().with(Block::KeyVal(record));
    if let Some(note) = self.fidelity.limitation() {
      report = report.noting(note);
    }
    for remedy in self.fidelity.remedies().entries() {
      report = report.remedying(remedy.clone());
    }
    View::report(ViewName::SessionDebug, report)
  }

  /// Enter the session.
  ///
  /// ```
  /// use xi_debug::{Cursor, DebugConfig, Fidelity, Session};
  /// use xi_view::{Failure, Layer, PathRef};
  ///
  /// let session = Session::over(
  ///   Cursor::on(PathRef::store("/nix/store/aaa-hello.drv")),
  ///   Failure::rejected(Layer::Build, "builder exited 1"),
  ///   vec!["error: nope".to_owned()],
  ///   Fidelity::Gone,
  ///   DebugConfig::default(),
  /// );
  ///
  /// let entry = session.enter();
  /// assert_eq!(entry.views()[0], entry.recap());
  /// let _prompt = entry.into_prompt();
  /// ```
  #[must_use]
  pub fn enter(self) -> Entry {
    let recap = self.recap.view();
    let state = self.state();
    Entry {
      recap,
      state,
      prompt: Prompt { session: self },
    }
  }
}

/// What entering a session produces, in the order it reaches the
/// operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
  recap:  View,
  state:  View,
  prompt: Prompt,
}

impl Entry {
  /// The failing output, which is what the operator sees first.
  #[must_use]
  pub const fn recap(&self) -> &View {
    &self.recap
  }

  /// What the session is, below the recap.
  #[must_use]
  pub const fn state(&self) -> &View {
    &self.state
  }

  /// The views, in reading order.
  ///
  /// Fixed length and fixed order: there is no `push`, so a surface
  /// cannot add a view above the recap, and no index a caller could
  /// reorder.
  #[must_use]
  pub const fn views(&self) -> [&View; 2] {
    [&self.recap, &self.state]
  }

  /// The prompt, which exists only because the entry does.
  #[must_use]
  pub const fn prompt(&self) -> &Prompt {
    &self.prompt
  }

  /// Take the prompt, leaving the entry behind.
  #[must_use]
  pub fn into_prompt(self) -> Prompt {
    self.prompt
  }
}

/// The session's prompt.
///
/// # Why there is no constructor
///
/// "The failing output MUST be shown above the first prompt" is an
/// ordering, and an ordering held by convention is an ordering that
/// holds until somebody writes the second caller. This one is held by
/// reachability instead: the field is private, there is no `new`, and
/// the only value of this type anywhere comes out of [`Entry`], which
/// [`Session::enter`] builds with the recap already in it.
///
/// ```compile_fail
/// use xi_debug::Prompt;
/// // There is no constructor: a prompt exists only after an entry.
/// let _ = Prompt::new();
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
  session: Session,
}

impl Prompt {
  /// The session the prompt is over.
  #[must_use]
  pub const fn session(&self) -> &Session {
    &self.session
  }

  /// Where the cursor stands.
  #[must_use]
  pub const fn cursor(&self) -> &Cursor {
    self.session.cursor()
  }

  /// What the session is now.
  ///
  /// Re-read rather than remembered: [`Entry::state`] is the view as it
  /// was when the session opened, and a command that moved the cursor
  /// has to be able to show where it moved to.
  #[must_use]
  pub fn state(&self) -> View {
    self.session.state()
  }

  /// What runs at the cursor, when anything does.
  ///
  /// This is the operator asking "what does this step actually do". The
  /// command is the one the session would run, not a second spelling of
  /// it, which is what makes it auditable: a printed command that is
  /// not the one that runs is worse than no command.
  #[must_use]
  pub fn what_runs(&self) -> Option<Step> {
    self.session.cursor.step()
  }

  /// Re-run the phase at the cursor, warning first when that is not
  /// safe.
  #[must_use]
  pub fn replay(&self) -> Option<Replay> {
    self.session.cursor.replay()
  }

  /// Source the setup script, which is what makes the phase functions
  /// callable and the phase coordinate exist.
  pub fn source(&mut self, script: PathRef) -> Phase {
    self.session.cursor = self.session.cursor.clone().sourcing(script);
    self.session.cursor.phase().unwrap_or(Phase::FIRST)
  }

  /// Move the cursor to the next phase.
  ///
  /// The prompt is unchanged when the move is refused, and the refusal
  /// names its reason rather than being a bare `None`.
  ///
  /// # Errors
  ///
  /// [`NoStep::NotSourced`] or [`NoStep::AtLastPhase`].
  pub fn step(&mut self) -> Result<Phase, NoStep> {
    let moved = self.session.cursor.stepped()?;
    let phase = moved.phase().ok_or(NoStep::NotSourced)?;
    self.session.cursor = moved;
    Ok(phase)
  }

  /// Move the cursor to the previous phase.
  ///
  /// # Errors
  ///
  /// [`NoStep::NotSourced`] or [`NoStep::AtFirstPhase`].
  pub fn back(&mut self) -> Result<Phase, NoStep> {
    let moved = self.session.cursor.backed()?;
    let phase = moved.phase().ok_or(NoStep::NotSourced)?;
    self.session.cursor = moved;
    Ok(phase)
  }

  /// Move the derivation coordinate, and say what has to be realised.
  ///
  /// The two coordinates move independently: this one leaves the phase
  /// coordinate behind rather than carrying it, because the phase
  /// functions belong to the derivation being left.
  pub fn continue_to(&mut self, derivation: PathRef) -> Realise {
    let (moved, realise) = self.session.cursor.continuing(derivation);
    self.session.cursor = moved;
    realise
  }

  /// Resolve `reference` to exactly one derivation, or refuse.
  ///
  /// # Errors
  ///
  /// [`Unresolved`], which never carries a derivation.
  pub fn resolve(&self, reference: &str) -> Result<PathRef, Unresolved> {
    self.session.resolve(reference)
  }

  /// Continue to the derivation `reference` names.
  ///
  /// The cursor moves only when the reference resolved. A refusal
  /// leaves it exactly where it was, which is what stops an ambiguous
  /// prefix becoming a session standing somewhere nobody chose.
  ///
  /// # Errors
  ///
  /// [`Unresolved`], which never carries a derivation.
  pub fn continue_to_reference(
    &mut self,
    reference: &str,
  ) -> Result<Realise, Unresolved> {
    let derivation = self.session.resolve(reference)?;
    Ok(self.continue_to(derivation))
  }
}
