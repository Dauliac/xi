//! The `Renderer` trait, and `Plain`, its reference implementation.
//!
//! # The trait, and why it is shaped this way
//!
//! There is exactly one required method. A renderer receives a [`View`]
//! and writes into a [`core::fmt::Write`], so rendering needs no terminal,
//! no stream, no environment variable and no global. A unit test anywhere
//! in the workspace can build a model and assert on bytes.
//!
//! The trait is object-safe on purpose: the composition root picks one
//! implementation at run time, after the capability cascade has resolved
//! the tier, the colour decision and the stream, and hands it down as a
//! `&dyn Renderer`.

use core::fmt;

use crate::views::View;

/// Turns a view model into bytes.
///
/// Four implementations are expected: `Line` and `Tui` in
/// `xi-design-component`, `Json` in `xi-design-component`, and [`Plain`] here.
/// Adding a fifth touches no consumer.
pub trait Renderer {
  /// Render `view` into `out`.
  ///
  /// # Errors
  ///
  /// Propagates whatever `out` returns. Writing into a [`String`] cannot
  /// fail, which is what makes [`Renderer::render_to_string`] infallible.
  fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result;

  /// Render `view` into a fresh [`String`].
  ///
  /// Provided rather than required, so an implementation only ever writes
  /// the one method.
  fn render_to_string(&self, view: &View) -> String {
    let mut out = String::new();
    let _ = self.render(view, &mut out);
    out
  }
}

#[cfg(feature = "plain")]
mod reference {
  use core::fmt;

  use super::Renderer;
  use crate::{
    components::{
      ConfigLocation,
      Envelope,
      FlagGroup,
      HealthCheck,
      HostBoard,
      Inventory,
      InventoryItem,
      ReplTurn,
      ResolvedPlan,
      StepBoard,
      TurnResult,
      UsageBlock,
    },
    failure::{Failure, OutputSegment, VerbatimOutput},
    location::Location,
    primitives::{
      Bar,
      Beneath,
      Change,
      DependencyGraph,
      Diff,
      Frame,
      Gutter,
      KeyVal,
      StatusList,
      Summary,
      Tree,
      TreeNode,
    },
    semantics::{
      ByteSize,
      Elision,
      Note,
      Origin,
      Outcome,
      Remedies,
      Rung,
      Timing,
      Value,
    },
    views::{Block, Board, Body, Report, View},
  };

  /// The reference, or conformance, renderer.
  ///
  /// **Zero dependencies, pure [`core::fmt`], ASCII only, byte-identical
  /// for fixed input.** It exists so the [`Renderer`] trait has a
  /// conformance implementation, and so any consumer anywhere in the
  /// workspace can unit-test its output without a terminal. It consults
  /// nothing: not `isatty`, not `TERM`, not `NO_COLOR`, not a width.
  ///
  /// The *styled* renderers (`Line`, `Tui`) and the machine target
  /// (`Json`) live in `xi-design-component`, below the facade, where a colour
  /// crate is allowed. `Plain` lives here only because it needs nothing,
  /// which is the condition the facade's manifest rule actually checks. It
  /// sits behind the default-on `plain` feature so moving it later is a
  /// feature flip rather than a refactor.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
  pub struct Plain {
    header: bool,
  }

  impl Plain {
    /// A renderer that prefixes each view with its name.
    ///
    /// The header is what makes a snapshot self-identifying, and it is
    /// also the assertion that views are named rather than described.
    #[must_use]
    pub const fn new() -> Self {
      Self { header: true }
    }

    /// A renderer that emits the body alone.
    ///
    /// Use this where the bytes are the product rather than the
    /// evidence, as `machine.json` is.
    #[must_use]
    pub const fn bare() -> Self {
      Self { header: false }
    }
  }

