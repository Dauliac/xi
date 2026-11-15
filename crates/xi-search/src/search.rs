use color_eyre::Result;
use tracing::trace;
use xi_core::sink::Sink;

use crate::{args, issues, offline, online, prs};

impl args::SearchArgs {
  /// Execute the search subcommand.
  ///
  /// Writes to the process streams. The body lives in
  /// [`args::SearchArgs::run_to`]; this is the one place in the crate that
  /// constructs a [`Sink`], which is what task 15.3 deletes once the binary
  /// threads one in from its own entry point.
  ///
  /// # Errors
  ///
  /// Returns an error if no query is provided when using the shorthand form,
  /// if the channel is unsupported, or if the underlying search request fails.
  pub fn run(&self) -> Result<()> {
    self.run_to(&Sink::stdio())
  }

  /// [`args::SearchArgs::run`], with the sink supplied.
  ///
  /// The injectable half: every operator-facing byte this subcommand writes
  /// goes through `sink`, so a test asserts on the bytes with no terminal
  /// and no process-wide state.
  ///
  /// # Errors
  ///
  /// As [`args::SearchArgs::run`].
  pub fn run_to(&self, sink: &Sink) -> Result<()> {
    trace!("args: {self:?}");
    match self.resolved_mode()? {
      args::ResolvedSearchMode::Packages {
        channel,
        limit,
        platforms,
        query,
      } => {
        online::run_packages(channel, limit, platforms, self.json, query, sink)
      },
      args::ResolvedSearchMode::Options {
        channel,
        limit,
        scope,
        query,
      } => online::run_options(channel, limit, self.json, scope, query, sink),
      args::ResolvedSearchMode::Offline {
        limit,
        databases,
        query,
      } => offline::run(limit, self.json, databases, query, sink),
      args::ResolvedSearchMode::Prs(args) => prs::run(self.json, args, sink),
      args::ResolvedSearchMode::Issues(args) => {
        issues::run(self.json, args, sink)
      },
    }
  }
}
