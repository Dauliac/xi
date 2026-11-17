//! The step board a pipeline draws on, named from the consumers' side.
//!
//! Task 12.1's live half. `xi-live` is a renderer and only the
//! composition root may name one, so `xi-flake`, which actually runs
//! `xi ci` and `xi test`, cannot hold a `Region`. It holds [`StepBoard`]
//! and the root hands down something that implements it.
//!
//! This is the same division [`crate::nixlog::Monitor`] already draws for
//! a build, and it is deliberately the same shape for the same reason.
//!
//! # Why this reports transitions and never a frame
//!
//! `Monitor`'s own documentation states the constraint: it is
//! "deliberately about *lines and time*, not about frames", because "a
//! caller must not be able to ask for a repaint at a moment of its
//! choosing, because the frame interval is the region's to enforce".
//!
//! The obvious shape for a board would have been `show(&View)`: the
//! caller builds the board it already builds for the append-only
//! surface, and hands it over. That is wrong for exactly the reason
//! above. Handing over a rendered view IS asking for a frame, and it
//! moves the repaint decision to the call site, where the 100ms floor
//! and the retirement rules cannot see it.
//!
//! So this trait says what happened to a step and nothing about drawing.
//! The implementation holds the board state and decides when a frame is
//! due. A caller cannot express "redraw now" in this vocabulary, which
//! is the point.

use xi_view::RowState;

/// The surface a pipeline's steps are reported to.
///
/// Implemented by the composition root. Every method states a fact about
/// the run; none of them requests a repaint.
pub trait StepBoard {
  /// The steps this invocation will run, in order, before any has
  /// started.
  ///
  /// Called once. The membership of a board is fixed for the run, which
  /// is what `xi-output-views` requires when it says the sequence "is
  /// known before the run starts, unlike a derivation graph". A step
  /// that arrives later is a different board, not a longer one.
  fn declared(&mut self, names: &[&str]);

  /// One step reached a state worth showing.
  ///
  /// `RowState` rather than a bool, because a skipped step and a failed
  /// one are different rows and the cause matters: `RowState::Skipped`
  /// carries a `SkipCause` naming what stopped it.
  fn settled(&mut self, name: &str, state: RowState);

  /// The run ended, successfully or not.
  ///
  /// The outcome decides whether the last frame is frozen into
  /// scrollback or erased, which is `xi-output-live`'s "the crash frame
  /// is evidence". Same contract as [`crate::nixlog::Monitor::finish`].
  fn finish(&mut self, failed: bool);
}
