//! The semantic vocabulary every view model is built from.
//!
//! Nothing here names an ink, a glyph, a width or a terminal. Each type
//! carries *meaning*; a renderer maps meaning to appearance. That is the
//! whole of the facade rule, expressed as types rather than as prose.

use core::{num::NonZeroUsize, time::Duration};

/// A settled severity.
///
/// The tokens specification defines exactly four semantic hues (danger,
/// warning, success, accent) and requires that severity never depend on hue
/// alone: a glyph **and** the severity word must both carry it. That only
/// works if the model carries the meaning and the renderer owns both
/// channels, which is why this enum has four variants and no colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Outcome {
  /// Danger. The thing did not work.
  Fail,
  /// Warning. The thing worked but needs attention.
  Warn,
  /// Accent. A neutral statement of fact.
  Info,
  /// Success. The thing worked.
  Ok,
}

impl Outcome {
  /// The severity word. A renderer MUST print this (or a translation of
  /// it); it is the channel that survives having colour stripped.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Fail => "fail",
      Self::Warn => "warn",
      Self::Info => "info",
      Self::Ok => "ok",
    }
  }

  /// Sort key for worst-first ordering. Lower is worse.
  #[must_use]
  pub const fn rank(self) -> u8 {
    match self {
      Self::Fail => 0,
      Self::Warn => 1,
      Self::Info => 2,
      Self::Ok => 3,
    }
  }

  /// Whether this outcome should make the invocation exit non-zero.
  #[must_use]
  pub const fn is_failure(self) -> bool {
    matches!(self, Self::Fail)
  }
}

/// Why a row did not run.
///
/// There is no `Unknown` variant and no bare `Skipped`. Every variant
/// carries the cause, so a skipped row that does not say why is not
/// representable: this is the type-level form of "a `StatusList` row that
/// did not run says why".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SkipCause {
  /// An earlier step in the same sequence failed, naming that step.
  EarlierStepFailed {
    /// The step whose failure stopped this one.
    step: String,
  },
  /// Something this row needed was not available.
  DependencyUnavailable {
    /// What was missing.
    what: String,
  },
  /// The row does not apply to this host, scope or platform.
  NotApplicable {
    /// Why it does not apply.
    because: String,
  },
  /// The run was cancelled before this row started.
  Cancelled {
    /// What cancelled it.
    because: String,
  },
  /// A filter excluded it, naming the flag that would include it.
  FilteredOut {
    /// The flag spelling that would have included this row.
    flag: String,
  },
}

impl SkipCause {
  /// The cause as a sentence fragment an operator can act on.
  #[must_use]
  pub fn describe(&self) -> String {
    match self {
      Self::EarlierStepFailed { step } => {
        format!("earlier step `{step}` failed")
      },
      Self::DependencyUnavailable { what } => format!("{what} unavailable"),
      Self::NotApplicable { because } => format!("not applicable: {because}"),
      Self::Cancelled { because } => format!("cancelled: {because}"),
      Self::FilteredOut { flag } => {
        format!("filtered out; `{flag}` includes it")
      },
    }
  }
}

/// The state of one row in a `StatusList` or a `StepBoard`.
///
/// A step whose membership is known before the run starts is still shown
/// (`Pending`), because omitting it would understate the work.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowState {
  /// Settled, with its severity.
  Settled(Outcome),
  /// Declared but not started.
  Pending,
  /// Started and still going.
  Running,
  /// Did not run, and says why.
  Skipped(SkipCause),
}

impl RowState {
  /// The severity word plus, for a skipped row, its cause.
  #[must_use]
  pub fn word(&self) -> String {
    match self {
      Self::Settled(outcome) => outcome.word().to_owned(),
      Self::Pending => "pending".to_owned(),
      Self::Running => "running".to_owned(),
      Self::Skipped(cause) => format!("skipped({})", cause.describe()),
    }
  }

  /// The settled outcome, if this row has settled.
  #[must_use]
  pub const fn outcome(&self) -> Option<Outcome> {
    match self {
      Self::Settled(outcome) => Some(*outcome),
      _ => None,
    }
  }

  /// Whether this row will not change again.
  ///
  /// Distinct from [`RowState::outcome`]: a skipped row produced no
  /// outcome, but it is as final as a settled one. An n-of-m progress
  /// count reads on THIS quantity (bead xi-kudt) - counting
  /// outcome-production instead left a successful `xi ci` on a remote
  /// flake reading 6 of 7 forever, because its health check skips.
  #[must_use]
  pub const fn is_final(&self) -> bool {
    matches!(self, Self::Settled(_) | Self::Skipped(_))
  }
}

/// A duration, carrying whether it was measured or predicted.
///
/// Both resolve the *same* intention: the `~` spelling a renderer gives a
/// prediction already carries the distinction, and encoding it on a second
/// channel breaks when either channel is stripped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Timing {
  /// Observed on this run.
  Measured(Duration),
  /// Estimated from history.
  Predicted(Duration),
}

impl Timing {
  /// The underlying duration.
  #[must_use]
  pub const fn duration(self) -> Duration {
    match self {
      Self::Measured(d) | Self::Predicted(d) => d,
    }
  }

  /// Whether this is an estimate.
  #[must_use]
  pub const fn is_predicted(self) -> bool {
    matches!(self, Self::Predicted(_))
  }
}

/// What a quantity counts.
///
/// Kept distinct because the compressed-wire total and the uncompressed
/// store total are different numbers for the same transfer, and merging
/// them fabricates an overflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
  /// Bytes on the wire.
  CompressedBytes,
  /// Bytes in the store.
  StoreBytes,
  /// Store paths.
  Paths,
  /// Derivations.
  Derivations,
  /// Declared pipeline steps.
  Steps,
  /// Lines of a log or of a file.
  Lines,
  /// Trace frames.
  Frames,
  /// Anything else countable, named by the caller.
  Items,
}

impl Unit {
  /// The unit's word.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::CompressedBytes => "compressed bytes",
      Self::StoreBytes => "store bytes",
      Self::Paths => "paths",
      Self::Derivations => "derivations",
      Self::Steps => "steps",
      Self::Lines => "lines",
      Self::Frames => "frames",
      Self::Items => "items",
    }
  }
}

