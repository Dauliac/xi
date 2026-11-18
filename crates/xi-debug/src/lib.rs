//! `xi-debug` is the debug session: a cursor over a derivation that
//! failed, and an honest account of what the session can and cannot do.
//!
//! # What this crate is, in the dependency graph
//!
//! A **consumer**. It knows what happened and emits view models;
//! [`xi_view`] is the only UI crate it may name, and it names no colour
//! crate, no terminal crate and no prompt crate. It writes to no stream:
//! every operation here returns a value, and the binary's entry point is
//! what turns one into bytes.
//!
//! ```text
//!   xi-debug  ──depends on──▶  xi-view  ◀──implemented by──  xi-design-component, xi-design-semantic, xi-live
//! ```
//!
//! `tests/bdd_manifest_discipline.rs` holds that as a regression rather
//! than as a paragraph, and `xtask arch` holds it workspace-wide.
//!
//! # Why there is no new vocabulary in here
//!
//! A debug session is a new *surface*, not a new *grammar*. Everything
//! it shows is a value the facade already defines: the failure is a
//! [`Failure`](xi_view::Failure), the lines it reproduces are a
//! [`VerbatimOutput`](xi_view::VerbatimOutput) cut by
//! [`LogSelection`](xi_view::LogSelection), the tree it does not have is
//! a [`Value::Absent`](xi_view::Value::Absent) carrying an
//! [`Absence`](xi_view::Absence), and the advice is a
//! [`Remedy`](xi_view::Remedy) whose
//! [`Applicability`](xi_view::Applicability) says when it applies. A
//! second spelling of any of those would be a second answer to a
//! question the facade has already answered, and two answers is how they
//! drift.
//!
//! The one thing the facade did not already have is a log window with a
//! *screen* budget rather than a report's budget, which is
//! [`LogSelection::bounded`](xi_view::LogSelection::bounded): it lives
//! there, beside the matching rule it has to agree with, rather than
//! here beside the surface that needed it.
//!
//! # The session's own shape
//!
//! | value | what it settles |
//! | ----- | --------------- |
//! | [`Session`] | the cursor, the recap, the fidelity, the config |
//! | [`Cursor`] | the derivation, and the phase once the script is sourced |
//! | [`Phase`] | the nine stdenv phases, their functions, and which may be re-run |
//! | [`Step`] | what runs at the cursor, spelled so it can be pasted |
//! | [`Replay`] | re-running a phase, with the warning first when it is not safe |
//! | [`Realise`] | one derivation to build, never a closure |
//! | [`Injections`] | every tool and dev shell the session added, uncapped |
//! | [`PathMode`] | where the session's `PATH` comes from |
//! | [`ShellPath`] | the build's entries, then the injected ones, always |
//! | [`Catalogue`] | what a reference resolves against, or is refused by |
//! | [`Recap`] | the failing output, bounded, with the whole log one command away |
//! | [`Fidelity`] | whether there is a build tree, and what to advise when there is not |
//! | [`Entry`] | the two views, in reading order |
//! | [`Prompt`] | reachable only from an [`Entry`], which is why the recap comes first |
//! | [`DebugConfig`] | the `[debug]` table of a `.xi.toml`, and its defaults |
//!
//! # What is unrepresentable on purpose
//!
//! - **A prompt with no recap above it.** [`Prompt`] has a private field and no
//!   constructor; [`Session::enter`] is the only producer, and it builds the
//!   recap on the way.
//!
//! - **A degraded session holding a tree.** [`Fidelity::Gone`] is a unit
//!   variant.
//!
//! - **A remedy that claims to undo a retention decision.**
//!   [`Fidelity::remedies`] is derived, and every remedy it yields is
//!   conditional, so [`Remedy::apply_command`](xi_view::Remedy::apply_command)
//!   answers `None` and an executor cannot reach the text.
//!
//! - **A recap of nothing.** [`DebugConfig::recap_lines`] is a
//!   [`NonZeroUsize`](core::num::NonZeroUsize).
//!
//!   ```compile_fail
//!   use xi_debug::DebugConfig;
//!   // A budget of zero is a prompt with no context above it.
//!   let _ = DebugConfig { recap_lines: 0 };
//!   ```
//!
//! - **An omission with no way back.** [`Recap::of`] takes the derivation, so
//!   the `nix log` command is derivable whenever the recap cuts anything.
//!
//! - **A phase with nothing to call it from.** [`Standing`] is a variant pair,
//!   not two `Option`s, so a phase coordinate and the script that defined it
//!   are set together or not at all. A [`Step`] therefore always has a script
//!   to source, and [`Step::command`] always spells the sourcing: a line
//!   reading `unpackPhase` on its own is a line that does not run.
//!
//! - **A risky replay nobody was warned about.** [`RiskyReplay`] holds its
//!   [`Step`] in a private field with no accessor, and
//!   [`RiskyReplay::confirmed`] takes `self` by value, so the warning is spent
//!   in the act of going past it.
//!
//! - **A closure where one derivation was asked for.** [`Realise`] holds one
//!   [`PathRef`](xi_view::PathRef) in a private, non-optional field. There is
//!   no list and no flag that widens it.
//!
//! - **A step that wraps.** [`Phase::next`] answers `None` at the end of the
//!   sequence, and the refusal that reaches the operator is a [`NoStep`] that
//!   names which end it hit.
//!
//! - **An injection that reaches the derivation.** [`Injection`] has two
//!   variants and neither carries one, and [`Injections::path`] is not handed a
//!   derivation, so there is nothing a body could reach to change. A hash that
//!   cannot be touched is a hash that cannot drift.
//!
//! - **A debug tool in front of the build's own.** [`ShellPath`] has one
//!   constructor, it writes the build's entries first and the injected ones
//!   after, and the entries are private: there is no `prepend`, no `insert` and
//!   no index.
//!
//! - **A collision resolved quietly.** [`Catalogue::resolve`] returns a
//!   `Result`, and [`Unresolved`] has no variant carrying a chosen derivation.
//!   There is no best match, no `resolve_or_first` and no `Option` to unwrap
//!   into a guess.
//!
//! - **A minimum prefix of zero.** [`DebugConfig::min_reference_chars`] is a
//!   [`NonZeroUsize`](core::num::NonZeroUsize), and the empty prefix matches
//!   every derivation there is.
//!
//!   ```compile_fail
//!   use xi_debug::DebugConfig;
//!   let _ = DebugConfig {
//!     min_reference_chars: 0,
//!     ..DebugConfig::default()
//!   };
//!   ```
//!
//! - **An injection list that quietly dropped one.** [`Injections`] holds a
//!   plain sequence rather than a [`Listing`](xi_view::Listing), and the
//!   session draws it as a [`KeyVal`](xi_view::KeyVal) rather than an
//!   [`Inventory`](xi_view::Inventory), because both of the alternatives cap.

pub mod config;
pub mod cursor;
pub mod fidelity;
pub mod inject;
pub mod phase;
pub mod recap;
pub mod resolve;
pub mod session;

pub use config::{
  ConfigError,
  DEBUG_KEYS,
  DEBUG_TABLE_KEYS,
  DebugConfig,
  written_order,
};
pub use cursor::{
  Cursor,
  NoStep,
  Realise,
  Replay,
  RiskyReplay,
  Standing,
  Step,
};
pub use fidelity::Fidelity;
pub use inject::{Injection, Injections, PathMode, ShellPath, UnknownPathMode};
pub use phase::Phase;
pub use recap::Recap;
pub use resolve::{Catalogue, Unresolved};
pub use session::{Entry, Prompt, Session};
