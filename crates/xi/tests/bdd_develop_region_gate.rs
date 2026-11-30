//! Which `xi develop` invocation is offered a live region, and which is not.
//!
//! Bead xi-c9ch drew the devshell prebuild through the live region. Only
//! the bare verb prebuilds: the ten subcommands report state or feed a
//! shell, and none of them spawns nix. So the composition root gates
//! `Driver::open` on `DevelopArgs::builds`, because `xi::live::Driver`
//! has no `Drop` and `Monitor::finish` is the only thing that returns the
//! reserved rows - a region opened for an arm that can never feed or
//! finish one leaves blank rows on the terminal, which is not an error
//! and so is reported by nothing else.
//!
//! The assertions run over the real argv through the real parser, which
//! is what makes them more than a restatement of `is_none()`: clap gives
//! a subcommand name precedence over `DevelopArgs::target`, and "every
//! one of these ten words lands on a non-building arm" is a fact about
//! that resolution rather than about the field.
//!
//! Known limit: this binds the *predicate* the gate consults, not the
//! gate's presence in the match arm. Deleting the `builds()` call in
//! `interface.rs` would still leave these green. Tightening it needs the
//! `Some` half of `Driver::open` to be reachable from a test, which today
//! only `crates/xi/src/live.rs`'s own `Driver::with` seam can do; upgrade
//! this when that seam becomes usable from outside the crate.

#![allow(clippy::expect_used)]

use clap::Parser as _;
use xi::interface::{Main, XiCommand};

/// The `DevelopArgs` these arguments parse to.
fn develop(args: &[&str]) -> xi_develop::args::DevelopArgs {
  let parsed = Main::try_parse_from(args).expect("these arguments must parse");
  match parsed.command {
    XiCommand::Develop(args) => args,
    other => panic!("expected the develop verb, got {other:?}"),
  }
}

/// Every subcommand of `xi develop`, with the least argv each accepts.
const SUBCOMMANDS: &[&[&str]] = &[
  &["xi", "develop", "trust"],
  &["xi", "develop", "untrust"],
  &["xi", "develop", "activate", "bash"],
  &["xi", "develop", "switch", "default"],
  &["xi", "develop", "clean"],
  &["xi", "develop", "daemon", "status"],
  &["xi", "develop", "exec", "true"],
  &["xi", "develop", "list"],
  &["xi", "develop", "status"],
  &["xi", "develop", "prompt"],
];

#[test]
fn a_subcommand_invocation_is_offered_no_region() {
  for args in SUBCOMMANDS {
    assert!(
      !develop(args).builds(),
      "{args:?} submits no build, so it must be offered no region"
    );
  }
}

#[test]
fn the_bare_verb_is_offered_a_region() {
  assert!(develop(&["xi", "develop"]).builds());
  // A named devShell is still the bare verb: `target` is a positional on
  // `DevelopArgs`, not an eleventh subcommand.
  assert!(develop(&["xi", "develop", "mydevshell"]).builds());
}
