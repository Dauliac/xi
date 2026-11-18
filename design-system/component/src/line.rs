//! `Line`: the renderer an operator actually reads, and the split that
//! proves the inventories are closed.
//!
//! # The seventeen blocks are six plus eight plus two plus one
//!
//! [`Drawable`] is the union of [`Primitive`], [`Component`], the two
//! surfaces that stream and a diff, and
//! [`Drawable::of`] is a `match` over every [`Block`] variant with no
//! wildcard arm. So "the layout primitives are six and the components
//! are eight" is not a sentence in a document; it is a total function
//! whose codomains have six, eight and one-apiece inhabitants, and an
//! eighteenth block would fail to compile here.

use core::fmt;

use xi_design_semantic::{Gap, Indent, Measure, VerticalSpace};
use xi_view::{
  Applicability,
  Block,
  Board,
  Body,
  BuildContext,
  DependencyGraph,
  Diff,
  Failure,
  HostBoard,
  Note,
  Outcome,
  OutputSegment,
  Remedies,
  Renderer,
  Report,
  Subject,
  Unit,
  VerbatimOutput,
  View,
};

use crate::{
  components::{Component, write_host_board},
  elide,
  graph::dependency_graph,
  primitives::Primitive,
  surface::{Pen, Surface, role_of, show_origin, show_path, show_timing},
};

