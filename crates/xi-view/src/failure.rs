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
//! - **A gap in a log window that the window does not state.** The window
//!   derives the gaps from the line numbers it holds, so dropping lines and
//!   reporting the drop are one act.
//! - **A window selected by position.** [`LogSelection`] is the only public way
//!   to make one, it holds no offset, head count or tail count, and the
//!   constructor that takes caller-chosen lines is private. "The last 25 lines"
//!   is not a selection this crate can express.
//! - **A failure that exits zero.**
//!   [`View::is_failure`](crate::View::is_failure) answers `true` for every
//!   failure-bodied view, with no field that could say otherwise.
//! - **A headline that is not the author's sentence.** The two kinds whose
//!   message a person wrote are reachable only through [`Authored`], whose
//!   message is private and which [`Failure::raised`] copies into the summary
//!   unchanged. There is no constructor taking both a message and a headline,
//!   and no setter for either, so a reworded cause has nowhere to be written.
//! - **A "report this" remedy on a `throw`.** The remedy is derived from the
//!   kind and the raise site by a private function with no public spelling, and
//!   it answers `None` for everything that is not an `abort`. A caller cannot
//!   obtain it to attach it to a failure that did not earn it.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;

use crate::{
  location::Location,
  primitives::{Frame, SourceLine},
  semantics::{
    Elision,
    ElisionReason,
    Listing,
    Origin,
    Outcome,
    PathRef,
    Remedies,
    Remedy,
    Timing,
  },
};

/// Which layer of the stack the failure happened in.
///
/// The set is taken from the failure corpus, whose 44 captures are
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

/// A message a person wrote, and which builtin raised it.
///
/// This is the only way to build a [`Failure`] of either authored kind,
/// and it holds the message in one private field that
/// [`Failure::raised`] copies into the summary unchanged. "The headline
/// is the author's sentence" is therefore a property of the value, not a
/// discipline at the call site: there is no constructor taking a message
/// *and* a headline, and no setter for either.
///
/// # Nix's framing is not the author's message
///
/// `e08-abort`'s last line reads
///
/// ```text
/// error: evaluation aborted with the following error message: 'internal invariant violated: generation index went backwards (42 -> 41)'
/// ```
///
/// Fifty-two characters of nix's own prose, then the sentence somebody
/// wrote, in quotes. Reproducing that line verbatim would be reproducing
/// nix, which is the rewording this type exists to refuse; what it holds
/// is the words inside the quotes. `e07-throw` needs no such unwrapping,
/// which is the whole point: one capture arrives framed and the other
/// bare, and the model has to spell them the same way or the operator
/// learns to read around xi.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Authored {
  /// Always [`FailureKind::Thrown`] or [`FailureKind::Aborted`]: it is
  /// settled by the constructor, so there is no authored value carrying
  /// a kind nobody wrote a message for.
  kind:    FailureKind,
  /// The person's sentence, as they wrote it.
  message: String,
}

impl Authored {
  /// A message a `throw`, a failed `assert` or a policy refusal raised.
  ///
  /// The code declined what it was given, which is the code working.
  /// Nothing here is reportable as a bug, and nothing in this type can
  /// make it so.
  #[must_use]
  pub fn thrown(message: impl Into<String>) -> Self {
    Self {
      kind:    FailureKind::Thrown,
      message: message.into(),
    }
  }

  /// A message an uncatchable `abort` raised.
  ///
  /// The message is still a person's and is still reproduced unchanged.
  /// What differs is whose problem it is: an `abort` is the raising code
  /// discovering it was already wrong, which the operator cannot fix by
  /// changing what they typed. That difference is what earns the one
  /// remedy a `throw` never gets.
  #[must_use]
  pub fn aborted(message: impl Into<String>) -> Self {
    Self {
      kind:    FailureKind::Aborted,
      message: message.into(),
    }
  }

  /// Which builtin raised it, as the kind the failure will carry.
  ///
  /// One vocabulary: this is the same [`FailureKind`] a renderer reads
  /// off the failure, rather than a second enum saying throw-or-abort in
  /// different words.
  #[must_use]
  pub const fn kind(&self) -> FailureKind {
    self.kind
  }

  /// The author's sentence, exactly as they wrote it.
  #[must_use]
  pub fn message(&self) -> &str {
    &self.message
  }

  /// Whether its existence is a defect in the code that raised it.
  #[must_use]
  pub const fn is_defect(&self) -> bool {
    self.kind.is_defect()
  }
}

