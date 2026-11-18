//! The dependency-graph view: the closure argument for the inventory.
//!
//! # What this is for
//!
//! Section 7. Every other section adds rows; this one spends them. The
//! claim the whole change rests on is that the row set is *closed*, and
//! the only honest way to test that is to build a surface nobody built
//! while the rows were being chosen, from rows alone, and see whether
//! anything is missing.
//!
//! This surface needs eight of them at once, which is more than any
//! surface in `xi-output-design-system` exercises: a frame, an h1
//! heading, the `Tree` primitive, a revision and two duration atoms, a
//! flag molecule, a glyph role per node, a column rule with tally cells,
//! two transfer counts, and the `Summary` primitive.
//!
//! # It is new output, not a restyling
//!
//! The block this is modelled on is **nix-output-monitor's**, not xi's.
//! `decision-nom.md` records why xi stopped piping into nom: "nom owns
//! the stream exclusively, so xi rendering and nom rendering cannot
//! coexist". There is no sum glyph, no `Downloads` header and no graph
//! renderer anywhere in `crates/`, which is worth stating plainly
//! because it is easy to read this as reproducing something that
//! already exists.
//!
//! # What it deliberately does not do
//!
//! It does not read a terminal, it does not move a cursor, and it does
//! not animate. A settled report is append-only by construction, and the
//! live redraw that makes a build graph move is `xi-live`'s, which drives
//! a `&dyn Renderer` over the same view. This draws one frame of it.

use core::fmt;

use xi_design_semantic::{
  ComponentToken,
  DurationMeasured,
  DurationPredicted,
  FlagLabel,
  Indent,
  Rev,
  Title,
  TransferPull,
  TransferPush,
};
use xi_view::{RowState, Summary};

use crate::{
  Pen,
  column_rule,
  flag,
  pulled,
  pushed,
  role_of_state,
  seam,
  tally,
  title,
};

/// One node of the graph: what it is, how it is going, and how long.
///
/// Carries no ink, no glyph and no delimiter. Every field is a *fact*,
/// and what each fact looks like is settled one tier down. That is the
/// property that makes this struct safe to hand to a renderer, and it is
/// the same property `xi-view`'s own models have.
#[derive(Debug, Clone)]
pub struct Node {
  /// Its name, as nix spells it.
  pub name:      String,
  /// Its revision, when it has one.
  pub rev:       Option<Rev>,
  /// Whether the tree it came from had uncommitted changes.
  pub dirty:     bool,
  /// How it is going.
  pub state:     RowState,
  /// How long it has taken.
  pub elapsed:   Option<DurationMeasured>,
  /// How long its history says it takes.
  pub predicted: Option<DurationPredicted>,
  /// How deep in the graph it sits.
  pub depth:     u16,
}

/// What is moving, as two counts.
#[derive(Debug, Clone, Copy)]
pub struct Transfers {
  /// Arriving.
  pub pull: TransferPull,
  /// Leaving.
  pub push: TransferPush,
}

/// The whole view.
#[derive(Debug, Clone)]
pub struct DependencyGraph {
  /// The nodes, outermost first.
  pub nodes:     Vec<Node>,
  /// What is moving.
  pub transfers: Transfers,
  /// The tally across the bottom.
  pub summary:   Summary,
}

/// Draw it.
///
/// # What this function contains, and what it must not
///
/// No format string that places a character of its own, which is task
/// 7.2 and is asserted by `tests/bdd_dependency_graph.rs` reading this
/// file's source. Everything drawn here is a row:
///
/// | shape | row |
/// | ----- | --- |
/// | the seam across the top | [`seam`] |
/// | the view's name | [`title`] |
/// | each node's state | [`role_of_state`] |
/// | a revision, a duration, a prediction | [`Pen::inked`] with its token |
/// | `dirty` | [`flag`] |
/// | the rule between tallies | [`column_rule`] |
/// | each tally cell | [`tally`] |
/// | what is moving | [`pulled`] and [`pushed`] |
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn dependency_graph(
  pen: &mut Pen<'_>,
  graph: &DependencyGraph,
) -> fmt::Result {
  // A heading, then the one seam a pinned region may draw. No bracket
  // down the left edge: see `seam` for the requirement that refused one
  // and for why the test enforcing it turned out to be right.
  title(pen, &Title::view("Dependency Graph"))?;
  pen.newline()?;
  seam(pen, SEAM_WIDTH)?;

  for node in &graph.nodes {
    pen.indent(indent_for(node.depth))?;
    pen.glyph(role_of_state(&node.state))?;
    pen.plain(" ")?;
    pen.inked(ComponentToken::AtKind, &node.name)?;

    if let Some(rev) = node.rev.as_ref() {
      pen.plain(" ")?;
      pen.inked(ComponentToken::AtRev, rev.as_str())?;
    }
    if node.dirty {
      pen.plain(" ")?;
      flag(pen, FlagLabel::dirty_tree())?;
    }
    if let Some(elapsed) = node.elapsed {
      pen.plain(" ")?;
      pen.inked(ComponentToken::AtDur, &show(elapsed.get()))?;
    }
    if let Some(predicted) = node.predicted {
      pen.plain(" ")?;
      pen.inked(ComponentToken::AtDurPred, &show(predicted.get()))?;
    }
    pen.newline()?;
  }

  seam(pen, SEAM_WIDTH)?;
  for (index, cell) in graph.summary.tallies().iter().enumerate() {
    if index > 0 {
      column_rule(pen)?;
    }
    tally(pen, crate::role_of(cell.outcome), cell.n, &cell.label)?;
  }
  pen.newline()?;

  pulled(pen, graph.transfers.pull)?;
  column_rule(pen)?;
  pushed(pen, graph.transfers.push)?;
  pen.newline()
}

/// How far in a node at `depth` sits.
///
/// Derived from the space scale rather than multiplied out here: an
/// indent is a semantic type and `nested` is how it deepens, so a graph
/// twenty levels down still indents in the scale's steps and not in
/// whatever arithmetic a call site chose.
/// How wide the seam is drawn.
///
/// A constant rather than the surface's measure, because a seam that
/// spanned the terminal would be the loudest thing on a surface whose
/// job is the rows under it.
const SEAM_WIDTH: usize = 24;

fn indent_for(depth: u16) -> Indent {
  let mut indent = Indent::NONE;
  for _ in 0..depth {
    indent = indent.nested();
  }
  indent
}

/// A duration, as the atom spells it.
///
/// One place, so a graph and a status board cannot disagree about
/// whether ninety seconds is `1m30s` or `90s`.
fn show(duration: core::time::Duration) -> String {
  let secs = duration.as_secs();
  if secs < 60 {
    return format!("{secs}s");
  }
  format!("{}m{:02}s", secs / 60, secs % 60)
}