/// Why content was dropped.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ElisionReason {
  /// A cap was applied.
  Capped {
    /// The cap that was applied.
    limit: usize,
  },
  /// Several items in one identical state collapsed to a count.
  Collapsed {
    /// The state they are all in.
    all_in_state: String,
  },
  /// Withheld unless a flag is passed, naming the flag.
  HiddenBehindFlag {
    /// The flag spelling that reveals them.
    flag: String,
  },
  /// Folded beneath the finding they are instances of.
  FoldedUnderFinding,
  /// Passed over because they did not match what was being looked for.
  ///
  /// The reason a *log window* drops a line. Selection is by matching
  /// rather than by position, so the lines around the match are not
  /// "capped" and not "collapsed": they simply did not match, and the
  /// count of them is what tells a reader the window is a window.
  Unmatched,
  /// Two omissions on one listing, each with its own count and reason.
  ///
  /// An [`Elision`] carries one count and a [`Listing`] carries one
  /// `Elision`, so a listing that dropped content twice for two
  /// different reasons - folded the settled rows away, then capped what
  /// was left - had no way to state both, and one of the two omissions
  /// went unsaid. Built only by [`Elision::then`], which computes the
  /// outer count as the sum of these two, so they always add up to the
  /// omission they sit inside.
  ///
  /// Boxed because this is the one reason that names its own type.
  Twice {
    /// What the first pass dropped.
    first:  Box<Elision>,
    /// What the second pass dropped, out of what the first left.
    second: Box<Elision>,
  },
}

impl ElisionReason {
  /// The reason as a sentence fragment.
  #[must_use]
  pub fn describe(&self) -> String {
    match self {
      Self::Capped { limit } => format!("capped at {limit}"),
      Self::Collapsed { all_in_state } => format!("all {all_in_state}"),
      Self::HiddenBehindFlag { flag } => format!("`{flag}` shows them"),
      Self::FoldedUnderFinding => "folded under this finding".to_owned(),
      Self::Unmatched => "did not match".to_owned(),
      // Both counts, because the reader is owed the split: "all built"
      // tells them nothing was lost and "capped" tells them something
      // was, and a composed elision that printed only the first would
      // be the second lying by omission.
      Self::Twice { first, second } => {
        format!(
          "{} {}, then {} more {}",
          first.omitted(),
          first.reason().describe(),
          second.omitted(),
          second.reason().describe()
        )
      },
    }
  }
}

/// A visible omission.
///
/// The count is a [`NonZeroUsize`], so an `Elision` that elides nothing
/// cannot be built; and the reason is not optional, so a silent cap is not
/// representable. "An omission the reader cannot see is a lie by volume."
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Elision {
  omitted: NonZeroUsize,
  reason:  ElisionReason,
}

impl Elision {
  /// Build an elision of `omitted` items for `reason`.
  #[must_use]
  pub const fn new(omitted: NonZeroUsize, reason: ElisionReason) -> Self {
    Self { omitted, reason }
  }

  /// Build an elision, or `None` when nothing was actually omitted.
  #[must_use]
  pub fn of(omitted: usize, reason: ElisionReason) -> Option<Self> {
    NonZeroUsize::new(omitted).map(|n| Self::new(n, reason))
  }

  /// Two omissions on one listing, as the single elision it may hold.
  ///
  /// The total is the sum, computed here rather than passed in, for the
  /// same reason every truncating constructor of [`Listing`] computes
  /// its own: a caller cannot state a total that disagrees with the two
  /// omissions it is made of, so [`Listing::total`] is still the number
  /// of items the caller handed in.
  ///
  /// `first` is the pass that ran first, and the order is not cosmetic:
  /// `second` dropped items out of what `first` left, not out of the
  /// original, so swapping them would misstate what each pass saw.
  #[must_use]
  pub fn then(first: Self, second: Self) -> Self {
    Self {
      omitted: first.omitted.saturating_add(second.omitted.get()),
      reason:  ElisionReason::Twice {
        first:  Box::new(first),
        second: Box::new(second),
      },
    }
  }

  /// How many items were dropped.
  #[must_use]
  pub const fn omitted(&self) -> usize {
    self.omitted.get()
  }

  /// Why they were dropped.
  #[must_use]
  pub const fn reason(&self) -> &ElisionReason {
    &self.reason
  }
}

/// A sequence that states what it dropped.
///
/// Every truncating component holds its content in a `Listing`. The
/// truncating constructors compute the [`Elision`] themselves, so a cap
/// cannot be applied without the omission becoming visible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing<T> {
  shown:  Vec<T>,
  elided: Option<Elision>,
}

impl<T> Listing<T> {
  /// Everything is shown; nothing was dropped.
  #[must_use]
  pub const fn all(shown: Vec<T>) -> Self {
    Self {
      shown,
      elided: None,
    }
  }

  /// Show at most `limit` items and record the rest as an elision.
  #[must_use]
  pub fn capped(items: Vec<T>, limit: usize) -> Self {
    Self::capped_with(items, limit, ElisionReason::Capped { limit })
  }

  /// Show at most `limit` items, recording the rest with a stated reason.
  ///
  /// The first of three truncating constructors - the others are
  /// [`Self::folding`] and [`Self::folding_then_capped`] - and like both
  /// of them it computes the [`Elision`] itself. A caller cannot drop
  /// content without the omission becoming part of the value. (This
  /// paragraph read "the only truncating constructor" for as long as it
  /// was true, which was until the first fold needed one.)
  #[must_use]
  pub fn capped_with(
    mut items: Vec<T>,
    limit: usize,
    reason: ElisionReason,
  ) -> Self {
    let dropped = items.len().saturating_sub(limit);
    items.truncate(limit);
    Self {
      shown:  items,
      elided: Elision::of(dropped, reason),
    }
  }

  /// Show only the items `keep` accepts, recording the rest with a
  /// stated reason.
  ///
  /// The partitioning sibling of [`Self::capped_with`], and the second
  /// of the three truncating constructors. A fold is not a prefix: a
  /// trace's own frames are interleaved with the foreign ones rather
  /// than sitting in front of them, so a cap cannot express one. Like every
  /// truncating constructor here it computes the [`Elision`] itself, so
  /// a caller cannot drop content without the count and the reason
  /// becoming part of the value.
  #[must_use]
  pub fn folding(
    items: Vec<T>,
    reason: ElisionReason,
    keep: impl FnMut(&T) -> bool,
  ) -> Self {
    let total = items.len();
    let shown: Vec<T> = items.into_iter().filter(keep).collect();
    Self {
      elided: Elision::of(total - shown.len(), reason),
      shown,
    }
  }

