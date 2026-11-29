//! The session, projected onto the view a person watches.
//!
//! # Why this is here and not in the composition root
//!
//! `Session::graph` has had an [`ActivityGraph`](crate::ActivityGraph) in
//! it since the parse was written, and until this module nothing read it.
//! `xi-core`'s pump says so in a comment on the arm that drops every
//! non-message event: "it is in the session; a surface that draws it is
//! `xi-live`'s and is not wired yet."
//!
//! This is that wiring, and it belongs in this crate for the reason every
//! other `*_view.rs` in the workspace belongs in the crate that owns its
//! facts: the projection is where nix's vocabulary becomes the view
//! model's, and that translation is this crate's whole subject. The
//! composition root draws what it is handed and decides nothing about
//! what a derivation is called.
//!
//! # What nix does not say, and so neither does this
//!
//! Three fields of [`GraphNode`] come back empty from every real nix
//! stream, and that is a statement about the producer rather than a gap
//! here:
//!
//! * `rev` and `dirty` are facts about the *flake*, not about a derivation. Nix
//!   never attaches them to an activity. A caller that has them - `xi build`
//!   knows its own input - may fill them in; this function will not invent
//!   them.
//! * `elapsed` and `predicted` need a clock and a history. Nothing below the
//!   composition root may read a clock (`Region::commit` takes the elapsed time
//!   by argument for exactly that reason), and the history is `xi-timings`'.
//!   Both arrive by being set on the projection, not by being guessed here.
//!
//! The model carries all five because the *view* must be able to show
//! them. Leaving them off would make the graph unable to draw what the
//! reference surface draws, which is the opposite of the problem.

use xi_view::{
  DependencyGraph,
  ElisionReason,
  GraphNode,
  Listing,
  Outcome,
  RowState,
  Summary,
  Tally,
  Transfers,
};

use crate::{
  ActivityGraph,
  ActivityKind,
  ActivityNode,
  Message,
  Session,
  Verbosity,
};

/// The graph this session describes, as the facade models it.
///
/// Three kinds of activity become a node, because three are what an
/// operator is asking about when they look at a build: a derivation being
/// built, a derivation queued behind the build-slot limit, and a path
/// being fetched from a cache. Every other activity kind is either an
/// aggregate over those (`actBuilds`, `actCopyPaths`, `actRealise`, whose
/// counts land in the summary instead) or a question asked of a store,
/// which is not work the operator is waiting on in any way they can act
/// upon.
#[must_use]
pub fn of(session: &Session) -> DependencyGraph {
  let failed = failing_derivations(session);
  let graph = session.graph();
  let nodes: Vec<GraphNode> = graph
    .in_stream_order()
    .filter(|node| is_shown(node.kind()))
    .map(|node| node_of(graph, node, &failed))
    .collect();

  DependencyGraph {
    transfers: transfers(graph),
    // The summary first, off every row, so the tally keeps counting what
    // the fold below is about to take out of view.
    summary:   summary(&nodes),
    nodes:     listing(nodes),
  }
}

/// The rows: the finished ones folded away, then a cap on what is left.
///
/// A graph is the one block whose length the producer chooses, and a
/// pinned region that grew to a thousand rows would push the entire log
/// off the screen. Two unrelated things make one long, and neither bound
/// is the other's.
///
/// A *settled* build is long in its finished rows, so past [`SHOWN`] rows
/// the settled-ok ones go: they are the rows carrying no news, they are
/// already counted in the `built` tally, and `Collapsed { all_in_state:
/// "built" }` is exactly true of the set that was removed because the
/// predicate removes nothing else.
///
/// A *wide* build is long in its unsettled rows, which the fold keeps by
/// construction. `max-jobs` bounds the running ones; nothing bounds the
/// `actBuildWaiting` queue behind them, so a wide closure can open
/// hundreds at once and the fold leaves every one of them standing. The
/// cap after the fold is what makes the block bounded at all: `shown` is
/// never longer than [`SHOWN`], whatever nix opens. Bead xi-3dme, which
/// this closes; before it the limit was stated in these docs instead.
///
/// Both omissions reach the reader, because
/// [`Listing::folding_then_capped`] composes them into the one
/// [`Elision`](xi_view::Elision) a listing holds rather than keeping the
/// first and dropping the second. A graph that folded nineteen and then
/// capped twelve says both numbers.
///
/// Stream order is preserved through both passes, because the depths nest
/// and sorting by state would separate every child from its parent. So
/// the cap keeps a prefix, which is the work nix opened earliest.
///
/// # What the cap may hide, and what catches it
///
/// A failing row. A prefix is not chosen for interest, so a failure
/// opened late enough falls outside it. That is survivable for one
/// reason: [`summary`] is computed off *every* row before this runs, and
/// `DependencyGraph::has_failure` reads the tally as well as the rows for
/// exactly this case. A failing build must not exit zero because the
/// screen was short. `a_failing_row_the_cap_hides_still_fails_the_block`
/// in `bdd_graph_view.rs` is the scenario that holds it.
fn listing(nodes: Vec<GraphNode>) -> Listing<GraphNode> {
  if nodes.len() <= SHOWN {
    return Listing::all(nodes);
  }
  Listing::folding_then_capped(
    nodes,
    ElisionReason::Collapsed {
      all_in_state: "built".to_owned(),
    },
    |node| node.state != RowState::Settled(Outcome::Ok),
    SHOWN,
  )
}

