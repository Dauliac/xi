//! Why the operator is here, restated above the first prompt.
//!
//! > A prompt with no context forces the operator to re-derive why they
//! > are there. The failing output MUST be shown above the first prompt.
//!
//! The recap is not a second failure report. It is the same
//! [`Failure`] the run already produced, with its log window re-cut to a
//! screen budget and a way back to the whole log attached to it. Nothing
//! here reformats anything: the value handed to a renderer is the
//! facade's own, so the recap and the report that preceded it cannot
//! spell the same failure two ways.

use core::num::NonZeroUsize;

use xi_view::{Failure, LogSelection, PathRef, Remedy, VerbatimOutput, View};

/// The failing output, bounded for a prompt, with the full log one
/// command away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recap {
  /// The cause, carrying the bounded window as its output.
  failure: Failure,
}

impl Recap {
  /// What the remedy back to the whole log achieves, in the session's
  /// words.
  pub const WHOLE_LOG: &'static str = "the whole log, with nothing cut";

  /// Recap `cause`, reproducing at most `budget` lines of `log`.
  ///
  /// The derivation is taken rather than read off the failure, and that
  /// is what makes "the full log one command away" a property of the
  /// value: `nix log` needs a derivation to name, [`Failure::context`]
  /// is an `Option`, and a recap built from a failure that happened to
  /// carry none would elide lines with no way back to them. A recap that
  /// cannot be undone is the omission the facade's [`Elision`] rule
  /// exists to forbid, so the fact it needs is a parameter instead.
  ///
  /// [`Elision`]: xi_view::Elision
  ///
  /// # Which lines
  ///
  /// [`LogSelection::failures`] decides, so the recap and the failure
  /// report agree about what a failing line is; the budget decides only
  /// how many of them fit above a prompt. The matches are served before
  /// their context, so the first thing that went wrong is the last thing
  /// a small budget drops.
  #[must_use]
  pub fn of(
    cause: Failure,
    derivation: &PathRef,
    log: Vec<String>,
    budget: NonZeroUsize,
  ) -> Self {
    let producer = cause
      .context()
      .and_then(|context| context.phase())
      .map_or_else(|| "build".to_owned(), ToOwned::to_owned);
    let output = LogSelection::failures().bounded(producer, log, budget);
    let cut = output.elided();
    let failure = cause.printing(output);

    // Attached only when something was actually cut. A way back to
    // lines that are all present is a line of advice about nothing,
    // and `xi doctor` printing one remedy seven times is the measured
    // cost of remedies that are not earned.
    let failure = if cut > 0 {
      failure.remedying(Remedy::always(
        format!("nix log {}", derivation.spelled()),
        Self::WHOLE_LOG,
      ))
    } else {
      failure
    };

    Self { failure }
  }

  /// The failure, as the session will show it.
  #[must_use]
  pub const fn failure(&self) -> &Failure {
    &self.failure
  }

  /// The recap as a view, which is `report.failure` and can be nothing
  /// else: [`View::failure`] takes no name.
  #[must_use]
  pub fn view(&self) -> View {
    View::failure(self.failure.clone())
  }

  /// The window the recap reproduces.
  #[must_use]
  pub const fn output(&self) -> Option<&VerbatimOutput> {
    self.failure.output()
  }

  /// How many lines it reproduces.
  #[must_use]
  pub fn shown(&self) -> usize {
    self.output().map_or(0, VerbatimOutput::shown)
  }

  /// How many lines it counted rather than reproduced.
  #[must_use]
  pub fn cut(&self) -> usize {
    self.output().map_or(0, VerbatimOutput::elided)
  }

  /// How many lines the log had.
  #[must_use]
  pub fn total(&self) -> usize {
    self.output().map_or(0, VerbatimOutput::total)
  }
}
