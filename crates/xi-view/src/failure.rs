//! The failure model: what failed, where, and what the thing that failed
//! said about it.
//!
//! Seven facts, and nothing about how any of them looks: the [`Layer`] it
//! happened in, the [`FailureKind`] it is, the summary, the
//! [`Location`](crate::Location), the folded frames, the
//! [`BuildContext`], and the [`VerbatimOutput`].
//!
//! # The cause is first because the model has nowhere else to put it
//!
//! Nix prints the trail and then the cause: across the 39 failing corpus
//! captures a median of 8 lines of trace precede it, and only 15 of 39
//! leave it on the final line at all. A [`Failure`] cannot be built
//! without a summary and carries it in exactly one field, so "the cause
//! is the first line" is a property of the value rather than a habit of
//! whoever assembled it.
//!
//! A [`Failure`] is its own [`Body`](crate::Body) rather than a
//! [`Report`](crate::Report) of blocks. Two reasons, both structural.
//! The block inventory is closed at fourteen and a headline is not one
//! of them, so a failure modelled as a report would have to print its
//! cause as a trailing note, which is the defect inverted rather than
//! removed. And [`View::failure`](crate::View::failure) takes no view
//! name: a failure is `report.failure` and cannot be filed under another
//! view, nor can another view be bodied by a failure.
//!
//! # What is unrepresentable here
//!
//! - **A dropped frame nobody counted.** [`Failure::tracing`] partitions
//!   through [`Listing::folding`], which computes the
//!   [`Elision`](crate::Elision) itself, and it demands the flag that reveals
//!   the folded frames.
//! - **Two fields naming one place.** The site is a [`Frame`](crate::Frame) and
//!   [`Failure::location`] is derived from it, so a failure cannot carry a
//!   position that disagrees with the source printed under it, and cannot print
//!   the same place twice.
//! - **A build whose derivation went unprinted.** [`BuildContext`] holds its
//!   derivation in a private, non-optional field with no setter. An operator
//!   cannot ask for a verbosity flag after the build has already failed, so
//!   there is no constructor that omits it.
//! - **A derivation that is not a store path.** [`BuildContext::new`] takes the
//!   path as text and builds the [`PathRef`] itself, so a working-tree path
//!   cannot be passed off as a derivation.
//! - **A gap in a log window that the window does not state.**
//!   [`VerbatimOutput::window`] derives the gaps from the line numbers it was
//!   handed, so dropping lines and reporting the drop are one act.
//! - **A failure that exits zero.**
//!   [`View::is_failure`](crate::View::is_failure) answers `true` for every
//!   failure-bodied view, with no field that could say otherwise.

use crate::{
  location::Location,
  primitives::{Frame, SourceLine},
  semantics::{
    Elision,
    ElisionReason,
    Listing,
    Origin,
    PathRef,
    Remedies,
    Remedy,
    Timing,
  },
};

/// Which layer of the stack the failure happened in.
///
/// The set is taken from the failure corpus, whose 43 captures are
/// grouped by exactly this question: `e*` evaluates, `b*` builds, `f*`
/// resolves a flake, `m*` composes modules, `p*` is refused on policy,
/// `s*` substitutes, `x*` is the command line. The two that are not
/// corpus prefixes are the two the corpus could not reach: it captures
/// `nix` and so never applies a system to a host, and it is a corpus of
/// nix's failures rather than of xi's.
///
/// The layer answers "at which stage", not "whose fault": that is
/// [`FailureKind`]. A failure can be `Xi` and not a defect (xi could not
/// read a file it was pointed at), and it can be `Evaluation` and very
/// much a defect (an `abort` in the flake's own code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
  /// Reading what the operator typed.
  Cli,
  /// Resolving the flake: its inputs, its outputs, its source files.
  Flake,
  /// Evaluating the expression.
  Evaluation,
  /// Composing module options.
  Modules,
  /// A rule about what may be built at all: unfree, broken, insecure,
  /// unsupported.
  Policy,
  /// Running a derivation's builder.
  Build,
  /// The binary cache, in either direction.
  Cache,
  /// Applying a built system to a host.
  Activation,
  /// xi's own work.
  Xi,
}

impl Layer {
  /// Every layer, in the order a run passes through them.
  pub const ALL: [Self; 9] = [
    Self::Cli,
    Self::Flake,
    Self::Evaluation,
    Self::Modules,
    Self::Policy,
    Self::Build,
    Self::Cache,
    Self::Activation,
    Self::Xi,
  ];