/// One drawable part of a view: a primitive, a component, or a board.
///
/// Named `Drawable` rather than `Part` because
/// [`xi_design_semantic::Part`](xi_design_semantic::Part) already owns that
/// word for a piece of a molecule. Two unrelated public types called `Part`,
/// both reachable from a consumer that imports both crates, is the
/// two-vocabulary problem this change exists to end, in miniature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawable<'a> {
  /// One of the six.
  Primitive(Primitive<'a>),
  /// One of the eight.
  Component(Component<'a>),
  /// A deploy's host board.
  ///
  /// Neither a primitive nor a component, and deliberately so. The
  /// eight components are the inventory for the surfaces that do *not*
  /// stream (`xi-output-components`: "Eight components carry the
  /// surfaces that do not stream"), and `deploy.tty` streams. Filing a
  /// host board as a ninth component would falsify that count and the
  /// test that holds it; filing it as a primitive would claim it is one
  /// of the six, which it is not either.
  HostBoard(&'a HostBoard),
  /// One frame of a build's dependency graph.
  ///
  /// Beside the board and apart from the eight for the same reason: a
  /// graph is what an operator watches *while* the build runs. The view it
  /// belongs to redraws, which is the one thing the eight state and
  /// reference surfaces never do.
  DependencyGraph(&'a DependencyGraph),
  /// What changed between two of something.
  ///
  /// Apart from the eight for a different reason than the two above: a diff
  /// neither streams nor settles into one of the eight state and reference
  /// surfaces. It is a comparison, produced on demand, and `xi develop` and
  /// `xi diff` both ask for one. Counting it as a ninth component would
  /// falsify the sentence the eight are the inventory for.
  Diff(&'a Diff),
}

impl<'a> Drawable<'a> {
  /// Classify a block.
  ///
  /// Exhaustive and wildcard-free, which is what makes the arithmetic
  /// checkable: seventeen variants in, six primitives, eight
  /// components, one board, one graph and one diff out.
  #[must_use]
  pub const fn of(block: &'a Block) -> Self {
    match block {
      Block::Frame(frame) => Self::Primitive(Primitive::Frame(frame)),
      Block::Tree(tree) => Self::Primitive(Primitive::Tree(tree)),
      Block::StatusList(list) => Self::Primitive(Primitive::StatusList(list)),
      Block::Bar(bar) => Self::Primitive(Primitive::Bar(bar)),
      Block::KeyVal(kv) => Self::Primitive(Primitive::KeyVal(kv)),
      Block::Summary(summary) => Self::Primitive(Primitive::Summary(summary)),
      Block::HealthCheck(health) => {
        Self::Component(Component::HealthCheck(health))
      },
      Block::Inventory(inventory) => {
        Self::Component(Component::Inventory(inventory))
      },
      Block::ResolvedPlan(plan) => {
        Self::Component(Component::ResolvedPlan(plan))
      },
      Block::ConfigLocation(location) => {
        Self::Component(Component::ConfigLocation(location))
      },
      Block::StepBoard(board) => Self::Component(Component::StepBoard(board)),
      Block::Usage(usage) => Self::Component(Component::Usage(usage)),
      Block::ReplTurn(turn) => Self::Component(Component::ReplTurn(turn)),
      Block::Envelope(envelope) => {
        Self::Component(Component::Envelope(envelope))
      },
      Block::HostBoard(board) => Self::HostBoard(board),
      Block::DependencyGraph(graph) => Self::DependencyGraph(graph),
      Block::Diff(diff) => Self::Diff(diff),
    }
  }

  /// The part's name, as the specification spells it.
  #[must_use]
  pub const fn name(&self) -> &'static str {
    match self {
      Self::Primitive(primitive) => primitive.name(),
      Self::Component(component) => component.name(),
      Self::HostBoard(_) => "HostBoard",
      Self::DependencyGraph(_) => "DependencyGraph",
      Self::Diff(_) => "Diff",
    }
  }

  /// Draw it at `indent`.
  ///
  /// # Errors
  ///
  /// Propagates whatever the pen's writer returns.
  pub fn write(&self, pen: &mut Pen<'_>, indent: Indent) -> fmt::Result {
    match self {
      Self::Primitive(primitive) => primitive.write(pen, indent),
      Self::Component(component) => component.write(pen, indent),
      Self::HostBoard(board) => write_host_board(pen, board, indent),
      // The graph owns its own indentation, one step per depth, so it
      // takes the pen rather than a column to start at.
      Self::DependencyGraph(graph) => dependency_graph(pen, graph),
      Self::Diff(diff) => crate::diff(pen, diff, indent),
    }
  }
}

/// The renderer for a settled surface read by a person.
///
/// Holds a [`Surface`] and nothing else: no stream, no global, no
/// handle on an environment. The composition root resolves the
/// capabilities once and builds one of these; everything below is
/// handed a `&dyn Renderer` and cannot tell which implementation it
/// has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
  surface: Surface,
}

impl Line {
  /// A renderer drawing on `surface`.
  #[must_use]
  pub const fn on(surface: Surface) -> Self {
    Self { surface }
  }

  /// A renderer at Tier 0, with no colour: the one a golden test wants.
  #[must_use]
  pub const fn plain() -> Self {
    Self::on(Surface::plain())
  }

  /// The surface being drawn on.
  #[must_use]
  pub const fn surface(self) -> Surface {
    self.surface
  }
}

impl Default for Line {
  fn default() -> Self {
    Self::plain()
  }
}

impl Renderer for Line {
  fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    let mut pen = Pen::new(out, self.surface);
    match &view.body {
      Body::Report(report) => write_report(&mut pen, report),
      Body::Board(board) => write_board(&mut pen, board),
      Body::Failure(failure) => write_failure(&mut pen, failure),
    }
  }
}

fn write_subject(pen: &mut Pen<'_>, subject: &Subject) -> fmt::Result {
  pen.plain(&format!("{} {}", subject.kind.word(), subject.name))?;
  pen.newline()
}

fn write_report(pen: &mut Pen<'_>, report: &Report) -> fmt::Result {
  // Whether anything has been drawn yet, so a section is separated from
  // what came before it rather than from nothing. A report with notes
  // and no blocks - which is what a one-line answer like
  // `xi cache clear` is - used to open with a blank line, because the
  // space before the notes was written whenever there were notes rather
  // than whenever there was something above them.
  //
  // Same rule `xi flake show`'s `push_word` states for a space and the
  // diff's fact list states for the qualifier rule: a separator is only
  // written when there is already something before it.
  let mut drawn = match &report.subject {
    Some(subject) => {
      write_subject(pen, subject)?;
      true
    },
    None => false,
  };
  for block in &report.blocks {
    if drawn {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    Drawable::of(block).write(pen, Indent::NONE)?;
    drawn = true;
  }
  if !report.notes.is_empty() {
    if drawn {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    write_notes(pen, &report.notes, Indent::NONE)?;
    drawn = true;
  }
  // `all_remedies`, never `remedies`: the finding owns its remedy and
  // the report prints it exactly once, worst finding first. A renderer
  // that printed the finding-level remedy as well is how `xi doctor`
  // ended up saying `xi update` seven times.
  let remedies = report.all_remedies();
  if !remedies.is_empty() {
    if drawn {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    write_remedies(pen, &remedies, Indent::NONE)?;
  }
  Ok(())
}

/// The cause, then the context it needs.
///
/// Note the order against `write_report`'s: a report's notes come after
/// its blocks, and a failure's cause comes before everything. That is
/// the whole reason a failure is a body of its own rather than a report
/// with a frame in it.
fn write_failure(pen: &mut Pen<'_>, failure: &Failure) -> fmt::Result {
  let cause = Note::new(Outcome::Fail, failure.summary());
  write_notes(pen, core::slice::from_ref(&cause), Indent::NONE)?;

  // The stage and the sort, in the same place and the same order the
  // reference renderer puts them. A fact the model carries and only one
  // renderer prints is a fact that disappears depending on where the
  // output is read.
  write_margin(
    pen,
    &format!("in: {} ({})", failure.layer().word(), failure.kind().word()),
  )?;

  // The site is located evidence, so it takes the gutter every other
  // piece of located evidence takes rather than a spelling of its own.
  if let Some(site) = failure.site() {
    Primitive::Frame(site).write(pen, Indent::ENTRY)?;
  }

  for frame in failure.frames().shown() {
    Primitive::Frame(frame).write(pen, Indent::ENTRY)?;
  }
  // The foreign frames, counted rather than drawn, with the flag that
  // shows them carried in the elision's own reason.
  if let Some(elision) = failure.frames().elided() {
    elide::write_elision(pen, elision, Indent::ENTRY, Unit::Frames)?;
  }

  if let Some(context) = failure.context() {
    write_build_context(pen, context)?;
  }
  if let Some(output) = failure.output() {
    write_output(pen, output)?;
  }

  let remedies = failure.remedies();
  if !remedies.is_empty() {
    pen.vertical(VerticalSpace::SECTION)?;
    write_remedies(pen, &remedies, Indent::NONE)?;
  }
  Ok(())
}

/// The build's facts, each as a `=` row at the margin.
///
/// The derivation is written unconditionally because the model has no
/// way to omit it: an operator cannot ask for a verbosity flag once the
/// build has already failed.
fn write_build_context(
  pen: &mut Pen<'_>,
  context: &BuildContext,
) -> fmt::Result {
  write_margin(
    pen,
    &format!("derivation: {}", show_path(context.derivation())),
  )?;
  if let Some(phase) = context.phase() {
    write_margin(pen, &format!("phase: {phase}"))?;
  }
  write_margin(pen, &format!("origin: {}", show_origin(context.origin())))?;
  if let Some(timing) = context.timing() {
    write_margin(pen, &format!("ran: {}", show_timing(timing)))?;
  }
  Ok(())
}

fn write_margin(pen: &mut Pen<'_>, text: &str) -> fmt::Result {
  pen.indent(Indent::ENTRY)?;
  pen.plain("= ")?;
  pen.plain(text)?;
  pen.newline()
}

/// The failing program's own output, with every gap it has stated.
fn write_output(pen: &mut Pen<'_>, output: &VerbatimOutput) -> fmt::Result {
  write_margin(
    pen,
    &format!(
      "{}: {} of {} lines",
      output.producer(),
      output.shown(),
      output.total()
    ),
  )?;
  for segment in output.segments() {
    match segment {
      OutputSegment::Kept(lines) => {
        for line in lines {
          pen.indent(Indent::ENTRY)?;
          pen.plain(&format!("{:>4} | {}", line.number, line.text))?;
          pen.newline()?;
        }
      },
      OutputSegment::Gap(elision) => {
        elide::write_elision(pen, elision, Indent::ENTRY, Unit::Lines)?;
      },
    }
  }
  Ok(())
}

fn write_board(pen: &mut Pen<'_>, board: &Board) -> fmt::Result {
  for (index, band) in board.bands.iter().enumerate() {
    if index > 0 {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    // A seam, drawn from the one glyph the vocabulary has for it.
    pen.glyph(xi_design_semantic::GlyphRole::Rule)?;
    pen.plain(&format!(" {}", band.label))?;
    pen.newline()?;
    for block in &band.blocks {
      Drawable::of(block).write(pen, Indent::ENTRY)?;
    }
  }
  Ok(())
}

fn write_notes(
  pen: &mut Pen<'_>,
  notes: &[Note],
  indent: Indent,
) -> fmt::Result {
  for note in notes {
    let role = role_of(note.outcome);
    // Prose wrapped in display columns, with the limit subtracting the
    // gutter the glyph and the severity word occupy. This is the line
    // `xi home status` ran to 138 columns.
    // The glyph, a space, the severity word and `: `. Measured rather
    // than guessed, so a translated severity word still lines its
    // continuations up under its first line.
    let gutter = Indent::cells(
      u16::try_from(pen.surface().columns(note.outcome.word()) + 4)
        .unwrap_or(u16::MAX),
    );
    let body = xi_design_semantic::wrap(
      &note.text,
      pen.surface().fitting(Measure::PROSE),
      Indent::cells(indent.get().saturating_add(gutter.get())),
      pen.surface().policy(),
    );
    for (index, line) in body.into_iter().enumerate() {
      pen.indent(indent)?;
      if index == 0 {
        pen.glyph(role)?;
        pen.plain(" ")?;
        pen.roled(role, note.outcome.word())?;
        pen.plain(": ")?;
      } else {
        pen.indent(gutter)?;
      }
      pen.plain(&line)?;
      pen.newline()?;
    }
  }
  Ok(())
}

fn write_remedies(
  pen: &mut Pen<'_>,
  remedies: &Remedies,
  indent: Indent,
) -> fmt::Result {
  for remedy in remedies.entries() {
    pen.indent(indent)?;
    pen.glyph(xi_design_semantic::GlyphRole::Transition)?;
    pen.plain(" ")?;
    pen.inked(
      xi_design_semantic::ComponentToken::AtInstallable,
      &remedy.command,
    )?;
    pen.gap(Gap::FACT)?;
    pen.glyph(xi_design_semantic::GlyphRole::Aside)?;
    pen.plain(&format!(" {}", remedy.what))?;
    match &remedy.applicability {
      Applicability::Always => {},
      Applicability::When(condition) => {
        pen.plain(&format!(" (when {condition})"))?;
      },
      // Spelled in words rather than given a token: the component
      // inventory is closed, and a badge that only this one surface
      // knew how to draw would be a second vocabulary for it.
      Applicability::Machine => pen.plain(" [machine-applicable]")?,
    }
    pen.newline()?;
  }
  Ok(())
}
