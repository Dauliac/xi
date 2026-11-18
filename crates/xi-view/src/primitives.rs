//! The six layout primitives: `Frame`, `Tree`, `StatusList`, `Bar`,
//! `KeyVal`, `Summary`.
//!
//! The inventory is closed at six. `Elision` is deliberately not among
//! them: it owns no alignment, no wrapping and no tier fallback, so by the
//! level test it is a molecule. Every primitive that truncates still owns
//! one, through [`Listing`]; that is composition, not
//! peerage.

use core::{num::NonZeroU64, time::Duration};

use crate::{
  location::Location,
  semantics::{
    Elision,
    Listing,
    Outcome,
    PathKind,
    PathRef,
    RowState,
    Rung,
    Timing,
    Unit,
    Value,
  },
};

/// The gutter: four marks, and the whole of it.
///
/// > "Located evidence MUST use a single gutter: `-->` for the location,
/// > `:::` for a second location inside the same diagnostic, `|` for the
/// > body, `=` for a note hanging at the margin. One left edge, so there
/// > is something to scan down."
///
/// Named here rather than typed at each call site because three places
/// draw located evidence: this crate's [`Plain`](crate::Plain),
/// `xi-design-component`'s `Line`, and `xi-design-component`'s
/// `ConfigLocation`. Three copies of a convention are three chances for it
/// to drift, which is the argument that moved the path spelling into
/// [`PathRef`](crate::PathRef), asked of the rows instead of the paths.
///
/// This is grammar rather than ink: it says which *kind of statement* a
/// row is, not what colour it is drawn in. The mark is here and not in
/// `xi-design-semantic` for the same reason
/// [`Outcome::word`](crate::Outcome::word) is: `xi-design-semantic` depends on
/// this crate, and `Plain` lives here and must write the same marks.
///
/// # What is unrepresentable
///
/// The inventory is four, and none of the four is a vertical rule or a
/// corner. Only the top edge of a redrawn region is real - the sides
/// belong to the terminal and the bottom moves every frame - so there is
/// deliberately nothing in this vocabulary a renderer could assemble a
/// four-sided box out of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gutter {
  /// The location this evidence is at: `-->`.
  Location,
  /// What stands beneath the location: `:::`.
  Beneath,
  /// The body - a source line, a caret row: `|`.
  Body,
  /// A note hanging at the margin: `=`.
  Note,
}

impl Gutter {
  /// Every mark, in the order a frame prints them.
  pub const ALL: [Self; 4] =
    [Self::Location, Self::Beneath, Self::Body, Self::Note];

  /// The characters the mark is written with.
  #[must_use]
  pub const fn mark(self) -> &'static str {
    match self {
      Self::Location => "-->",
      Self::Beneath => ":::",
      Self::Body => "|",
      Self::Note => "=",
    }
  }

  /// One sentence a reader can look the mark up by.
  ///
  /// Carried so the vocabulary is complete in both directions, the way
  /// the glyph table is: a mark nothing explains is as much a gap as a
  /// row nothing prints.
  #[must_use]
  pub const fn meaning(self) -> &'static str {
    match self {
      Self::Location => "where the evidence is",
      Self::Beneath => "what stands beneath the location",
      Self::Body => "the source, and what is underlined in it",
      Self::Note => "a note hanging at the margin",
    }
  }
}

/// What a `:::` row carries.
///
/// Three occupants, and each is a different answer to "what else is true
/// of where this is". They share one mark because they share one
/// question, which is what makes a single left edge scannable rather
/// than merely tidy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beneath {
  /// The store path a location was rewritten from.
  ///
  /// Never written by a caller. [`Frame`] derives it from the
  /// [`Location`] it was handed, so "both, never one" stays a property
  /// of the location rather than becoming a row a caller may forget.
  Store(PathRef),
  /// A second location, inside the same diagnostic.
  ///
  /// A build failure whose log line and whose source line are both
  /// relevant is one diagnostic with two places in it, not two stacked
  /// frames: stacking them makes the reader decide which of the two the
  /// headline was about.
  Source(Location),
  /// The rung of the precedence ladder a file xi read from the
  /// filesystem occupies.
  ///
  /// `.xi.toml`, `nix.conf` and `bootstrap-receipt.json` have no store
  /// identity, so the row that would carry one carries the rung instead:
  /// for an operator-owned file the ground truth is which layer supplied
  /// the value.
  Rung(Rung),
}