/// The "report this" remedy a failure of `kind` raised at `raised_at`
/// earns, and `None` for every failure that does not.
///
/// Private, and the whole of task 8.7's second claim. There is no public
/// spelling of this remedy anywhere in the crate, so a caller cannot
/// obtain it and attach it to a `throw`: the only way to reach it is to
/// hold a failure whose kind earns it, and the only way to reach that
/// kind is [`Authored::aborted`].
///
/// It answers `None` for [`FailureKind::Defect`] too, which is xi's own
/// bug rather than the raising code's. That case is reported through
/// xi's panic surface, which carries a report URL and is the one place
/// permitted to print internal detail; inventing a URL here would be a
/// second answer to the same question.
///
/// Its sentence is where "marked as a defect in the code that raised
/// it" is actually written. The kind's word, `aborted`, names the shape
/// of the raise; whose defect it is has to be said in words, and the
/// derived remedy is the one place that is printed by every renderer
/// whenever the kind earns it - so the marking cannot be a thing one
/// surface remembers to add.
///
/// The command is `git blame` on the raising line because that is the
/// runnable form of "tell whoever wrote this". An `abort` names a file
/// and a line, [`crate::StoreRewrite`] has already turned the store copy
/// back into a path in the operator's tree, and the one thing between
/// the operator and a useful report is the name of the person to send
/// it to. It is applicable only [`when`](Remedy::when) the file is in a
/// readable git tree, because a path from a fetched input is not, and
/// judging that is not xi's to do.
///
/// # What this does not claim
///
/// That no other remedy can ever read like a report. A [`Remedy`] holds
/// text, and a caller is free to write the same command out by hand and
/// attach it to a `throw` with [`Failure::remedying`]. What is
/// unrepresentable is reaching *this* derivation: there is no public
/// path to it, so no caller gets the answer to "does this failure earn a
/// report" wrong by asking. A guarantee read wider than it is, is the
/// kind that fails quietly.
fn report_remedy(kind: FailureKind, raised_at: &Location) -> Option<Remedy> {
  if !matches!(kind, FailureKind::Aborted) {
    return None;
  }
  let file = raised_at.path().spelled();
  let line = raised_at.line();
  Some(Remedy::when(
    format!("git blame -L {line},{line} -- {file}"),
    "an abort is a defect in the raising code: name who wrote it",
    "the file is in a git tree you can read",
  ))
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
      .map(|(index, text)| numbered_line(index, text))
      .collect();
    Self::windowed(producer, total, numbered)
  }

  /// A window onto `total` lines of output, showing `kept`.
  ///
  /// Private, and that is the whole of task 8.5's structural claim. A
  /// public constructor taking caller-chosen lines is a constructor
  /// through which `lines[total - 25..]` fits, which is the defect the
  /// requirement names: nix keeps the last 25 lines, and `b07-long-log`'s
  /// only real error sits seventeen lines outside that window. The lines
  /// are chosen by [`LogSelection`] or not at all.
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
  fn windowed(
    producer: impl Into<String>,
    total: usize,
    kept: Vec<SourceLine>,
  ) -> Self {
    Self::windowed_with(producer, total, kept, ElisionReason::Unmatched)
  }

  /// A window onto `total` lines, showing `kept`, whose *trailing* gap is
  /// `tail` rather than [`ElisionReason::Unmatched`].
  ///
  /// Private, and the only reason it exists is that one caller stops the
  /// window early for a reason of its own.
  /// [`LogSelection::bounded`] holds a line budget, and when the budget
  /// is what ends the window the lines past it were not "passed over
  /// because they did not match": some of them matched and were dropped
  /// anyway. Reporting them as unmatched would be the model lying about
  /// why they are missing, which is the one thing [`Elision`] exists to
  /// prevent.
  ///
  /// The gaps *between* kept runs keep [`ElisionReason::Unmatched`] in
  /// every case, because a line between two kept lines is missing for
  /// exactly that reason whatever ended the window.
  #[must_use]
  fn windowed_with(
    producer: impl Into<String>,
    total: usize,
    kept: Vec<SourceLine>,
    tail: ElisionReason,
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
    if let Some(elision) = Elision::of(total.saturating_sub(last), tail) {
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
  ///
  /// Private, because the kind and the summary answer to each other.
  /// Two of the four kinds say a person wrote the sentence, and a
  /// constructor taking both a kind and free text is a constructor
  /// through which `(Thrown, "evaluation failed")` fits - a claim that
  /// somebody wrote a message, attached to one nobody did. The public
  /// way in is [`rejected`](Self::rejected), [`defect`](Self::defect) or
  /// [`raised`](Self::raised), and each settles the kind itself.
  fn new(layer: Layer, kind: FailureKind, summary: impl Into<String>) -> Self {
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

  /// What was offered was not acceptable, and nobody wrote a sentence
  /// about it: a type error, a missing attribute, a builder that exited
  /// non-zero, a hash that did not match.
  ///
  /// `summary` is xi's sentence here, because there is no author's to
  /// reproduce. That is the difference [`raised`](Self::raised) exists
  /// to keep: a caller cannot reach a kind that claims an author through
  /// a constructor that takes free text.
  #[must_use]
  pub fn rejected(layer: Layer, summary: impl Into<String>) -> Self {
    Self::new(layer, FailureKind::Rejected, summary)
  }

  /// A defect in xi itself.
  ///
  /// It earns no remedy from this model. A bug in xi is reported through
  /// xi's panic surface, which carries a report URL and is the one place
  /// permitted to print internal detail; a second "report this" spelled
  /// here would be a second answer to the same question.
  #[must_use]
  pub fn defect(layer: Layer, summary: impl Into<String>) -> Self {
    Self::new(layer, FailureKind::Defect, summary)
  }

  /// A failure raised by code that said why, at the place it said it.
  ///
  /// The summary is [`Authored::message`] and nothing else: `raised`
  /// takes no headline of its own, and the field it writes into has no
  /// setter. Rewording an author's message means overriding the one
  /// person who knew what went wrong, so the model has nowhere to put a
  /// rewording even if a caller had written one.
  ///
  /// The site is not optional, and that is what pays for the
  /// distinction. Both authored captures carry `at <file>:<line>:<col>`,
  /// because `throw` and `abort` are builtin calls and the evaluator
  /// always knows where it was standing. A message whose author cannot
  /// be located is a message no "report this" remedy could be addressed
  /// to, which is precisely the remedy an `abort` earns.
  ///
  /// # What this does not claim
  ///
  /// That the string handed over is the author's. This crate holds no
  /// nix text and parses none: it guarantees that the message it was
  /// given reaches the headline unchanged, which is the half of
  /// "verbatim" a type can enforce. Recovering the author's sentence
  /// from nix's own framing - `e08-abort` arrives as `evaluation
  /// aborted with the following error message: '...'` - is the reading
  /// side's work, and belongs where the rest of nix's grammar is read.
  /// `tests/bdd_authored_message.rs` measures both halves against the
  /// two captures.
  #[must_use]
  pub fn raised(layer: Layer, authored: Authored, site: Frame) -> Self {
    let mut failure = Self::new(layer, authored.kind, authored.message);
    failure.site = Some(site);
    failure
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
  ///
  /// The caller's own advice, then the "report this" remedy the kind and
  /// the site earn - derived here rather than stored, for the reason
  /// [`location`](Self::location) is derived: a fact computed on the way
  /// out cannot go stale when a builder is called again. Storing it at
  /// construction would leave a remedy naming line 5 on a failure later
  /// re-sited to line 9, and [`Remedies`] deduplicates by command, so
  /// the stale one would survive beside the fresh one.
  ///
  /// It returns the set rather than a borrow of it for that reason: the
  /// derived remedy does not exist in any field, so there is nothing to
  /// lend. [`HealthCheck::remedies`](crate::HealthCheck::remedies)
  /// already answers this way, for the same reason, so this is the
  /// crate's existing spelling of "a remedy list that is computed"
  /// rather than a second one. That is also what keeps the rule
  /// single-surfaced - every renderer prints this one list, and none of
  /// them has to remember to ask a second question about aborts.
  #[must_use]
  pub fn remedies(&self) -> Remedies {
    let mut out = self.remedies.clone();
    if let Some(site) = &self.site
      && let Some(remedy) = report_remedy(self.kind, site.location())
    {
      out.push(remedy);
    }
    out
  }
}

/// A line number or a line count as a `usize`.
///
/// Spelled out rather than cast: a cast that cannot lose anything on the
/// platforms this runs on still reads as one that might.
fn count(n: u32) -> usize {
  usize::try_from(n).unwrap_or(usize::MAX)
}

/// A zero-based index turned into the line number it stands for.
///
/// One place, because `whole` and [`LogSelection::window`] both number
/// lines and a second copy is a second answer to "is it one-based".
fn numbered_line(index: usize, text: String) -> SourceLine {
  SourceLine {
    number: u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
    text,
  }
}

/// What a line of program output announces about itself, and the
/// [`Outcome`] it announces.
///
/// A closed table, in one place, because the alternative is three
/// callers with three regular expressions and three answers to "is this
/// line the error". Every entry is a marker a build tool emits in a
/// fixed spelling, matched case-sensitively for that reason: folding
/// case would make `error` match `error_handling.c` and turn a 2 002
/// line log into 2 002 matches.
///
/// It is deliberately a table of *announcements* rather than of
/// severities. `[1961/2000] CC   src/module_1961.o` is a line about work
/// succeeding; `src/link.c:118:7: error: undefined reference` is a line
/// about work failing. Nothing here matches on where a line sits.
///
/// It is not the table `xi-nixlog` uses to open a frame, and the two
/// must not be merged. That one anchors `error:` at the *start* of a
/// trimmed line, because it is parsing the grammar of a block nix
/// rendered. This one looks anywhere in a line, because it is reading
/// what a builder wrote, and a builder puts the marker after the file
/// and the position: `src/link.c:118:7: error: ...`. One table doing
/// both would have to pick, and picking either breaks the other.
const MARKERS: &[(&str, Outcome)] = &[
  // The compiler and linker families: gcc, clang, rustc, and nix's own
  // diagnostics all spell it this way.
  ("error:", Outcome::Fail),
  ("Error:", Outcome::Fail),
  // Broader than the two above, and deliberately so: it catches
  // `ERROR: `, `[ERROR]` and the all-caps forms build scripts use, at
  // the cost of also catching `-DERROR_LEVEL=2` in an echoed compiler
  // invocation. The trade is not symmetric. A false positive keeps five
  // lines nobody needed; a false negative keeps the one line the
  // operator needed out, which is the defect being removed here.
  ("ERROR", Outcome::Fail),
  ("fatal:", Outcome::Fail),
  ("fatal error", Outcome::Fail),
  // gnu ld, which reports the cause on a line of its own and then
  // reports its own exit on the last line of the log.
  ("undefined reference to", Outcome::Fail),
  // Test harnesses and build drivers: ninja, automake, GNU make.
  ("FAILED", Outcome::Fail),
  ("FAIL:", Outcome::Fail),
  (": *** ", Outcome::Fail),
  // Runtimes that announce a failure without the word "error".
  ("panicked at", Outcome::Fail),
  ("Traceback (most recent call last)", Outcome::Fail),
  ("Segmentation fault", Outcome::Fail),
  ("assertion failed", Outcome::Fail),
  ("Assertion failed", Outcome::Fail),
  // The two errno spellings that reach a builder's output most often,
  // and the two an operator can act on without reading further.
  ("No such file or directory", Outcome::Fail),
  ("Permission denied", Outcome::Fail),
  ("warning:", Outcome::Warn),
  ("Warning:", Outcome::Warn),
  ("WARNING", Outcome::Warn),
];

/// Which lines of a program's output are worth reproducing.
///
/// # Why this is a type and not a parameter
///
/// The requirement is one sentence: "Lines MUST be selected by matching,
/// not by position." The measured case is `b07-long-log`, 2 002 lines
/// whose only real error is at line 1 961 - seventeen lines outside the
/// last-25 window nix keeps, so nix prints twenty-five lines of
/// `[1999/2000] CC` and not the one line that says what went wrong.
///
/// A selection is therefore a value with **no field a position could be
/// written into**. There is no offset, no head count, no tail count and
/// no limit; the only thing it holds is how severe a line has to be to
/// be worth keeping. "The last 25 lines" has nothing to say itself with,
/// which is the difference between a rule and a convention.
///
/// # What it keeps
///
/// Every line whose announcement is at least as severe as
/// [`Self::keeps_from`], plus [`Self::CONTEXT`] lines either side of
/// each one. The context is a radius around a *match*, not a position in
/// the log: a match an operator cannot read is a match that was only
/// located. The radius is a constant on this type rather than a
/// parameter, for the reason every other threshold in this crate is -
/// six call sites passing six radii is six behaviours.
///
/// # When nothing matches
///
/// The window is the whole output. The build has already failed and an
/// operator cannot ask for a verbosity flag retroactively, so a log xi
/// could not find a cause in is a log xi hands over rather than one it
/// withholds. The alternative that keeps the volume down - fall back to
/// the last N lines - is precisely the positional selection this type
/// exists to make unrepresentable.
///
/// # What this does not claim
///
/// It is a claim about the operations this crate offers, not about what
/// a caller did before calling one. No public operation here cuts a log
/// by position, and [`Self::window`] counts the total off the lines it
/// was handed rather than taking one alongside them; a caller that
/// slices its own vector first and hands over the tail is beyond the
/// reach of any type, and [`VerbatimOutput::whole`] is the honest
/// spelling of "no selection was made" rather than a second way to cut
/// one. Stating that limit is part of the requirement: a guarantee read
/// wider than it is, is the kind that fails quietly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogSelection {
  keep: Outcome,
}

impl LogSelection {
  /// How many lines either side of a match are kept, so that a match can
  /// be read rather than merely located.
  pub const CONTEXT: usize = 2;

  /// Keep every line that announces a failure.
  #[must_use]
  pub const fn failures() -> Self {
    Self {
      keep: Outcome::Fail,
    }
  }

  /// Keep every line that announces something at least as severe as
  /// `keep`.
  #[must_use]
  pub const fn at_least(keep: Outcome) -> Self {
    Self { keep }
  }

  /// The severity a line has to announce to be kept.
  #[must_use]
  pub const fn keeps_from(self) -> Outcome {
    self.keep
  }

  /// What `line` announces about itself.
  ///
  /// The worst of every marker present, rather than the first one found,
  /// so a line carrying both `warning:` and `error:` is an error whatever
  /// order [`MARKERS`] happens to be written in. A line announcing
  /// nothing is [`Outcome::Info`]: a neutral statement of fact, which is
  /// what `[1961/2000] CC   src/module_1961.o` is.
  #[must_use]
  pub fn reading(line: &str) -> Outcome {
    MARKERS
      .iter()
      .filter(|(marker, _)| line.contains(marker))
      .map(|(_, outcome)| *outcome)
      .min_by_key(|outcome| outcome.rank())
      .unwrap_or(Outcome::Info)
  }

  /// Whether `line` is one this selection keeps.
  #[must_use]
  pub fn keeps(self, line: &str) -> bool {
    Self::reading(line).rank() <= self.keep.rank()
  }

  /// The line numbers this selection matches in `lines`, one-based.
  fn matches(self, lines: &[String]) -> Vec<usize> {
    lines
      .iter()
      .enumerate()
      .filter(|(_, text)| self.keeps(text))
      .map(|(index, _)| index.saturating_add(1))
      .collect()
  }

  /// The one-based numbers of the lines a window over `matched` keeps,
  /// within a budget of `budget` reproduced lines.
  ///
  /// One definition of "what a window is", so [`Self::window`] and
  /// [`Self::bounded`] cannot answer differently; the unbounded one
  /// passes [`usize::MAX`] and is the same walk with nothing to ration.
  ///
  /// When nothing matched, the window is the whole output: the build has
  /// already failed and an operator cannot ask for a verbosity flag
  /// retroactively, so a log xi could not find a cause in is a log xi
  /// hands over. A budget still applies to it, and in that one case it
  /// is spent in line order, because with no match there is no cause to
  /// centre the window on. That is not nix's window arrived at by
  /// another route: nix keeps the *last* lines of a log it has not read,
  /// here there is nothing to read and the lines that are dropped are
  /// counted with the cap named as the reason.
  ///
  /// When something did, **the matches are taken first and their context
  /// afterwards**, radius by radius. That order is the whole of what
  /// makes a budget safe. Filling the budget in line order would spend
  /// it on the two context lines that precede the first match, so a
  /// budget of one would reproduce `[1959/2000] CC   src/module_1959.o`
  /// and drop the line that says what went wrong - which is nix's defect
  /// arrived at from the other end.
  fn window_numbers(
    matched: &[usize],
    total: usize,
    budget: usize,
  ) -> BTreeSet<usize> {
    if matched.is_empty() {
      return (1..=total).take(budget).collect();
    }

    let mut keep = BTreeSet::new();
    for at in matched {
      if keep.len() >= budget {
        return keep;
      }
      keep.insert(*at);
    }
    for radius in 1..=Self::CONTEXT {
      for at in matched {
        if !keep.contains(at) {
          continue;
        }
        let neighbours =
          [at.checked_sub(radius), at.checked_add(radius)].into_iter();
        for neighbour in neighbours.flatten() {
          if neighbour == 0 || neighbour > total || keep.contains(&neighbour) {
            continue;
          }
          if keep.len() >= budget {
            return keep;
          }
          keep.insert(neighbour);
        }
      }
    }
    keep
  }

  /// The lines of `lines` whose numbers are in `keep`, numbered from one.
  fn reproduce(lines: Vec<String>, keep: &BTreeSet<usize>) -> Vec<SourceLine> {
    lines
      .into_iter()
      .enumerate()
      .filter(|(index, _)| keep.contains(&index.saturating_add(1)))
      .map(|(index, text)| numbered_line(index, text))
      .collect()
  }

  /// The window this selection makes onto `lines`, everything it did not
  /// keep counted rather than dropped.
  ///
  /// `lines` is the output as it arrived, whole. The total is the number
  /// of lines handed over rather than a number taken alongside them, so
  /// a window cannot claim lines it never received - and a window that
  /// cannot claim them has nothing to go back to `nix log` for.
  #[must_use]
  pub fn window(
    self,
    producer: impl Into<String>,
    lines: Vec<String>,
  ) -> VerbatimOutput {
    let total = lines.len();
    let matched = self.matches(&lines);
    let keep = Self::window_numbers(&matched, total, usize::MAX);
    VerbatimOutput::windowed(producer, total, Self::reproduce(lines, &keep))
  }

  /// [`Self::window`], stopped at `limit` reproduced lines, with the rest
  /// counted and the cap named as the reason.
  ///
  /// # Why a budget is not a position
  ///
  /// The rule this type exists for is "lines are selected by matching,
  /// not by position", and the measured defect is nix keeping the *last*
  /// twenty-five lines: `b07-long-log`'s only real error sits at line
  /// 1 961 of 2 002 and falls outside that window, so the twenty-five
  /// lines nix prints are twenty-five lines of `[1999/2000] CC`.
  ///
  /// A budget does not reintroduce that. The matching happens first and
  /// decides *which* lines are candidates; the budget decides only *how
  /// many* of them fit, and the matches are served before their context,
  /// so the first thing that went wrong is the last thing to be dropped.
  /// Under a budget of one, `b07-long-log` reproduces line 1 961 and
  /// nothing else, where nix reproduces lines 1 978 to 2 002 and not the
  /// cause. `tests/bdd_log_selection.rs` measures that difference rather
  /// than asserting it.
  ///
  /// The budget is a parameter of the operation and not a field of the
  /// selection, which is what keeps "a selection holds no position"
  /// true: there is still nowhere on a [`LogSelection`] to write an
  /// offset, a head count or a tail count, and a caller holding one
  /// cannot cut a log with it.
  ///
  /// # Who needs one
  ///
  /// A surface with a screen budget rather than a report's budget: the
  /// recap a debug session prints above its first prompt, which has to
  /// leave room for the prompt. A failure report has no such constraint
  /// and uses [`Self::window`].
  ///
  /// # What the trailing gap says
  ///
  /// [`ElisionReason::Capped`], naming the limit, but only when the
  /// budget is what shortened the window. When the whole window fits,
  /// the trailing gap is [`ElisionReason::Unmatched`] exactly as it is
  /// for [`Self::window`], because nothing was capped. The reason is
  /// derived from what happened rather than from which method was
  /// called, so a bounded window that had nothing to bound is
  /// indistinguishable from an unbounded one - which is the truth.
  #[must_use]
  pub fn bounded(
    self,
    producer: impl Into<String>,
    lines: Vec<String>,
    limit: NonZeroUsize,
  ) -> VerbatimOutput {
    let total = lines.len();
    let budget = limit.get();
    let matched = self.matches(&lines);
    let keep = Self::window_numbers(&matched, total, budget);
    let whole = Self::window_numbers(&matched, total, usize::MAX);
    let tail = if whole.len() > keep.len() {
      ElisionReason::Capped { limit: budget }
    } else {
      ElisionReason::Unmatched
    };
    VerbatimOutput::windowed_with(
      producer,
      total,
      Self::reproduce(lines, &keep),
      tail,
    )
  }
}
