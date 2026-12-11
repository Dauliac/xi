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
//! surface in `xi-output-design-system` exercises: a seam, an h1
//! heading, a revision and two duration atoms, a flag molecule, a glyph
//! role per node, a column rule with tally cells, two transfer counts,
//! and the `Summary` primitive.
//!
//! # The model is the facade's, not this crate's
//!
//! [`DependencyGraph`] is an `xi-view` type and
//! [`Block::DependencyGraph`](xi_view::Block::DependencyGraph) is a
//! variant beside the other fifteen. That is what makes this view
//! *integrated* rather than merely *written*: a consumer that cannot
//! name this crate still assembles a graph, and every renderer in the
//! workspace is forced by an exhaustive match to answer for it.
//!
//! The first draft had the model here, which read fine and was useless:
//! nothing below this crate could build one, so the view could only ever
//! be driven by its own test.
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
  FlagLabel,
  Indent,
  Rev,
  Title,
  TransferPull,
  TransferPush,
};
use xi_view::{DependencyGraph, Timing, Unit};

use crate::{
  Pen,
  column_rule,
  flag,
  pulled,
  pushed,
  role_of_state,
  seam,
  show_timing,
  tally,
  title,
  write_elision,
};

/// Draw it.
///
/// # What this function contains, and what it must not
///
/// No format string at all, and no literal but a single space, which is
/// task 7.2 and is asserted by `tests/bdd_dependency_graph.rs` reading
/// this file's source. Everything drawn here is a row:
///
/// | shape | row |
/// | ----- | --- |
/// | the seam across the top | [`seam`] |
/// | the view's name | [`title`] |
/// | each node's state | [`role_of_state`] |
/// | a revision | [`Rev`], under its token |
/// | a duration, a prediction | [`show_timing`], under its token |
/// | `dirty` | [`flag`] |
/// | the rule between tallies | [`column_rule`] |
/// | each tally cell | [`tally`] |
/// | what is moving | [`pulled`] and [`pushed`] |
/// | what was folded away | [`write_elision`] |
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

  for node in graph.nodes.shown() {
    pen.indent(indent_for(node.depth))?;
    pen.glyph(role_of_state(&node.state))?;
    pen.plain(" ")?;
    pen.inked(ComponentToken::AtKind, &node.name)?;

    if let Some(text) = node.rev.as_ref() {
      pen.plain(" ")?;
      match Rev::new(text.clone()) {
        Ok(rev) => pen.inked(ComponentToken::AtRev, rev.as_str())?,
        // Not a revision. Still shown, because dropping a fact the
        // operator can read off their own tree is worse than drawing it
        // in the wrong ink - but it does not get to wear the revision
        // token, which is the channel that says "this is a commit".
        Err(_) => pen.inked(ComponentToken::AtProse, text)?,
      }
    }
    if node.dirty {
      pen.plain(" ")?;
      flag(pen, FlagLabel::dirty_tree())?;
    }
    if let Some(elapsed) = node.elapsed {
      pen.plain(" ")?;
      pen.inked(
        ComponentToken::AtDur,
        &show_timing(Timing::Measured(elapsed)),
      )?;
    }
    if let Some(predicted) = node.predicted {
      pen.plain(" ")?;
      pen.inked(
        ComponentToken::AtDurPred,
        &show_timing(Timing::Predicted(predicted)),
      )?;
    }
    pen.newline()?;
  }

  // The omission before the seam, because it is the last of the rows
  // rather than the first of the tally.
  if let Some(elision) = graph.nodes.elided() {
    write_elision(pen, elision, Indent::NONE, Unit::Derivations)?;
  }

  seam(pen, SEAM_WIDTH)?;
  for (index, cell) in graph.summary.tallies().iter().enumerate() {
    if index > 0 {
      column_rule(pen)?;
    }
    tally(pen, crate::role_of(cell.outcome), cell.n, &cell.label)?;
  }
  pen.newline()?;

  pulled(pen, TransferPull::of(graph.transfers.pull))?;
  column_rule(pen)?;
  pushed(pen, TransferPush::of(graph.transfers.push))?;
  pen.newline()
}

/// How wide the seam is drawn.
///
/// A constant rather than the surface's measure, because a seam that
/// spanned the terminal would be the loudest thing on a surface whose job
/// is the rows under it.
const SEAM_WIDTH: usize = 24;

/// How far in a node at `depth` sits.
///
/// Derived from the space scale rather than multiplied out here: an
/// indent is a semantic type and `nested` is how it deepens, so a graph
/// twenty levels down still indents in the scale's steps and not in
/// whatever arithmetic a call site chose.
fn indent_for(depth: u16) -> Indent {
  let mut indent = Indent::NONE;
  for _ in 0..depth {
    indent = indent.nested();
  }
  indent
}
