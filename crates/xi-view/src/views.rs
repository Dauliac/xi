//! Named views, and the three bodies they are built from.
//!
//! A view is named for the invocation and the conditions that produce it,
//! never for how it looks: `status.report`, not "the wide tree layout".
//! The set is closed at seventeen.
//!
//! A `Report` is **not** a failure report. `status.report`,
//! `doctor.report`, `inventory.list`, `plan.dry` and `help.usage` are all
//! `Report`s with no failure in them; modelling them as failures is what
//! made the state surfaces invisible to the first pass.

use crate::{
  components::{
    ConfigLocation,
    Envelope,
    HealthCheck,
    HostBoard,
    Inventory,
    ReplTurn,
    ResolvedPlan,
    StepBoard,
    UsageBlock,
  },
  failure::Failure,
  primitives::{
    Bar,
    DependencyGraph,
    Diff,
    Frame,
    KeyVal,
    StatusList,
    Summary,
    Tree,
  },
  semantics::{Note, Outcome, Remedies, Remedy, Subject},
};

/// The closed set of seventeen views.
///
/// Four of them are the CI rendering of another four. A surface that
/// differs from one of these only in what its components are pointed at
/// is a *variant* of it (see [`View::variant`]), not an eighteenth view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewName {
  /// A build on a terminal.
  BuildTty,
  /// A build in CI.
  BuildCi,
  /// `xi ci` / `xi test` on a terminal.
  PipelineTty,
  /// `xi ci` / `xi test` in CI.
  PipelineCi,
  /// A cache push on a terminal.
  CachePushTty,
  /// A cache push in CI.
  CachePushCi,
  /// A deploy on a terminal.
  DeployTty,
  /// A deploy in CI.
  DeployCi,
  /// A record of one subject's state.
  StatusReport,
  /// Health findings, folded.
  DoctorReport,
  /// Counted groups of named things.
  InventoryList,
  /// A dry run.
  PlanDry,
  /// A command's usage.
  HelpUsage,
  /// A machine payload.
  MachineJson,
  /// A failure.
  ReportFailure,
  /// A debug session.
  SessionDebug,
  /// A repl session.
  SessionRepl,
}

impl ViewName {
  /// Every view, in a fixed order.
  pub const ALL: [Self; 17] = [
    Self::BuildTty,
    Self::BuildCi,
    Self::PipelineTty,
    Self::PipelineCi,
    Self::CachePushTty,
    Self::CachePushCi,
    Self::DeployTty,
    Self::DeployCi,
    Self::StatusReport,
    Self::DoctorReport,
    Self::InventoryList,
    Self::PlanDry,
    Self::HelpUsage,
    Self::MachineJson,
    Self::ReportFailure,
    Self::SessionDebug,
    Self::SessionRepl,
  ];

  /// The view's name, in `<command>.<condition>` form.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::BuildTty => "build.tty",
      Self::BuildCi => "build.ci",
      Self::PipelineTty => "pipeline.tty",
      Self::PipelineCi => "pipeline.ci",
      Self::CachePushTty => "cache.push.tty",
      Self::CachePushCi => "cache.push.ci",
      Self::DeployTty => "deploy.tty",
      Self::DeployCi => "deploy.ci",
      Self::StatusReport => "status.report",
      Self::DoctorReport => "doctor.report",
      Self::InventoryList => "inventory.list",
      Self::PlanDry => "plan.dry",
      Self::HelpUsage => "help.usage",
      Self::MachineJson => "machine.json",
      Self::ReportFailure => "report.failure",
      Self::SessionDebug => "session.debug",
      Self::SessionRepl => "session.repl",
    }
  }
}

impl core::fmt::Display for ViewName {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(self.as_str())
  }
}

/// One drawable part of a view.
///
/// Seventeen variants: the six layout primitives, the eight components,
/// two surfaces that stream, and a diff. All three inventories are closed,
/// which is what lets a renderer be written once and never revisited when a new
/// *view* is assembled.
///
/// The streaming two are counted apart on purpose.
/// `xi-output-components` says the component inventory "grows by exactly
/// eight for the state and reference surfaces", and `deploy.tty` and a
/// live build graph are not state surfaces; folding them in would make
/// that count report ten and quietly redefine what it counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
  /// A located diagnostic.
  Frame(Frame),
  /// A hierarchy of named work.
  Tree(Tree),
  /// Rows of named work with their states.
  StatusList(StatusList),
  /// Progress against a measured total.
  Bar(Bar),
  /// A record of labelled values.
  KeyVal(KeyVal),
  /// A tally.
  Summary(Summary),
  /// Findings, folded, with their remedies.
  HealthCheck(HealthCheck),
  /// Counted groups of named things.
  Inventory(Inventory),
  /// A dry run with provenance on every row.
  ResolvedPlan(ResolvedPlan),
  /// A configuration value and the rung it came from.
  ConfigLocation(ConfigLocation),
  /// A pipeline's declared steps.
  StepBoard(StepBoard),
  /// Every host of one deploy, each exactly once.
  HostBoard(HostBoard),
  /// A command's usage.
  Usage(UsageBlock),
  /// One repl expression and its typed value.
  ReplTurn(ReplTurn),
  /// A machine payload.
  Envelope(Envelope),
  /// A build's dependency graph, as one frame of it.
  DependencyGraph(DependencyGraph),
  /// What changed between two of something.
  Diff(Diff),
}

