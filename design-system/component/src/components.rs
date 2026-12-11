//! The eight components: `HealthCheck`, `InventoryGroup`,
//! `ResolvedPlan`, `ConfigLocation`, `StepBoard`, `UsageBlock`,
//! `ReplTurn`, `Envelope`.
//!
//! Each earns its place by a property none of the six primitives has,
//! and each is a *shape over data another crate computed*, which is why
//! they live beside the primitives rather than in a crate of their own:
//! a component that also computed its data would be a consumer, and the
//! edge rule would have something to say about it.
//!
//! | component | the property no primitive has |
//! | --------- | ----------------------------- |
//! | `HealthCheck` | folds instances under one finding |
//! | `InventoryGroup` | counts a group |
//! | `ResolvedPlan` | carries a provenance column |
//! | `ConfigLocation` | carries a rung where a store path would be |
//! | `StepBoard` | has a membership known before the run |
//! | `UsageBlock` | groups commands |
//! | `ReplTurn` | pairs an expression with a typed value |
//! | `Envelope` | ignores the tier entirely |
//!
//! # One name, two spellings
//!
//! The specification calls the inventory component `InventoryGroup` and
//! the facade calls it [`Inventory`], with [`InventoryGroup`] as its row
//! type, "because *the inventory states what it hid* is a fact about the
//! set and no single group can carry it". This crate follows the facade
//! in the Rust name - it draws what it is handed - and the specification
//! in [`Component::NAMES`], so the inventory of eight reads as the
//! specification writes it and nothing in the code is renamed twice.

use core::fmt;

// `Tally` and `Annotation` are reached through their module rather than
// through the flat re-export list in `xi-design-semantic`'s `lib.rs`,
// which does not name either yet. The path is the tier below this one
// either way; what the flat list buys is spelling, not reach.
use xi_design_semantic::atoms::{Annotation, Tally};
use xi_design_semantic::{
  ComponentToken,
  FlagLabel,
  Gap,
  GlyphRole,
  Indent,
  Kind,
  Measure,
  Qualifier,
  VerticalSpace,
};
use xi_view::{
  ConfigLocation,
  Envelope,
  FlagGroup,
  Gutter,
  HealthCheck,
  HostBoard,
  Inventory,
  InventoryGroup,
  InventoryItem,
  OutputKind,
  ReplTurn,
  ResolvedPlan,
  StepBoard,
  TurnResult,
  Unit,
  UsageBlock,
  Value,
};

use crate::{
  elide::{Drawn, write_elision},
  primitives::{write_tree_into, write_value},
  rows::{flag, kind},
  surface::{Pen, role_of, role_of_state, show_rung},
};

