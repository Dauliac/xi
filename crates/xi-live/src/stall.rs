//! Silence, reported as a warning and never as a verdict.
//!
//! > "After `stall.hint` with no output, a stall marker MUST appear
//! > naming the last thing seen. A stall is a warning and MUST NOT
//! > change the exit code."
//!
//! Two sentences and they pull in opposite directions, which is the
//! whole difficulty. The first says the operator must be told. The
//! second says telling them must cost nothing: a build that goes quiet
//! for eleven seconds and then succeeds has succeeded, and a run that
//! exits non-zero because a compiler took its time is worse than one
//! that said nothing at all.
//!
//! # Why a stall is not a [`Retirement`](crate::Retirement)
//!
//! They look alike - both are things the region noticed about time, and
//! neither is an error - and they are opposites. A retirement is the
//! region giving up: the block goes away and the reason is published
//! through [`Region::retirement`](crate::Region::retirement) so an
//! operator wondering where it went can be told once. A stall is the
//! region still working: the block stays, the run continues, and the
//! marker is *content for a row* rather than an explanation for the
//! block's absence.
//!
//! That difference decides how each one travels. A retirement is read
//! off the region by whoever wants it, because there is nothing to draw
//! it into. A stall is handed to [`Composer::compose`](crate::Composer)
//! as an argument, because there is, and because a value a caller is
//! trusted to go and fetch is a value a caller forgets to fetch. The
//! requirement says the marker MUST appear; a getter beside the region
//! would make it appear whenever somebody remembered, which is the
//! difference between an invariant and a preference this whole change
//! started from.
//!
//! **What that buys, stated exactly, because it is less than it looks.**
//! An argument cannot be forgotten - every `Composer` implementation has
//! to name the parameter and decide about it, and one written before
//! this requirement existed stops compiling until somebody does. It
//! cannot be *refused*: a composer may bind it and draw nothing, which
//! is what `Deaf` in `tests/bdd_stall.rs` does on purpose. The gap is
//! real and it is not closeable from here, because the block's content
//! belongs to the layer with the model and this crate has no business
//! inventing a row. So the guarantee `xi-live` actually makes is "the
//! observation is delivered to the only thing that could draw it, and
//! it is correct"; whether a marker reaches the screen is a property of
//! the view, and `xi-output-views` is where that is checked.
//!
//! # Why the exit code is safe by construction and not by care
//!
//! Three things, none of which is a test assertion.
//!
//! * **This type is not an [`Error`](core::error::Error).** It is the same move
//!   [`Retirement`](crate::Retirement) makes and for the same stated reason: an
//!   `Error` invites a `?` at a call site, and a `?` on a path that returns a
//!   process exit code is how a cosmetic warning becomes a failing build.
//!   `lib.rs` pins it with a `compile_fail` that has a control beside it.
//! * **[`Stall::severity`] takes no arguments.** There is no condition under
//!   which a stall is a failure, so there is no parameter that could select
//!   one. [`Motion::for_severity`](xi_design_semantic::Motion::for_severity) is
//!   the same shape for the same reason, and the value it returns -
//!   [`Outcome::Warn`] - is one [`Outcome::is_failure`] already answers `false`
//!   for, so this crate neither defines nor decides the exit-code rule. It
//!   names the existing one.
//! * **[`Region::close`](crate::Region::close) is not told.** Its outcome comes
//!   from the caller's run, and there is no parameter, field or branch by which
//!   a stall observed during that run could reach it. "A stall must not change
//!   the exit code" is therefore not a rule the close path follows; it is a
//!   value that is not in scope there.
//!
//! # Why the marker cannot be empty
//!
//! [`Stall`] has one constructor and it requires a [`LogLine`]. A stall
//! that names nothing is not constructible, because a marker that says
//! only "quiet for 12s" tells an operator the one thing they already
//! know from watching the screen, and withholds the one thing they
//! cannot get - *what it was doing when it went quiet*, which is the
//! name they need in order to decide whether twelve seconds is alarming
//! or is a link step.
//!
//! **The cost, stated rather than discovered.** Silence before the very
//! first complete line is therefore never reported. A region opens on a
//! resolved plan and the producer that resolved it is the one being
//! watched, so in practice a line has arrived; but a producer that
//! opened a region and then said nothing at all, forever, is silence
//! this crate will not describe. It is the honest outcome rather than a
//! gap: the alternative is a marker naming "nothing yet", which is a
//! sentence about the renderer's own state of knowledge rather than
//! about the build, and the operator cannot act on it either way.
//!
//! # Why there is no `Repaint::Stalled`
//!
//! A stall changes nothing about what a commit *did*. The frame was
//! composed, the queue was drained and the block was redrawn, exactly
//! as on any other frame; the only difference is a row that says the
//! producer has gone quiet. A fifth [`Repaint`](crate::Repaint) variant
//! would make every caller matching on it handle a case whose correct
//! handling is identical to [`Written`](crate::Repaint::Written), which
//! is how a warning turns into something a caller branches on and then,
//! one refactor later, returns early from.
//!
//! # What this deliberately does not know
//!
//! **Which derivation went quiet.** The requirement's scenario says "a
//! running derivation" and "its row", and this crate cannot tell one
//! row's output from another's: it is handed a stream of lines, not a
//! typed model, and attributing a line to a derivation means reading it,
//! which "producer bytes pass through unchanged" forbids. So what is
//! observed here is that *the producer* has gone quiet and what the last
//! line was; which row wears the marker is decided by the composer,
//! which has the model this crate refuses to build. Each layer says only
//! what it can honestly see.