  /// Fold, then cap whatever the fold left.
  ///
  /// The two truncating constructors above bound two different things
  /// and neither bounds the other. A fold bounds the items in the state
  /// it folds and says nothing about the rest; a cap bounds the whole
  /// and so cannot prefer the items carrying news. A dependency graph
  /// needs both - fold the finished rows, which are the long part of a
  /// settled build, then cap what is left, which is the long part of a
  /// wide one - and a `Listing` holds one [`Elision`], so the two
  /// omissions are composed into it by [`Elision::then`] rather than
  /// one of them being silently dropped.
  ///
  /// The fold runs first, and that order is the point: a cap applied
  /// first would spend its whole budget on the very items the fold was
  /// about to remove.
  ///
  /// Like both of its halves it computes the omission itself, and since
  /// the composed count is their sum, [`Self::total`] is still the
  /// length of `items`. Either pass dropping nothing leaves the other's
  /// reason standing alone, because an elision of nothing is not
  /// representable and a composed one with an empty half would be a
  /// count with no meaning.
  #[must_use]
  pub fn folding_then_capped(
    items: Vec<T>,
    reason: ElisionReason,
    keep: impl FnMut(&T) -> bool,
    limit: usize,
  ) -> Self {
    let folded = Self::folding(items, reason, keep);
    let capped = Self::capped(folded.shown, limit);
    let elided = match (folded.elided, capped.elided) {
      (Some(fold), Some(cap)) => Some(Elision::then(fold, cap)),
      (fold, cap) => fold.or(cap),
    };
    Self {
      shown: capped.shown,
      elided,
    }
  }

  /// Nothing is shown; the whole set collapsed to a counted line because
  /// every member is in one identical state.
  #[must_use]
  pub fn collapsed(count: usize, all_in_state: impl Into<String>) -> Self {
    Self {
      shown:  Vec::new(),
      elided: Elision::of(count, ElisionReason::Collapsed {
        all_in_state: all_in_state.into(),
      }),
    }
  }

  /// The items a renderer should draw.
  #[must_use]
  pub fn shown(&self) -> &[T] {
    &self.shown
  }

  /// The omission, when there is one.
  #[must_use]
  pub const fn elided(&self) -> Option<&Elision> {
    self.elided.as_ref()
  }

  /// Shown plus omitted.
  #[must_use]
  pub fn total(&self) -> usize {
    self.shown.len() + self.elided.as_ref().map_or(0, Elision::omitted)
  }

  /// Whether the listing has no members at all.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.total() == 0
  }
}

impl<T> Default for Listing<T> {
  fn default() -> Self {
    Self::all(Vec::new())
  }
}

/// When a remedy applies, and whether xi may run it unasked.
///
/// Three answers to one question, because "every suggestion states its
/// applicability" is only worth asserting if the answers differ in what
/// they permit. [`Always`](Self::Always) and [`When`](Self::When) are
/// for a person to read and a person to run.
/// [`Machine`](Self::Machine) is the one answer that permits automatic
/// application, and it is a *tag on the remedy's own command* rather
/// than a second command beside it: xi applies the fix by running the
/// line it printed, so there is no apply command an operator could not
/// also see.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Applicability {
  /// Always worth suggesting for this finding. A person runs it.
  Always,
  /// Only under a stated condition. A person runs it, having judged the
  /// condition met; xi cannot judge it.
  When(String),
  /// A mechanical edit with one correct outcome, which xi may make
  /// itself.
  Machine,
}

impl Applicability {
  /// Whether xi may apply this without being asked again.
  ///
  /// The single predicate behind "only machine-applicable ones MAY be
  /// applied automatically". A caller that wants to run something asks
  /// this, rather than each caller deciding which variants it trusts.
  #[must_use]
  pub const fn is_machine_applicable(&self) -> bool {
    matches!(self, Self::Machine)
  }
}

/// Something the operator can run.
///
/// A remedy belongs to the *finding*, never to the row, which is why
/// [`Remedies`] deduplicates by command: seven stale inputs produce one
/// `xi update`.
///
/// Every remedy states an [`Applicability`], because the constructors
/// are the only way to build one and each of them sets it. There is no
/// default and no `Option`, so "this suggestion did not say whether it
/// could be applied" is not a value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Remedy {
  /// The command, spelled the way the operator would type it.
  pub command:       String,
  /// What running it achieves.
  pub what:          String,
  /// When it applies.
  pub applicability: Applicability,
}

impl Remedy {
  /// A remedy that always applies, for a person to run.
  #[must_use]
  pub fn always(command: impl Into<String>, what: impl Into<String>) -> Self {
    Self {
      command:       command.into(),
      what:          what.into(),
      applicability: Applicability::Always,
    }
  }

  /// A remedy that applies only under `condition`.
  ///
  /// The condition is the judgement xi is not making. It is stated
  /// rather than implied, because a suggestion printed without its
  /// condition reads as one that always applies.
  #[must_use]
  pub fn when(
    command: impl Into<String>,
    what: impl Into<String>,
    condition: impl Into<String>,
  ) -> Self {
    Self {
      command:       command.into(),
      what:          what.into(),
      applicability: Applicability::When(condition.into()),
    }
  }

  /// A mechanical fix xi may apply itself: an option rename, a spelling
  /// correction, anything with one correct outcome and no judgement in
  /// it.
  #[must_use]
  pub fn machine(command: impl Into<String>, what: impl Into<String>) -> Self {
    Self {
      command:       command.into(),
      what:          what.into(),
      applicability: Applicability::Machine,
    }
  }

  /// The command xi may run on the operator's behalf, when it may run
  /// one at all.
  ///
  /// `None` for everything that needs judgement, which is the whole of
  /// "the rest MUST be printed and never executed": an executor reading
  /// this cannot reach the text of a suggestion it is not allowed to
  /// apply, and does not have to re-derive which variants those are.
  #[must_use]
  pub fn apply_command(&self) -> Option<&str> {
    self
      .applicability
      .is_machine_applicable()
      .then_some(self.command.as_str())
  }
}

/// An ordered set of remedies, deduplicated by command.
///
/// Insertion order is preserved so rendering is deterministic, and the
/// first occurrence wins so the worst-first ordering of findings decides
/// which description survives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remedies {
  entries: Vec<Remedy>,
}

