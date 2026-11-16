//! The six layout primitives: `Frame`, `Tree`, `StatusList`, `Bar`,
//! `KeyVal`, `Summary`.
//!
//! The inventory is closed at six. `Elision` is deliberately not among
//! them: it owns no alignment, no wrapping and no tier fallback, so by the
//! level test it is a molecule. Every primitive that truncates still owns
//! one, through [`Listing`]; that is composition, not
//! peerage.

use core::num::NonZeroU64;

use crate::semantics::{
  Elision,
  Listing,
  Outcome,
  PathKind,
  PathRef,
  RowState,
  Timing,
  Unit,
  Value,
};

/// A located diagnostic.
///
/// The gutter grammar is `-->`, `:::`, `|` and `=`; there is no
/// four-sided box anywhere in this design, so the model offers nothing a
/// renderer could draw one from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
  /// Where the operator can go and edit.
  pub location: Location,
  /// The source lines worth showing, with their numbers.
  pub lines:    Listing<SourceLine>,
  /// What the frame is pointing at.
  pub span:     Option<Span>,
  /// Trailing `=` notes.
  pub notes:    Vec<String>,
}

impl Frame {
  /// Whether this frame sits in code the operator did not write.
  ///
  /// A flake input and the store belong to somebody else; the working
  /// tree and the command line are the operator's own. The distinction
  /// is made here, once, so that "fold the foreign frames" cannot mean
  /// one thing on one surface and something else on the next.
  #[must_use]
  pub const fn is_foreign(&self) -> bool {
    matches!(
      self.location.path.kind,
      PathKind::Input { .. } | PathKind::Store
    )
  }
}

/// A place in a file.
///
/// `store` is the store path the openable path was rewritten from. Both
/// are always printed when both exist: the openable one so the operator
/// can act, the store one so they can tell which copy was evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
  /// The path the operator can open.
  pub path:   PathRef,
  /// Line number, one-based.
  pub line:   u32,
  /// Column number, one-based, when known.
  pub column: Option<u32>,
  /// The store path this was rewritten from, when it was.
  pub store:  Option<PathRef>,
}

/// One numbered line of source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
  /// Its number.
  pub number: u32,
  /// Its text, verbatim.
  pub text:   String,
}

/// What a frame underlines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
  /// The line it is on.
  pub line:    u32,
  /// Where the underline starts, zero-based in characters.
  pub start:   usize,
  /// How long the underline is, in characters.
  pub width:   usize,
  /// What the underline says.
  pub message: String,
}

/// A hierarchy of named work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
  /// The single root.
  pub root: TreeNode,
}

/// One node of a [`Tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
  /// Its name.
  pub label:    String,
  /// Its state.
  pub state:    RowState,
  /// Where it ran.
  pub origin:   Option<crate::semantics::Origin>,
  /// How long it took, or is expected to take.
  pub timing:   Option<Timing>,
  /// Its children, which may collapse to a count when they are all in one
  /// identical state.
  pub children: Listing<Self>,
}

impl Tree {
  /// Whether anything anywhere in the hierarchy failed.
  ///
  /// A build tree's failure is normally on a leaf derivation, not on the
  /// synthetic root, so this walks the whole hierarchy. Shown children
  /// only: a collapsed [`Listing`] states the one state its members are
  /// all in, and a collapse onto a failing state is not a shape the
  /// model can produce.
  #[must_use]
  pub fn has_failure(&self) -> bool {
    self.root.has_failure()
  }
}

impl TreeNode {
  /// Whether this node, or anything beneath it, failed.
  #[must_use]
  pub fn has_failure(&self) -> bool {
    self.state.outcome().is_some_and(Outcome::is_failure)
      || self.children.shown().iter().any(Self::has_failure)
  }

  /// A leaf in a settled state.
  #[must_use]
  pub fn leaf(label: impl Into<String>, state: RowState) -> Self {
    Self {
      label: label.into(),
      state,
      origin: None,
      timing: None,
      children: Listing::default(),
    }
  }
}

/// Rows of named work, each carrying its state.
///
/// A row that did not run names its cause, because [`RowState::Skipped`]
/// carries a [`SkipCause`](crate::SkipCause) that has no empty variant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusList {
  rows:   Vec<StatusRow>,
  elided: Option<Elision>,
}

impl StatusList {
  /// How many rows a capped list shows before the rest become a stated
  /// count.
  ///
  /// On the component rather than in the signature, for the reason
  /// [`HealthCheck::FOLD_LIMIT`](crate::HealthCheck::FOLD_LIMIT) is: a
  /// threshold restated per surface is one behaviour per surface.
  pub const ROW_LIMIT: usize = 10;

  /// A list showing every row.
  #[must_use]
  pub const fn all(rows: Vec<StatusRow>) -> Self {
    Self { rows, elided: None }
  }