use core::time::Duration;

use xi_view::Outcome;

use crate::pending::LogLine;

/// The producer has written nothing for a while, and this is what it
/// last said.
///
/// Produced by [`Region::commit`](crate::Region::commit) and handed
/// straight to [`Composer::compose`](crate::Composer::compose). Never
/// constructed by a caller: there is no public constructor, for the
/// reason [`LogLine`] has none either - a stall a caller can fabricate
/// is a marker that can appear on a build that is talking.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stall {
  silence: Duration,
  last:    LogLine,
}

impl Stall {
  /// The observation, from the only place entitled to make one.
  pub(crate) const fn new(silence: Duration, last: LogLine) -> Self {
    Self { silence, last }
  }

  /// How long the producer has been quiet.
  ///
  /// Measured from when this region *first observed* the producer's
  /// byte count holding still, which lags the last actual write by at
  /// most one frame interval. The same approximation
  /// [`Region::commit`](crate::Region::commit)'s grace timer makes, for
  /// the same reason: nothing below the composition root reads a clock,
  /// so "when" is always "when this region was last told the time".
  ///
  /// It errs short, which is the safe direction for a warning: a stall
  /// is announced no earlier than the silence deserves, never earlier.
  #[must_use]
  pub const fn silence(&self) -> Duration {
    self.silence
  }

  /// The last complete line the producer wrote before going quiet.
  ///
  /// Terminated, because every [`LogLine`] is. A renderer putting this
  /// in a marker wants [`LogLine::as_str`] trimmed; it is not trimmed
  /// here, because trimming is a decision about the producer's bytes and
  /// this crate does not make those.
  #[must_use]
  pub const fn last_line(&self) -> &LogLine {
    &self.last
  }

  /// What a stall is worth, which is a warning.
  ///
  /// Takes no arguments, because the answer does not depend on any -
  /// the shape [`Motion::for_severity`](xi_design_semantic::Motion::for_severity)
  /// uses to say the same thing about animating a severity.
  ///
  /// [`Outcome::Warn`] rather than a severity of this crate's own, and
  /// that is the point of returning it at all: `Outcome::Warn` is
  /// already a value [`Outcome::is_failure`] answers `false` for,
  /// workspace-wide. A `StallSeverity` here would be a second
  /// vocabulary for a question `xi-view` has already answered, and the
  /// first thing it would need is a rule about how it maps onto the
  /// answer that decides the exit code.
  #[must_use]
  pub const fn severity() -> Outcome {
    Outcome::Warn
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_stall_is_a_warning_and_a_warning_is_not_a_failure() {
    assert_eq!(Stall::severity(), Outcome::Warn);
    assert!(!Stall::severity().is_failure());
  }
}
