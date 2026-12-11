//! The six layout primitives: `Frame`, `Tree`, `StatusList`, `Bar`,
//! `KeyVal`, `Summary`.
//!
//! The inventory is **closed at six**, and [`Primitive`] is that closure
//! as a type: a seventh surface part is a seventh variant, which is an
//! edit to this file and to [`Primitive::NAMES`], not something a call
//! site can introduce.
//!
//! `Elision` is deliberately not among them. It owns no alignment, no
//! wrapping and no tier fallback, so by the level rule it is a molecule;
//! every primitive here that truncates owns one through [`Drawn`], which
//! is composition rather than peerage.
//!
//! # What "owns its own alignment" means here
//!
//! Each primitive computes its columns from **its own rows and nothing
//! else**. A [`KeyVal`] pads to the widest key in that block; a
//! [`StatusList`] pads to the widest name in that list. There is no
//! shared width, no settable field, and no handle on a sibling - the
//! facade already makes the first two unrepresentable, and this file is
//! where the third would have had to be written down to exist at all.

use core::fmt;

// `Tally` through its module and not the flat re-export list, which does
// not name it yet. `components.rs` reaches it the same way and says why:
// the path is the tier below this one either way, and what the flat list
// buys is spelling rather than reach.
use xi_design_semantic::atoms::{Shadow, Size, Tally};
use xi_design_semantic::{ComponentToken, Gap, Indent, Measure, Motion};
use xi_view::{
  Bar,
  Beneath,
  ByteSize,
  DeterminateBar,
  Frame,
  Gutter,
  IndeterminateBar,
  KeyVal,
  Location,
  StatusList,
  Summary,
  Tree,
  TreeNode,
  Unit,
  Value,
};

use crate::{
  elide::Drawn,
  glyphs,
  surface::{
    Pen,
    role_of,
    role_of_state,
    show_origin,
    show_path,
    show_rung,
    show_timing,
    token_of_origin,
    token_of_path,
    token_of_timing,
  },
};

