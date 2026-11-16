//! `Line`: the renderer an operator actually reads, and the split that
//! proves the inventories are closed.
//!
//! # The fourteen blocks are six plus eight
//!
//! [`Drawable`] is the union of [`Primitive`] and [`Component`], and
//! [`Drawable::of`] is a `match` over every [`Block`] variant with no
//! wildcard arm. So "the layout primitives are six and the components
//! are eight" is not a sentence in a document; it is a total function
//! whose two codomains have six and eight inhabitants, and a fifteenth
//! block would fail to compile here.

use core::fmt;

use xi_tokens::{Gap, Indent, Measure, VerticalSpace};
use xi_view::{
  Applicability,
  Block,
  Board,
  Body,
  Note,
  Remedies,
  Renderer,
  Report,
  Subject,
  View,
};

use crate::{
  components::Component,
  primitives::Primitive,
  prose,
  surface::{Pen, Surface, role_of},
};

/// One drawable part of a view: a primitive or a component.
///
/// Named `Drawable` rather than `Part` because
/// [`xi_tokens::Part`](xi_tokens::Part) already owns that word for a
/// piece of a molecule. Two unrelated public types called `Part`, both
/// reachable from a consumer that imports both crates, is the
/// two-vocabulary problem this change exists to end, in miniature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawable<'a> {
  /// One of the six.
  Primitive(Primitive<'a>),
  /// One of the eight.
  Component(Component<'a>),
}

impl<'a> Drawable<'a> {
  /// Classify a block.
  ///
  /// Exhaustive and wildcard-free, which is what makes the arithmetic
  /// checkable: fourteen variants in, six primitives and eight
  /// components out.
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
    }
  }

  /// The part's name, as the specification spells it.
  #[must_use]
  pub const fn name(&self) -> &'static str {
    match self {
      Self::Primitive(primitive) => primitive.name(),
      Self::Component(component) => component.name(),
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
    }
  }
}

fn write_subject(pen: &mut Pen<'_>, subject: &Subject) -> fmt::Result {
  pen.plain(&format!("{} {}", subject.kind.word(), subject.name))?;
  pen.newline()
}

fn write_report(pen: &mut Pen<'_>, report: &Report) -> fmt::Result {
  if let Some(subject) = &report.subject {
    write_subject(pen, subject)?;
  }
  for (index, block) in report.blocks.iter().enumerate() {
    if index > 0 {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    Drawable::of(block).write(pen, Indent::NONE)?;
  }
  if !report.notes.is_empty() {
    pen.vertical(VerticalSpace::SECTION)?;
    write_notes(pen, &report.notes, Indent::NONE)?;
  }
  // `all_remedies`, never `remedies`: the finding owns its remedy and
  // the report prints it exactly once, worst finding first. A renderer
  // that printed the finding-level remedy as well is how `xi doctor`
  // ended up saying `xi update` seven times.
  let remedies = report.all_remedies();
  if !remedies.is_empty() {
    pen.vertical(VerticalSpace::SECTION)?;
    write_remedies(pen, &remedies, Indent::NONE)?;
  }
  Ok(())
}

fn write_board(pen: &mut Pen<'_>, board: &Board) -> fmt::Result {
  for (index, band) in board.bands.iter().enumerate() {
    if index > 0 {
      pen.vertical(VerticalSpace::SECTION)?;
    }
    // A seam, drawn from the one glyph the vocabulary has for it.
    pen.glyph(xi_tokens::GlyphRole::Rule)?;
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
    let body = prose::wrap(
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
    pen.glyph(xi_tokens::GlyphRole::Transition)?;
    pen.plain(" ")?;
    pen.inked(xi_tokens::ComponentToken::AtInstallable, &remedy.command)?;
    pen.gap(Gap::FACT)?;
    pen.glyph(xi_tokens::GlyphRole::Aside)?;
    pen.plain(&format!(" {}", remedy.what))?;
    match &remedy.applicability {
      Applicability::Always => {},
      Applicability::When(condition) => {
        pen.plain(&format!(" (when {condition})"))?;
      },
    }
    pen.newline()?;
  }
  Ok(())
}