  /// The layer's word.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Cli => "cli",
      Self::Flake => "flake",
      Self::Evaluation => "evaluation",
      Self::Modules => "modules",
      Self::Policy => "policy",
      Self::Build => "build",
      Self::Cache => "cache",
      Self::Activation => "activation",
      Self::Xi => "xi",
    }
  }
}

impl core::fmt::Display for Layer {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(self.word())
  }
}

/// What sort of failure it is.
///
/// Four, and the division that matters is whether somebody wrote the
/// message and whether its existence is a defect. `e07-throw` and
/// `e08-abort` are the same shape on the wire and opposite answers here:
/// a `throw` is a program declining, an `abort` is a program discovering
/// it was already wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FailureKind {
  /// The failing code said why, in a message a person wrote: a `throw`,
  /// a failed `assert`, a policy refusal.
  Thrown,
  /// An uncatchable `abort`. The message is still a person's, and its
  /// existence is a defect in the code that raised it.
  Aborted,
  /// What was offered was not acceptable, and nobody wrote a sentence
  /// about it: a type error, a missing attribute, a builder that exited
  /// non-zero, a hash that did not match.
  Rejected,
  /// A defect in xi.
  Defect,
}

impl FailureKind {
  /// Every kind, worst-to-explain first.
  pub const ALL: [Self; 4] =
    [Self::Thrown, Self::Aborted, Self::Rejected, Self::Defect];

  /// The kind's word.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Thrown => "thrown",
      Self::Aborted => "aborted",
      Self::Rejected => "rejected",
      Self::Defect => "defect",
    }
  }

  /// Whether the summary is a sentence a person wrote.
  ///
  /// An authored message is reproduced rather than reworded, because
  /// rewording it overrides the one person who knew what went wrong.
  #[must_use]
  pub const fn is_authored(self) -> bool {
    matches!(self, Self::Thrown | Self::Aborted)
  }

  /// Whether the failure is a defect in the code that raised it.
  ///
  /// The predicate a "report this" remedy belongs to. A `throw` is not
  /// one: declining an unsupported input is the code working.
  #[must_use]
  pub const fn is_defect(self) -> bool {
    matches!(self, Self::Aborted | Self::Defect)
  }
}

impl core::fmt::Display for FailureKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(self.word())
  }
}

/// What a build was doing when it failed.
///
/// The derivation is private and not optional. "Omission is not
/// deferrable to a verbosity flag": the build has already failed, and an
/// operator cannot ask for a flag retroactively.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildContext {
  derivation: PathRef,
  phase:      Option<String>,
  origin:     Origin,
  timing:     Option<Timing>,
}

impl BuildContext {
  /// A context for the derivation at `derivation`, built at `origin`.
  ///
  /// The path is taken as text and wrapped here, so the only kind of
  /// path a derivation can be is a store path.
  ///
  /// The origin is not optional either, and is never a boolean: nix
  /// reports the machine on every build start, with the empty string
  /// standing for this one, so "local" is a value of the column rather
  /// than the absence of it.
  #[must_use]
  pub fn new(derivation: impl Into<String>, origin: Origin) -> Self {
    Self {
      derivation: PathRef::store(derivation),
      phase: None,
      origin,
      timing: None,
    }
  }

  /// Name the phase that was running.
  #[must_use]
  pub fn in_phase(mut self, phase: impl Into<String>) -> Self {
    self.phase = Some(phase.into());
    self
  }

  /// Record how long it ran before it failed.
  #[must_use]
  pub const fn after(mut self, timing: Timing) -> Self {
    self.timing = Some(timing);
    self
  }

  /// The derivation, always present.
  #[must_use]
  pub const fn derivation(&self) -> &PathRef {
    &self.derivation
  }

  /// The phase, when nix named one.
  #[must_use]
  pub fn phase(&self) -> Option<&str> {
    self.phase.as_deref()
  }

  /// Where it ran.
  #[must_use]
  pub const fn origin(&self) -> &Origin {
    &self.origin
  }

  /// How long it ran, when that was measured.
  #[must_use]
  pub const fn timing(&self) -> Option<Timing> {
    self.timing
  }
}

/// One run of a [`VerbatimOutput`]: lines kept, or lines counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputSegment {
  /// Lines reproduced exactly, with the numbers they had.
  Kept(Vec<SourceLine>),
  /// Lines that were passed over, counted.
  Gap(Elision),
}