/// How many rows a graph draws, after folding and after capping.
///
/// Twelve, which is half of the twenty-four-row fallback terminal
/// `Terminal::of(Measure::FALLBACK, 24)` assumes. A pinned region that
/// took more than half the screen would be the log's problem rather than
/// the build's.
///
/// Public so that the fixtures asserting the bound read the bound rather
/// than a copy of it: a constant a test restates is a constant the test
/// stops checking the moment somebody changes one of the two.
pub const SHOWN: usize = 12;

/// Whether this kind of activity is a row an operator reads.
///
/// Exhaustive and wildcard-free but for `Other`, so a kind nix adds
/// cannot quietly start or stop appearing in the graph: somebody has to
/// decide.
const fn is_shown(kind: ActivityKind) -> bool {
  match kind {
    ActivityKind::Build
    | ActivityKind::BuildWaiting
    | ActivityKind::Substitute => true,
    ActivityKind::Unknown
    | ActivityKind::CopyPath
    | ActivityKind::FileTransfer
    | ActivityKind::Realise
    | ActivityKind::CopyPaths
    | ActivityKind::Builds
    | ActivityKind::OptimiseStore
    | ActivityKind::VerifyPaths
    | ActivityKind::QueryPathInfo
    | ActivityKind::PostBuildHook
    | ActivityKind::FetchTree
    | ActivityKind::Other(_) => false,
  }
}

/// One activity, as a row.
fn node_of(
  graph: &ActivityGraph,
  node: &ActivityNode,
  failed: &[String],
) -> GraphNode {
  let path = path_of(node);
  GraphNode {
    name:      path
      .map_or_else(|| node.start.text.clone(), |path| name_of(path).to_owned()),
    // Nix attaches neither to an activity. See the module docs.
    rev:       None,
    dirty:     false,
    state:     state_of(node, path, failed),
    elapsed:   None,
    predicted: None,
    // `ancestry` puts the node itself first, so a root is zero deep.
    depth:     u16::try_from(graph.ancestry(node.id()).len().saturating_sub(1))
      .unwrap_or(u16::MAX),
  }
}

/// The store path this activity is about, when it has one.
///
/// A build names a derivation and a substitution names the path it is
/// fetching. Both are in `fields`, which is why they are read off the
/// typed detail rather than parsed back out of `text`.
fn path_of(node: &ActivityNode) -> Option<&str> {
  node
    .start
    .detail
    .as_build()
    .map(|build| build.derivation.as_str())
    .or_else(|| {
      node
        .start
        .detail
        .as_copy()
        .map(|copy| copy.store_path.as_str())
    })
}

/// How this activity is going.
///
/// Nix reports no per-activity verdict: an activity starts and later
/// stops, and a build that failed stops exactly as one that succeeded
/// does. So the failure comes from the diagnostics, which do name the
/// derivation, and `stop` alone means finished rather than fine.
///
/// A queued build is `Pending` because that is what it is: nix opened
/// `actBuildWaiting` to say the work exists and the slot does not.
fn state_of(
  node: &ActivityNode,
  path: Option<&str>,
  failed: &[String],
) -> RowState {
  if node.kind() == ActivityKind::BuildWaiting {
    return RowState::Pending;
  }
  if path.is_some_and(|path| failed.iter().any(|named| named == path)) {
    return RowState::Settled(Outcome::Fail);
  }
  if node.stopped {
    RowState::Settled(Outcome::Ok)
  } else {
    RowState::Running
  }
}