  impl Renderer for Plain {
    fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
      if self.header {
        match &view.variant {
          Some(variant) => writeln!(out, "view: {} ({variant})", view.name)?,
          None => writeln!(out, "view: {}", view.name)?,
        }
      }
      match &view.body {
        Body::Report(report) => write_report(out, report),
        Body::Board(board) => write_board(out, board),
        Body::Failure(failure) => write_failure(out, failure),
      }
    }
  }

  fn write_report(out: &mut dyn fmt::Write, report: &Report) -> fmt::Result {
    if let Some(subject) = &report.subject {
      writeln!(out, "subject: {} {}", subject.kind.word(), subject.name)?;
    }
    for block in &report.blocks {
      write_block(out, block, 2)?;
    }
    write_notes(out, &report.notes, 0)?;
    write_remedies(out, &report.all_remedies(), 0)
  }

  /// The cause, then everything that is context for it.
  ///
  /// The order is the requirement. Nix puts a median of 8 lines of trace
  /// in front of the cause and leaves it on the last line in 15 of 39
  /// captures; here the summary is written before anything else can be,
  /// and it is written exactly once, from the one field that holds it.
  fn write_failure(out: &mut dyn fmt::Write, failure: &Failure) -> fmt::Result {
    writeln!(out, "{}: {}", Outcome::Fail.word(), failure.summary())?;
    writeln!(
      out,
      "  in: {} ({})",
      failure.layer().word(),
      failure.kind().word()
    )?;

    // The site is a frame and is drawn as one, so the place the
    // headline points at and the source under it cannot drift apart.
    if let Some(site) = failure.site() {
      write_frame(out, site, 2)?;
    }

    for frame in failure.frames().shown() {
      write_frame(out, frame, 2)?;
    }
    if let Some(elision) = failure.frames().elided() {
      write_elision(out, elision, 2)?;
    }

    if let Some(context) = failure.context() {
      writeln!(out, "  = derivation: {}", context.derivation().spelled())?;
      if let Some(phase) = context.phase() {
        writeln!(out, "  = phase: {phase}")?;
      }
      writeln!(out, "  = origin: {}", show_origin(context.origin()))?;
      if let Some(timing) = context.timing() {
        writeln!(out, "  = ran: {}", show_duration(timing))?;
      }
    }

    if let Some(output) = failure.output() {
      write_output(out, output)?;
    }

    write_remedies(out, &failure.remedies(), 0)
  }

  fn write_output(
    out: &mut dyn fmt::Write,
    output: &VerbatimOutput,
  ) -> fmt::Result {
    writeln!(
      out,
      "  output: {} ({} of {} lines)",
      output.producer(),
      output.shown(),
      output.total()
    )?;
    for segment in output.segments() {
      match segment {
        OutputSegment::Kept(lines) => {
          for line in lines {
            writeln!(out, "  {:>4} | {}", line.number, line.text)?;
          }
        },
        OutputSegment::Gap(elision) => write_elision(out, elision, 2)?,
      }
    }
    Ok(())
  }

  fn write_board(out: &mut dyn fmt::Write, board: &Board) -> fmt::Result {
    for band in &board.bands {
      writeln!(out, "band: {}", band.label)?;
      for block in &band.blocks {
        write_block(out, block, 2)?;
      }
    }
    Ok(())
  }

  fn write_notes(
    out: &mut dyn fmt::Write,
    notes: &[Note],
    indent: usize,
  ) -> fmt::Result {
    for note in notes {
      writeln!(out, "{:indent$}{}: {}", "", note.outcome.word(), note.text)?;
    }
    Ok(())
  }

  fn write_remedies(
    out: &mut dyn fmt::Write,
    remedies: &Remedies,
    indent: usize,
  ) -> fmt::Result {
    for remedy in remedies.entries() {
      write!(
        out,
        "{:indent$}remedy: `{}` -- {}",
        "", remedy.command, remedy.what
      )?;
      match &remedy.applicability {
        crate::semantics::Applicability::Always => writeln!(out)?,
        crate::semantics::Applicability::When(cond) => {
          writeln!(out, " (when {cond})")?;
        },
        // The badge is the operator's copy of the permission: this is
        // the one xi would have applied for them.
        crate::semantics::Applicability::Machine => {
          writeln!(out, " [machine-applicable]")?;
        },
      }
    }
    Ok(())
  }

  fn write_block(
    out: &mut dyn fmt::Write,
    block: &Block,
    indent: usize,
  ) -> fmt::Result {
    match block {
      Block::Frame(frame) => write_frame(out, frame, indent),
      Block::Tree(tree) => write_tree(out, tree, indent),
      Block::StatusList(list) => write_status_list(out, list, indent),
      Block::Bar(bar) => write_bar(out, bar, indent),
      Block::KeyVal(kv) => write_keyval(out, kv, indent),
      Block::Summary(summary) => write_summary(out, summary, indent),
      Block::HealthCheck(hc) => write_health(out, hc, indent),
      Block::Inventory(inv) => write_inventory(out, inv, indent),
      Block::ResolvedPlan(plan) => write_plan(out, plan, indent),
      Block::ConfigLocation(loc) => write_config_location(out, loc, indent),
      Block::StepBoard(board) => write_step_board(out, board, indent),
      Block::HostBoard(board) => write_host_board(out, board, indent),
      Block::Usage(usage) => write_usage(out, usage, indent),
      Block::ReplTurn(turn) => write_repl_turn(out, turn, indent),
      Block::Envelope(envelope) => write_envelope(out, envelope, indent),
      Block::DependencyGraph(graph) => {
        write_dependency_graph(out, graph, indent)
      },
      Block::Diff(diff) => write_diff(out, diff, indent),
    }
  }

  /// A dependency graph, as plain text.
  ///
  /// No glyph and no seam: `Plain` is the renderer for a reader that is
  /// not a terminal, so a node's state arrives as the word
  /// `RowState::word` already spells rather than as the mark
  /// `xi-design-component` draws. Both renderers read the same model,
  /// which is the property that makes the two surfaces comparable.
  fn write_dependency_graph(
    out: &mut dyn fmt::Write,
    graph: &DependencyGraph,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}graph:", "")?;
    for node in graph.nodes.shown() {
      let w = indent + 2 + usize::from(node.depth) * 2;
      write!(out, "{:w$}{} {}", "", node.state.word(), node.name)?;
      if let Some(rev) = node.rev.as_ref() {
        write!(out, " {rev}")?;
      }
      if node.dirty {
        write!(out, " [dirty]")?;
      }
      if let Some(elapsed) = node.elapsed {
        write!(out, " {}", show_duration(Timing::Measured(elapsed)))?;
      }
      if let Some(predicted) = node.predicted {
        write!(out, " {}", show_duration(Timing::Predicted(predicted)))?;
      }
      writeln!(out)?;
    }
    if let Some(elision) = graph.nodes.elided() {
      write_elision(out, elision, indent + 2)?;
    }
    write_summary(out, &graph.summary, indent + 2)?;
    writeln!(
      out,
      "{:w$}transfers: {} pulled, {} pushed",
      "",
      graph.transfers.pull,
      graph.transfers.push,
      w = indent + 2
    )
  }

  /// A diff, as plain text.
  ///
  /// The marks are words here rather than glyphs, for the reason every other
  /// arm in this renderer spells a state out: `Plain` is read by something
  /// that is not a terminal, and `+`/`-`/`~` is a convention a person has
  /// learned rather than a label a parser can rely on.
  ///
  /// The transition is drawn when both sides exist, which is the row's
  /// business and not the mode's. See [`DiffRow`] for why one `value` field
  /// could not express it.
  fn write_diff(
    out: &mut dyn fmt::Write,
    diff: &Diff,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}diff:", "")?;
    for row in diff.rows.shown() {
      let w = indent + 2;
      write!(out, "{:w$}{} {}", "", word_of(row.change), row.name)?;
      match (row.before.as_deref(), row.after.as_deref()) {
        (Some(before), Some(after)) => write!(out, " {before} -> {after}")?,
        (Some(only), None) | (None, Some(only)) => write!(out, " {only}")?,
        (None, None) => {},
      }
      writeln!(out)?;
    }
    if let Some(elision) = diff.rows.elided() {
      write_elision(out, elision, indent + 2)?;
    }
    Ok(())
  }

  /// What happened to a row, as the one word for it.
  ///
  /// Exhaustive and wildcard-free, so a fifth change has to be named here
  /// before it can reach a reader.
  const fn word_of(change: Change) -> &'static str {
    match change {
      Change::Added => "added",
      Change::Removed => "removed",
      Change::Changed => "changed",
      Change::Context => "same",
    }
  }

  fn write_elision(
    out: &mut dyn fmt::Write,
    elision: &Elision,
    indent: usize,
  ) -> fmt::Result {
    writeln!(
      out,
      "{:indent$}... {} more ({})",
      "",
      elision.omitted(),
      elision.reason().describe()
    )
  }

  fn show_location(location: &Location) -> String {
    let base = location.path().spelled();
    location.column().map_or_else(
      || format!("{base}:{}", location.line()),
      |column| format!("{base}:{}:{column}", location.line()),
    )
  }

  fn show_duration(timing: Timing) -> String {
    let d = timing.duration();
    let tilde = if timing.is_predicted() { "~" } else { "" };
    format!("{tilde}{}.{:03}s", d.as_secs(), d.subsec_millis())
  }

  fn show_origin(origin: &Origin) -> String {
    match origin {
      Origin::Local => "local".to_owned(),
      Origin::Remote(machine) => format!("@{machine}"),
    }
  }

  fn show_rung(rung: &Rung) -> String {
    rung.source.as_ref().map_or_else(
      || rung.name.clone(),
      |source| format!("{} ({source})", rung.name),
    )
  }

  /// What goes between two names in a [`Value::List`].
  ///
  /// Spacing included in the constant, for the reason
  /// `xi-design-semantic`'s `Qualifier::RULE` gives about the ` :: `
  /// rule: a separator whose padding the caller decides is a separator
  /// that aligns differently in two columns.
  ///
  /// # Why this is a second copy, and why that is not an oversight
  ///
  /// `xi-design-component` writes the same two characters, as
  /// `LIST_RULE` in its `primitives.rs`. The right home for one copy is
  /// `xi-design-semantic`, beside `Qualifier`, where every other
  /// separator in this workspace lives - and this crate may not name
  /// that one, because the dependency runs the other way. So the
  /// facade's renderer cannot read a separator out of the design
  /// system; it can only agree with it.
  ///
  /// That is already true of `Value::Count`, whose `{n} {unit}` is
  /// spelled here and as `Tally::spelled` there, and of the whole of
  /// `write_inventory`.
  ///
  /// This paragraph said the drift was "caught rather than prevented,
  /// by `design-system/component/tests/bdd_corpus_surfaces.rs`", and a
  /// verifier measured that and it is false. That file names `Plain`
  /// nowhere and renders only through `Line`, so it cannot compare the
  /// two spellings. Nothing else can either: the one harness that does
  /// render one view model through both,
  /// `design-system/component/tests/bdd_inventory_fact_parity.rs`, is
  /// scoped to `InventoryItem` and draws no key/value row at all.
  /// Changing the sibling copy to a different separator left the
  /// workspace's pass count unmoved, because every scenario in
  /// `crates/xi-view/tests/bdd_value_list.rs` draws through `Plain` and
  /// no test renders a [`Value::List`] through `Line`.
  ///
  /// So the duplicate is RECORDED and not caught. Recorded here so the
  /// next edit knows there is a sibling to move with it, and knows that
  /// no test will say so if it forgets.
  const LIST_RULE: &str = ", ";

  fn show_value(value: &Value) -> String {
    match value {
      Value::Text(text) => text.clone(),
      // Joined by the renderer, which is the point of the variant: the
      // consumer handed over names and not a sentence. `xi search` is
      // the surface this reaches - it draws through `Plain::bare` - so
      // dropping the list here would have deleted the package column
      // from the only output an operator gets. See bd:xi-xoz7 for why
      // that is a live hazard rather than a hypothetical one.
      Value::List(items) => items.join(LIST_RULE),
      Value::Count { n, unit } => format!("{n} {unit}"),
      // Delegated, and this is the one spelling in this file that is
      // NOT a sibling of the component tier's. `show_duration` above
      // and `LIST_RULE` below are both deliberate duplicates, because a
      // duration's precision and a separator's padding are styling and
      // the two renderers are allowed to differ. Which RUNG a size
      // lands on is not styling: `12.0 GiB` through one renderer and
      // `12884901888 B` through the other are two answers to one
      // question. The facade owns it; both renderers ask.
      Value::Size(bytes) => ByteSize::of(*bytes).spelled(),
      // The name, verbatim. A reader of `Plain` gets no ink, so this is
      // the renderer where the shadow vocabulary has to carry itself -
      // and it does, because the value IS the name and the surrounding
      // sentence belongs to the row that placed it. Nothing numeric is
      // reachable from here, which is the variant's whole argument.
      Value::Shadow(name) => name.clone(),
      Value::Absent(absence) => format!("absent -- {}", absence.because),
      Value::State { outcome, text } => format!("{text} ({})", outcome.word()),
      Value::Path(path) => path.spelled(),
      Value::Origin(origin) => show_origin(origin),
    }
  }

  fn write_frame(
    out: &mut dyn fmt::Write,
    frame: &Frame,
    indent: usize,
  ) -> fmt::Result {
    // Every mark comes from `Gutter`. A literal typed here is a fourth
    // copy of the grammar, and the three that existed had already
    // drifted into two spellings of the `:::` row.
    let location = Gutter::Location.mark();
    let beneath = Gutter::Beneath.mark();
    let body = Gutter::Body.mark();
    let note = Gutter::Note.mark();

    writeln!(
      out,
      "{:indent$}{location} {}",
      "",
      show_location(frame.location())
    )?;
    for row in frame.beneath() {
      writeln!(out, "{:indent$}{beneath} {}", "", show_beneath(row))?;
    }
    for line in frame.lines().shown() {
      writeln!(out, "{:indent$}{:>4} {body} {}", "", line.number, line.text)?;
    }
    if let Some(elision) = frame.lines().elided() {
      write_elision(out, elision, indent)?;
    }
    if let Some(span) = frame.span() {
      let caret = "^".repeat(span.width.max(1));
      writeln!(
        out,
        "{:indent$}     {body} {:>start$}{caret} {}",
        "",
        "",
        span.message,
        start = span.start
      )?;
    }
    for text in frame.notes() {
      writeln!(out, "{:indent$}{note} {text}", "")?;
    }
    Ok(())
  }

  /// One `:::` row, whichever of the three facts it carries.
  fn show_beneath(row: &Beneath) -> String {
    match row {
      Beneath::Store(path) => path.spelled(),
      Beneath::Source(location) => show_location(location),
      Beneath::Rung(rung) => show_rung(rung),
    }
  }

  fn write_tree(
    out: &mut dyn fmt::Write,
    tree: &Tree,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}tree:", "")?;
    write_tree_node(out, &tree.root, indent + 2)
  }

  fn write_tree_node(
    out: &mut dyn fmt::Write,
    node: &TreeNode,
    indent: usize,
  ) -> fmt::Result {
    write!(out, "{:indent$}{} {}", "", node.state.word(), node.label)?;
    if let Some(origin) = &node.origin {
      write!(out, " [{}]", show_origin(origin))?;
    }
    if let Some(timing) = node.timing {
      write!(out, " {}", show_duration(timing))?;
    }
    writeln!(out)?;
    for child in node.children.shown() {
      write_tree_node(out, child, indent + 2)?;
    }
    if let Some(elision) = node.children.elided() {
      write_elision(out, elision, indent + 2)?;
    }
    Ok(())
  }

  fn write_status_list(
    out: &mut dyn fmt::Write,
    list: &StatusList,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}status:", "")?;
    for row in list.rows() {
      write!(
        out,
        "{:w$}{} {}",
        "",
        row.state.word(),
        row.name,
        w = indent + 2
      )?;
      if let Some(timing) = row.timing {
        write!(out, " {}", show_duration(timing))?;
      }
      if let Some(note) = &row.note {
        write!(out, " -- {note}")?;
      }
      writeln!(out)?;
    }
    if let Some(elision) = list.elided() {
      write_elision(out, elision, indent + 2)?;
    }
    Ok(())
  }

  const BAR_CELLS: usize = 10;

  fn write_bar(
    out: &mut dyn fmt::Write,
    bar: &Bar,
    indent: usize,
  ) -> fmt::Result {
    match bar {
      Bar::Determinate(b) => {
        let filled = b.filled_cells(BAR_CELLS);
        let fill = "#".repeat(filled);
        let rest = ".".repeat(BAR_CELLS - filled);
        writeln!(
          out,
          "{:indent$}bar: {}/{} {} [{fill}{rest}]",
          "",
          b.done(),
          b.total(),
          b.unit().word()
        )
      },
      Bar::Indeterminate(b) => {
        writeln!(
          out,
          "{:indent$}bar: {} {}, total not reported [indeterminate]",
          "",
          b.done(),
          b.unit().word()
        )
      },
    }
  }

  fn write_keyval(
    out: &mut dyn fmt::Write,
    kv: &KeyVal,
    indent: usize,
  ) -> fmt::Result {
    let width = kv.key_width();
    for row in kv.rows() {
      let key_len = row.key.chars().count();
      let pad = width.saturating_sub(key_len) + 1;
      writeln!(
        out,
        "{:indent$}{}:{:pad$}{}",
        "",
        row.key,
        "",
        show_value(&row.value)
      )?;
    }
    Ok(())
  }

  fn write_summary(
    out: &mut dyn fmt::Write,
    summary: &Summary,
    indent: usize,
  ) -> fmt::Result {
    let line = summary
      .tallies()
      .iter()
      .map(|t| format!("{} {}", t.n, t.label))
      .collect::<Vec<_>>()
      .join(", ");
    writeln!(out, "{:indent$}summary: {line}", "")
  }

  fn write_health(
    out: &mut dyn fmt::Write,
    health: &HealthCheck,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}health:", "")?;
    for finding in health.findings() {
      writeln!(
        out,
        "{:w$}{} {}: {}",
        "",
        finding.outcome.word(),
        finding.check,
        finding.title,
        w = indent + 2
      )?;
      for instance in finding.instances.shown() {
        writeln!(out, "{:w$}- {instance}", "", w = indent + 4)?;
      }
      if let Some(elision) = finding.instances.elided() {
        write_elision(out, elision, indent + 4)?;
      }
      // The finding owns its remedy; the *report* prints it, once, worst
      // finding first, via `Report::all_remedies`. Printing it here as
      // well is how the capture ended up with `xi update` seven times.
    }
    write_summary(out, health.summary(), indent)
  }

  /// Everything one inventory row says beside its name, in the order a
  /// reader meets it.
  ///
  /// Bead xi-xoz7, and the half of it this file owes. There are two
  /// inventory renderers. The component tier's draws every field an item
  /// has; this one drew `- {name}` and optionally ` -- {description}`,
  /// and silently dropped `version`, `kind`, `default`, `dirty` and
  /// `facts`. This one is the one production reaches: `Plain::bare()`
  /// appears thirty times in the workspace and `Line::on` appears in one
  /// file that never names an inventory.
  ///
  /// The consequence was not a cosmetic gap. It was a VETO on a model
  /// fix: `xi_nixos::info_view::describe` and `xi_vm::list_view::view`
  /// each held several facts, each had `InventoryItem::facts` to put
  /// them in, and each kept joining them into `description` with a
  /// hand-typed `" - "` because moving them would have deleted them from
  /// the only rendering an operator gets. Three doc comments said so and
  /// `design-system/component/tests/bdd_inventory_fact_parity.rs`
  /// executed it. That file is deleted with this change, which is what
  /// its own instructions asked for.
  ///
  /// The order is the component tier's `facts_of`, deliberately and not
  /// coincidentally: flags, then the kind, then the stated facts, then
  /// the prose. Two renderers that agreed about WHICH facts a row has
  /// and disagreed about the order a reader meets them in would be
  /// harder to compare than two that disagreed about everything.
  ///
  /// What this does NOT copy is the component tier's separator rule.
  /// There, two flags are one column of flags and take a gap while every
  /// other pair takes the qualifier rule; here every fact takes ` -- `,
  /// which is this renderer's one qualifier spelling. A reader of plain
  /// text has no column to see, so a gap would read as a missing
  /// separator rather than as a grouping.
  fn facts_of(item: &InventoryItem) -> Vec<String> {
    let mut facts = Vec::with_capacity(item.facts.len() + 3);
    if item.default {
      facts.push("default".to_owned());
    }
    if item.dirty {
      facts.push("dirty".to_owned());
    }
    if let Some(of) = item.kind {
      facts.push(of.word().to_owned());
    }
    facts.extend(item.facts.iter().map(show_value));
    if let Some(prose) = item.description.as_deref() {
      facts.push(prose.to_owned());
    }
    facts
  }

  fn write_inventory(
    out: &mut dyn fmt::Write,
    inventory: &Inventory,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}inventory:", "")?;
    if inventory.groups.is_empty() {
      writeln!(out, "{:w$}(no groups declared)", "", w = indent + 2)?;
    }
    for group in &inventory.groups {
      write!(
        out,
        "{:w$}{} ({} {})",
        "",
        group.name,
        group.count(),
        group.noun,
        w = indent + 2
      )?;
      if group.count() == 0 {
        write!(out, " -- empty")?;
      }
      writeln!(out)?;
      for item in group.members.shown() {
        write!(out, "{:w$}- {}", "", item.name, w = indent + 4)?;
        // Inside the name run, exactly where the component tier draws
        // it: a version is a fact about the thing the name identifies,
        // not a column of its own.
        if let Some(version) = item.version.as_deref() {
          write!(out, " ({version})")?;
        }
        for fact in facts_of(item) {
          write!(out, " -- {fact}")?;
        }
        writeln!(out)?;
      }
      if let Some(elision) = group.members.elided() {
        write_elision(out, elision, indent + 4)?;
      }
    }
    if let Some(hidden) = &inventory.hidden {
      writeln!(
        out,
        "{:w$}... {} group(s) hidden ({})",
        "",
        hidden.omitted(),
        hidden.reason().describe(),
        w = indent + 2
      )?;
    }
    Ok(())
  }

  fn write_plan(
    out: &mut dyn fmt::Write,
    plan: &ResolvedPlan,
    indent: usize,
  ) -> fmt::Result {
    writeln!(
      out,
      "{:indent$}verdict: {} ({})",
      "",
      plan.verdict.statement(),
      plan.verdict.outcome().word()
    )?;
    let width = plan
      .rows
      .iter()
      .map(|r| r.key.chars().count())
      .max()
      .unwrap_or(0);
    for row in &plan.rows {
      let pad = width.saturating_sub(row.key.chars().count()) + 1;
      writeln!(
        out,
        "{:w$}{}:{:pad$}{} [from {}]",
        "",
        row.key,
        "",
        row.value.as_str(),
        show_rung(&row.rung),
        w = indent + 2
      )?;
    }
    Ok(())
  }

  fn write_config_location(
    out: &mut dyn fmt::Write,
    location: &ConfigLocation,
    indent: usize,
  ) -> fmt::Result {
    // The gutter a `Frame` uses, carrying a rung where a frame would
    // carry a store path. That is the property no primitive has, and
    // reusing the grammar is what makes it read as the same kind of
    // statement: "this is where it came from". This renderer spelled it
    // `[from ...]` and `shadowing:` while `xi-design-component` spelled it with
    // the gutter, so one component had two shapes depending on which
    // surface drew it.
    writeln!(out, "{:indent$}{} = {}", "", location.key, location.value)?;
    writeln!(
      out,
      "{:indent$}{} {}",
      "",
      Gutter::Location.mark(),
      show_rung(&location.rung)
    )?;
    if let Some(shadowed) = &location.shadowed {
      writeln!(
        out,
        "{:indent$}{} shadowing {}",
        "",
        Gutter::Beneath.mark(),
        show_rung(shadowed)
      )?;
    }
    Ok(())
  }

  fn write_step_board(
    out: &mut dyn fmt::Write,
    board: &StepBoard,
    indent: usize,
  ) -> fmt::Result {
    let progress = board.progress();
    writeln!(
      out,
      "{:indent$}steps: {} of {}",
      "", progress.done, progress.total
    )?;
    for step in &board.steps {
      writeln!(
        out,
        "{:w$}{} {}",
        "",
        step.state.word(),
        step.name,
        w = indent + 2
      )?;
      if let Some(tree) = &step.expands {
        write_tree(out, tree, indent + 4)?;
      }
    }
    Ok(())
  }

  fn write_flag_group(
    out: &mut dyn fmt::Write,
    group: &FlagGroup,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}{}:", "", group.label)?;
    let width = group
      .flags
      .shown()
      .iter()
      .map(|f| f.spelling.chars().count())
      .max()
      .unwrap_or(0);
    for flag in group.flags.shown() {
      let pad = width.saturating_sub(flag.spelling.chars().count()) + 2;
      write!(
        out,
        "{:w$}{}{:pad$}{}",
        "",
        flag.spelling,
        "",
        flag.what,
        w = indent + 2
      )?;
      // One pair of parentheses per *kind* of annotation, not per value.
      // `env` is a cascade read left to right, so its variables are
      // comma-joined inside their own group; putting all three kinds in
      // one group would read `env: A, B, default: C` and leave a reader
      // guessing which comma separated which fact.
      //
      // Parentheses and not brackets, because that is this renderer's
      // idiom throughout - `(no groups declared)`, `(no checks run)` -
      // and because the delimiter is the renderer's to choose. `Line`
      // draws a delimited label from the one character table, which
      // makes it a chevron, and the man page writes a bracket. Three
      // spellings of one label is the correct number, as long as no
      // *consumer* picks any of them.
      if !flag.env.is_empty() {
        write!(out, " (env: {})", flag.env.join(", "))?;
      }
      if let Some(default) = &flag.default {
        write!(out, " (default: {default})")?;
      }
      if flag.required {
        write!(out, " (required)")?;
      }
      writeln!(out)?;
    }
    if let Some(elision) = group.flags.elided() {
      write_elision(out, elision, indent + 2)?;
    }
    Ok(())
  }

  /// One row per host, both phases as columns, the target stated once.
  fn write_host_board(
    out: &mut dyn fmt::Write,
    board: &HostBoard,
    indent: usize,
  ) -> fmt::Result {
    writeln!(
      out,
      "{:indent$}target: {} ({} of {} arrived)",
      "",
      board.target,
      board.arrived(),
      board.hosts.len()
    )?;
    for host in &board.hosts {
      write!(
        out,
        "{:w$}{}: copy {} | activate {} | {}",
        "",
        host.host,
        host.copy.word(),
        host.activate.word(),
        host.generation,
        w = indent + 2
      )?;
      // Progress, not a final value: a count only appears while the
      // restart is still moving.
      if let Some(units) = host.units {
        write!(out, " | restarting {} of {}", units.done(), units.total())?;
      }
      // The reason rides on the row, so a reader never matches a note
      // back to a host.
      if let Some(reason) = &host.reason {
        write!(out, " | {reason}")?;
      }
      writeln!(out)?;
    }
    Ok(())
  }

  fn write_usage(
    out: &mut dyn fmt::Write,
    usage: &UsageBlock,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}usage: {}", "", usage.synopsis)?;
    writeln!(out, "{:indent$}about: {}", "", usage.about)?;
    if !usage.examples.is_empty() {
      writeln!(out, "{:indent$}examples:", "")?;
      for example in &usage.examples {
        writeln!(
          out,
          "{:w$}{} -- {}",
          "",
          example.command,
          example.what,
          w = indent + 2
        )?;
      }
    }
    for group in &usage.groups {
      write_flag_group(out, group, indent)?;
    }
    if let Some(hidden) = &usage.hidden {
      write_elision(out, hidden, indent)?;
    }
    Ok(())
  }

  fn write_repl_turn(
    out: &mut dyn fmt::Write,
    turn: &ReplTurn,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}> {}", "", turn.input)?;
    match &turn.result {
      TurnResult::Value {
        type_name,
        rendered,
      } => writeln!(out, "{:w$}{type_name}: {rendered}", "", w = indent + 2),
      TurnResult::Failed { summary } => {
        writeln!(out, "{:w$}failed: {summary}", "", w = indent + 2)
      },
    }
  }

  fn write_envelope(
    out: &mut dyn fmt::Write,
    envelope: &Envelope,
    indent: usize,
  ) -> fmt::Result {
    writeln!(out, "{:indent$}schema: {}", "", envelope.schema)?;
    writeln!(out, "{:indent$}command: {}", "", envelope.command)?;
    // The whole envelope, in wire order, from the model rather than
    // reassembled here: `machine.json` is the Envelope component and
    // nothing else, so the component's members are the whole view.
    writeln!(out, "{:indent$}{}", "", envelope.to_json())
  }
}

#[cfg(feature = "plain")] pub use reference::Plain;