/// Output a program produced, reproduced exactly, with every gap stated.
///
/// The motivating capture is `b07-long-log`: 2 002 lines whose only real
/// error is at line 1 961, seventeen lines outside the last-25 window nix
/// keeps. A window onto it is three segments, and the two gaps are what
/// make it legible as a window rather than as the whole log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerbatimOutput {
  producer: String,
  total:    usize,
  segments: Vec<OutputSegment>,
}

impl VerbatimOutput {
  /// Everything `producer` printed, with nothing dropped.
  ///
  /// It takes the lines as text and numbers them from one, because
  /// "everything" fixes the numbering: a caller that handed over
  /// pre-numbered lines starting at seven would be claiming the whole
  /// output and describing a window of it, and the gap arithmetic below
  /// would dutifully invent six missing lines.
  #[must_use]
  pub fn whole(producer: impl Into<String>, lines: Vec<String>) -> Self {
    let total = lines.len();
    let numbered = lines
      .into_iter()
      .enumerate()
      .map(|(index, text)| {
        SourceLine {
          number: u32::try_from(index + 1).unwrap_or(u32::MAX),
          text,
        }
      })
      .collect();
    Self::window(producer, total, numbered)
  }

  /// A window onto `total` lines of output, showing `kept`.
  ///
  /// The gaps are derived from the numbers on the lines rather than
  /// taken from the caller, so a window cannot drop a line without
  /// saying so. `kept` is ordered by line number here: the number is
  /// what places a line in the output, and sorting is the only reading
  /// under which a window of unordered lines means anything.
  ///
  /// `total` is raised to the last line number when it is smaller,
  /// because a window cannot be a window onto fewer lines than it shows.
  #[must_use]
  pub fn window(
    producer: impl Into<String>,
    total: usize,
    kept: Vec<SourceLine>,
  ) -> Self {
    let mut kept = kept;
    kept.sort_by_key(|line| line.number);
    kept.dedup_by_key(|line| line.number);

    let last = kept.last().map_or(0, |line| count(line.number));
    let total = total.max(last);

    let mut segments: Vec<OutputSegment> = Vec::new();
    let mut run: Vec<SourceLine> = Vec::new();
    let mut previous = 0_u32;
    for line in kept {
      let gap = count(line.number.saturating_sub(previous).saturating_sub(1));
      if let Some(elision) = Elision::of(gap, ElisionReason::Unmatched) {
        if !run.is_empty() {
          segments.push(OutputSegment::Kept(core::mem::take(&mut run)));
        }
        segments.push(OutputSegment::Gap(elision));
      }
      previous = line.number;
      run.push(line);
    }
    if !run.is_empty() {
      segments.push(OutputSegment::Kept(run));
    }
    if let Some(elision) =
      Elision::of(total.saturating_sub(last), ElisionReason::Unmatched)
    {
      segments.push(OutputSegment::Gap(elision));
    }

    Self {
      producer: producer.into(),
      total,
      segments,
    }
  }

  /// What produced the output: a phase, a builder, a command.
  #[must_use]
  pub fn producer(&self) -> &str {
    &self.producer
  }

  /// How many lines the output had in total.
  #[must_use]
  pub const fn total(&self) -> usize {
    self.total
  }

  /// The kept runs and the gaps between them, in order.
  #[must_use]
  pub fn segments(&self) -> &[OutputSegment] {
    &self.segments
  }

  /// How many lines are reproduced.
  #[must_use]
  pub fn shown(&self) -> usize {
    self
      .segments
      .iter()
      .map(|segment| {
        match segment {
          OutputSegment::Kept(lines) => lines.len(),
          OutputSegment::Gap(_) => 0,
        }
      })
      .sum()
  }

  /// How many lines are counted rather than reproduced.
  #[must_use]
  pub fn elided(&self) -> usize {
    self
      .segments
      .iter()
      .map(|segment| {
        match segment {
          OutputSegment::Kept(_) => 0,
          OutputSegment::Gap(elision) => elision.omitted(),
        }
      })
      .sum()
  }
}

/// A failure, as data.
///
/// The fields are private because four of them answer to an invariant:
/// the summary cannot be absent, the frames cannot be folded without the
/// fold being stated, the remedies cannot repeat, and the layer and the
/// kind are set together at construction so a failure cannot acquire a
/// stage without a sort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
  layer:    Layer,
  kind:     FailureKind,
  summary:  String,
  site:     Option<Frame>,
  frames:   Listing<Frame>,
  context:  Option<BuildContext>,
  output:   Option<VerbatimOutput>,
  remedies: Remedies,
}