/// The closed set of six.
///
/// Borrowed rather than owned: a primitive is a *way of drawing* a model
/// value, never a second copy of one. A renderer that owned its input
/// could diverge from it, and then "the model is the single source of
/// what happened" would be true of one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive<'a> {
  /// A located diagnostic.
  Frame(&'a Frame),
  /// A hierarchy of named work.
  Tree(&'a Tree),
  /// Rows of named work with their states.
  StatusList(&'a StatusList),
  /// Progress against a measured total.
  Bar(&'a Bar),
  /// A record of labelled values.
  KeyVal(&'a KeyVal),
  /// A tally.
  Summary(&'a Summary),
}

impl Primitive<'_> {
  /// Every primitive, by name, in the order the specification lists
  /// them.
  ///
  /// Six, and the test that asserts it is the test that the inventory
  /// is closed rather than merely small.
  pub const NAMES: [&'static str; 6] =
    ["Frame", "Tree", "StatusList", "Bar", "KeyVal", "Summary"];

  /// This primitive's name.
  #[must_use]
  pub const fn name(&self) -> &'static str {
    match self {
      Self::Frame(_) => "Frame",
      Self::Tree(_) => "Tree",
      Self::StatusList(_) => "StatusList",
      Self::Bar(_) => "Bar",
      Self::KeyVal(_) => "KeyVal",
      Self::Summary(_) => "Summary",
    }
  }

  /// Draw it at `indent`.
  ///
  /// # Errors
  ///
  /// Propagates whatever the pen's writer returns.
  pub fn write(&self, pen: &mut Pen<'_>, indent: Indent) -> fmt::Result {
    match self {
      Self::Frame(frame) => write_frame(pen, frame, indent),
      Self::Tree(tree) => write_tree(pen, tree, indent),
      Self::StatusList(list) => write_status_list(pen, list, indent),
      Self::Bar(bar) => write_bar(pen, bar, indent),
      Self::KeyVal(block) => write_keyval(pen, block, indent),
      Self::Summary(summary) => write_summary(pen, summary, indent),
    }
  }
}

// -- Bar ----------------------------------------------------------------

/// How many cells a bar is drawn in.
///
/// On the primitive, not in its signature, for the reason every other
/// threshold in this design is: a width passed per call site is one
/// width per call site.
pub const BAR_CELLS: usize = 20;

/// A drawn fill.
///
/// **The only constructor takes a [`DeterminateBar`].** That is task 5.2's
/// rendering half, and it is the half a type can actually hold: the facade
/// already makes a fabricated total unrepresentable in the model
/// ([`Bar::measured`] takes a `NonZeroU64`, and "no total yet" is a
/// distinct variant), and this makes a fill drawn from anything else
/// unreachable in the renderer.
///
/// A prediction has no path here at all, because a prediction is a
/// [`Timing`](xi_view::Timing) and this takes a bar:
///
/// ```compile_fail
/// use core::time::Duration;
///
/// use xi_design_semantic::DurationPredicted;
/// use xi_design_component::Fill;
/// // E0308: a predicted quantity is not a measured total.
/// let _ = Fill::of(&DurationPredicted::of(Duration::from_secs(130)), 20);
/// ```
///
/// and neither has a bar whose total never arrived:
///
/// ```compile_fail
/// use xi_view::{Bar, Unit};
/// use xi_design_component::Fill;
/// let bar = Bar::unmeasured(Unit::StoreBytes, 4096);
/// let Bar::Indeterminate(inner) = bar else { panic!() };
/// // E0308: an indeterminate bar carries no proportion to fill with.
/// let _ = Fill::of(&inner, 20);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
  filled: usize,
  cells:  usize,
}

impl Fill {
  /// The fill `bar` draws in `cells` cells.
  ///
  /// The arithmetic is [`DeterminateBar::filled_cells`], in the facade,
  /// which ratchets the fraction so a denominator revised upward cannot
  /// make the bar go backwards, and withholds the last cell until the
  /// work is actually complete.
  #[must_use]
  pub fn of(bar: &DeterminateBar, cells: usize) -> Self {
    Self {
      filled: bar.filled_cells(cells),
      cells,
    }
  }

  /// How many cells are filled.
  #[must_use]
  pub const fn filled(self) -> usize {
    self.filled
  }

  /// How many cells there are.
  #[must_use]
  pub const fn cells(self) -> usize {
    self.cells
  }
}

/// An indeterminate sweep: one cell, advancing one step per frame.
///
/// It carries **no proportion at all**, and there is no method on it
/// that could produce one. "A transfer that has moved bytes but
/// reported no total" is not a transfer that is zero percent done, and
/// a bar drawn empty would say it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sweep {
  cell:  usize,
  cells: usize,
}

impl Sweep {
  /// How long one step lasts: `spin.frame`, from `xi-design-semantic`.
  pub const FRAME: Motion = Motion::SPIN_FRAME;

  /// The sweep at `frame`, in `cells` cells.
  ///
  /// Taking the frame number rather than reading a clock is what makes
  /// a live surface's bytes reproducible in a test.
  #[must_use]
  pub const fn at(frame: u64, cells: usize) -> Self {
    let cells = if cells == 0 { 1 } else { cells };
    // `frame % cells` in `usize`: the modulus is at most `cells`, which
    // is a `usize`, so the cast cannot truncate the result.
    #[expect(
      clippy::cast_possible_truncation,
      reason = "the remainder is bounded by `cells`, which is a usize"
    )]
    let cell = (frame % cells as u64) as usize;
    Self { cell, cells }
  }

  /// Which cell is lit.
  #[must_use]
  pub const fn cell(self) -> usize {
    self.cell
  }

  /// How many cells there are.
  #[must_use]
  pub const fn cells(self) -> usize {
    self.cells
  }
}

fn write_bar(pen: &mut Pen<'_>, bar: &Bar, indent: Indent) -> fmt::Result {
  pen.indent(indent)?;
  match bar {
    Bar::Determinate(inner) => write_determinate(pen, inner),
    Bar::Indeterminate(inner) => write_indeterminate(pen, inner),
  }
}