impl Block {
  /// Whether this block is a failure.
  ///
  /// The single definition of what "failed" means for a block, so a
  /// block reports the same verdict wherever it is composed: inside a
  /// settled [`Report`] and inside a streaming [`Board`] alike. An
  /// earlier split between the two let a failing `Tree` exit zero on
  /// every streaming surface.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    match self {
      Self::HealthCheck(hc) => hc.has_failure(),
      Self::HostBoard(board) => board.has_failure(),
      Self::ResolvedPlan(plan) => plan.verdict.would_not_run(),
      Self::StatusList(list) => {
        list
          .rows()
          .iter()
          .any(|r| r.state.outcome().is_some_and(Outcome::is_failure))
      },
      Self::StepBoard(board) => {
        board
          .steps
          .iter()
          .any(|s| s.state.outcome().is_some_and(Outcome::is_failure))
      },
      // A build tree's failure is normally on a leaf, not on the root,
      // and a dependency graph is the same shape for the same reason.
      Self::Tree(tree) => tree.has_failure(),
      Self::DependencyGraph(graph) => graph.has_failure(),
      // A frame is a located diagnostic: its existence is the failure.
      Self::Frame(_) => true,
      // Neither a measurement nor a record is a verdict: a bar, a
      // key/value record, a tally, an inventory, a config location, a
      // usage page, a repl turn and a machine payload all carry their
      // severity elsewhere (in a note, or in a sibling block).
      Self::Bar(_)
      | Self::KeyVal(_)
      | Self::Summary(_)
      | Self::Inventory(_)
      | Self::ConfigLocation(_)
      | Self::Usage(_)
      | Self::ReplTurn(_)
      | Self::Envelope(_)
      // A diff is a comparison, not a verdict. Two things differing
      // is the answer `xi develop` and `xi diff` were asked for; what
      // makes a difference a problem is stated beside it, in a note
      // or in a sibling block, exactly as for a bar or a tally.
      | Self::Diff(_) => false,
    }
  }
}

/// A record: a subject, blocks about it, notes below them, remedies last.
///
/// Notes are a field rather than a [`Block`] variant on purpose. It keeps
/// the block inventory closed at sixteen, and it makes "a finding is not
/// wrapped into a value" structural: prose about the subject cannot be
/// positioned inside the record, only below it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
  /// What the report is a record of.
  pub subject:  Option<Subject>,
  /// The blocks, in reading order.
  pub blocks:   Vec<Block>,
  /// Prose findings about the subject, below the record.
  pub notes:    Vec<Note>,
  /// What to do about them, each exactly once.
  pub remedies: Remedies,
}

impl Report {
  /// An empty report.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Name the subject.
  #[must_use]
  pub fn about(mut self, subject: Subject) -> Self {
    self.subject = Some(subject);
    self
  }

  /// Append a block.
  #[must_use]
  pub fn with(mut self, block: Block) -> Self {
    self.blocks.push(block);
    self
  }

  /// Append a note.
  #[must_use]
  pub fn noting(mut self, note: Note) -> Self {
    self.notes.push(note);
    self
  }

  /// Append a remedy, unless its command is already present.
  #[must_use]
  pub fn remedying(mut self, remedy: Remedy) -> Self {
    self.remedies.push(remedy);
    self
  }

  /// Absorb a health check's remedies, each still exactly once.
  #[must_use]
  pub fn remedying_all(mut self, remedies: &Remedies) -> Self {
    for remedy in remedies.entries() {
      self.remedies.push(remedy.clone());
    }
    self
  }

