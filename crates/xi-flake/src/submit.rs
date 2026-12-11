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
  /// `monitor` is the composition root's live region when it opened one.
  /// It is an `Option` rather than two methods because being watched is a
  /// property of the *process*, decided once at the root: a build does
  /// not get to choose, and a submission that took no monitor at all
  /// would silently discard the region the root had already opened.
  /// Which is exactly what this path did before task 2.5 - see
  /// [`BuildArgs::run_live`](crate::args::BuildArgs), whose `--all` arm
  /// dropped its monitor on the floor.
  ///
  /// # Errors
  ///
  /// Returns an error if the command could not be spawned, or if it
  /// exited non-zero.
  fn submit(
    &self,
    cmd: &NixCommand,
    sink: &Sink,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()>;
}

/// Where a submission runs, as opposed to what it submits.
///
/// Four things that are all answers to "how is this executed" rather
/// than "what is being built": where bytes go, who spawns, where a
/// non-packaged mirror is written, and whether anyone is watching.
///
/// Bundled because the list was growing one field per task - five
/// parameters, then six, then seven, then eight, which is where clippy
/// stops - and because every one of them is decided once by the
/// composition root while the build arguments beside them come from the
/// operator. That is two different lifetimes of decision in one
/// signature, and splitting them is what makes the call sites readable.
/// Not bundled for the argument count alone: an `#[expect]` would have
/// silenced that without saying anything.
/// # Two lifetimes, and the compiler is right to want them
///
/// `&mut` is invariant, so a single `'a` would force the monitor's
/// borrow to equal the other three. Those three are often locals of the
/// calling function (`xdg_cache_dir()` returns an owned `PathBuf`),
/// while the monitor arrives from the composition root and outlives
/// them. One lifetime makes a local "not live long enough" against a
/// borrow it has nothing to do with.
pub struct Run<'a, 'm> {
  /// Where the two process streams go.
  pub sink:       &'a Sink,
  /// Who actually spawns. The seam; see this module's documentation.
  pub submit:     &'a dyn Submit,
  /// Where a non-packaged xi writes the mirror. See
  /// `flake_mirror::Mirror::prepare` for why the policy is the caller's.
  pub cache_root: &'a std::path::Path,
  /// The composition root's live region, when it opened one.
  pub monitor:    Option<&'m mut dyn xi_core::nixlog::Monitor>,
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
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()> {
    xi_core::nixlog::run_live_filtered(cmd.to_exec(), sink, monitor, suppress)?;
    Ok(())
  }
}