fn write_determinate(pen: &mut Pen<'_>, bar: &DeterminateBar) -> fmt::Result {
  let fill = Fill::of(bar, BAR_CELLS);
  pen.plain("[")?;
  for cell in 0..fill.cells() {
    let glyph = if cell < fill.filled() {
      glyphs::BAR_FILLED
    } else {
      glyphs::BAR_EMPTY
    };
    pen.plain(glyph)?;
  }
  pen.plain("] ")?;
  pen.inked(
    xi_design_semantic::ComponentToken::AtRate,
    &format!("{}/{} {}", bar.done(), bar.total(), bar.unit().word()),
  )?;
  pen.newline()
}

fn write_indeterminate(
  pen: &mut Pen<'_>,
  bar: &IndeterminateBar,
) -> fmt::Result {
  // Frame zero: a settled report draws one still frame of the sweep. A
  // *moving* one belongs to the live region, which owns the clock.
  let sweep = Sweep::at(0, BAR_CELLS);
  pen.plain("[")?;
  for cell in 0..sweep.cells() {
    let glyph = if cell == sweep.cell() {
      glyphs::BAR_FILLED
    } else {
      glyphs::BAR_EMPTY
    };
    pen.plain(glyph)?;
  }
  pen.plain("] ")?;
  pen.inked(
    xi_design_semantic::ComponentToken::AtRate,
    &format!("{} {}", bar.done(), bar.unit().word()),
  )?;
  pen.plain(", total not reported")?;
  pen.newline()
}

// -- KeyVal -------------------------------------------------------------

/// What goes between two names in a [`Value::List`].
///
/// Spacing included in the constant, for the reason `Qualifier::RULE`
/// gives about the ` :: ` rule: a separator whose padding the caller
/// decides is a separator that aligns differently in two columns.
///
/// A comma and a space, and not `GlyphRole::FieldSeparator` through
/// `rows::column_rule`, because that row divides two TALLIES - two
/// measurements packed into one line - and a list of names is making a
/// different claim. It is also the spelling the consumer already had:
/// bead xi-unv7 closed `rec.packages.join(", ")` in
/// `crates/xi-search/src/offline.rs`, where the comma was the right
/// character chosen in the wrong place, so moving the decision here is
/// meant to leave the bytes alone.
///
/// # Where this should live, and why it does not yet
///
/// In `xi-design-semantic`, beside `Qualifier`, as a `Series` molecule
/// with a token of its own - that is where every other separator in
/// this workspace lives and it is the only place both renderers could
/// read ONE copy from. `Plain` carries the same two characters as
/// `LIST_RULE` in `crates/xi-view/src/renderers.rs`, which cannot be
/// avoided from that side: the facade may not name this tier. Bead
/// xi-unv7's file partition did not include the semantic crate, so the
/// duplicate is recorded rather than hidden, exactly as `Value::Count`'s
/// already is.
const LIST_RULE: &str = ", ";

/// A list of names as one run of bytes.
///
/// Here and not at the two call sites below for the reason
/// `PathAtom::spelled` gives: the parts are reachable, so `items.join`
/// is the obvious thing to write twice and the second chance to write
/// it differently.
fn show_list(items: &[String]) -> String {
  items.join(LIST_RULE)
}

