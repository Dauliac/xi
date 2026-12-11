//! xi-agent, structured project context for AI coding agents.
//!
//! Emits JSON envelopes on `Stream::Out` of the sink the composition
//! root hands down, human progress on `Stream::Err`. See the design set
//! at `specs/001-xi-agent/` for the full contract.

use color_eyre::eyre::Result;
use xi_core::sink::Sink;

pub mod args;
pub mod context;
pub mod devshell;
pub mod install;
pub mod manifest;
pub mod outputs;
pub mod schema;
pub mod stage;
pub mod validate;

/// Skills embedded from `crates/xi-agent/skills/` at compile time.
pub static SKILLS: include_dir::Dir<'_> =
  include_dir::include_dir!("$CARGO_MANIFEST_DIR/skills");

/// Entry point wired into `xi` main via the `Agent` subcommand variant.
///
/// Takes the `Sink` rather than letting the subcommands reach for
/// `io::stdout()` themselves: this crate is a consumer, and which bytes
/// go where is the composition root's call. See `schema::emit`.
///
/// # Errors
/// Returns an error only for argument-level failures. Every runtime
/// failure is reported inside the JSON envelope on the sink's out
/// stream.
pub fn run(args: args::AgentArgs, sink: &Sink) -> Result<()> {
  match args.command {
    args::AgentCommand::Context(a) => context::run(&a, sink),
    args::AgentCommand::Outputs(a) => outputs::run(&a, sink),
    args::AgentCommand::Devshell(a) => devshell::run(&a, sink),
    args::AgentCommand::Stage(a) => stage::run(&a, sink),
    args::AgentCommand::Manifest(a) => manifest::run(&a, sink),
    args::AgentCommand::Validate(a) => validate::run(&a, sink),
    args::AgentCommand::Install(a) => install::run(&a, sink),
  }
}