/// A located diagnostic.
///
/// Four kinds of row, one left edge: the location under
/// [`Gutter::Location`], what stands beneath it under
/// [`Gutter::Beneath`], the source and its carets under
/// [`Gutter::Body`], the notes under [`Gutter::Note`]. There is no
/// four-sided box anywhere in this design, and the model offers nothing
/// a renderer could draw one from.
///
/// # What is unrepresentable
///
/// - **A fabricated store path on a `:::` row.** The field is private and the
///   constructors derive [`Beneath::Store`] from the [`Location`] itself. A
///   caller may build the variant and has nowhere to put it.
/// - **A second location stated as a second frame.** [`Frame::between`] takes
///   both places at once and returns one frame.
/// - **A second location that repeats the first.** `between` drops a source
///   naming the same path, line and column as the location above it, which is
///   the `-->`-and-`:::`-carrying-identical-text defect
///   [`StoreRewrite`](crate::StoreRewrite) already refuses for store paths.
/// - **A store path dropped to make room for a rung.** Both rows are kept when
///   both facts exist. "In place of the store path" is what happens to a file
///   that has none, not a licence to discard one a location does have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
  /// Where the operator can go and edit.
  location: Location,
  /// The `:::` rows, in the order they are printed. At most three: the
  /// location's own store path, a second location, and that second
  /// location's store path.
  beneath:  Vec<Beneath>,
  /// The source lines worth showing, with their numbers.
  lines:    Listing<SourceLine>,
  /// What the frame is pointing at.
  span:     Option<Span>,
  /// Trailing `=` notes.
  notes:    Vec<String>,
}

impl Frame {
  /// A frame at `location`.
  ///
  /// Its `:::` row is the store path the location was rewritten from,
  /// when there is one, and nothing when there is not.
  #[must_use]
  pub fn at(location: Location) -> Self {
    let beneath = store_row(&location).into_iter().collect();
    Self {
      location,
      beneath,
      lines: Listing::all(Vec::new()),
      span: None,
      notes: Vec::new(),
    }
  }

  /// One frame holding two places: `location` under `-->` and `source`
  /// under `:::`.
  ///
  /// The constructor takes both at once because the alternative - a
  /// builder that adds the second place afterwards - is a frame that
  /// exists for a moment with only half the diagnostic in it, and the
  /// specification's complaint is precisely about the two halves being
  /// printed apart.
  ///
  /// Each location brings its own store path, so neither gives up the
  /// identity that survives a rebuild by being the second one named.
  #[must_use]
  pub fn between(location: Location, source: Location) -> Self {
    let mut beneath: Vec<Beneath> = store_row(&location).into_iter().collect();
    if !names_the_same_place(&location, &source) {
      let store = store_row(&source);
      beneath.push(Beneath::Source(source));
      beneath.extend(store);
    }
    Self {
      location,
      beneath,
      lines: Listing::all(Vec::new()),
      span: None,
      notes: Vec::new(),
    }
  }

  /// A frame on a file `xi` read from the filesystem, whose `:::` row
  /// carries `rung` where a store-evaluated file would carry its store
  /// path.
  ///
  /// A location that *does* have a store path keeps it, and keeps it
  /// first: the exemption is anchored on the location rather than on the
  /// file's name, so a store-evaluated file that happens to be called
  /// `.xi.toml` is still held to the store-path rule.
  #[must_use]
  pub fn supplied(location: Location, rung: Rung) -> Self {
    let mut beneath: Vec<Beneath> = store_row(&location).into_iter().collect();
    beneath.push(Beneath::Rung(rung));
    Self {
      location,
      beneath,
      lines: Listing::all(Vec::new()),
      span: None,
      notes: Vec::new(),
    }
  }

  /// Show these source lines under `|`.
  #[must_use]
  pub fn showing(mut self, lines: Listing<SourceLine>) -> Self {
    self.lines = lines;
    self
  }

  /// Underline `span` under `|`.
  #[must_use]
  pub fn underlining(mut self, span: Span) -> Self {
    self.span = Some(span);
    self
  }

  /// Hang `note` at the margin, under `=`.
  #[must_use]
  pub fn noting(mut self, note: impl Into<String>) -> Self {
    self.notes.push(note.into());
    self
  }

  /// Where the operator can go and edit.
  #[must_use]
  pub const fn location(&self) -> &Location {
    &self.location
  }

  /// The `:::` rows, in the order they are printed.
  #[must_use]
  pub fn beneath(&self) -> &[Beneath] {
    &self.beneath
  }

  /// The source lines worth showing.
  #[must_use]
  pub const fn lines(&self) -> &Listing<SourceLine> {
    &self.lines
  }

  /// What the frame underlines, when it underlines anything.
  #[must_use]
  pub const fn span(&self) -> Option<&Span> {
    self.span.as_ref()
  }

  /// The notes hanging at the margin.
  #[must_use]
  pub fn notes(&self) -> &[String] {
    &self.notes
  }