/// Write one value, and report how many columns it took.
///
/// # Why it reports its width
///
/// Because the one caller that composes values onto a shared line could
/// not otherwise know what was left. `write_facts` draws an inventory
/// row's facts left to right and fits the LAST one to the remaining
/// width, which means every fact before it has to be measured exactly;
/// its own comment records the constraint as "`Pen::fitted` does not
/// report how much it spent". Every other fact on that row is measured
/// by calling the spelling function twice, once to draw and once to
/// count, which is the pattern this tier uses everywhere - and it is
/// exactly the pattern `PathAtom::spelled` warns about, because the
/// second call is the chance to spell it differently. A value has eight
/// variants and two of them are a glyph plus two runs of text, so the
/// second copy would have been eight chances rather than one.
///
/// Returning the count means there is one spelling and the caller does
/// no arithmetic about what it drew.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn write_value(
  pen: &mut Pen<'_>,
  value: &Value,
) -> Result<usize, fmt::Error> {
  // The surface is `Copy`, and taking it by value here rather than
  // asking the pen each time is what lets the arms below both draw and
  // measure: a closure holding `&Pen` would hold an immutable borrow
  // across every `pen.inked` call in the match.
  let surface = pen.surface();
  let columns = |text: &str| surface.columns(text);
  match value {
    Value::Text(text) => {
      pen.plain(text)?;
      Ok(columns(text))
    },
    // Every item is a name, so one token covers the run and nothing is
    // lost by joining before inking. `AtName` and not `AtProse`: these
    // are identities a reader may have to type back, which is the
    // distinction `at-name` exists to carry.
    Value::List(items) => {
      let spelling = show_list(items);
      pen.inked(ComponentToken::AtName, &spelling)?;
      Ok(columns(&spelling))
    },
    // `Tally` owns the count-and-noun spelling, and `at-tally` owns its
    // ink. This was `pen.plain(&format!("{n} {unit}"))`: the same bytes
    // with no ink at all, which on a dark theme is not "no ink" but the
    // loudest one the terminal has - the defect `AtName`'s own row
    // documents. `AtTally`'s row was earned partly by this site; see
    // bd:xi-xoz7, which found the two spellings colliding in the dark.
    //
    // `n` is a `u64` on the facade and a `usize` here; the saturation
    // is what the conversion costs on a 32-bit target and is preferred
    // to a cast that would wrap silently.
    Value::Count { n, unit } => {
      let spelling =
        Tally::of(usize::try_from(*n).unwrap_or(usize::MAX), unit.as_str())
          .spelled();
      pen.inked(ComponentToken::AtTally, &spelling)?;
      Ok(columns(&spelling))
    },
    // The atom carries the ink and the facade carries the rung, which
    // is the split `Value::Size`'s own documentation argues: the number
    // a reader is told must not depend on which renderer drew it.
    Value::Size(bytes) => {
      let spelling = Size::of(ByteSize::of(*bytes)).spelled();
      pen.inked(ComponentToken::AtSize, &spelling)?;
      Ok(columns(&spelling))
    },
    // A name, drawn as a name. The whole of `at-shadow`'s argument is
    // that there is nothing numeric here to draw: the atom holds one
    // field, the field is a `String`, and the integer the mechanism
    // actually uses never leaves `xi-profile`.
    //
    // The word that makes it a sentence - "shadowed", "behind" - is the
    // enclosing construct's and not this arm's, for the reason
    // `Shadow::spelled` gives: a column whose label is decided by the
    // atom cannot be a column.
    Value::Shadow(name) => {
      let spelling = Shadow::of(name.as_str()).spelled();
      pen.inked(ComponentToken::AtShadow, &spelling)?;
      Ok(columns(&spelling))
    },
    Value::Absent(absence) => {
      // Absent facts render absent rather than being omitted: a dropped
      // row and an unsupported one look the same to a reader who does
      // not know the schema.
      //
      // No glyph leads this one, and the omission is deliberate: the
      // vocabulary has no row meaning "a fact that is not there", and
      // borrowing the waiting glyph would say the value is coming,
      // which is a different claim. The word `absent` carries it, and
      // the crate documentation records the missing row.
      let aside = xi_design_semantic::GlyphRole::Aside;
      pen.plain("absent ")?;
      pen.glyph(aside)?;
      let tail = format!(" {}", absence.because);
      pen.plain(&tail)?;
      Ok(columns("absent ") + columns(glyphs::text(aside)) + columns(&tail))
    },
    Value::State { outcome, text } => {
      let role = role_of(*outcome);
      let spelling = format!("{text} ({})", outcome.word());
      pen.glyph(role)?;
      pen.plain(" ")?;
      pen.roled(role, &spelling)?;
      Ok(columns(glyphs::text(role)) + 1 + columns(&spelling))
    },
    Value::Path(path) => {
      let spelling = show_path(path);
      match token_of_path(path) {
        // A path inside a runnable command line takes no token: the
        // enclosing construct owns the ink.
        None => pen.plain(&spelling)?,
        Some(token) => pen.inked(token, &spelling)?,
      }
      Ok(columns(&spelling))
    },
    Value::Origin(origin) => {
      let spelling = show_origin(origin);
      pen.inked(token_of_origin(origin), &spelling)?;
      Ok(columns(&spelling))
    },
  }
}

