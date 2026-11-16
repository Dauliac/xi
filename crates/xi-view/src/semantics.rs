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
  /// This is the only truncating constructor, and it computes the
  /// [`Elision`] itself. A caller cannot drop content without the
  /// omission becoming part of the value.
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
  /// truncating constructor. A fold is not a prefix: a trace's own
  /// frames are interleaved with the foreign ones rather than sitting
  /// in front of them, so a cap cannot express one. Like every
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

/// When a remedy applies.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Applicability {
  /// Always worth suggesting for this finding.
  Always,
  /// Only under a stated condition.
  When(String),
}

/// Something the operator can run.
///
/// A remedy belongs to the *finding*, never to the row, which is why
/// [`Remedies`] deduplicates by command: seven stale inputs produce one
/// `xi update`.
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
  /// A remedy that always applies.
  #[must_use]
  pub fn always(command: impl Into<String>, what: impl Into<String>) -> Self {
    Self {
      command:       command.into(),
      what:          what.into(),
      applicability: Applicability::Always,
    }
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

/// A value in a record.
///
/// There is no free-form "styled" variant, and no variant carries an ink,
/// a glyph or a width. `State` carries a severity because severity is
/// meaning; how it is drawn is the renderer's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
  /// Plain prose.
  Text(String),
  /// A quantity with its noun.
  Count {
    /// How many.
    n:    u64,
    /// What of.
    unit: String,
  },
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
}

/// What kind of path a reference names.
///
/// The kind decides the one rooting claim the path is spelled with, which
/// is exactly why the model carries the kind rather than a prefixed
/// string: see [`PathRef::spelled`], which is the only place that claim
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