/// Which derivations the diagnostics blame.
///
/// Matched on the store path, which nix writes into the error text in
/// full: `builder for '/nix/store/...-foo.drv' failed with exit code 1`.
/// A substring test on a path that carries a content hash is a far
/// narrower claim than it looks - the hash is what makes it unambiguous -
/// and it is the only link the wire offers, because a `stop` carries no
/// status.
///
/// Read off `rendered_plain` rather than `rendered`, so an escape
/// sequence between the quote and the path cannot hide the match.
///
/// # Every error message, not only `Session::diagnostics`
///
/// This read `session.diagnostics()` until the aggregate path was
/// captured. `diagnostics()` means "the wire marked this a diagnostic",
/// which is `raw_msg` being present, and MEASURED on Nix 2.34.7 that
/// excludes the one message attribution depends on. Both captures are
/// committed under `tests/keep-going`:
///
/// | submission             | `builder for '<drv>' failed` carries `raw_msg` |
/// | ---------------------- | ---------------------------------------------- |
/// | installables, direct   | yes                                            |
/// | through an aggregate   | **no**                                         |
///
/// The aggregate's own summary (`N dependencies of derivation
/// '<mirror>.drv' failed to build`) does carry it. So the old filter kept
/// the message naming xi's own scaffolding and dropped the one naming the
/// operator's broken output, and the failing leaf was reported as having
/// SUCCEEDED - the exact inversion `[BB-005]` exists to prevent, on the
/// path `xi build --all` and `xi ci` actually take.
///
/// Widening the source costs nothing: `rendered_plain` is available on
/// every message, and only `raw` is optional.
fn failing_derivations(session: &Session) -> Vec<String> {
  let texts: Vec<String> = session
    .messages()
    .iter()
    .filter(|message| message.level == Verbosity::Error)
    .map(Message::rendered_plain)
    .collect();

  session
    .graph()
    .builds()
    .filter_map(|node| path_of(node).map(str::to_owned))
    .filter(|path| texts.iter().any(|text| text.contains(path.as_str())))
    .collect()
}

/// A store path's name, with the hash taken off.
///
/// `/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-b01-exit-one.drv` becomes
/// `b01-exit-one`. The full path is what identifies the derivation and the
/// name is what identifies it *to a reader*, and a graph is read, so the
/// rows carry the name.
///
/// Deliberately not a method on a facade path type. `PathRef` spells a
/// path a person might open; this is a label, and the thing it labels is
/// not openable in any sense that helps.
fn name_of(path: &str) -> &str {
  let entry = path.rsplit('/').next().unwrap_or(path);
  let named = entry.split_once('-').map_or(entry, |(hash, rest)| {
    if hash.len() >= 32 { rest } else { entry }
  });
  named.strip_suffix(".drv").unwrap_or(named)
}

/// What is moving, counted in paths.
///
/// A substitution is a pull: something arrived that this machine did not
/// have. A copy *out of* the local daemon is a push: something left for
/// somewhere else.
/// [`StoreRef::is_substitution_source`](crate::StoreRef::is_substitution_source)
/// is what tells the two apart, and it exists because `nix copy --to`
/// with no `--from` emits events a cache hit is otherwise
/// indistinguishable from.
///
/// Paths rather than bytes, because the reference surface counts paths
/// and because a byte total is a `Bar`, which is a different row with a
/// different job.
fn transfers(graph: &ActivityGraph) -> Transfers {
  let mut transfers = Transfers::default();
  for node in graph.in_stream_order() {
    let Some(copy) = node.start.detail.as_copy() else {
      continue;
    };
    if copy.source.is_substitution_source() {
      transfers.pull += 1;
    } else {
      transfers.push += 1;
    }
  }
  transfers
}

/// The tally across the bottom, counted off the rows above it.
///
/// Derived from the nodes rather than from nix's own `actBuilds`
/// expectation, and that is the point: a summary that disagreed with the
/// rows it sits under would be worse than no summary. Cells with a count
/// of zero are left out, because "0 failed" is noise on the one surface
/// where a reader is scanning for a number that is not zero.
fn summary(nodes: &[GraphNode]) -> Summary {
  let count = |pick: fn(&GraphNode) -> bool| {
    u64::try_from(nodes.iter().filter(|node| pick(node)).count())
      .unwrap_or(u64::MAX)
  };
  let cells = [
    (
      Outcome::Ok,
      count(|n| n.state == RowState::Settled(Outcome::Ok)),
      "built",
    ),
    (
      Outcome::Fail,
      count(|n| n.state == RowState::Settled(Outcome::Fail)),
      "failed",
    ),
    (
      Outcome::Info,
      count(|n| n.state == RowState::Running),
      "running",
    ),
    (
      Outcome::Info,
      count(|n| n.state == RowState::Pending),
      "waiting",
    ),
  ];

  Summary::new(
    cells
      .into_iter()
      .filter(|&(_, n, _)| n > 0)
      .map(|(outcome, n, label)| Tally::new(outcome, n, label))
      .collect(),
  )
}