impl Remedies {
  /// An empty set.
  #[must_use]
  pub const fn new() -> Self {
    Self {
      entries: Vec::new(),
    }
  }

  /// Add a remedy unless its command is already present.
  pub fn push(&mut self, remedy: Remedy) {
    if !self.entries.iter().any(|e| e.command == remedy.command) {
      self.entries.push(remedy);
    }
  }

  /// The remedies, in insertion order.
  #[must_use]
  pub fn entries(&self) -> &[Remedy] {
    &self.entries
  }

  /// Whether there are none.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.entries.is_empty()
  }

  /// The ones xi may apply itself, in insertion order.
  ///
  /// The model answers "what is safe to run", rather than each surface
  /// filtering [`entries`](Self::entries) with its own idea of which
  /// applicabilities count. The rest are still in `entries`, because
  /// they are still printed; they are only never run.
  pub fn machine_applicable(&self) -> impl Iterator<Item = &Remedy> {
    self
      .entries
      .iter()
      .filter(|remedy| remedy.applicability.is_machine_applicable())
  }
}

impl FromIterator<Remedy> for Remedies {
  fn from_iter<I: IntoIterator<Item = Remedy>>(iter: I) -> Self {
    let mut out = Self::new();
    for remedy in iter {
      out.push(remedy);
    }
    out
  }
}

/// The rule that is excluding a file, named the way `git check-ignore
/// -v` names it.
///
/// It is a value rather than a sentence because the operator has to go
/// and edit it: "something in your .gitignore" is not a place, and
/// `.gitignore:12` is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IgnoreRule {
  /// The file the rule is written in, such as `.gitignore` or
  /// `.git/info/exclude`.
  pub source:  String,
  /// Which line of it.
  pub line:    u32,
  /// The pattern, as written.
  pub pattern: String,
}

impl IgnoreRule {
  /// The rule at `source:line`, spelled `pattern`.
  #[must_use]
  pub fn new(
    source: impl Into<String>,
    line: u32,
    pattern: impl Into<String>,
  ) -> Self {
    Self {
      source: source.into(),
      line,
      pattern: pattern.into(),
    }
  }
}

impl core::fmt::Display for IgnoreRule {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}:{}: {}", self.source, self.line, self.pattern)
  }
}

/// A file the flake needs that never reached the store, and why.
///
/// # Why this is a type and not two calls to [`Remedy::always`]
///
/// Nix's advice for a source file it cannot find is "add it to git".
/// For a file a rule is *excluding*, `git add` exits zero and does
/// nothing: the operator runs the advice, sees no error, retries the
/// build and gets the same failure. The corrected remedy is the forcing
/// form, and it is a different remedy rather than the same one with a
/// flag, because it also has a different applicability: `--force`
/// overrides a rule somebody wrote on purpose, and the rule may be
/// there because the file holds a secret.
///
/// So the remedy is *derived* from which case this is, by
/// [`remedy`](Self::remedy), and there is no constructor that takes a
/// command. A caller who did not notice the file was ignored cannot
/// hand the no-op to the ignored case, because the only way to build
/// the ignored case is [`ignored`](Self::ignored), and it names the
/// rule.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MissingSource {
  /// Always a working-tree path: it is the only kind `git add` takes.
  path: PathRef,
  /// The rule excluding it, when one is. The discriminator.
  rule: Option<IgnoreRule>,
}

impl MissingSource {
  /// A file git has never been told about, with nothing excluding it.
  ///
  /// The path is taken as text and the [`PathKind`] is settled here, so
  /// the kind is not the caller's to choose: a missing source is always
  /// a working-tree path, which is the only kind `git add` takes and the
  /// only kind a renderer will spell with a `./`.
  #[must_use]
  pub fn untracked(path: impl Into<String>) -> Self {
    Self {
      path: PathRef::worktree(path),
      rule: None,
    }
  }

  /// A file a rule is excluding, which is the case nix gets wrong.
  #[must_use]
  pub fn ignored(path: impl Into<String>, rule: IgnoreRule) -> Self {
    Self {
      path: PathRef::worktree(path),
      rule: Some(rule),
    }
  }

  /// The file.
  #[must_use]
  pub const fn path(&self) -> &PathRef {
    &self.path
  }

  /// The rule excluding it, when one is.
  #[must_use]
  pub const fn rule(&self) -> Option<&IgnoreRule> {
    self.rule.as_ref()
  }

  /// Whether a rule is excluding it.
  #[must_use]
  pub const fn is_ignored(&self) -> bool {
    self.rule.is_some()
  }

  /// The remedy that actually works for this file.
  ///
  /// Derived, never chosen: the plain `git add` nix advises is only
  /// reachable through [`untracked`](Self::untracked), and the ignored
  /// case always gets the forcing form with the rule named beside it.
  #[must_use]
  pub fn remedy(&self) -> Remedy {
    let spelled = self.path.spelled();
    // Nothing is excluding it, so staging it is mechanical: one correct
    // outcome, no judgement, nothing of the operator's overridden.
    let Some(rule) = &self.rule else {
      return Remedy::machine(
        format!("git add {spelled}"),
        "stage it so the flake's source includes it",
      );
    };
    // `--force` overrides a rule a person wrote. That is a judgement,
    // and the rule is named so they can make it.
    Remedy::when(
      format!("git add --force {spelled}"),
      format!("stage it despite {rule}"),
      "excluding it was not deliberate",
    )
  }
}

/// A fact that is absent, and why.
///
/// Absence is an answer. A missing optional fact is rendered absent rather
/// than having its row omitted, because a dropped row and an unsupported
/// one are indistinguishable to a reader who does not know the schema.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Absence {
  /// Why the fact is not there, in words.
  pub because: String,
}

impl Absence {
  /// State an absence.
  #[must_use]
  pub fn new(because: impl Into<String>) -> Self {
    Self {
      because: because.into(),
    }
  }
}

