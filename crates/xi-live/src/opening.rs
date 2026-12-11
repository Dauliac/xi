//! The region before its plan is known, and the one thing it can
//! become.
//!
//! > "The region MUST NOT open before the plan is known, MUST open at
//! > its final height so nothing below it jumps."
//!
//! # Why this is a type and not a flag on [`Region`]
//!
//! An `opened: bool` consulted at the top of
//! [`Region::commit`](crate::Region::commit) would be a fifth check in a
//! function that already has four, and the one check whose failure mode
//! is a caller forgetting rather than a terminal misbehaving. The whole
//! of "must not open before the plan is known" is that a frame is not
//! something the caller can ask for yet, so the method is not something
//! the value has: [`Unopened`] carries no `commit`, and there is no
//! other way to obtain a `Region`.
//!
//! That is the same move [`Pinned::rendered`](crate::Pinned::rendered)
//! makes for a row containing a newline, and the same move the cascade
//! gate makes for a pipe. It is also the move `xi-design-component` failed to
//! finish once: a fabricated progress fill was unrepresentable through
//! `Fill::of` and the bar cells were exported anyway, so a caller could
//! draw one regardless. So [`Region`] has no public constructor at all -
//! no `new`, no `Default`, no `from_capabilities`. [`Unopened::open`] is
//! the only one, and it consumes the `Unopened`, so one cascade grant
//! yields one region.
//!
//! # Why the height arrives as a block and not as a number
//!
//! `open(rows: u16)` would be a number any caller can state without
//! having a plan, which is the thing this requirement is about. The
//! argument is a [`Pinned`] instead, and a `Pinned` has exactly one
//! constructor: a renderer and a view. So the caller that opens the
//! region is the caller that has already drawn the block the resolved
//! plan implies, and the height is read off that drawing rather than
//! asserted beside it.
//!
//! What this does **not** do is check that the view really was a plan.
//! No type can: a `View` is a `View`. Stated rather than implied,
//! because "the plan is known" is a fact about the caller's sequencing
//! and the types can only make the sequencing visible.
//!
//! # What "its final height" costs
//!
//! The height is a reservation for the whole run, not for the first
//! frame. [`Region::reserved`] never falls, so a block that collapses to
//! two rows after opening at six keeps drawing six, the surplus being
//! blank rows above it.
//!
//! That is the cost and it is the point. The alternative - give the rows
//! back when the block shrinks - is what the three-row build display
//! does when the last derivation finishes, and the operator watches the
//! whole log jump three rows down and then three rows back up when the
//! next one starts. A plan that over-estimates leaves blank rows on the
//! screen; a plan that is obeyed only until the block gets smaller
//! leaves the thing the requirement is named after.
//!
//! The reservation is a floor and not a ceiling. A block taller than the
//! plan predicted is still drawn in full, because truncating a row is
//! not a thing a renderer may do to its own content; the frame grows and
//! the log jumps once, which is a plan that was wrong rather than a
//! region that refused to draw. Nothing here can tell the two apart.
//!
//! # Which edge is held, which the requirement does not say
//!
//! "Nothing below it jumps" fixes the boundary between the log and the
//! region, and that boundary is the region's **top** edge, because the
//! bottom one is the bottom of the screen. So the surplus rows go above
//! the block and the block's last row stays welded to the bottom: the
//! region's height on the screen never changes, which is the thing that
//! was jumping.
//!
//! The other arrangement - surplus below, so the block's first row stays
//! put and lanes fill in downward - keeps the header at a fixed screen
//! row and was not chosen, for two reasons. `src/region.rs` already pads
//! above for the anchoring reservation, and it has to: padding below
//! slides the block down one row per log line as the freed rows are
//! consumed. Having the two reservations pad in opposite directions
//! would make a frame's shape depend on which of them was the taller.
//! And the cost is the smaller one: with surplus above, the header moves
//! as lanes appear, which is one row of movement inside a region whose
//! own edges are still.
//!
//! # The log still flows
//!
//! [`Unopened::append`] exists so that "not open yet" is not "silent".
//! Nix writes for several seconds before it knows what it is going to
//! build - evaluating, fetching inputs, locking - and a renderer that
//! held those lines until the plan resolved would be worse than one
//! with no region at all. The lines go out as themselves, with no escape
//! byte of any kind, exactly as a retired region's do.

