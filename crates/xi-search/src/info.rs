//! The `xi info <pkg>` verb: one package, every fact search already
//! fetched.
//!
//! Task 2.7 and 2.8 of `openspec/changes/xi-package-verbs`. The view is
//! in [`crate::info_view`] and is pure; what is here is the part that
//! needs the network, which is finding WHICH package the operator meant.

use color_eyre::Result;
use tracing::debug;
use xi_core::sink::{Sink, Stream};
use xi_view::{Plain, Renderer as _};

use crate::{
  args::InfoArgs,
  backend::{self, SearchContexts},
  channel,
  info_view,
  query,
  types::PackageSearchResult,
};

/// How many hits to ask for before choosing one.
///
/// More than one, deliberately. The backend ranks by its own relevance
/// and the exact name an operator typed is not always its first answer:
/// `xi info fd` against a limit of one can return `fd-find` or a
/// package whose description mentions `fd`. Ten is enough for
/// [`best`] to find an exact match where there is one and cheap enough
/// that the verb stays a single request.
const CANDIDATES: u64 = 10;

/// Which hit the operator meant.
///
/// Exact attribute name, then exact `pname`, then the backend's own
/// first answer. Stated as a rule rather than left to whichever hit the
/// backend happened to rank first, which is the same correction task 3.7
/// makes to `xi search`: an ordering nobody wrote down is an ordering
/// nobody can be wrong about.
///
/// The fallback is deliberate and is NOT a guess dressed as an answer -
/// the chosen package's attribute name is the report's subject, so a
/// reader always sees which package they were told about, and a verb
/// that refused everything but an exact match would refuse
/// `xi info ripgrep` on a channel where the attribute is spelled
/// differently.
fn best<'a>(
  wanted: &str,
  hits: &'a [PackageSearchResult],
) -> Option<&'a PackageSearchResult> {
  hits
    .iter()
    .find(|hit| hit.package_attr_name == wanted)
    .or_else(|| hits.iter().find(|hit| hit.package_pname == wanted))
    .or_else(|| hits.first())
}

/// Report on one package.
///
/// # Errors
///
/// A bad channel name, or a backend that cannot be reached or parsed.
pub fn run(args: &InfoArgs, sink: &Sink) -> Result<()> {
  let channel = channel::validate(&args.channel.value)?;
  let wanted = args.package.as_str();
  debug!(?wanted, ?channel);

  // Progress, so stderr: `xi_core::sink::Stream::Err` is "everything
  // about the run rather than its result", and a pipe downstream of
  // `xi info` reads the report.
  if !args.json {
    sink.line(
      Stream::Err,
      format_args!("Querying search.nixos.org, with channel {channel}..."),
    );
  }

  let (hits, elapsed) = backend::search_documents::<PackageSearchResult>(
    &query::packages(wanted, CANDIDATES),
    &channel,
    SearchContexts {
      build:   "building the package query",
      execute: "querying the elasticsearch API",
      parse:   "parsing the search document",
    },
    sink,
  )?;

  let Some(package) = best(wanted, &hits) else {
    // Not an error. A question about a thing that does not exist is
    // answered with an empty result and a zero exit code, which is
    // `xi-output-state`'s own requirement; `xi vm list` in a flake with
    // no VMs reads the same way.
    sink.line(
      Stream::Err,
      format_args!("no package matching {wanted} in channel {channel}"),
    );
    return Ok(());
  };

  if args.json {
    sink.line(Stream::Out, serde_json::to_string_pretty(package)?);
    return Ok(());
  }

  sink.line(Stream::Err, format_args!("Took {}ms", elapsed.as_millis()));
  let rendered = Plain::bare().render_to_string(&info_view::view(package));
  for line in rendered.lines() {
    sink.line(Stream::Out, line);
  }
  Ok(())
}
