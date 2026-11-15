use color_eyre::Result;
use tracing::trace;
use xi_core::sink::Sink;

use crate::{args, issues, offline, online, prs};

impl args::SearchArgs {
  /// Execute the search subcommand.
  ///
  /// Writes through the `sink` handed down from the binary's entry
  /// point (task 15.3): nothing in this crate constructs one, which is
  /// what lets a test read any search surface back out of a
  /// [`Sink::capture`] with no terminal.
  ///
  /// # Errors
  ///
  /// Returns an error if no query is provided when using the shorthand form,
  /// if the channel is unsupported, or if the underlying search request fails.
  pub fn run(&self, sink: &Sink) -> Result<()> {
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