  /// Every remedy this report implies, each exactly once.
  ///
  /// A remedy belongs to the *finding*, so the ones a
  /// [`HealthCheck`] owns are collected first, worst
  /// finding first, and the report's own are appended. The
  /// deduplication lives in [`Remedies::push`], in the model, so every
  /// renderer gets it right without doing anything: a renderer that
  /// printed the finding-level remedy as well would put `xi update` on
  /// seven consecutive lines, which is exactly what the lab capture of
  /// `xi doctor` does today.
  ///
  /// A renderer MUST print this rather than [`Report::remedies`].
  #[must_use]
  pub fn all_remedies(&self) -> Remedies {
    let mut out = Remedies::new();
    for block in &self.blocks {
      if let Block::HealthCheck(health) = block {
        for remedy in health.remedies().entries() {
          out.push(remedy.clone());
        }
      }
    }
    for remedy in self.remedies.entries() {
      out.push(remedy.clone());
    }
    out
  }

  /// Whether anything in the report is a failure.
  ///
  /// This is the fact a composition root turns into an exit code. An
  /// empty inventory is not a failure; a plan that would refuse is.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    self.notes.iter().any(|n| n.outcome.is_failure())
      || self.blocks.iter().any(Block::is_failure)
  }
}

/// A band of a board: a label and the blocks under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
  /// The band's label, which a renderer may draw as a seam.
  pub label:  String,
  /// Its blocks.
  pub blocks: Vec<Block>,
}

impl Band {
  /// Whether any block under this band is a failure.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    self.blocks.iter().any(Block::is_failure)
  }
}

/// A live surface: ordered bands over the same ordered set of work.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Board {
  /// The bands, top to bottom.
  pub bands: Vec<Band>,
}

impl Board {
  /// Whether anything on the board is a failure.
  ///
  /// A board holds the same [`Block`] values a [`Report`] does, so it
  /// answers the same way: a failed `Tree` or `StatusList` is a failure
  /// whether it is streaming or settled. The eight streaming views
  /// (`build`, `pipeline`, `cache.push`, `deploy`, each in its tty and
  /// ci spelling) are board-bodied, and this is what lets a composition
  /// root turn a failed build into a non-zero exit.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    self.bands.iter().any(Band::is_failure)
  }
}

/// What a view is made of.
///
/// Three, and the third is not a special [`Report`]. A failure's cause
/// has to come first, and a `Report` has nowhere to put a headline: its
/// notes hang below its blocks, which would print the cause last, which
/// is the defect this change exists to remove. Giving the failure its
/// own body also makes every renderer's match non-exhaustive until it
/// handles one, so a renderer cannot quietly leave the cause out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
  /// A settled record.
  Report(Report),
  /// A set of bands over running work.
  Board(Board),
  /// A failure.
  ///
  /// Boxed. A failure carries seven facts where a report carries four
  /// fields, so holding it inline would make every `Body` - including
  /// the sixteen views that never fail - four times the size of the
  /// largest one that needs it.
  Failure(Box<Failure>),
}

/// A named view, ready to render.
///
/// A renderer matches on [`Block`], not on [`ViewName`]. Adding a view is
/// therefore assembling existing blocks under a new name, and no renderer
/// changes; adding a renderer is one `impl Renderer`, and no consumer
/// changes. Those are the two axes this design has to keep apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
  /// Which of the seventeen.
  pub name:    ViewName,
  /// A variant suffix, for a surface that differs only in what its
  /// components are pointed at, as `report.failure · usage` does.
  pub variant: Option<String>,
  /// Its body.
  pub body:    Body,
}

impl View {
  /// A view whose body is a report.
  #[must_use]
  pub const fn report(name: ViewName, report: Report) -> Self {
    Self {
      name,
      variant: None,
      body: Body::Report(report),
    }
  }

  /// A view whose body is a board.
  #[must_use]
  pub const fn board(name: ViewName, board: Board) -> Self {
    Self {
      name,
      variant: None,
      body: Body::Board(board),
    }
  }

  /// A view whose body is a failure.
  ///
  /// It takes no [`ViewName`]. A failure is `report.failure` and there
  /// is no parameter another name could arrive through, which is the
  /// closed view set made structural for the one view every single
  /// invocation can produce.
  #[must_use]
  pub fn failure(failure: Failure) -> Self {
    Self {
      name:    ViewName::ReportFailure,
      variant: None,
      body:    Body::Failure(Box::new(failure)),
    }
  }

  /// Mark this as a variant of its view.
  #[must_use]
  pub fn as_variant(mut self, variant: impl Into<String>) -> Self {
    self.variant = Some(variant.into());
    self
  }

  /// Whether this view should make the invocation exit non-zero.
  ///
  /// A failure-bodied view always does. There is no field on a
  /// [`Failure`] that could say otherwise, which is the same
  /// arrangement [`Verdict`](crate::Verdict) uses to stop a refusal
  /// exiting zero.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    match &self.body {
      Body::Report(report) => report.is_failure(),
      Body::Board(board) => board.is_failure(),
      Body::Failure(_) => true,
    }
  }
}