/// A measured size in bytes, and the one place bytes become text.
///
/// # Why a type, and not a `u64` and a `format!`
///
/// MEASURED rather than argued. Before this existed the workspace
/// spelled a byte count at three sites, in three crates, three ways,
/// and `12_884_901_888` reached an operator differently from each:
///
/// | site | spelling | reads |
/// | ---- | -------- | ----- |
/// | `xi_nixos::generations::bytes_to_gb_string` | `{:.1} GB`, divided by 1024^3 | `12.0 GB` |
/// | `xi_core::sources::deployment::ClosureStats::human_size` | a 1024 ladder | `12.0 GiB` |
/// | `xi_deploy::push::preflight::gib` | KiB to GiB only | `12.0 GiB` |
///
/// Two spellings of one unit, one of them labelled `GB` while dividing
/// by 1024, and a third that can only ever say `GiB` - and all three in
/// *consumer* crates, which is the layer rule broken rather than a style
/// quibble: a consumer names a token and never picks the bytes.
///
/// # The facade owns the spelling, the atoms own the ink
///
/// Exactly as [`PathRef::spelled`] does, for the sentence
/// `xi-design-semantic`'s `PathAtom::spelled` states: "the atoms name
/// the *ink*; the facade names the spelling". A size scaled at the
/// component tier and scaled again by [`Plain`](crate::Plain) would be
/// the duplicate `LIST_RULE` already is, except worse - two renderers
/// disagreeing about a separator is a styling difference, and two
/// renderers disagreeing about whether a closure is `12.0 GiB` or
/// `12884901888 B` is two different answers. Both renderers call this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteSize(u64);

impl ByteSize {
  /// The ladder, binary because the store's own numbers are.
  ///
  /// `nix path-info -S` reports `closureSize` as a byte count and `-Sh`
  /// scales it by 1024 and spells the result `GiB`. xi scales its own -
  /// `design.md` section 7: "`-Sh` asks nix to format the number, and
  /// formatting a number is not a fact" - so this ladder has to agree
  /// with the one an operator sees when they run `nix` themselves, or
  /// one closure reads as two sizes.
  const LADDER: &'static [&'static str] = &["B", "KiB", "MiB", "GiB", "TiB"];

  /// The step between two rungs.
  const STEP: f64 = 1024.0;

  /// Name a size in bytes.
  #[must_use]
  pub const fn of(bytes: u64) -> Self {
    Self(bytes)
  }

  /// The size, in bytes.
  ///
  /// Bytes, never a scaled float: this is the value, and which rung to
  /// scale it onto is a presentation decision [`spelled`](Self::spelled)
  /// takes once.
  #[must_use]
  pub const fn bytes(self) -> u64 {
    self.0
  }

  /// The size as a reader meets it.
  ///
  /// Whole bytes below a kibibyte, one decimal above it. The decimal is
  /// dropped on the bottom rung deliberately: the next digit of `512 B`
  /// would be a fraction of a byte, and a reader being told a number
  /// that small wants the number.
  ///
  /// The top rung is a floor rather than an overflow - a closure past a
  /// pebibyte is spelled in tebibytes, because indexing off the end of
  /// [`LADDER`](Self::LADDER) would be a panic on a display path.
  #[must_use]
  pub fn spelled(self) -> String {
    if self.0 < 1024 {
      return format!("{} {}", self.0, Self::LADDER[0]);
    }
    #[expect(
      clippy::cast_precision_loss,
      reason = "a size this is asked to spell is a store closure, and the \
                digit f64 would drop sits far below the one decimal this \
                renders"
    )]
    let mut scaled = self.0 as f64;
    let mut rung = 0;
    while scaled >= Self::STEP && rung + 1 < Self::LADDER.len() {
      scaled /= Self::STEP;
      rung += 1;
    }
    format!("{scaled:.1} {}", Self::LADDER[rung])
  }
}

/// A value in a record.
///
/// There is no free-form "styled" variant, and no variant carries an ink,
/// a glyph or a width. `State` carries a severity because severity is
/// meaning; how it is drawn is the renderer's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
  /// Plain prose.
  Text(String),
  /// Several names, in the order the producer listed them.
  ///
  /// A list rather than a joined string, because joining is choosing a
  /// character and the character is the renderer's. Until this variant
  /// existed, `crates/xi-search/src/offline.rs` wrote
  /// `rec.packages.join(", ")` and carried a comment saying it had no
  /// choice: `Text`, `Count`, `Absent`, `State`, `Path` and `Origin`
  /// between them had nowhere to put a list, so the one surviving
  /// formatting decision in a crate that had otherwise stopped
  /// formatting bytes was a separator a consumer picked. Bead xi-unv7.
  ///
  /// `Text` is still right for prose that happens to contain commas.
  /// The distinction is whose the commas are: the producer's words, or
  /// punctuation between items the producer handed over separately.
  ///
  /// Unbounded by construction, like `Text` and unlike every other
  /// variant - which is why `xi-design-component`'s `write_keyval` fits
  /// this one too. It fitted `Text` alone before this landed, and the
  /// reason it gave for that ("the one variant whose length is
  /// unbounded by construction") now has two members.
  List(Vec<String>),
  /// A quantity with its noun.
  Count {
    /// How many.
    n:    u64,
    /// What of.
    unit: String,
  },
  /// A measured size, in bytes.
  ///
  /// # Why [`Count`](Value::Count) does not fit
  ///
  /// `Count` is a quantity and the noun it counts, and it renders
  /// `{n} {unit}` verbatim - which for a closure is
  /// `12884901888 store bytes`. That is not a smaller version of the
  /// right answer; it is the number no reader can act on, and it is the
  /// reason all three byte formatters this variant retires were written
  /// in consumer crates in the first place. There was nowhere else for a
  /// size to land.
  ///
  /// The distinction is whether the unit is the producer's or the
  /// value's. A `Count`'s noun is the producer's: it names what is being
  /// counted - paths, derivations, lines - and no two of those are
  /// interconvertible, so a renderer that rescaled one would be lying. A
  /// size's unit is the *value's*: `B`, `KiB` and `GiB` are one quantity
  /// at three magnitudes, which rung it lands on is a question about how
  /// big it happens to be, and that is exactly the kind of question a
  /// renderer is for.
  ///
  /// So this carries bytes and nothing else. [`ByteSize::spelled`] is
  /// where the rung is chosen, once, for both renderers.
  ///
  /// `u64` and not `ByteSize`, deliberately: every other variant here
  /// holds the plainest thing that carries the meaning, and a consumer
  /// with a `closureSize` out of `nix path-info` writes
  /// `Value::Size(bytes)` without first learning a type name. The
  /// renderers wrap it.
  Size(u64),
  /// A name this thing ships and does not answer to.
  ///
  /// # Why this is not a `Text`, and not a number at all
  ///
  /// Because it is the variant that makes "no operator-facing output
  /// contains a Nix priority integer" a property of the types.
  ///
  /// The mechanism behind a taken-over name is a Nix profile priority,
  /// an integer answering "which symlink wins inside the union". Nobody
  /// has that question. The question an operator has is "when I type
  /// `fd`, what runs", and `--priority 4` is that mechanism leaking
  /// through a verb: nix's own collision message offers three remedies,
  /// two of which are magic integers and one of which would uninstall the
  /// operator's whole home-manager closure.
  ///
  /// So what is carried here is a `String` that is a binary NAME. There
  /// is no second field and no numeric constructor, so a surface drawing
  /// a shadow has nothing numeric to draw. A [`Text`](Self::Text) would
  /// have carried the same bytes and resolved `at-prose`, which recedes -
  /// and a shadowed name is the fact most likely to explain why
  /// `fd --version` disagrees with what the operator just installed, so a
  /// recessed answer to that question is one they will not find.
  ///
  /// # What it does not carry
  ///
  /// Which element answers instead. That is a *relation between two
  /// names*, and the tier below already has a shape for one - the
  /// qualifier, `default :: nix-shell` - so a surface showing both sides
  /// composes them. Folding the second name in here would make this the
  /// one variant that is a pair, and the pair is the renderer's spelling
  /// rather than the producer's fact.
  ///
  /// # Why a fifth extension
  ///
  /// Section 4 of `openspec/changes/xi-package-verbs`'s design foresaw
  /// four facade extensions and this is a fifth, so it owes a reason.
  /// `InventoryItem::default` is the POSITIVE side of the same fact -
  /// "whether a bare invocation would pick this one" - and the design
  /// calls it "the shadow flag under another name", which it is. What it
  /// has no room for is the negative side, which is not a flag but a name,
  /// and which resolves a different intention on purpose: one is
  /// informational and the other is a warning, exactly as `at-flag-default`
  /// and `at-flag-dirty` already differ.
  Shadow(String),
  /// The fact is not there.
  Absent(Absence),
  /// A value that carries a severity.
  State {
    /// The severity.
    outcome: Outcome,
    /// The value itself.
    text:    String,
  },
  /// A reference to a path, carrying what kind of path it is.
  Path(PathRef),
  /// Where work ran.
  Origin(Origin),
}