  /// Whether this frame sits in code the operator did not write.
  ///
  /// A flake input and the store belong to somebody else; the working
  /// tree and the command line are the operator's own. The distinction
  /// is made here, once, so that "fold the foreign frames" cannot mean
  /// one thing on one surface and something else on the next.
  #[must_use]
  pub const fn is_foreign(&self) -> bool {
    matches!(
      self.location.path().kind(),
      PathKind::Input { .. } | PathKind::Store
    )
  }
}

/// The `:::` row a location brings with it, which is its store path or
/// nothing at all.
fn store_row(location: &Location) -> Option<Beneath> {
  location.store().cloned().map(Beneath::Store)
}

/// Whether two locations would print as the same place.
///
/// Compared on what reaches the surface - the spelling, the line, the
/// column - because "stated twice" is a claim about the rows a reader
/// sees, not about the values behind them.
fn names_the_same_place(one: &Location, other: &Location) -> bool {
  one.path().spelled() == other.path().spelled()
    && one.line() == other.line()
    && one.column() == other.column()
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

/// One node of a dependency graph: what it is, how it is going, and how
/// long.
///
/// Carries no ink, no glyph and no delimiter. Every field is a fact, which
/// is the property that makes it safe to hand to a renderer and the same
/// property every other model here has.
///
/// # Why the two durations are `Duration` and not one `Timing`
///
/// [`Timing`] says a row has one duration and names which kind it is. That
/// is right for a [`TreeNode`], where a row either has been measured or has
/// been predicted. A graph node has *both at once*: a derivation that is
/// still building shows the time it has spent beside the time its history
/// says it needs, and the whole point of showing them together is the
/// comparison. One `Timing` cannot hold two.
///
/// So the distinction moves into the field names, where it is just as
/// total: `elapsed` has exactly one reading and so does `predicted`. The
/// tier above resolves each to its own atom.
///
/// # Why `rev` is a `String`
///
/// Because this crate may not name the design system. `xi-design-semantic`
/// has a validated `Rev` atom and it is the right type one tier up; here it
/// would be a cycle, since the semantic tier already names this one. The
/// facade carries the fact and the tier above validates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode {
  /// Its name, as nix spells it.
  pub name:      String,
  /// Its revision, when it has one.
  pub rev:       Option<String>,
  /// Whether the tree it came from had uncommitted changes.
  pub dirty:     bool,
  /// How it is going.
  pub state:     RowState,
  /// How long it has taken so far.
  pub elapsed:   Option<Duration>,
  /// How long its history says it takes.
  pub predicted: Option<Duration>,
  /// How deep in the graph it sits.
  pub depth:     u16,
}

/// What is moving, as two counts.
///
/// Two fields rather than a direction and a number, because a graph shows
/// both at once and a single directed count could not say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Transfers {
  /// Arriving from somewhere else.
  pub pull: u64,
  /// Leaving for somewhere else.
  pub push: u64,
}

/// A dependency graph: its nodes, what is moving, and the tally.
///
/// The surface an operator reads while a build runs, and the reason it is
/// a [`Block`](crate::Block) rather than a function in the renderer: a
/// consumer assembles one without naming any crate above this, and every
/// renderer is then forced to answer for it.
///
/// # What is unrepresentable
///
/// No width, no colour, no box. A graph says which derivations exist, how
/// they nest, how they are going and what is moving; how any of that is
/// drawn is settled one tier up, which is why the same model serves the
/// live redraw and the settled report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyGraph {
  /// The rows, in the order nix opened them.
  ///
  /// A [`Listing`] and not a `Vec`, because a graph is the one block whose
  /// length is the *producer's* choice: a thousand-derivation closure would
  /// otherwise draw a thousand rows into a pinned region and push the whole
  /// log off the screen. The listing is how a block says what it folded,
  /// and the truncating constructors compute the omission themselves, so a
  /// caller cannot shorten a graph without the count becoming part of the
  /// value.
  ///
  /// Stream order rather than sorted, so the depths still nest. Ordering by
  /// state would read better row by row and would separate every child from
  /// its parent, which is the one thing an indented graph cannot survive.
  pub nodes:     Listing<GraphNode>,
  /// What is moving.
  pub transfers: Transfers,
  /// The tally across the bottom.
  pub summary:   Summary,
}

