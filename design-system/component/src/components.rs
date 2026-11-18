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
  InventoryItem,
  OutputKind,
  ReplTurn,
  ResolvedPlan,
  StepBoard,
  TurnResult,
  Unit,
  UsageBlock,
};

use crate::{
  elide::{Drawn, write_elision},
  primitives::write_tree_into,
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
    pen.plain(&format!(
      "{} ({} {})",
      group.name,
      group.count(),
      group.noun
    ))?;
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
      .filter(|item| item.has_facts())
      .map(|item| pen.surface().columns(&named(item)))
      .max()
      .unwrap_or(0);
    for item in drawn.shown() {
      pen.indent(members)?;
      let name = named(item);
      pen.plain(&name)?;
      if item.has_facts() {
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

/// An item's name, with its version where it has one.
///
/// The one place the two are joined, which is the whole point: three call
/// sites spelled this, and `xi_core::nix_value::render_entry` existed to
/// hold the fourth.
///
/// The parentheses are the last delimiter in this function that is not a
/// row, and they are here rather than at a call site so there is exactly
/// one of them to replace. What they are waiting on is a token for a
/// version: a version is a fact with no row of its own today, and giving
/// it one is an intention decision rather than a rename. Bead xi-hxja,
/// which also covers the name itself and the group header.
fn named(item: &InventoryItem) -> String {
  item.version.as_deref().map_or_else(
    || item.name.clone(),
    |version| format!("{} ({version})", item.name),
  )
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
  /// Prose about it.
  Prose(&'a str),
}

/// Every fact an item has, in the order a reader meets them.
///
/// Flags first, because they are about *this* item and a reader scanning
/// for the default one is scanning that column. Then the kind, then the
/// prose, which is the only one of the four that can be any length.
fn facts_of(item: &InventoryItem) -> Vec<Fact<'_>> {
  let mut facts = Vec::with_capacity(4);
  if item.default {
    facts.push(Fact::Default);
  }
  if item.dirty {
    facts.push(Fact::Dirty);
  }
  if let Some(of) = item.kind {
    facts.push(Fact::Kind(of));
  }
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
      // Last by construction, so nothing is measured after it.
      Fact::Prose(prose) => {
        pen.fitted(ComponentToken::AtProse, prose, used)?;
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