  /// A list capped at [`Self::ROW_LIMIT`] rows, with the remainder
  /// stated.
  #[must_use]
  pub fn capped(rows: Vec<StatusRow>) -> Self {
    let listing = Listing::capped(rows, Self::ROW_LIMIT);
    let elided = listing.elided().cloned();
    Self {
      rows: listing.shown().to_vec(),
      elided,
    }
  }

  /// The rows a renderer should draw.
  #[must_use]
  pub fn rows(&self) -> &[StatusRow] {
    &self.rows
  }

  /// The omission, when the list was capped.
  #[must_use]
  pub const fn elided(&self) -> Option<&Elision> {
    self.elided.as_ref()
  }
}

/// One row of a [`StatusList`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRow {
  /// Its name.
  pub name:   String,
  /// Its state; a skipped state carries its cause.
  pub state:  RowState,
  /// How long it took, where that applies.
  pub timing: Option<Timing>,
  /// A short note, where one applies.
  pub note:   Option<String>,
}

impl StatusRow {
  /// A row in a given state and nothing else.
  #[must_use]
  pub fn new(name: impl Into<String>, state: RowState) -> Self {
    Self {
      name: name.into(),
      state,
      timing: None,
      note: None,
    }
  }

  /// Attach a timing.
  #[must_use]
  pub const fn with_timing(mut self, timing: Timing) -> Self {
    self.timing = Some(timing);
    self
  }

  /// Attach a note.
  #[must_use]
  pub fn with_note(mut self, note: impl Into<String>) -> Self {
    self.note = Some(note.into());
    self
  }
}

/// Progress against a total nix actually reported.
///
/// There is no constructor taking a percentage and no field a fraction
/// could be written into. A total that has not arrived is
/// [`Bar::Indeterminate`], never zero: zero would render as an empty
/// determinate fill, which is a claim about how much work remains that
/// nobody made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bar {
  /// A measured total arrived, on its own activity id.
  Determinate(DeterminateBar),
  /// Bytes have moved but no total was reported.
  Indeterminate(IndeterminateBar),
}

impl Bar {
  /// A bar against a total that was reported.
  ///
  /// `total` is a [`NonZeroU64`], so "no total yet" cannot be smuggled in
  /// as zero.
  #[must_use]
  pub const fn measured(unit: Unit, done: u64, total: NonZeroU64) -> Self {
    Self::Determinate(DeterminateBar::new(unit, done, total))
  }

  /// A bar for work whose total has not been reported.
  #[must_use]
  pub const fn unmeasured(unit: Unit, done: u64) -> Self {
    Self::Indeterminate(IndeterminateBar { unit, done })
  }

  /// Build from what nix reported, where the total may not have arrived.
  ///
  /// `None` and `Some(0)` both become [`Bar::Indeterminate`]. This is the
  /// only place a zero total is accepted, and it is converted rather than
  /// propagated.
  #[must_use]
  pub fn reported(unit: Unit, done: u64, total: Option<u64>) -> Self {
    total.and_then(NonZeroU64::new).map_or_else(
      || Self::unmeasured(unit, done),
      |total| Self::measured(unit, done, total),
    )
  }

  /// What this bar counts.
  #[must_use]
  pub const fn unit(&self) -> Unit {
    match self {
      Self::Determinate(b) => b.unit,
      Self::Indeterminate(b) => b.unit,
    }
  }

  /// How much has been done.
  #[must_use]
  pub const fn done(&self) -> u64 {
    match self {
      Self::Determinate(b) => b.done,
      Self::Indeterminate(b) => b.done,
    }
  }
}

/// A bar with a measured denominator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeterminateBar {
  unit:           Unit,
  done:           u64,
  total:          NonZeroU64,
  floor_permille: u16,
}

impl DeterminateBar {
  /// A new bar.
  #[must_use]
  pub const fn new(unit: Unit, done: u64, total: NonZeroU64) -> Self {
    Self {
      unit,
      done,
      total,
      floor_permille: 0,
    }
  }

  /// What it counts.
  #[must_use]
  pub const fn unit(&self) -> Unit {
    self.unit
  }

  /// How much is done.
  #[must_use]
  pub const fn done(&self) -> u64 {
    self.done
  }

  /// The measured total.
  #[must_use]
  pub const fn total(&self) -> u64 {
    self.total.get()
  }

  /// Record more work done. The drawn fraction is ratcheted, so it can
  /// never decrease.
  pub fn advance(&mut self, done: u64) {
    self.floor_permille = self.permille();
    self.done = done;
    self.ratchet();
  }