use core::fmt;

use xi_design_semantic::Capabilities;

use crate::{
  pending::Pending,
  pinned::Pinned,
  region::{Bracket, Region, Repaint},
};

/// A region the capability cascade has granted, waiting for a plan.
///
/// Deliberately **not** `Clone`, for [`Region`]'s reason carried one
/// step earlier: two copies would open two regions over one physical
/// area of somebody's screen, each erasing rows the other drew.
#[derive(Debug)]
pub struct Unopened(Region);

impl Unopened {
  /// A region-to-be, if `capabilities` permit one.
  ///
  /// Returns `None` under [`Redraw::AppendOnly`](xi_design_semantic::Redraw),
  /// which is the only condition. A pipe, a file and a CI log have no
  /// cursor to move, and the append-only surface they get instead is
  /// not a degraded region - it is a different renderer, and one that
  /// would be worse for having a half-disabled region in it.
  ///
  /// # On the synchronised-update markers, which the region carries
  ///
  /// [`Region::commit`] brackets a frame in `CSI ? 2026 h` and
  /// `CSI ? 2026 l` **when the tier advertises them**, and the region is
  /// told which at construction rather than asking later. That is why
  /// this method reads two axes out of one `Capabilities` instead of
  /// one: [`redraw`](Capabilities::redraw) decides whether there is a
  /// region at all, and
  /// [`may_synchronise`](Capabilities::may_synchronise) decides whether
  /// its frames are bracketed. Both are answered here because this is
  /// where the one `Capabilities` arrives, and a `Region` that held a
  /// `Capabilities` would be a renderer re-deciding downstream what the
  /// cascade already decided.
  ///
  /// This used to be unconditional, and the argument for that was that
  /// the cascade granted [`Redraw::Allowed`](xi_design_semantic::Redraw)
  /// only above [`Tier::Synchronised`](xi_design_semantic::Tier), so a
  /// region could not exist at Tier 0 or 1 and the question could not
  /// arise. Bead xi-9o4y retired that argument: redraw now asks only
  /// whether a cursor can be addressed, so `xterm-256color` gets a
  /// region at Tier 1 and the implication is gone in one direction while
  /// `XI_LIVE=0` on a `kitty` removes it in the other.
  /// `tests/bdd_commit_protocol.rs` pins what replaced it - markers
  /// present *if and only if* the tier advertises them - over the same
  /// environment space, and still pins it here rather than citing the
  /// cascade, because the rule it is about belongs to another crate and
  /// could move there without anyone in this one noticing.
  ///
  /// The markers are a hint either way. A terminal on the list that
  /// ignores them - the list is a list and not a probe - loses nothing
  /// but the absence of flicker, because neither marker carries any
  /// content. That is also why withholding them from a Tier 1 terminal
  /// costs it nothing but flicker: the frame it receives is otherwise
  /// byte-identical to the bracketed one.
  #[must_use]
  pub fn new(capabilities: Capabilities) -> Option<Self> {
    capabilities
      .redraw()
      .is_allowed()
      .then(|| Self(Region::fresh(Bracket::of(capabilities.may_synchronise()))))
  }

  /// Write the complete queued lines and nothing else.
  ///
  /// What the renderer does between the first byte of output and the
  /// resolved plan. Byte-for-byte the same as a retired region's
  /// append, and the same [`Repaint::Appended`] comes back, because
  /// there is nothing different for a caller to do about them: in both
  /// cases the lines reached the stream and no block was drawn.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns.
  pub fn append(
    &self,
    out: &mut dyn fmt::Write,
    pending: &mut Pending,
  ) -> Result<Repaint, fmt::Error> {
    crate::region::append(out, pending)
  }

  /// Open the region, reserving as many rows as `plan` draws.
  ///
  /// Consuming, so that the cascade's one grant becomes one region and
  /// a second `open` is not a sentence the caller can say.
  ///
  /// `plan` is read for its height and then dropped. It is not the first
  /// frame: the frame is composed by the [`Composer`](crate::Composer)
  /// at commit time, against the terminal as it is then, which is the
  /// resize re-check and is not something a block handed in here could
  /// survive.
  #[must_use]
  pub fn open(self, plan: &Pinned) -> Region {
    let mut region = self.0;
    region.reserve(plan.height());
    region
  }
}
