//! Entering a session, and what the operator sees before they can type.
//!
//! The ordering requirement is the awkward one to hold with a test,
//! because "first" is a claim about a sequence nobody has to produce in
//! any particular order. So it is not held with a test: [`Session::enter`]
//! is the only way to a [`Prompt`], it returns an [`Entry`], and the
//! entry's first view is the recap. A caller that wanted a prompt without
//! a recap would have to construct one, and there is no constructor.

use xi_view::{Block, Failure, KeyVal, PathRef, Report, Value, View, ViewName};

use crate::{config::DebugConfig, fidelity::Fidelity, recap::Recap};

/// A debug session over one failed derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
  derivation: PathRef,
  recap:      Recap,
  fidelity:   Fidelity,
  config:     DebugConfig,
}

impl Session {
  /// Open a session over the build that failed.
  ///
  /// The recap is cut here, from the configured budget, so a session
  /// cannot exist without one.
  #[must_use]
  pub fn over(
    derivation: PathRef,
    cause: Failure,
    log: Vec<String>,
    fidelity: Fidelity,
    config: DebugConfig,
  ) -> Self {
    let recap = Recap::of(cause, &derivation, log, config.recap_lines);
    Self {
      derivation,
      recap,
      fidelity,
      config,
    }
  }

  /// The derivation the session is over.
  #[must_use]
  pub const fn derivation(&self) -> &PathRef {
    &self.derivation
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
  fn state(&self) -> View {
    let mut record = KeyVal::new()
      .with("derivation", Value::Path(self.derivation.clone()))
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
  /// use xi_debug::{DebugConfig, Fidelity, Session};
  /// use xi_view::{Failure, Layer, PathRef};
  ///
  /// let session = Session::over(
  ///   PathRef::store("/nix/store/aaa-hello.drv"),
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
}