/// The closed set of eight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component<'a> {
  /// Findings, folded, with their remedies.
  HealthCheck(&'a HealthCheck),
  /// Counted groups of named things.
  Inventory(&'a Inventory),
  /// A dry run with provenance on every row.
  ResolvedPlan(&'a ResolvedPlan),
  /// A configuration value and the rung it came from.
  ConfigLocation(&'a ConfigLocation),
  /// A pipeline's declared steps.
  StepBoard(&'a StepBoard),
  /// A command's usage.
  Usage(&'a UsageBlock),
  /// One repl expression and its typed value.
  ReplTurn(&'a ReplTurn),
  /// A machine payload.
  Envelope(&'a Envelope),
}

impl Component<'_> {
  /// Every component, by the name the specification gives it.
  ///
  /// Eight, and the count is the claim: the inventory grew by exactly
  /// eight for the surfaces that do not stream, and anything a ninth
  /// would do is something one of these eight already does.
  pub const NAMES: [&'static str; 8] = [
    "HealthCheck",
    "InventoryGroup",
    "ResolvedPlan",
    "ConfigLocation",
    "StepBoard",
    "UsageBlock",
    "ReplTurn",
    "Envelope",
  ];

  /// This component's name, as the specification spells it.
  #[must_use]
  pub const fn name(&self) -> &'static str {
    match self {
      Self::HealthCheck(_) => "HealthCheck",
      Self::Inventory(_) => "InventoryGroup",
      Self::ResolvedPlan(_) => "ResolvedPlan",
      Self::ConfigLocation(_) => "ConfigLocation",
      Self::StepBoard(_) => "StepBoard",
      Self::Usage(_) => "UsageBlock",
      Self::ReplTurn(_) => "ReplTurn",
      Self::Envelope(_) => "Envelope",
    }
  }

  /// Draw it at `indent`.
  ///
  /// # Errors
  ///
  /// Propagates whatever the pen's writer returns.
  pub fn write(&self, pen: &mut Pen<'_>, indent: Indent) -> fmt::Result {
    match self {
      Self::HealthCheck(health) => write_health(pen, health, indent),
      Self::Inventory(inventory) => write_inventory(pen, inventory, indent),
      Self::ResolvedPlan(plan) => write_plan(pen, plan, indent),
      Self::ConfigLocation(location) => {
        write_config_location(pen, location, indent)
      },
      Self::StepBoard(board) => write_step_board(pen, board, indent),
      Self::Usage(usage) => write_usage(pen, usage, indent),
      Self::ReplTurn(turn) => write_repl_turn(pen, turn, indent),
      // No pen, no surface, no indent: see `write_envelope`.
      Self::Envelope(envelope) => write_envelope(pen.writer(), envelope),
    }
  }
}

// -- Envelope -----------------------------------------------------------

/// Write a machine payload.
///
/// **This function takes no [`Surface`](crate::Surface), no
/// [`Capabilities`](xi_design_semantic::Capabilities) and no
/// [`Tier`](xi_design_semantic::Tier).** That is task 5.6, and it is a
/// signature rather than a promise: there is no argument the tier could arrive
/// on, so "`Envelope` does not consult the tier at all" is not a rule a
/// future edit could forget. A terminal tier is a fact about a human's
/// terminal, and this block's reader is a program.
///
/// It takes a [`fmt::Write`] rather than a [`Pen`] for the same reason:
/// a pen resolves inks, and an envelope has none to resolve.
///
/// The payload is [`Json`](xi_view::Json), whose object members are a
/// `Vec` of pairs in insertion order and which has no floating-point
/// variant, so the bytes are the same every time for the same value.
///
/// # Why the schema goes through `Json` too
///
/// It is a caller-supplied `String`, and the framing this block promises
/// is **one well-formed JSON object per line**. Interpolating it into a
/// string literal spends that promise on the first schema carrying a
/// quote (which injects a top-level member) or a newline (which splits
/// one record into two for every NDJSON reader). [`Json::str`] escapes
/// it with exactly the routine `xi-view` already applies to every other
/// string in the payload, so there is one escaping rule here and not
/// two.
///
/// # Errors
///
/// Propagates whatever `out` returns.
pub fn write_envelope(
  out: &mut dyn fmt::Write,
  envelope: &Envelope,
) -> fmt::Result {
  // The model builds the object, in wire order, including which
  // members are omitted when empty. Reassembling it here would be a
  // second encoder of one schema, and the two could drift.
  writeln!(out, "{}", envelope.to_json())
}

// -- HealthCheck --------------------------------------------------------

fn write_health(
  pen: &mut Pen<'_>,
  health: &HealthCheck,
  indent: Indent,
) -> fmt::Result {
  let evidence = indent.nested();
  for finding in health.findings() {
    pen.indent(indent)?;
    pen.glyph(role_of(finding.outcome))?;
    pen.plain(" ")?;
    pen.roled(role_of(finding.outcome), &finding.title)?;
    pen.gap(Gap::FACT)?;
    pen.glyph(xi_design_semantic::GlyphRole::FieldSeparator)?;
    pen.plain(&format!(" {}", finding.check))?;
    pen.newline()?;

    let instances = Drawn::of(&finding.instances);
    for instance in instances.shown() {
      pen.indent(evidence)?;
      pen.glyph(xi_design_semantic::GlyphRole::Aside)?;
      pen.plain(&format!(" {instance}"))?;
      pen.newline()?;
    }
    instances.write_elision(pen, evidence, Unit::Items)?;
    // The remedy is NOT printed here. It belongs to the finding, and the
    // report prints it once through `Report::all_remedies`; printing it
    // per finding is how the lab capture got `xi update` on seven
    // consecutive lines.
  }
  write_summary_line(pen, health, indent)
}

fn write_summary_line(
  pen: &mut Pen<'_>,
  health: &HealthCheck,
  indent: Indent,
) -> fmt::Result {
  crate::primitives::Primitive::Summary(health.summary()).write(pen, indent)
}

// -- Inventory ----------------------------------------------------------

/// Draw an inventory: counted groups, and a row per member.
///
/// # The facts are rows now, not a sentence
///
/// `xi flake show` used to space-join three unrelated things into one
/// `description` string - the output's kind, the word `[default]`, and the
/// prose from the derivation's `meta` - and this function drew the result
/// as one fitted run of text. So all three got one ink, the brackets
/// around `default` were a delimiter chosen at a call site, and what
/// separated them was a space.
///
/// Each is its own row here: [`kind`] for the kind, which is one constant
/// ink everywhere it appears; [`flag`] for a flag, whose delimiters recede
/// while its word carries its own severity; `AtProse` for the prose. What
/// separates two of them is `Qualifier::RULE`, which is the one separator
/// in this workspace and the reason it is a row at all - it was typed as
/// text at six sites in `xi show` alone.
fn write_inventory(
  pen: &mut Pen<'_>,
  inventory: &Inventory,
  indent: Indent,
) -> fmt::Result {
  let members = indent.nested();
  for group in &inventory.groups {
    pen.indent(indent)?;
    write_group_header(pen, group)?;
    if group.count() == 0 {
      // An empty group is stated, not dropped: a dropped group and an
      // unsupported one look the same to a reader who does not know the
      // schema, and `xi vm list` in a VM-less flake has to exit 0 with
      // an inventory rather than with nothing.
      pen.gap(Gap::FACT)?;
      pen.glyph(xi_design_semantic::GlyphRole::Aside)?;
      pen.plain(" none")?;
    }
    pen.newline()?;

    let drawn = Drawn::of(&group.members);
    // The name column, measured over the rows that will be drawn and
    // only over the ones that need it: an item that is only a name has
    // nothing to its right, and padding a column into existence for it
    // is how a list of bare names comes to have a ragged right edge.
    let width = drawn
      .shown()
      .iter()
      .filter(|item| draws_facts(item))
      .map(|item| pen.surface().columns(&named(item)))
      .max()
      .unwrap_or(0);
    for item in drawn.shown() {
      pen.indent(members)?;
      let name = named(item);
      write_named(pen, item)?;
      if draws_facts(item) {
        pen.pad_to(pen.surface().columns(&name), width)?;
        pen.gap(Gap::COLUMN)?;
        write_facts(pen, item, members, width)?;
      }
      pen.newline()?;
    }
    drawn.write_elision(pen, members, Unit::Items)?;
  }
  if let Some(hidden) = &inventory.hidden {
    write_elision(pen, hidden, indent, Unit::Items)?;
  }
  Ok(())
}

/// An item's name, with its version where it has one, as ONE string.
///
/// The one place the two are joined, which is the whole point: three call
/// sites spelled this, and `xi_core::nix_value::render_entry` existed to
/// hold the fourth.
///
/// This spells; [`write_named`] draws. The split is not a tidy-up: the
/// name column is measured over this and written by that, so a surface
/// whose two halves disagreed would pad every row by the wrong amount
/// and do it invisibly.
/// `tests/bdd_inventory_facts.rs`'s
/// `a_versioned_name_occupies_the_columns_it_was_measured_for` holds
/// them to the same columns, which is the only thing that makes keeping
/// both safe.
///
/// The pair around the version used to be typed here, as part of a
/// format string, and the one in [`write_named`] was typed there. Two
/// spellings of one delimiter, which is the drift this function's own
/// doc warns about applied to the punctuation rather than to the width.
/// [`Annotation::around`] is the single spelling both halves ask for
/// now, gap included.
fn named(item: &InventoryItem) -> String {
  item.version.as_deref().map_or_else(
    || item.name.clone(),
    |version| format!("{}{}", item.name, Annotation::around(version)),
  )
}

/// An item's name, with its version where it has one, as ROWS.
///
/// Bead xi-hxja. A name used to be `pen.plain`, which is the one run of
/// bytes on this row that asked for no ink - and `plain` is not "no
/// colour", it is the operator's own foreground, which on most dark
/// themes is the loudest thing on the surface. So the thing a reader
/// scans for was both untokened and, by accident, shouting.
///
/// It is `at-name` now, which resolves the same ink as `at-kind` beside
/// it rather than a louder one. That was measured, not assumed, and the
/// numbers are on `ComponentToken::AtName`'s rationale: the only
/// non-hue above `ink-2` is `ink-1`, and `ink-1` against `ink-2` is
/// CIEDE2000 6.7 at the `ansi_256` tier `sgr.rs` actually emits. What
/// holds a name apart from the facts is this row's LAYOUT - the measured
/// column, then [`Gap::COLUMN`] - and the colour channel is spent where
/// it can be received, which is the name against its own version.
///
/// # The parentheses, which were the half left over
///
/// This function used to write them itself, as a literal through the pen
/// method that applies no ink, between two runs that each took a row.
/// The row either side was right and the marks between them were the
/// defect the whole change exists to forbid: a delimiter chosen at the
/// place that draws it.
///
/// Measured rather than argued, on `xterm-kitty`: the name arrived as
/// `ansi_256` 252 and the version as 245, with ` (` and `)` carrying no
/// sequence at all. That is not "no colour" - it is the operator's own
/// foreground, so the punctuation was the loudest run on a row whose
/// point is the name.
///
/// They are [`Annotation`] now, which the tier below owns, and they are
/// drawn inside the version's own [`ComponentToken::AtVersion`] run - so
/// one call writes `" (1.2.3)"` where three used to write it in three
/// strengths. That type's documentation carries the rule for when a pair
/// takes its content's row and when it needs one of its own, and why
/// this is the first case.
///
/// The glyph route was considered and is NOT what landed, which is worth
/// recording because this comment used to propose it: `label-open` and
/// `label-close` are the wrong characters, since section 8.1 made the
/// chevron pair mean "a flag" and a chevroned version would say a
/// version is a flag. A new pair in `xi-design-primitive`'s glyph table
/// would be a second vocabulary for the same two cells, and the glyph
/// table's own rule is that a role is named for what it means - a
/// parenthesis means "appended fact" only in the construct that drew it.
///
/// The pair is still written by hand elsewhere in this tier, and the
/// sites are NAMED rather than counted. This comment carried a tally
/// twice and it was low both times: it said three, the port that landed
/// corrected it, and a grep over the tier found more again. A number in
/// prose rots the next time one site is ported, so here is the set. In
/// this file, `write_plan` and `write_host_board` below. Outside it,
/// `elide.rs`'s reason suffix, `line.rs`'s failure layer and its `when`
/// condition, `primitives.rs`'s outcome word and `surface.rs`'s rung
/// source. None of them is an inventory row, which is why this change
/// stops here; each that wraps ONE fact on a row that is not a hue is
/// the same one-line port as the two above, by the rule on
/// [`Annotation`].
fn write_named(pen: &mut Pen<'_>, item: &InventoryItem) -> fmt::Result {
  pen.inked(ComponentToken::AtName, &item.name)?;
  if let Some(version) = item.version.as_deref() {
    pen.inked(ComponentToken::AtVersion, &Annotation::around(version))?;
  }
  Ok(())
}

/// A group's name, and how many members it has.
///
/// Two rows and not one, which is the whole of this half of bead
/// xi-hxja. The whole header was one composed string pushed through the
/// pen method that applies no ink: a heading, a count, a noun and a pair
/// of parentheses, none of them asking for anything. The spelling of
/// that call is deliberately not quoted here, because
/// `tests/bdd_everything_is_a_token.rs` greps this crate's own source
/// for it and a quotation in a doc comment would hold its ratchet up by
/// one.
///
/// The heading is `at-title-h2`, a row that already existed and whose
/// documented example is literally `packages` - this call site is the
/// one the row was written for, and it was drawing through `plain`
/// anyway. The count and its noun are `at-tally`, which recedes: a
/// group's content is its name, and `(11 outputs)` says how far to
/// scroll rather than what is there.
///
/// The parentheses are [`Annotation`], the same pair [`write_named`]
/// draws and for the same reason. They are inside the tally's own run,
/// so `(11 outputs)` recedes as one unit behind the group name rather
/// than reaching the operator as a count in one strength between two
/// marks in whatever strength their terminal defaults to.
fn write_group_header(
  pen: &mut Pen<'_>,
  group: &InventoryGroup,
) -> fmt::Result {
  pen.inked(ComponentToken::AtTitleH2, &group.name)?;
  pen.inked(
    ComponentToken::AtTally,
    &Annotation::around(&Tally::of(group.count(), &group.noun).spelled()),
  )
}

/// Whether this item draws anything to the RIGHT of its name column.
///
/// Not [`InventoryItem::has_facts`], and the difference is a defect
/// found while splitting the name from its version. `has_facts` counts
/// the version; [`facts_of`] does not, because a version is drawn inside
/// the name run and never in the fact column. An item carrying only a
/// version therefore satisfied `has_facts`, was padded out to the name
/// column, was given a [`Gap::COLUMN`] - and then had nothing to put in
/// it, emitting the name run followed by the padding and a newline.
///
/// The surface this was first attributed to was wrong and the correction
/// is worth keeping: `crates/xi-vm/src/list_view.rs` never calls
/// `at_version`. The two production callers are
/// `crates/xi-develop/src/lib.rs:311` and `crates/xi-flake/src/show.rs`,
/// and both happen to set a second fact as well, so the trailing-space
/// case is latent rather than shipping. The predicate was still wrong.
///
/// The predicate has to be the one the drawing uses or it will drift
/// again, so this asks `facts_of` rather than restating its conditions.
/// The `Vec` is the price of that and is paid at most twice per row on a
/// list capped at ten.
///
/// Fixing it in `has_facts` instead would be wrong: that method answers
/// a question about the MODEL, and "does this item have facts" is still
/// yes for a versioned one. What was wrong is that a renderer used a
/// model predicate to decide a layout.
fn draws_facts(item: &InventoryItem) -> bool {
  !facts_of(item).is_empty()
}

/// One thing an item says about itself, beside its name.
///
/// A list rather than four `if`s, because what separates two facts depends
/// on which two they are: two flags are one column of flags and take a
/// gap, and everything else takes the qualifier rule. That is a statement
/// about a *pair*, and a pair is only expressible once the facts are
/// values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fact<'a> {
  /// What a bare invocation would pick.
  Default,
  /// That the tree it came from had uncommitted changes.
  Dirty,
  /// What kind of output it is.
  Kind(OutputKind),
  /// The free prose of `InventoryItem::description`.
  ///
  /// This variant used to carry the stated facts too, on the ground that
  /// "the difference between them is a budget, not a kind". The budget
  /// turned out to be the kind: prose is the one fact whose length is
  /// the producer's rather than the schema's, so it is the one that is
  /// fitted to what the line has left, and it is now the only `&str`
  /// here because it is the only fact that is not a typed value.
  Prose(&'a str),
  /// One statement out of [`InventoryItem::facts`].
  ///
  /// A [`Value`] since section 2 of
  /// `openspec/changes/xi-package-verbs`, which is what lets a
  /// generation's closure size be stated as a measurement rather than
  /// pre-scaled into a sentence by the consumer that holds the bytes.
  /// What separates it from its neighbour is unchanged: the qualifier
  /// rule, chosen by [`between`] and not by the caller.
  Stated(&'a Value),
}

/// Every fact an item has, in the order a reader meets them.
///
/// Flags first, because they are about *this* item and a reader scanning
/// for the default one is scanning that column. Then the kind, then the
/// stated facts, then the prose - which is the only one of them that can
/// be any length, and therefore the only one it is safe to fit to what
/// the line has left.
///
/// Bead xi-0jfi is the `InventoryItem::facts` arm. Until it existed, a
/// consumer holding two facts had exactly one field to put them in, so it
/// joined them and picked the character: `" - "` in `xi os info` and
/// again in `xi vm list`. The joining is not what this function fixes -
/// it is what this function makes unnecessary, because once two facts are
/// two values, [`between`] is a statement about a *pair* and the
/// separator is the tier's to choose.
///
/// Order within the stated facts is the caller's, because it is the only
/// ordering this tier cannot know: `--fields` on `xi os info` means
/// "which cells, in which order", and a renderer that re-sorted them
/// would be answering a question the operator already answered.
fn facts_of(item: &InventoryItem) -> Vec<Fact<'_>> {
  let mut facts = Vec::with_capacity(item.facts.len() + 4);
  if item.default {
    facts.push(Fact::Default);
  }
  if item.dirty {
    facts.push(Fact::Dirty);
  }
  if let Some(of) = item.kind {
    facts.push(Fact::Kind(of));
  }
  facts.extend(item.facts.iter().map(Fact::Stated));
  if let Some(prose) = item.description.as_deref() {
    facts.push(Fact::Prose(prose));
  }
  facts
}

/// What separates `before` from `after`.
///
/// Two flags are one column of flags about one item, so they take a gap.
/// Every other pair is two different kinds of statement, and what divides
/// those is the qualifier rule - the one separator in this workspace, and
/// a row precisely because it was typed as text at six sites in `xi show`
/// alone.
const fn between(before: Fact<'_>, after: Fact<'_>) -> Separator {
  match (before, after) {
    (Fact::Default | Fact::Dirty, Fact::Default | Fact::Dirty) => {
      Separator::Gap
    },
    _ => Separator::Rule,
  }
}

/// What goes between two facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Separator {
  /// The space between two facts packed into one line.
  Gap,
  /// The qualifier rule.
  Rule,
}

impl Separator {
  /// Draw it.
  fn write(self, pen: &mut Pen<'_>) -> fmt::Result {
    match self {
      Self::Gap => pen.gap(Gap::FACT),
      Self::Rule => pen.inked(ComponentToken::MolQualifier, Qualifier::RULE),
    }
  }

  /// How many columns it occupies.
  fn columns(self, pen: &Pen<'_>) -> usize {
    match self {
      Self::Gap => usize::from(Gap::FACT.get()),
      Self::Rule => pen.surface().columns(Qualifier::RULE),
    }
  }
}

/// Everything to the right of the name column.
///
/// The prose is fitted to what the line has left, so a long description
/// truncates with the column-elision marker instead of wrapping under the
/// name column, which is what [`Pen::fitted`] is for. What it has left is
/// computed from the same [`Fact`] list this draws, so the budget cannot
/// drift from what was written.
fn write_facts(
  pen: &mut Pen<'_>,
  item: &InventoryItem,
  indent: Indent,
  column: usize,
) -> fmt::Result {
  let facts = facts_of(item);
  // What the line has spent before the facts start.
  let mut used =
    usize::from(indent.get()) + column + usize::from(Gap::COLUMN.get());

  for (index, fact) in facts.iter().enumerate() {
    if let Some(previous) = index.checked_sub(1).and_then(|i| facts.get(i)) {
      let separator = between(*previous, *fact);
      separator.write(pen)?;
      used += separator.columns(pen);
    }
    match *fact {
      Fact::Default => {
        flag(pen, FlagLabel::default_output())?;
        used += flag_columns(pen, FlagLabel::default_output());
      },
      Fact::Dirty => {
        flag(pen, FlagLabel::dirty_tree())?;
        used += flag_columns(pen, FlagLabel::dirty_tree());
      },
      Fact::Kind(of) => {
        kind(pen, Kind::of(of))?;
        used += pen.surface().columns(Kind::of(of).word());
      },
      // Bounded by what it states - a version, a kernel, a VM's state, a
      // closure size - so it is written whole and measured exactly.
      // `write_value` reports its own width for this call site: the
      // alternative was a second spelling of all eight variants here,
      // purely to count them.
      Fact::Stated(value) => {
        used += write_value(pen, value)?;
      },
      // Only the LAST fact may be fitted, because fitting is what
      // spends whatever the line has left and `Pen::fitted` does not
      // report how much it spent. The free prose is unbounded, is last
      // by construction, and is the one that truncates.
      //
      // The `else` arm is not dead. `description` is last among the
      // facts, but a row may still have nothing to its right if the
      // prose is absent, and the branch is what keeps the measurement
      // honest if a fact is ever appended after it.
      Fact::Prose(prose) => {
        if index + 1 == facts.len() {
          pen.fitted(ComponentToken::AtProse, prose, used)?;
        } else {
          pen.inked(ComponentToken::AtProse, prose)?;
          used += pen.surface().columns(prose);
        }
      },
    }
  }
  Ok(())
}

/// How many columns a flag occupies, delimiters included.
///
/// The delimiters are measured through [`GlyphRole::LabelOpen`] and
/// [`GlyphRole::LabelClose`] rather than counted as two. A chevron is one
/// cell today and the width table is what says so; assuming the number
/// here would be the same mistake as padding a column by byte count.
fn flag_columns(pen: &Pen<'_>, label: FlagLabel) -> usize {
  let columns = |text: &str| pen.surface().columns(text);
  columns(GlyphRole::LabelOpen.text())
    + columns(label.word())
    + columns(GlyphRole::LabelClose.text())
}

// -- ResolvedPlan -------------------------------------------------------

fn write_plan(
  pen: &mut Pen<'_>,
  plan: &ResolvedPlan,
  indent: Indent,
) -> fmt::Result {
  // Verdict first, because the rest is moot if it refuses - and the
  // severity is the verdict's own, so a refusal cannot be spelled as a
  // warning.
  let outcome = plan.verdict.outcome();
  pen.indent(indent)?;
  pen.glyph(role_of(outcome))?;
  pen.plain(" ")?;
  pen.roled(
    role_of(outcome),
    &format!("{} ({})", plan.verdict.statement(), outcome.word()),
  )?;
  pen.newline()?;

  let rows = indent.nested();
  let width = plan
    .rows
    .iter()
    .map(|row| pen.surface().columns(&row.key))
    .max()
    .unwrap_or(0);
  for row in &plan.rows {
    pen.indent(rows)?;
    pen.plain(&row.key)?;
    pen.plain(":")?;
    pen.pad_to(pen.surface().columns(&row.key), width)?;
    pen.gap(Gap::FACT)?;
    // A spelling, never a `Debug` variant: the facade's constructor
    // refuses a bare `UpperCamel` identifier, so `mechanism:
    // SystemManager` is not a value that reached this line.
    pen.plain(row.value.as_str())?;
    // The provenance column, on EVERY row and never optional: a value
    // with no provenance is a value nobody can change.
    pen.gap(Gap::COLUMN)?;
    pen.glyph(xi_design_semantic::GlyphRole::FieldSeparator)?;
    pen.plain(&format!(" from {}", show_rung(&row.rung)))?;
    pen.newline()?;
  }
  Ok(())
}

// -- ConfigLocation -----------------------------------------------------

fn write_config_location(
  pen: &mut Pen<'_>,
  location: &ConfigLocation,
  indent: Indent,
) -> fmt::Result {
  pen.indent(indent)?;
  pen.plain(&format!("{} = {}", location.key, location.value))?;
  pen.newline()?;
  // The gutter grammar a `Frame` uses, carrying a rung where a frame
  // would carry a store path. That is the property no primitive has,
  // and reusing the grammar is what makes it read as the same kind of
  // statement: "this is where it came from".
  pen.indent(indent)?;
  pen.plain(&format!("{} ", Gutter::Location.mark()))?;
  pen.plain(&show_rung(&location.rung))?;
  pen.newline()?;
  if let Some(shadowed) = &location.shadowed {
    pen.indent(indent)?;
    pen.plain(&format!("{} ", Gutter::Beneath.mark()))?;
    // Plain, for the reason the frame's rung row is plain: this row
    // carried `AtPathStore`, which means "a path in the nix store", for
    // a rung that is neither a store path nor unopenable. One `:::` row
    // carrying a rung, one ink, and it is the one that claims nothing.
    pen.plain(&format!("shadowing {}", show_rung(shadowed)))?;
    pen.newline()?;
  }
  Ok(())
}

// -- StepBoard ----------------------------------------------------------

/// A deploy's host board: one row per host, both phases as columns.
///
/// Not a `Component`: see [`Drawable`](crate::line::Drawable) for why
/// the eight-component count excludes it.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn write_host_board(
  pen: &mut Pen<'_>,
  board: &HostBoard,
  indent: Indent,
) -> fmt::Result {
  // The target, once, on the seam. A row that repeated it would ask a
  // reader to diff two strings per host to answer "is this one done".
  pen.indent(indent)?;
  pen.plain(&format!(
    "target {} ({} of {} arrived)",
    board.target,
    board.arrived(),
    board.hosts.len()
  ))?;
  pen.newline()?;

  let rows = indent.nested();
  for host in &board.hosts {
    pen.indent(rows)?;
    pen.plain(&format!(
      "{}: copy {} | activate {} | {}",
      host.host,
      host.copy.word(),
      host.activate.word(),
      host.generation
    ))?;
    // A count only while the restart is still moving: a finished host
    // has no progress to show, and `UnitProgress` cannot be built for
    // one.
    if let Some(units) = host.units {
      pen.plain(&format!(
        " | restarting {} of {}",
        units.done(),
        units.total()
      ))?;
    }
    // The reason rides on the row it belongs to, so a reader never has
    // to match a note below the board back to a host above it.
    if let Some(reason) = &host.reason {
      pen.plain(&format!(" | {reason}"))?;
    }
    pen.newline()?;
  }
  Ok(())
}

fn write_step_board(
  pen: &mut Pen<'_>,
  board: &StepBoard,
  indent: Indent,
) -> fmt::Result {
  let progress = board.progress();
  pen.indent(indent)?;
  // A count, never a proportion: the steps are of unequal duration and
  // are not commensurable, so `n of m` is the only honest measure - and
  // the model offers nothing else to draw.
  pen.plain(&format!("{} of {} steps", progress.done, progress.total))?;
  pen.newline()?;

  let rows = indent.nested();
  let width = board
    .steps
    .iter()
    .map(|step| pen.surface().columns(&step.name))
    .max()
    .unwrap_or(0);
  for step in &board.steps {
    pen.indent(rows)?;
    pen.glyph(role_of_state(&step.state))?;
    pen.plain(" ")?;
    pen.plain(&step.name)?;
    pen.pad_to(pen.surface().columns(&step.name), width)?;
    pen.gap(Gap::COLUMN)?;
    pen.roled(role_of_state(&step.state), &step.state.word())?;
    pen.newline()?;
    if let Some(tree) = &step.expands {
      // The same `Tree` a build draws. There is no second tree layout,
      // which is why this reaches for the primitive rather than
      // re-implementing one.
      write_tree_into(pen, tree, rows.nested())?;
    }
  }
  Ok(())
}

// -- UsageBlock ---------------------------------------------------------

fn write_flag_group(
  pen: &mut Pen<'_>,
  group: &FlagGroup,
  indent: Indent,
) -> fmt::Result {
  // Unbracketed, and carrying a colon at Tier 0: the colon is the
  // channel that survives having every style stripped, and a label that
  // relied on weight alone would read as another flag.
  //
  // The label now takes the h2 heading ink, where it previously went
  // through `plain` and therefore had no ink at all. That is the whole
  // of the port: a group heading in help output is the same KIND of
  // thing as `packages` in `xi show`, and it reads as one.
  //
  // The colon is still written here rather than owned by `Title`, and
  // that is a FINDING rather than an oversight. `Title` ties the colon
  // to the level: a view name takes one and a group name does not,
  // which is what `xi show` prints. This site is a group heading that
  // needs one, for the reason the comment above gives, so the real rule
  // is not about level at all - it is whether the heading's POSITION
  // already separates it from what follows. In `xi show` the
  // indentation does that; here, at indent zero with flags beneath at
  // the same visual weight, it does not.
  //
  // Encoding that properly means a second group constructor, and one
  // data point is not enough to name it. Recorded on bd:xi-txm6.6.1
  // rather than guessed at.
  pen.indent(indent)?;
  pen.inked(xi_design_semantic::ComponentToken::AtTitleH2, &group.label)?;
  pen.plain(":")?;
  pen.newline()?;

  let flags = Drawn::of(&group.flags);
  let entries = indent.nested();
  let width = flags
    .shown()
    .iter()
    .map(|flag| pen.surface().columns(&flag.spelling))
    .max()
    .unwrap_or(0);
  let used =
    usize::from(entries.get()) + width + usize::from(Gap::COLUMN.get());
  for flag in flags.shown() {
    pen.indent(entries)?;
    pen.plain(&flag.spelling)?;
    pen.pad_to(pen.surface().columns(&flag.spelling), width)?;
    pen.gap(Gap::COLUMN)?;
    // A flag's description is a column, not prose: it is fitted into
    // what the surface has left and says so when it did not fit, rather
    // than running off the edge the way `xi home status` did.
    pen.fitted(ComponentToken::AtProse, &flag.what, used)?;
    pen.newline()?;
  }
  flags.write_elision(pen, entries, Unit::Items)
}

fn write_usage(
  pen: &mut Pen<'_>,
  usage: &UsageBlock,
  indent: Indent,
) -> fmt::Result {
  pen.indent(indent)?;
  pen.plain(&format!("usage: {}", usage.synopsis))?;
  pen.newline()?;
  for line in xi_design_semantic::wrap(
    &usage.about,
    pen.surface().fitting(Measure::PROSE),
    indent,
    pen.surface().policy(),
  ) {
    pen.indent(indent)?;
    pen.plain(&line)?;
    pen.newline()?;
  }

  // Examples above the flag list, because that is the order a reader
  // needs them in: what to type first, which knobs exist second.
  if !usage.examples.is_empty() {
    pen.vertical(VerticalSpace::SECTION)?;
    pen.indent(indent)?;
    pen.plain("examples:")?;
    pen.newline()?;
    let entries = indent.nested();
    for example in &usage.examples {
      pen.indent(entries)?;
      pen.inked(
        xi_design_semantic::ComponentToken::AtInstallable,
        &example.command,
      )?;
      pen.newline()?;
      pen.indent(entries.nested())?;
      pen.glyph(xi_design_semantic::GlyphRole::Aside)?;
      pen.plain(&format!(" {}", example.what))?;
      pen.newline()?;
    }
  }

  for group in &usage.groups {
    pen.vertical(VerticalSpace::SECTION)?;
    write_flag_group(pen, group, indent)?;
  }
  if let Some(hidden) = &usage.hidden {
    write_elision(pen, hidden, indent, Unit::Items)?;
  }
  Ok(())
}

// -- ReplTurn -----------------------------------------------------------

fn write_repl_turn(
  pen: &mut Pen<'_>,
  turn: &ReplTurn,
  indent: Indent,
) -> fmt::Result {
  pen.indent(indent)?;
  pen.glyph(xi_design_semantic::GlyphRole::Transition)?;
  pen.plain(&format!(" {}", turn.input))?;
  pen.newline()?;
  let answer = indent.nested();
  match &turn.result {
    TurnResult::Value {
      type_name,
      rendered,
    } => {
      pen.indent(answer)?;
      // The type name as a word, so the classification survives having
      // colour stripped.
      pen.plain(&format!("{type_name}: {rendered}"))?;
      pen.newline()
    },
    TurnResult::Failed { summary } => {
      // At one indent rather than as a full report: a repl turn that
      // failed is one line of news, and a frame would push the next
      // prompt off the screen.
      pen.indent(answer)?;
      pen.glyph(xi_design_semantic::GlyphRole::OutcomeFailed)?;
      pen.plain(" ")?;
      pen.roled(xi_design_semantic::GlyphRole::OutcomeFailed, summary)?;
      pen.newline()
    },
  }
}