fn write_keyval(
  pen: &mut Pen<'_>,
  block: &KeyVal,
  indent: Indent,
) -> fmt::Result {
  // The widest key in **this** block. `KeyVal::key_width` counts
  // `char`s, which is the facade declining to own a display-column
  // question; the column count is this crate's, and it is the one that
  // is right for a label carrying a combining mark.
  let width = block
    .rows()
    .iter()
    .map(|row| pen.surface().columns(&row.key))
    .max()
    .unwrap_or(0);
  for row in block.rows() {
    pen.indent(indent)?;
    pen.plain(&row.key)?;
    pen.plain(":")?;
    pen.pad_to(pen.surface().columns(&row.key), width)?;
    pen.gap(Gap::FACT)?;
    // What the row has spent before the value starts: the indent, the
    // padded key column, its colon, and the gap. Counted and not
    // guessed, for the reason the status list gives - what is left for
    // the value is what the surface has minus exactly this.
    //
    // Hoisted out of the `Text` arm when `Value::List` joined it: two
    // arms needing the same budget is what made it a fact about the
    // ROW rather than about one variant.
    let used =
      usize::from(indent.get()) + width + 1 + usize::from(Gap::FACT.get());
    match &row.value {
      // The unbounded variants are fitted to what the surface has left,
      // and the bounded ones are not. Bead xi-8ni9: this block went into
      // the live region, a `Text` row carried whatever nix had last
      // said, and nothing bounded it, so the row was as wide as the
      // longest line the build happened to emit. On an 80-column
      // terminal the first `error: builder for '/nix/store/...' failed`
      // line made the block need 116 columns, `Terminal::admits` refused
      // it, and the region retired **permanently** after one frame. The
      // fit check was right; this row was what it was handed.
      //
      // `Text` was the only member of that set until bead xi-unv7 added
      // `List`, which is unbounded the same way and for the same
      // reason: its length is the producer's, not the schema's. A
      // `Count` is a number and a unit, a `State` is a word, an
      // `Origin` is an enum. A `Path` *can* be long, and is
      // deliberately left whole: a store path is the actionable thing
      // in the row, and SC-ODS-003 asks for it to be printed rather
      // than elided.
      //
      // `write_status_list` below has done this since it was written.
      // The two differed, and only one of them was reached by a region.
      Value::Text(text) => {
        // The value of a key/value row is prose: it is whatever the
        // producer said, and nothing about it is a fact with a row of
        // its own. A `Value::Count` or a `Value::Path` takes its own
        // token through `write_value`.
        pen.fitted(ComponentToken::AtProse, text, used)?;
      },
      // Joined here rather than inked item by item, which costs nothing
      // because `write_value` gives the whole run one token anyway, and
      // buys the fit: `Pen::fitted` takes one string and one token, so
      // a per-item loop could not be bounded without this crate
      // re-deciding where to stop mid-list.
      Value::List(items) => {
        pen.fitted(ComponentToken::AtName, &show_list(items), used)?;
      },
      other => {
        write_value(pen, other)?;
      },
    }
    pen.newline()?;
  }
  Ok(())
}

// -- StatusList ---------------------------------------------------------

