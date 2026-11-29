//! The port the build path takes rather than constructs.
//!
//! Task 2.1 of `openspec/changes/xi-single-build-backend`, and it is the
//! first thing phase 2 lands because the design names its absence as the
//! cause of the bug the change exists to delete.
//!
//! # Why this exists, measured rather than preferred
//!
//! `xi-b7fv` is a dispatch function whose auto-detect arm was
//! unreachable, and it sat there undetected until an operator hit it.
//! The explanation is not inattention: **zero tests in this workspace
//! name `resolve_backend` or `CiBackend`**, and none could, because
//! every path to them ends in a `NixCommand` constructed in place. A
//! function that can only be exercised by having a real Nix, a real
//! store and a real flake is a function nothing exercises.
//!
//! `crates/xi-deploy/src/push/engine.rs` solved this already for the
//! deploy path, with `pub trait Nix` and six test files in
//! `crates/xi-deploy/tests/` driving it from fixtures. This module is
//! the same move for the build path.
//!
//! # Why it is NOT `xi_deploy::push::engine::Nix`
//!
//! That trait's build method is
//! `fn build(&self, installable: &str) -> Result<String>`: it hands back
//! a finished store path. The build path's entire purpose is a live
//! event stream, so a port that returns a completed value would force it
//! to buffer and discard exactly what the view renders. Two ports, named
//! in `design.md` under "The port the pipeline needs is not the one
//! `xi-deploy` has", and conflating them would lose the animation.
//!
//! # Why the predicate is a parameter and not baked into the adapter
//!
//! Suppression is a property of ONE invocation rather than of building,
//! for the reason [`crate::execute_build_filtered`] spells out: a filter
//! reachable from every build would hide the read-only lock warning on
//! `xi build .#thing` too, where the flake being talked about is the
//! author's own and the author wants to read it. Keeping it in the
//! signature leaves that decision at the call site it belongs to, and
//! leaves a fixture able to observe that a submission asked for it.

use color_eyre::Result;
use nix_command::NixCommand;
use xi_core::sink::Sink;

/// One assembled `nix` command, and the stream it produces.
///
/// Taken as a parameter, never constructed by the code that builds the
/// command: that is the whole point of the trait, and the reason its
/// callers can be tested with no store, no flake and no network.
pub trait Submit: Send + Sync {
  /// Run `cmd`, writing its two streams into `sink` as they arrive and
  /// dropping every message block `suppress` matches.
  ///
  /// # Errors
  ///
  /// Returns an error if the command could not be spawned, or if it
  /// exited non-zero.
  fn submit(
    &self,
    cmd: &NixCommand,
    sink: &Sink,
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()>;
}

/// The production adapter: spawn the command and stream it.
///
/// Zero-sized and stateless, so a caller that needs one can write
/// `&Spawn` inline and two of them can never disagree about anything.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spawn;

impl Submit for Spawn {
  fn submit(
    &self,
    cmd: &NixCommand,
    sink: &Sink,
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()> {
    crate::execute_build_filtered(cmd, sink, suppress)
  }
}