impl DependencyGraph {
  /// Whether any node of it has failed.
  ///
  /// A graph's failure is on a node, never on the graph: the same
  /// reasoning [`Tree::has_failure`] states, for the same reason, which is
  /// that a root reported as fine while a leaf burned is how a failing
  /// build exits zero.
  #[must_use]
  pub fn has_failure(&self) -> bool {
    // The summary as well as the rows, and that is not redundancy.
    // A folded row is gone from `shown`, so asking the rows alone
    // would let a long graph report itself as fine the moment the
    // failing derivation was elided - a failing build exiting zero
    // because the screen was short, which is the worst available
    // outcome. The tally keeps its count whatever the fold did.
    let in_a_row = self
      .nodes
      .shown()
      .iter()
      .any(|node| node.state.outcome().is_some_and(Outcome::is_failure));
    let in_the_tally = self
      .summary
      .tallies()
      .iter()
      .any(|tally| tally.outcome.is_failure() && tally.n > 0);
    in_a_row || in_the_tally
  }
}

/// What a diff's rows cover.
///
/// The only thing that differs between the two modes, which is why they are
/// one family. A mode decides what a row is CALLED, never how a change is
/// marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
  /// Each row is a line of text.
  Code,
  /// Each row is a named thing with a version or a value.
  Data,
}

/// What happened to one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
  /// Present here, absent there.
  Added,
  /// Absent here, present there.
  Removed,
  /// Present on both sides, and different.
  Changed,
  /// Present on both sides, and the same.
  ///
  /// Carries no mark, on purpose. A diff that drew a glyph on every context
  /// row would spend its loudest channel on the rows carrying no news, and
  /// a reader would have to filter the marks to find the changes.
  Context,
}

/// One row of a diff: what happened, to what, and on which sides.
///
/// # Why two sides and not one value
///
/// Because the four changes need different numbers of them, and a single
/// `value` field cannot say which. An addition has an after and no
/// before; a removal has a before and no after; a modification has both,
/// and showing both *is* the point - `cargo 1.94.0 -> 1.95.0` is the row,
/// not `cargo 1.95.0`. A model with one value forces the renderer to
/// guess, and the guess is wrong for three of the four.
///
/// The transition mark between them is therefore a property of the row
/// rather than of the mode: it is drawn exactly when both sides exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRow {
  /// What happened to it.
  pub change: Change,
  /// What it is called: a line's text, or a package's name.
  pub name:   String,
  /// What it was, when there was a before.
  pub before: Option<String>,
  /// What it became, when there is an after.
  pub after:  Option<String>,
}

impl DiffRow {
  /// A row that appeared, with what it appeared as.
  ///
  /// Named constructors rather than a literal, because the pairing of a
  /// change with its sides is the invariant: `Added` with a `before` is a
  /// contradiction, and a struct literal cannot refuse one.
  #[must_use]
  pub fn added(name: impl Into<String>, after: Option<String>) -> Self {
    Self {
      change: Change::Added,
      name: name.into(),
      before: None,
      after,
    }
  }

  /// A row that went, with what it had been.
  #[must_use]
  pub fn removed(name: impl Into<String>, before: Option<String>) -> Self {
    Self {
      change: Change::Removed,
      name: name.into(),
      before,
      after: None,
    }
  }

  /// A row that stayed and moved, with both sides.
  #[must_use]
  pub fn changed(
    name: impl Into<String>,
    before: impl Into<String>,
    after: impl Into<String>,
  ) -> Self {
    Self {
      change: Change::Changed,
      name:   name.into(),
      before: Some(before.into()),
      after:  Some(after.into()),
    }
  }

  /// A row that carries no news.
  #[must_use]
  pub fn context(name: impl Into<String>) -> Self {
    Self {
      change: Change::Context,
      name:   name.into(),
      before: None,
      after:  None,
    }
  }
}

/// A diff: a mode and its rows.
///
/// # Why one family and not two components
///
/// There are two diffs in this workspace: `xi-develop` compares devshell
/// package sets and `xi-diff` compares store closures. Both carried raw
/// escape sequences before this change, which is how two implementations
/// of one shape drift.
///
/// What differs between them is not how a change is MARKED. It is what a
/// row covers: a line of text in one, a named package in the other. The
/// marks are identical, and they already exist as glyph roles with their
/// inks decided. So the family is one block and a mode, and the mode
/// changes only what a row is called.
///
/// A [`Listing`], for the reason [`DependencyGraph`] holds one: the row
/// count belongs to the thing being compared, not to the surface, and a
/// closure diff of nine hundred paths has to be able to say so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
  /// What the rows cover.
  pub mode: DiffMode,
  /// The rows, in the order they should be read.
  pub rows: Listing<DiffRow>,
}

impl Diff {
  /// Whether anything changed.
  ///
  /// A diff of two identical things is a real answer and not an empty
  /// block, which is why this is asked rather than inferred from the row
  /// count: a diff can be all context rows and still have nothing to
  /// report.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.rows.total() == 0
      || self
        .rows
        .shown()
        .iter()
        .all(|row| row.change == Change::Context)
  }
}