fn write_status_list(
  pen: &mut Pen<'_>,
  list: &StatusList,
  indent: Indent,
) -> fmt::Result {
  let drawn = Drawn::paired(list.rows(), list.elided());
  let width = drawn
    .shown()
    .iter()
    .map(|row| pen.surface().columns(&row.name))
    .max()
    .unwrap_or(0);
  for row in drawn.shown() {
    pen.indent(indent)?;
    pen.glyph(role_of_state(&row.state))?;
    pen.plain(" ")?;
    pen.plain(&row.name)?;
    pen.pad_to(pen.surface().columns(&row.name), width)?;
    pen.gap(Gap::COLUMN)?;
    // The severity word, always: "severity never depends on hue alone".
    // For a skipped row this is where the cause arrives, so a row that
    // did not run says why without the renderer deciding to ask.
    let word = row.state.word();
    pen.roled(role_of_state(&row.state), &word)?;
    // The glyph, its separator, the padded name column, the gap and the
    // severity word. Counted rather than guessed, because what is left
    // for the note is what the surface has minus exactly this.
    let mut used = usize::from(indent.get())
      + 2
      + width
      + usize::from(Gap::COLUMN.get())
      + pen.surface().columns(&word);
    if let Some(timing) = row.timing {
      pen.gap(Gap::FACT)?;
      let spelled = show_timing(timing);
      pen.inked(token_of_timing(timing), &spelled)?;
      used += usize::from(Gap::FACT.get()) + pen.surface().columns(&spelled);
    }
    if let Some(note) = &row.note {
      pen.plain(" ")?;
      pen.glyph(xi_design_semantic::GlyphRole::Aside)?;
      pen.plain(" ")?;
      // A space, the aside glyph and a space.
      used += 3;
      // The one caller-supplied run of text on this row, and the only
      // one that can be any length. It is fitted into what the surface
      // has left rather than written whole: a row that overhangs is the
      // defect this crate exists to end, and a row that was cut without
      // saying so is the other one.
      pen.fitted(ComponentToken::AtProse, note, used)?;
    }
    pen.newline()?;
  }
  drawn.write_elision(pen, indent, Unit::Items)
}

// -- Tree ---------------------------------------------------------------

/// Where a node sits among its siblings.
///
/// Three cases and not a `bool`, because the root is neither a last
/// child nor a non-last one and a `bool` has to lie about it. The two
/// child cases occupy the **same two columns**: the last child spends
/// them on the one structural glyph the vocabulary carries, and its
/// siblings spend them on nothing. Spending them on one row only is what
/// put a tree's final row two cells right of every other row at its
/// depth, which is a component failing the alignment property this crate
/// claims to own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Branch {
  /// The single root, which has no siblings and no branch column.
  Root,
  /// The last child drawn at this depth.
  Last,
  /// A child with more siblings after it.
  More,
}

fn write_tree(pen: &mut Pen<'_>, tree: &Tree, indent: Indent) -> fmt::Result {
  write_tree_into(pen, tree, indent)
}

/// Draw a hierarchy at `indent`.
///
/// Crate-visible because a `StepBoard`'s build step expands into "the
/// same `Tree` a build draws; there is no second tree layout". A
/// component reaching for the primitive is the reuse the matrix claims;
/// a component with its own tree code would be the claim quietly
/// failing.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub(crate) fn write_tree_into(
  pen: &mut Pen<'_>,
  tree: &Tree,
  indent: Indent,
) -> fmt::Result {
  write_tree_node(pen, &tree.root, indent, Branch::Root)
}

fn write_tree_node(
  pen: &mut Pen<'_>,
  node: &TreeNode,
  indent: Indent,
  branch: Branch,
) -> fmt::Result {
  pen.indent(indent)?;
  match branch {
    Branch::Root => {},
    // The one structural glyph the vocabulary carries for a hierarchy.
    // There is no row for a non-final child or for a continuation bar,
    // so neither is drawn: inventing one here would be a second glyph
    // vocabulary, which is the drift the table exists to prevent.
    Branch::Last => {
      pen.glyph(xi_design_semantic::GlyphRole::TreeLastChild)?;
      pen.plain(" ")?;
    },
    // The same two columns, left blank. Every sibling at one depth
    // starts its glyph in the same column, which is the whole of "a
    // component owns its alignment" applied downward instead of across.
    Branch::More => pen.pad_to(0, 2)?,
  }
  pen.glyph(role_of_state(&node.state))?;
  pen.plain(&format!(" {} ", node.label))?;
  pen.roled(role_of_state(&node.state), &node.state.word())?;
  if let Some(origin) = &node.origin {
    pen.gap(Gap::FACT)?;
    pen.inked(token_of_origin(origin), &show_origin(origin))?;
  }
  if let Some(timing) = node.timing {
    pen.gap(Gap::FACT)?;
    pen.inked(token_of_timing(timing), &show_timing(timing))?;
  }
  pen.newline()?;

  let children = Drawn::of(&node.children);
  let shown = children.shown();
  let nested = indent.nested();
  for (index, child) in shown.iter().enumerate() {
    let last = index + 1 == shown.len() && !children.is_truncated();
    let branch = if last { Branch::Last } else { Branch::More };
    write_tree_node(pen, child, nested, branch)?;
  }
  children.write_elision(pen, nested, Unit::Derivations)
}