  /// Revise the denominator upward (or downward) mid-transfer. The drawn
  /// fraction still does not decrease.
  pub fn revise_total(&mut self, total: NonZeroU64) {
    // Lock in what is currently drawn *before* the denominator moves.
    // Doing it afterwards lets a revision from 1000 to 2000 halve the
    // fill, which is the defect this ratchet exists to prevent.
    self.floor_permille = self.permille();
    self.total = total;
    self.ratchet();
  }

  fn ratchet(&mut self) {
    let raw = self.raw_permille();
    if raw > self.floor_permille {
      self.floor_permille = raw;
    }
  }

  fn raw_permille(&self) -> u16 {
    let total = u128::from(self.total.get());
    let done = u128::from(self.done.min(self.total.get()));
    // Widened on purpose. `done * 1000` in `u64` saturates for any total
    // above `u64::MAX / 1000`, and a saturated numerator collapses the
    // quotient toward 1: a half-finished `StoreBytes` transfer would
    // draw as an empty bar rather than overflow anything, which is the
    // same class of silently-wrong fraction the ratchet exists to stop.
    let permille = done * 1000 / total;
    u16::try_from(permille).unwrap_or(1000)
  }

  /// The fraction to draw, in parts per thousand, monotonically
  /// non-decreasing across revisions.
  #[must_use]
  pub fn permille(&self) -> u16 {
    self.raw_permille().max(self.floor_permille)
  }

  /// Whether the work is actually finished.
  #[must_use]
  pub const fn is_complete(&self) -> bool {
    self.done >= self.total.get()
  }

  /// How many of `width` cells a renderer should fill.
  ///
  /// The last cell is withheld until the work is complete, so a bar never
  /// reads as finished while bytes are still moving.
  #[must_use]
  pub fn filled_cells(&self, width: usize) -> usize {
    if width == 0 {
      return 0;
    }
    if self.is_complete() {
      return width;
    }
    let scaled = usize::from(self.permille()).saturating_mul(width) / 1000;
    scaled.min(width.saturating_sub(1))
  }
}

/// A bar with no denominator: it sweeps, and claims no proportion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndeterminateBar {
  unit: Unit,
  done: u64,
}

impl IndeterminateBar {
  /// What it counts.
  #[must_use]
  pub const fn unit(&self) -> Unit {
    self.unit
  }

  /// How much has moved.
  #[must_use]
  pub const fn done(&self) -> u64 {
    self.done
  }
}

/// A record of labelled values.
///
/// A block owns its rows and nothing else. There is no shared-width field
/// and no handle on another block, so "pad these two blocks to a common
/// column" is not expressible: alignment is computed by the renderer from
/// the rows of the one block it is drawing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyVal {
  rows: Vec<KeyValRow>,
}

impl KeyVal {
  /// An empty block.
  #[must_use]
  pub const fn new() -> Self {
    Self { rows: Vec::new() }
  }

  /// A block from rows.
  #[must_use]
  pub const fn from_rows(rows: Vec<KeyValRow>) -> Self {
    Self { rows }
  }

  /// Add a row.
  #[must_use]
  pub fn with(mut self, key: impl Into<String>, value: Value) -> Self {
    self.rows.push(KeyValRow {
      key: key.into(),
      value,
    });
    self
  }

  /// The rows.
  #[must_use]
  pub fn rows(&self) -> &[KeyValRow] {
    &self.rows
  }

  /// The widest key in **this** block, in characters.
  ///
  /// Deliberately a method on the block rather than a field anyone could
  /// set from outside: the only width available is the one this block's
  /// own rows imply.
  #[must_use]
  pub fn key_width(&self) -> usize {
    self
      .rows
      .iter()
      .map(|r| r.key.chars().count())
      .max()
      .unwrap_or(0)
  }
}

/// One labelled value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyValRow {
  /// The label, without its separator.
  pub key:   String,
  /// The value.
  pub value: Value,
}

/// A tally line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
  tallies: Vec<Tally>,
}

impl Summary {
  /// A summary from tallies.
  #[must_use]
  pub const fn new(tallies: Vec<Tally>) -> Self {
    Self { tallies }
  }

  /// The tallies, in the order given.
  #[must_use]
  pub fn tallies(&self) -> &[Tally] {
    &self.tallies
  }

  /// The worst outcome tallied, if anything was tallied.
  #[must_use]
  pub fn worst(&self) -> Option<Outcome> {
    self
      .tallies
      .iter()
      .filter(|t| t.n > 0)
      .map(|t| t.outcome)
      .min_by_key(|o| o.rank())
  }
}

/// One count in a [`Summary`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
  /// The severity being counted.
  pub outcome: Outcome,
  /// How many.
  pub n:       u64,
  /// What is being counted, as a noun.
  pub label:   String,
}

impl Tally {
  /// A tally.
  #[must_use]
  pub fn new(outcome: Outcome, n: u64, label: impl Into<String>) -> Self {
    Self {
      outcome,
      n,
      label: label.into(),
    }
  }
}