impl Value {
  /// Convenience for the common prose case.
  #[must_use]
  pub fn text(s: impl Into<String>) -> Self {
    Self::Text(s.into())
  }

  /// Convenience for a list of names the caller does not own.
  ///
  /// Mirrors [`Value::text`], and for a sharper reason than symmetry.
  /// A consumer holding a `Vec<String>` already has the cheapest path and
  /// should write `Value::List(v)`, which moves. This exists for the
  /// consumer that holds a BORROW - a slice, an iterator, a `&[&str]`
  /// const - because that consumer otherwise reaches for `.join` again
  /// while it works out the conversion, and the `.join` is the thing this
  /// variant exists to take away.
  ///
  /// `AsRef<str>` rather than `Into<String>`, which is the whole point and
  /// was wrong when this shipped. `Into<String>` reads as the more
  /// permissive bound and is not: `IntoIterator for &[&str]` yields
  /// `&&str`, and `String: From<&&str>` is not satisfied, so
  /// `Value::list(NAMES)` over a `const NAMES: &[&str]` failed to compile
  /// with E0277. The paragraph above promised that exact case while the
  /// signature refused it, and the proof it was refused is that this
  /// crate's OWN test had to write
  /// `PACKAGES.iter().map(|name| (*name).to_owned())` - the conversion
  /// the constructor was written to delete. Found by compiling it, not by
  /// reading it.
  ///
  /// The cost is honest and it is why both paths exist: `AsRef<str>`
  /// copies, so an owning caller that came through here would allocate
  /// twice. That caller has `Value::List` and the doc sends it there.
  #[must_use]
  pub fn list<I, S>(items: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
  {
    Self::List(
      items
        .into_iter()
        .map(|item| item.as_ref().to_owned())
        .collect(),
    )
  }
}

/// Prose, as the one conversion a fact list needs.
///
/// [`InventoryItem::facts`](crate::InventoryItem::facts) takes
/// `impl Into<Self>` so a consumer that holds a typed fact writes
/// `.stating(Value::Size(bytes))` and one that holds a sentence still
/// writes `.stating("kernel 6.12")`. Without this the terse call is the
/// one that costs more to write, and the whole point of the typed list
/// is that reaching for the type is the cheap path.
impl From<&str> for Value {
  fn from(text: &str) -> Self {
    Self::Text(text.to_owned())
  }
}

/// Prose a consumer already owns, moved rather than copied.
impl From<String> for Value {
  fn from(text: String) -> Self {
    Self::Text(text)
  }
}

/// What kind of path a reference names.
///
/// The kind decides the one rooting claim the path is spelled with, which
/// is exactly why the model carries the kind rather than a prefixed
/// string: see [`PathRef::spelled`], which is the only place that claim
/// What KIND of thing a flake output is.
///
/// A closed set, and it lives in the facade rather than in `xi-core`
/// for the reason every other view-model type does: the consumer knows
/// the answer and the renderer needs it, so it crosses as a typed field
/// rather than as a word the renderer has to recognise.
///
/// That placement is what makes the design system's `at-kind` row
/// possible. `xi-output-tokens` declined a row for a derivation kind,
/// on the ground that "no pattern distinguishes `openssl-3.4.1` from
/// any other word". Sound about a checker reading bytes, and false
/// about a type: nothing here is recovered from output.
///
/// `xi-core`'s `FlakeOutputKind` is the richer domain enum and maps
/// onto this. The two are deliberately not the same type: that one answers
/// "what did nix say this was"; this one answers "what does a reader need
/// to see beside the name", and a reader needs no word at all for an
/// ordinary derivation.
///
/// So the mapping is deliberately partial, and what it drops is the test
/// of whether that distinction is real:
///
/// | `FlakeOutputKind` | here | why |
/// | ----------------- | ---- | --- |
/// | `Derivation` | nothing | the name is the whole answer |
/// | `Unknown` | nothing | the absence of a kind, not a kind |
/// | `NixosConfiguration` | `Configuration` | one word for every system configuration |
/// | `Test` | `Check` | one word for everything `xi check` runs |
/// | `App`, `Function` | themselves | see each variant for why a reader needs the word |
///
/// `App` and `Function` were added when `xi flake show` was ported onto
/// this set: both were already being printed, as words joined into a
/// description string, and dropping them to fit a seven-variant set would
/// have been a quieter decision than it looks. An app is run rather than
/// built, and a function has nothing else to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OutputKind {
  /// A development shell. `nix-shell`.
  Shell,
  /// A NixOS, Home Manager or Darwin module. `nixos-module`, `module`.
  Module,
  /// A nixpkgs overlay. `nixpkgs-overlay`.
  Overlay,
  /// A library attribute set. `lib`.
  Lib,
  /// A flake template. `template`.
  Template,
  /// A system configuration: home, darwin, system-manager, nixos.
  Configuration,
  /// A check or test case. `vm-test-run`.
  Check,
  /// A runnable app: `{ type = "app"; program = ...; }`.
  ///
  /// Added because a reader does need this word. The set's rule is that an
  /// ordinary derivation needs no kind beside its name, and an app is the
  /// case where that reasoning points the other way: `xi run .#thing` works
  /// and `xi build .#thing` does not, so "this one is run, not built" is
  /// exactly what the column is for.
  App,
  /// An opaque nix function.
  ///
  /// The other word a reader needs, for the opposite reason: a function has
  /// no description to show and no output to build, so an item with no kind
  /// and no prose beside it reads as a broken entry. Saying `function` is
  /// what tells the reader there is nothing missing.
  Function,
}