impl Failure {
  /// A failure in `layer`, of `kind`, whose cause is `summary`.
  ///
  /// The summary is the headline and the only place the cause is held.
  /// Where it was written by a person - a `throw`, an `abort`, an
  /// `assert` - it is reproduced here unchanged; the model has no field
  /// a reworded version could go in alongside the original.
  #[must_use]
  pub fn new(
    layer: Layer,
    kind: FailureKind,
    summary: impl Into<String>,
  ) -> Self {
    Self {
      layer,
      kind,
      summary: summary.into(),
      site: None,
      frames: Listing::all(Vec::new()),
      context: None,
      output: None,
      remedies: Remedies::new(),
    }
  }

  /// Give the located evidence for the cause.
  ///
  /// A [`Frame`] rather than a bare
  /// [`Location`](crate::Location), because the specification's gutter
  /// grammar is for "all located evidence" and a frame is what it
  /// grammar is written for: one place, the store path beneath it, the
  /// source around it, the span under that. Splitting the site's
  /// position from the site's source would give a failure two fields
  /// naming the same place, and two fields naming the same place get
  /// printed twice - which is the defect this change exists to remove,
  /// pointed at locations instead of at the error text.
  ///
  /// This is where the failure *is*. [`Self::tracing`] takes the calls
  /// that led there, which in nix's own rendering is the part printed
  /// first and read last.
  #[must_use]
  pub fn at(mut self, site: Frame) -> Self {
    self.site = Some(site);
    self
  }

  /// Give the trail that led to the failure, folding the frames the
  /// operator did not write.
  ///
  /// `flag` is the spelling that reveals the folded frames, and it is
  /// not optional: an omission whose reader cannot undo it is a count
  /// with no use for it.
  #[must_use]
  pub fn tracing(
    mut self,
    frames: Vec<Frame>,
    flag: impl Into<String>,
  ) -> Self {
    self.frames = Listing::folding(
      frames,
      ElisionReason::HiddenBehindFlag { flag: flag.into() },
      |frame| !frame.is_foreign(),
    );
    self
  }

  /// Give the build context.
  #[must_use]
  pub fn building(mut self, context: BuildContext) -> Self {
    self.context = Some(context);
    self
  }

  /// Give the output the failing program produced.
  #[must_use]
  pub fn printing(mut self, output: VerbatimOutput) -> Self {
    self.output = Some(output);
    self
  }

  /// Append a remedy, unless its command is already present.
  #[must_use]
  pub fn remedying(mut self, remedy: Remedy) -> Self {
    self.remedies.push(remedy);
    self
  }

  /// Which stage it happened in.
  #[must_use]
  pub const fn layer(&self) -> Layer {
    self.layer
  }

  /// What sort of failure it is.
  #[must_use]
  pub const fn kind(&self) -> FailureKind {
    self.kind
  }

  /// The cause, in one sentence.
  #[must_use]
  pub fn summary(&self) -> &str {
    &self.summary
  }

  /// The located evidence for the cause, when there is any.
  #[must_use]
  pub const fn site(&self) -> Option<&Frame> {
    self.site.as_ref()
  }

  /// Where the headline points, when it points anywhere.
  ///
  /// Derived from [`Self::site`] rather than stored beside it: one
  /// place is named once, and a renderer reading this and a renderer
  /// reading the site cannot disagree about where the failure is.
  #[must_use]
  pub const fn location(&self) -> Option<&Location> {
    match &self.site {
      Some(frame) => Some(frame.location()),
      None => None,
    }
  }

  /// The trail: the operator's frames shown, the rest counted.
  #[must_use]
  pub const fn frames(&self) -> &Listing<Frame> {
    &self.frames
  }

  /// What the build was doing, when a build is what failed.
  #[must_use]
  pub const fn context(&self) -> Option<&BuildContext> {
    self.context.as_ref()
  }

  /// What the failing program printed, when it printed anything.
  #[must_use]
  pub const fn output(&self) -> Option<&VerbatimOutput> {
    self.output.as_ref()
  }

  /// What to do about it, each remedy exactly once.
  #[must_use]
  pub const fn remedies(&self) -> &Remedies {
    &self.remedies
  }
}

/// A line number or a line count as a `usize`.
///
/// Spelled out rather than cast: a cast that cannot lose anything on the
/// platforms this runs on still reads as one that might.
fn count(n: u32) -> usize {
  usize::try_from(n).unwrap_or(usize::MAX)
}
