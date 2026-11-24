use color_eyre::Result;
use elasticsearch_dsl::Search;
use serde::de::DeserializeOwned;
use tracing::debug;
use xi_core::sink::{Sink, Stream};

use crate::{
  args,
  backend::{self, SearchContexts},
  channel,
  query,
  render,
  types::{
    OptionJsonOutput,
    OptionSearchResult,
    PackageJsonOutput,
    PackageSearchResult,
  },
};

pub fn run_packages(
  channel: &str,
  limit: u64,
  platforms: bool,
  json: bool,
  query: &[String],
  sink: &Sink,
) -> Result<()> {
  run_online(&Packages { platforms }, channel, limit, json, query, sink)
}

pub fn run_options(
  channel: &str,
  limit: u64,
  json: bool,
  scope: args::OptionScope,
  query: &[String],
  sink: &Sink,
) -> Result<()> {
  run_online(&Options { scope }, channel, limit, json, query, sink)
}

fn run_online<M>(
  mode: &M,
  requested_channel: &str,
  limit: u64,
  json: bool,
  query: &[String],
  sink: &Sink,
) -> Result<()>
where
  M: OnlineMode + ?Sized,
{
  let channel = channel::validate(requested_channel)?;
  let query_s = query.join(" ");
  mode.log_query(&query_s);

  let search = mode.search_query(&query_s, limit);

  if !json {
    mode.print_querying(&channel, sink);
  }

  let (documents, elapsed) = backend::search_documents::<M::Document>(
    &search,
    &channel,
    mode.contexts(),
    sink,
  )?;

  if json {
    return mode.print_json(
      query_s,
      channel,
      elapsed.as_millis(),
      documents,
      sink,
    );
  }

  // The preamble is about the run rather than about its answer, so all
  // three writes are on stderr: `xi_core::sink::Stream::Err` is
  // "everything *about* the run rather than its result: progress,
  // warnings, suggestions, confirmations", where `Stream::Out` is "what
  // a pipe downstream of `xi` reads". The ordering note is a suggestion
  // by that reading - it is the same constant string for a thirty-hit
  // search and for a zero-hit one, so it carries no bit of the answer.
  // The separator goes with them, because every rendered entry opens
  // with a blank of its own and one left here would only be a stray
  // leading blank on stdout. Bead xi-nrwd.6.
  sink.line(Stream::Err, format_args!("Took {}ms", elapsed.as_millis()));
  sink.line(Stream::Err, "Most relevant results at the end");
  sink.blank(Stream::Err);
  mode.print_results(&channel, &documents, sink);

  Ok(())
}

trait OnlineMode {
  type Document: DeserializeOwned;

  fn log_query(&self, query: &str);
  fn search_query(&self, query: &str, limit: u64) -> Search;
  fn contexts(&self) -> SearchContexts;
  fn print_querying(&self, channel: &str, sink: &Sink);
  fn print_json(
    &self,
    query: String,
    channel: String,
    elapsed_ms: u128,
    documents: Vec<Self::Document>,
    sink: &Sink,
  ) -> Result<()>;
  fn print_results(
    &self,
    channel: &str,
    documents: &[Self::Document],
    sink: &Sink,
  );
}

struct Packages {
  platforms: bool,
}

impl OnlineMode for Packages {
  type Document = PackageSearchResult;

  fn log_query(&self, query_s: &str) {
    debug!(?query_s);
  }

  fn search_query(&self, query: &str, limit: u64) -> Search {
    query::packages(query, limit)
  }

  fn contexts(&self) -> SearchContexts {
    SearchContexts {
      build:   "building search query",
      execute: "querying the elasticsearch API",
      parse:   "parsing search document",
    }
  }

  fn print_querying(&self, channel: &str, sink: &Sink) {
    // Progress, so stderr - see the preamble in `search` above and
    // `xi_core::sink::Stream::Err`. Bead xi-nrwd.6.
    sink.line(
      Stream::Err,
      format_args!("Querying search.nixos.org, with channel {channel}..."),
    );
  }

  fn print_json(
    &self,
    query: String,
    channel: String,
    elapsed_ms: u128,
    documents: Vec<Self::Document>,
    sink: &Sink,
  ) -> Result<()> {
    let json_output = PackageJsonOutput {
      query,
      channel,
      elapsed_ms,
      results: documents,
    };

    sink.line(Stream::Out, serde_json::to_string_pretty(&json_output)?);
    Ok(())
  }

  fn print_results(
    &self,
    channel: &str,
    documents: &[Self::Document],
    sink: &Sink,
  ) {
    render::packages::print(channel, self.platforms, documents, sink);
  }
}

struct Options {
  scope: args::OptionScope,
}

impl OnlineMode for Options {
  type Document = OptionSearchResult;

  fn log_query(&self, query_s: &str) {
    let scope = self.scope;
    debug!(?query_s, ?scope);
  }

  fn search_query(&self, query: &str, limit: u64) -> Search {
    query::options(self.scope, query, limit)
  }

  fn contexts(&self) -> SearchContexts {
    SearchContexts {
      build:   "building option search query",
      execute: "querying the elasticsearch API for options",
      parse:   "parsing option search document",
    }
  }

  fn print_querying(&self, channel: &str, sink: &Sink) {
    // Progress, so stderr - see the preamble in `search` above and
    // `xi_core::sink::Stream::Err`. Bead xi-nrwd.6.
    sink.line(
      Stream::Err,
      format_args!(
        "Querying options on search.nixos.org, with channel {channel}..."
      ),
    );
  }

  fn print_json(
    &self,
    query: String,
    channel: String,
    elapsed_ms: u128,
    documents: Vec<Self::Document>,
    sink: &Sink,
  ) -> Result<()> {
    let json_output = OptionJsonOutput {
      query,
      channel,
      scope: query::option_scope_label(self.scope).to_string(),
      elapsed_ms,
      results: documents,
    };

    sink.line(Stream::Out, serde_json::to_string_pretty(&json_output)?);
    Ok(())
  }

  fn print_results(
    &self,
    channel: &str,
    documents: &[Self::Document],
    sink: &Sink,
  ) {
    render::options::print(channel, documents, sink);
  }
}