impl OutputKind {
  /// Every kind, in the order a reader meets them in `xi show`.
  pub const ALL: &'static [Self] = &[
    Self::Shell,
    Self::Module,
    Self::Overlay,
    Self::Lib,
    Self::Template,
    Self::Configuration,
    Self::Check,
    Self::App,
    Self::Function,
  ];

  /// The word a reader sees.
  ///
  /// Exhaustive and wildcard-free, so a kind cannot be added without
  /// its spelling being decided in the same edit as its meaning.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Shell => "nix-shell",
      Self::Module => "module",
      Self::Overlay => "nixpkgs-overlay",
      Self::Lib => "lib",
      Self::Template => "template",
      Self::Configuration => "configuration",
      Self::Check => "check",
      Self::App => "app",
      Self::Function => "function",
    }
  }
}

/// is written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathKind {
  /// A path inside the operator's working tree.
  Worktree,
  /// A path contributed by a flake input.
  Input {
    /// The input's name.
    input: String,
  },
  /// A path in the nix store.
  Store,
  /// A token of the command line.
  Argv,
}

/// A path, with what kind of path it is.
///
/// # One rooting claim, never two
///
/// Every spelling a path can take answers the same question: *relative
/// to what?* A working-tree path answers "to where you are standing" and
/// says so with `./`. A path from an input answers "to that input's
/// root" and says so with `nixpkgs:/`. A store path and an absolute path
/// already carry their root in the text. A span of argv is rooted in the
/// command line, and says `argv:`.
///
/// Exactly one of those claims is made, which is why the fields are
/// private: the prefix is a *spelling*, applied by
/// [`spelled`](Self::spelled), and never part of the value. The
/// constructors strip any claim a caller wrote into the path, so
/// `nixpkgs:./lib/modules.nix` - an input path that also claims to be
/// the local tree - has no way to be built, rather than being a mistake
/// each renderer is trusted not to make.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathRef {
  /// What kind of path this is.
  kind: PathKind,
  /// The path itself, with no rooting claim on it.
  path: String,
}

impl PathRef {
  /// A working-tree path.
  ///
  /// A `./` the caller wrote is dropped: it is the spelling this type
  /// applies, so storing it too would print `.//modules/base.nix`.
  #[must_use]
  pub fn worktree(path: impl Into<String>) -> Self {
    let path = path.into();
    Self {
      path: unclaimed(&path).to_owned(),
      kind: PathKind::Worktree,
    }
  }

  /// A path inside a flake input.
  ///
  /// The path is stored relative to the input's root, with any `./` or
  /// leading `/` a caller wrote removed. `./` would claim the local
  /// tree, which is the one claim this kind must never make, and the
  /// `/` is re-applied by the spelling.
  #[must_use]
  pub fn input(input: impl Into<String>, path: impl Into<String>) -> Self {
    let path = path.into();
    Self {
      path: at_input_root(&path).to_owned(),
      kind: PathKind::Input {
        input: input.into(),
      },
    }
  }

  /// A store path.
  #[must_use]
  pub fn store(path: impl Into<String>) -> Self {
    Self {
      kind: PathKind::Store,
      path: path.into(),
    }
  }

  /// A token of the command line.
  ///
  /// What `report.failure · usage` frames: the variant "whose only
  /// difference is that the frame spans argv rather than a file".
  /// [`PathKind::Argv`] existed from the first draft with no way to
  /// build one, which left the variant describable and unreachable.
  #[must_use]
  pub fn argv(path: impl Into<String>) -> Self {
    Self {
      kind: PathKind::Argv,
      path: path.into(),
    }
  }

  /// What kind of path this is.
  #[must_use]
  pub const fn kind(&self) -> &PathKind {
    &self.kind
  }

  /// The path, with no rooting claim on it.
  ///
  /// This is the value. What an operator reads is
  /// [`spelled`](Self::spelled), and the difference between the two is
  /// the whole of the prefix rule.
  #[must_use]
  pub fn path(&self) -> &str {
    &self.path
  }

  /// The path as an operator reads it, carrying its one rooting claim.
  ///
  /// The only place a path prefix is written. Both renderers call it,
  /// so a working-tree path cannot be spelled `./modules/base.nix` on
  /// one surface and `modules/base.nix` on the next - which is a second
  /// vocabulary for one rule, and the way the two drift apart.
  ///
  /// Unrelated to [`Spelling`], which is a guard rather than a
  /// rendering: that type refuses a bare `UpperCamel` identifier so a
  /// `Debug`-printed variant cannot reach a plan row. This is how one
  /// path is written.
  #[must_use]
  pub fn spelled(&self) -> String {
    match &self.kind {
      // `./` says "relative to where you are standing", which is a
      // claim rather than decoration, so it is made only where it is
      // true. An absolute path already names its own root, and `.//etc`
      // opens nothing.
      PathKind::Worktree if self.path.starts_with('/') => self.path.clone(),
      PathKind::Worktree => format!("./{}", self.path),
      // Rooted at the input rather than at the operator, and never
      // given a `./`, which would claim it is the local tree.
      PathKind::Input { input } => format!("{input}:/{}", self.path),
      PathKind::Store => self.path.clone(),
      PathKind::Argv => format!("argv:{}", self.path),
    }
  }
}