// -- Frame --------------------------------------------------------------

fn show_location(location: &Location) -> String {
  let base = show_path(location.path());
  location.column().map_or_else(
    || format!("{base}:{}", location.line()),
    |column| format!("{base}:{}:{column}", location.line()),
  )
}

/// One location, inked by what the operator can do with it and linked
/// where the surface can carry a link.
///
/// A link needs both a token and a path that is actually openable. The
/// URI comes from the location rather than from the printed spelling:
/// the spelling is relative on purpose, and `file://` plus a relative
/// path resolves against the terminal's own working directory, which
/// opens the wrong file or nothing.
///
/// Written once and called for both the `-->` row and a `:::` row
/// carrying a second location. A second location drawn by a second
/// piece of code is how one of the two ends up without its hyperlink.
fn write_located(pen: &mut Pen<'_>, location: &Location) -> fmt::Result {
  let spelled = show_location(location);
  match (token_of_path(location.path()), location.open_uri()) {
    (Some(token), Some(uri)) => {
      // The tier fallback with bytes behind it: at Tier 3 the operator
      // can open the file from the diagnostic, and below it the same
      // text is printed plainly. A fallback makes a surface plainer,
      // never quieter.
      pen.linked(token, &uri, &spelled)
    },
    (Some(token), None) => pen.inked(token, &spelled),
    (None, _) => pen.plain(&spelled),
  }
}

fn write_frame(
  pen: &mut Pen<'_>,
  frame: &Frame,
  indent: Indent,
) -> fmt::Result {
  // Every mark is resolved from `Gutter`, which is the facade's one
  // statement of the grammar. There is no four-sided box in this
  // design, and `Gutter` carries neither a vertical rule nor a corner,
  // so there is nothing here to draw one out of.
  pen.indent(indent)?;
  pen.plain(&format!("{} ", Gutter::Location.mark()))?;
  write_located(pen, frame.location())?;
  pen.newline()?;

  for row in frame.beneath() {
    // Always printed, and deliberately recessed. The store path
    // survives a rebuild, which is why it is shown, and it cannot be
    // opened, which is why it never competes with the path above it; a
    // second location is a second place in the same diagnostic rather
    // than a second diagnostic; a rung is where an operator-owned file
    // sits on the precedence ladder.
    pen.indent(indent)?;
    pen.plain(&format!("{} ", Gutter::Beneath.mark()))?;
    match row {
      Beneath::Store(store) => {
        pen.inked(
          xi_design_semantic::ComponentToken::AtPathStore,
          &show_path(store),
        )?;
      },
      Beneath::Source(location) => write_located(pen, location)?,
      // Plain, and deliberately not `AtPathStore`. A rung is not a
      // path in the store, and the file it names - `.xi.toml` - is one
      // the operator opens and edits, which by this design's own rule
      // takes the accent rather than the most recessed ink there is.
      // There is no token for a rung and the inventory is closed, so
      // the honest channel is the one that claims nothing.
      Beneath::Rung(rung) => pen.plain(&show_rung(rung))?,
    }
    pen.newline()?;
  }

  let lines = Drawn::of(frame.lines());
  let mut underlined = false;
  for line in lines.shown() {
    pen.indent(indent)?;
    pen.plain(&format!(
      "{:>4} {} {}",
      line.number,
      Gutter::Body.mark(),
      line.text
    ))?;
    pen.newline()?;
    // The caret row goes directly under **the line the span names**, not
    // under whichever line happened to be drawn last. `Span::line` is a
    // field on the model and a diagnostic that underlines a different
    // line than the one it points at misdirects more than one that
    // underlines nothing.
    if let Some(span) = frame.span()
      && span.line == line.number
    {
      write_carets(pen, span, &line.text, indent)?;
      underlined = true;
    }
  }
  lines.write_elision(pen, indent, Unit::Items)?;

  // The line the span names was not drawn - it was elided, or the frame
  // carries no source at all. The message is still news, so it is stated
  // with its line number and **no carets**: carets with nothing above
  // them are an underline of the elision note.
  if let Some(span) = frame.span()
    && !underlined
  {
    pen.indent(indent)?;
    pen.plain(&format!("     {} ", Gutter::Body.mark()))?;
    pen.roled(
      xi_design_semantic::GlyphRole::OutcomeFailed,
      &format!("line {}: {}", span.line, span.message),
    )?;
    pen.newline()?;
  }

  // Trailing `=` notes, wrapped: a frame is the widest surface xi
  // *may* draw, and its notes are prose - but never wider than the
  // surface actually is, which is what `Surface::fitting` decides.
  let limit = pen.surface().fitting(Measure::FRAME);
  // `= ` on the first line and two spaces on every continuation. The
  // gutter is the caller's to write and therefore the caller's to
  // subtract: `prose::wrap` guarantees the *line* fits the limit, and it
  // is this addition that makes the gutter plus the line fit it too.
  // The mark plus its trailing space, measured rather than assumed:
  // the width of the gutter belongs to whoever decides the mark.
  let mark = u16::try_from(Gutter::Note.mark().len()).unwrap_or(1);
  let gutter =
    Indent::cells(indent.get().saturating_add(mark).saturating_add(1));
  for note in frame.notes() {
    for (index, line) in
      xi_design_semantic::wrap(note, limit, gutter, pen.surface().policy())
        .into_iter()
        .enumerate()
    {
      pen.indent(indent)?;
      pen.plain(&if index == 0 {
        format!("{} ", Gutter::Note.mark())
      } else {
        "  ".to_owned()
      })?;
      pen.plain(&line)?;
      pen.newline()?;
    }
  }
  Ok(())
}