/// A path with any `./` a caller wrote stripped off.
///
/// The claim is the renderer's to make, so carrying it in the value as
/// well is how `.//modules/base.nix` gets printed.
fn unclaimed(path: &str) -> &str {
  let mut rest = path;
  while let Some(stripped) = rest.strip_prefix("./") {
    rest = stripped;
  }
  rest
}

/// A path spelled relative to an input's root, with every rooting claim
/// stripped off.
///
/// Both `./lib/modules.nix` and `/lib/modules.nix` name the same file
/// inside the input; only the second survives, as the `/` the spelling
/// re-applies.
fn at_input_root(path: &str) -> &str {
  let mut rest = path;
  loop {
    let Some(stripped) =
      rest.strip_prefix("./").or_else(|| rest.strip_prefix('/'))
    else {
      return rest;
    };
    rest = stripped;
  }
}

/// Where a piece of work ran.
///
/// An origin is never a boolean: "local" and "on `builder-1`" are two
/// values of one column, not the presence and absence of a flag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Origin {
  /// On this machine.
  Local,
  /// On a remote builder.
  Remote(String),
}

/// A rung of the precedence ladder that supplied a value.
///
/// Every resolved row carries one, so the operator knows which file to
/// edit. It is not optional: a value with no provenance is a value nobody
/// can change.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rung {
  /// The rung's name, as the documentation spells it.
  pub name:   String,
  /// Where it lives, when that is a place.
  pub source: Option<String>,
}

impl Rung {
  /// A rung with no file behind it (a default, a flag).
  #[must_use]
  pub fn named(name: impl Into<String>) -> Self {
    Self {
      name:   name.into(),
      source: None,
    }
  }

  /// A rung backed by a file.
  #[must_use]
  pub fn from_file(name: impl Into<String>, source: impl Into<String>) -> Self {
    Self {
      name:   name.into(),
      source: Some(source.into()),
    }
  }
}

/// A value was spelled the way an internal type spells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotASpelling {
  /// The rejected text.
  pub offending: String,
}

impl core::fmt::Display for NotASpelling {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(
      f,
      "`{}` looks like an internal variant name rather than a spelling an \
       operator could type",
      self.offending
    )
  }
}

impl std::error::Error for NotASpelling {}

/// A value spelled the way the flag, the config key or the documentation
/// spells it.
///
/// `Spelling::new` rejects a bare Rust identifier in `UpperCamel` shape,
/// which is what an enum variant rendered through `Debug` looks like.
/// That is how `destination: refuse (NotAdopted)` and
/// `mechanism: SystemManager` stop being reachable: the only way to put a
/// value in a resolved plan is through a constructor that will not take
/// them.
///
/// The test is narrower than "mixes case" on purpose. Plenty of values an
/// operator really does type carry a capital: `github:NixOS/nixpkgs`,
/// `nixosConfigurations.laptop`, `Juliens-MacBook-Pro`,
/// `/etc/NixOS/flake.nix`. What they all have and a variant name never
/// does is a separator - `-`, `_`, `.`, `/`, `:`, a space - or a
/// lowercase first character. A rule that rejected them would push every
/// porting site into `.expect()`, which is a panic in output code, or
/// into lowercasing real data, which is a lie about it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Spelling(String);

impl Spelling {
  /// Build a spelling, rejecting anything that looks like `Debug` output.
  ///
  /// # Errors
  ///
  /// Returns [`NotASpelling`] when the text is a bare `UpperCamel`
  /// identifier: alphanumerics only, no separator anywhere, first
  /// character an uppercase ASCII letter. That is the shape of a Rust
  /// variant name and nothing else.
  pub fn new(text: impl Into<String>) -> Result<Self, NotASpelling> {
    let text = text.into();
    if Self::is_variant_name(&text) {
      return Err(NotASpelling { offending: text });
    }
    Ok(Self(text))
  }

  /// Whether `text` is a bare `UpperCamel` Rust identifier.
  fn is_variant_name(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
      return false;
    };
    first.is_ascii_uppercase() && chars.all(|c| c.is_ascii_alphanumeric())
  }

  /// The spelling itself.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// A piece of prose attached to a report rather than to a row.
///
/// A finding about the subject is a note below the record, never a value
/// wrapped into a key's column: that is what produced a 138-column line in
/// `xi home status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
  /// Its severity.
  pub outcome: Outcome,
  /// The prose. Wrapping is the renderer's job, not the model's.
  pub text:    String,
}

impl Note {
  /// A note with a severity.
  #[must_use]
  pub fn new(outcome: Outcome, text: impl Into<String>) -> Self {
    Self {
      outcome,
      text: text.into(),
    }
  }
}

/// What kind of thing a report is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubjectKind {
  /// A flake.
  Flake,
  /// A deployment scope.
  Scope,
  /// A host.
  Host,
  /// A cache target.
  Cache,
  /// A command.
  Command,
  /// A package in a nixpkgs channel.
  ///
  /// Added for `xi info <pkg>`, which is a record of one subject in the
  /// sense `ViewName::StatusReport` means it: one named thing, and every
  /// fact the search backend already knows about it. `Flake` would have
  /// been the nearest incumbent and is the wrong claim - the flake a
  /// package came from is not the thing being reported on, and a reader
  /// who sees `flake: ripgrep` has been told something untrue.
  Package,
}

impl SubjectKind {
  /// The kind's word.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Flake => "flake",
      Self::Scope => "scope",
      Self::Host => "host",
      Self::Cache => "cache",
      Self::Command => "command",
      Self::Package => "package",
    }
  }
}

/// The single thing a report is a record of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
  /// What kind of thing.
  pub kind: SubjectKind,
  /// Its name.
  pub name: String,
}

impl Subject {
  /// Name a subject.
  #[must_use]
  pub fn new(kind: SubjectKind, name: impl Into<String>) -> Self {
    Self {
      kind,
      name: name.into(),
    }
  }
}