/// Underline `span` beneath `text`, counted in display columns.
///
/// `Span::start` and `Span::width` are documented by the facade as
/// counts of **characters**, and every other column in this crate is a
/// display column. The conversion is possible here and only here,
/// because this is the one place that holds the source line the span
/// indexes into: the offset is the width of the first `start`
/// characters and the underline is the width of the next `width` of
/// them. Spending one space per `char` instead puts the carets three
/// columns left of their target on a line beginning with three CJK
/// characters, which is exactly the silent miscount
/// [`Surface::columns`](crate::Surface::columns) exists to prevent.
fn write_carets(
  pen: &mut Pen<'_>,
  span: &xi_view::Span,
  text: &str,
  indent: Indent,
) -> fmt::Result {
  let before: String = text.chars().take(span.start).collect();
  let under: String = text.chars().skip(span.start).take(span.width).collect();
  let offset = pen.surface().columns(&before);
  // A span can run past the end of the line it names (a truncated
  // capture, a span on a line that was trimmed). Falling back to the
  // character count keeps an underline of at least one column, because
  // an underline nobody can see is a message nobody can place.
  let measured = pen.surface().columns(&under);
  let width = if measured == 0 {
    span.width.max(1)
  } else {
    measured
  };

  pen.indent(indent)?;
  pen.plain(&format!("     {} ", Gutter::Body.mark()))?;
  pen.pad_to(0, offset)?;
  pen.roled(
    xi_design_semantic::GlyphRole::OutcomeFailed,
    &"^".repeat(width),
  )?;
  pen.plain(&format!(" {}", span.message))?;
  pen.newline()
}

// -- Summary ------------------------------------------------------------

fn write_summary(
  pen: &mut Pen<'_>,
  summary: &Summary,
  indent: Indent,
) -> fmt::Result {
  pen.indent(indent)?;
  for (index, cell) in summary.tallies().iter().enumerate() {
    if index > 0 {
      crate::column_rule(pen)?;
    }
    crate::tally(pen, role_of(cell.outcome), cell.n, &cell.label)?;
  }
  pen.newline()
}
