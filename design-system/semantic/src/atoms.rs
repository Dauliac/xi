//! The atoms: one value each, one intention each, at the type level.
//!
//! The heading counted them ("the eleven atoms") and the count was wrong
//! by nine before bead xi-hxja touched it. A number in a heading is a
//! second place to maintain the inventory, and
//! `tests/bdd_token_layers.rs` is the first; it asserts the count and
//! fails when it moves, which is what a count is for.
//!
//! > "Each resolves exactly one intention **at the type level**, so a
//! > renderer cannot pass an ink."
//!
//! Every type here holds only the *value*. There is no ink field, no
//! glyph field and no style field, so the sentence above is not a rule a
//! reviewer has to remember.
//!
//! # The one type here that is not an atom
//!
//! [`Annotation`] holds no value and resolves no token, so the opening
//! sentence is about every type here except it. No count, deliberately:
//! the heading above records what a number in prose costs, and one
//! exception is cheaper to state than a tally that needs maintaining.
//!
//! It is the pair that wraps a fact appended to the thing it qualifies,
//! and it is here because a delimiter is vocabulary: the tier that owns
//! meaning owns it, rather than whichever renderer happens to draw one.
//! Its own documentation says why it is not a row.
//!
//! That used to read "exactly one field", which was a true observation
//! standing in for the rule it was evidence of. [`Tally`] has two - a
//! count and its noun - and is not an exception to anything, because
//! both of them are the value. The rule was never about the count of
//! fields; it is about what a field is allowed to be. The
//! measured defect it prevents is in the change's own numbers: a measured
//! duration wore **seven** different inks across 145 occurrences and a
//! store path **three** across 28, one of them brighter than the openable
//! path beside it, because each decision was taken wherever the data
//! happened to be.
//!
//! # What is reused from `xi-view`, and where the line is
//!
//! `xi-view` already carries `Timing`, `Origin`, `PathRef`, `PathKind`
//! and `Unit`. Those are *meaning*, and meaning is the facade's. This
//! module does not redefine one of them: every atom here is built **from**
//! an `xi-view` value, and the only thing it adds is the one thing
//! `xi-view` must never carry, which is how the value resolves.
//!
//! So `Timing::Measured` and `Timing::Predicted` stay the model;
//! [`DurationAtom`] is what they resolve to. `Origin::Local` and
//! `Origin::Remote` stay the model; [`OriginAtom`] is what they resolve
//! to. The division is "what happened" against "how it resolves", and it
//! lands exactly on the crate boundary.
//!
//! # The one `PathKind` with no atom
//!
//! `PathKind::Argv` has none, on purpose, and the requirement says why:
//!
//! > "A store path after a column gap takes its atom's intention, and the
//! > same store path as an argument inside a runnable command line does
//! > not, because inside running text the enclosing construct owns the
//! > ink."
//!
//! [`PathAtom::EnclosedByRunningText`] is that sentence as a variant, and
//! [`PathAtom::token`] returns `None` for it. Without the distinction the
//! rule recolours the word "local" in prose and the `--local` flag, which
//! is how a shape-gated rule starts lying.

use core::time::Duration;

use xi_view::{ByteSize, Origin, OutputKind, PathKind, PathRef, Timing, Unit};

use crate::{component::ComponentToken, space::VerticalSpace};

/// One value a console prints, bound to one component token.
pub trait Atom {
  /// The token this atom always resolves.
  const TOKEN: ComponentToken;

  /// The token this atom always resolves.
  #[must_use]
  fn token(&self) -> ComponentToken {
    Self::TOKEN
  }
}

/// A duration observed on this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationMeasured(Duration);

impl DurationMeasured {
  /// Name a measured duration.
  #[must_use]
  pub const fn of(duration: Duration) -> Self {
    Self(duration)
  }

  /// The duration.
  #[must_use]
  pub const fn get(self) -> Duration {
    self.0
  }
}

impl Atom for DurationMeasured {
  const TOKEN: ComponentToken = ComponentToken::AtDur;
}

/// A duration estimated from history.
///
/// Resolves a *different token* and the **same intention** as
/// [`DurationMeasured`]. That is task 4.7 and it is deliberate: the `~`
/// a renderer puts in front of a prediction already carries the
/// distinction, and a second channel repeating it buys nothing and
/// breaks the moment either channel is stripped. The two tokens exist
/// anyway, because a reader looking a class up needs to find the row
/// that explains the spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationPredicted(Duration);

impl DurationPredicted {
  /// Name a predicted duration.
  #[must_use]
  pub const fn of(duration: Duration) -> Self {
    Self(duration)
  }

  /// The duration.
  #[must_use]
  pub const fn get(self) -> Duration {
    self.0
  }
}

impl Atom for DurationPredicted {
  const TOKEN: ComponentToken = ComponentToken::AtDurPred;
}

/// Whichever of the two a [`Timing`] turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DurationAtom {
  /// Observed.
  Measured(DurationMeasured),
  /// Estimated.
  Predicted(DurationPredicted),
}

impl DurationAtom {
  /// Resolve the facade's `Timing`.
  #[must_use]
  pub const fn of(timing: Timing) -> Self {
    match timing {
      Timing::Measured(d) => Self::Measured(DurationMeasured::of(d)),
      Timing::Predicted(d) => Self::Predicted(DurationPredicted::of(d)),
    }
  }

  /// The token, which differs between the two.
  #[must_use]
  pub const fn token(self) -> ComponentToken {
    match self {
      Self::Measured(_) => DurationMeasured::TOKEN,
      Self::Predicted(_) => DurationPredicted::TOKEN,
    }
  }

  /// The duration.
  #[must_use]
  pub const fn get(self) -> Duration {
    match self {
      Self::Measured(d) => d.get(),
      Self::Predicted(d) => d.get(),
    }
  }
}

impl From<Timing> for DurationAtom {
  fn from(timing: Timing) -> Self {
    Self::of(timing)
  }
}

/// A measured throughput.
///
/// The unit is `xi-view`'s, not a second enumeration of the same nouns:
/// the compressed-wire total and the store total are different numbers
/// for one transfer, and that distinction is meaning, so it belongs to
/// the facade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rate {
  per_second: u64,
  unit:       Unit,
}

impl Rate {
  /// Name a rate.
  #[must_use]
  pub const fn of(per_second: u64, unit: Unit) -> Self {
    Self { per_second, unit }
  }

  /// How much per second.
  #[must_use]
  pub const fn per_second(self) -> u64 {
    self.per_second
  }

  /// Of what.
  #[must_use]
  pub const fn unit(self) -> Unit {
    self.unit
  }
}

impl Atom for Rate {
  const TOKEN: ComponentToken = ComponentToken::AtRate;
}

/// A value that does not have the shape of a git revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotARev {
  /// The rejected text.
  pub offending: String,
}

impl core::fmt::Display for NotARev {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(
      f,
      "`{}` is not a git revision: a rev is 7 to 40 lowercase hex digits",
      self.offending
    )
  }
}

impl core::error::Error for NotARev {}

/// A git revision.
///
/// Validated rather than trusted, for the reason the inventory records:
/// the atom is *word-bounded*, "because an unbounded 7-hex run matches
/// inside a 32-character store hash". A constructor that took any string
/// would move that problem to every call site.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rev(String);

impl Rev {
  /// Name a revision.
  ///
  /// # Errors
  ///
  /// [`NotARev`] when the text is not 7 to 40 lowercase hex digits.
  pub fn new(text: impl Into<String>) -> Result<Self, NotARev> {
    let text = text.into();
    let shaped = (7..=40).contains(&text.len())
      && text
        .chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase());
    if shaped {
      Ok(Self(text))
    } else {
      Err(NotARev { offending: text })
    }
  }

  /// The revision.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Rev {
  const TOKEN: ComponentToken = ComponentToken::AtRev;
}

/// Work that ran on this machine.
///
/// A unit struct, because "local" carries no payload: an origin is never
/// a boolean and never a flag, it is one of two values of one column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OriginLocal;

impl Atom for OriginLocal {
  const TOKEN: ComponentToken = ComponentToken::AtOriginLocal;
}

/// Work that ran somewhere else, naming where.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OriginRemote(String);

impl OriginRemote {
  /// Name the builder.
  #[must_use]
  pub fn of(host: impl Into<String>) -> Self {
    Self(host.into())
  }

  /// The builder.
  #[must_use]
  pub fn host(&self) -> &str {
    &self.0
  }
}

impl Atom for OriginRemote {
  const TOKEN: ComponentToken = ComponentToken::AtOriginRemote;
}

/// Whichever of the two an [`Origin`] turned out to be.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OriginAtom {
  /// Here.
  Local(OriginLocal),
  /// Elsewhere.
  Remote(OriginRemote),
}

impl OriginAtom {
  /// Resolve the facade's `Origin`.
  #[must_use]
  pub fn of(origin: &Origin) -> Self {
    match origin {
      Origin::Local => Self::Local(OriginLocal),
      Origin::Remote(host) => Self::Remote(OriginRemote::of(host.clone())),
    }
  }

  /// The token, which differs between the two because the difference is
  /// meaning: the machine in front of you is not the one doing the work.
  #[must_use]
  pub const fn token(&self) -> ComponentToken {
    match self {
      Self::Local(_) => OriginLocal::TOKEN,
      Self::Remote(_) => OriginRemote::TOKEN,
    }
  }
}

impl From<&Origin> for OriginAtom {
  fn from(origin: &Origin) -> Self {
    Self::of(origin)
  }
}

/// A path the operator can open.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathWorktree(String);

impl PathWorktree {
  /// Name a working-tree path, unprefixed.
  #[must_use]
  pub fn of(path: impl Into<String>) -> Self {
    Self(path.into())
  }

  /// The path, unprefixed. The `./` is the renderer's spelling, not part
  /// of the value.
  #[must_use]
  pub fn path(&self) -> &str {
    &self.0
  }
}

impl Atom for PathWorktree {
  const TOKEN: ComponentToken = ComponentToken::AtPathWork;
}

/// A path inside a flake input.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathInput {
  input: String,
  path:  String,
}

impl PathInput {
  /// Name a path inside `input`.
  #[must_use]
  pub fn of(input: impl Into<String>, path: impl Into<String>) -> Self {
    Self {
      input: input.into(),
      path:  path.into(),
    }
  }

  /// Which input.
  #[must_use]
  pub fn input(&self) -> &str {
    &self.input
  }

  /// The path within it.
  #[must_use]
  pub fn path(&self) -> &str {
    &self.path
  }
}

impl Atom for PathInput {
  const TOKEN: ComponentToken = ComponentToken::AtPathInput;
}

/// A path in the nix store.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathStore(String);

impl PathStore {
  /// Name a store path.
  #[must_use]
  pub fn of(path: impl Into<String>) -> Self {
    Self(path.into())
  }

  /// The path.
  #[must_use]
  pub fn path(&self) -> &str {
    &self.0
  }
}

impl Atom for PathStore {
  const TOKEN: ComponentToken = ComponentToken::AtPathStore;
}

/// Whichever of the four cases a [`PathRef`] turned out to be.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathAtom {
  /// Openable, and the thing the operator is meant to act on.
  Worktree(PathWorktree),
  /// Contributed by an input.
  Input(PathInput),
  /// Ground truth, deliberately recessed.
  Store(PathStore),
  /// Inside a runnable command line, where the enclosing construct owns
  /// the ink. Resolves no token at all; see the module documentation.
  EnclosedByRunningText,
}

impl PathAtom {
  /// Resolve the facade's `PathRef`.
  #[must_use]
  pub fn of(reference: &PathRef) -> Self {
    match reference.kind() {
      PathKind::Worktree => Self::Worktree(PathWorktree::of(reference.path())),
      PathKind::Input { input } => {
        Self::Input(PathInput::of(input.clone(), reference.path()))
      },
      PathKind::Store => Self::Store(PathStore::of(reference.path())),
      PathKind::Argv => Self::EnclosedByRunningText,
    }
  }

  /// The token, or `None` for a path inside running text.
  #[must_use]
  pub const fn token(&self) -> Option<ComponentToken> {
    match self {
      Self::Worktree(_) => Some(PathWorktree::TOKEN),
      Self::Input(_) => Some(PathInput::TOKEN),
      Self::Store(_) => Some(PathStore::TOKEN),
      Self::EnclosedByRunningText => None,
    }
  }

  /// The path as an operator reads it, carrying its one rooting claim.
  ///
  /// `None` for a path inside running text, where the enclosing command
  /// line already carries the text.
  ///
  /// A delegation to [`PathRef::spelled`], and it exists so that holding
  /// an atom is not a reason to compose a spelling by hand. The parts
  /// are reachable - [`PathInput::input`] beside [`PathInput::path`] -
  /// and `format!("{}:{}", input, path)` is the obvious thing to write
  /// and the wrong answer: it drops the `/` that roots the path at the
  /// input. The atoms name the *ink*; the facade names the spelling.
  #[must_use]
  pub fn spelled(&self) -> Option<String> {
    match self {
      Self::Worktree(path) => Some(PathRef::worktree(path.path()).spelled()),
      Self::Input(path) => {
        Some(PathRef::input(path.input(), path.path()).spelled())
      },
      Self::Store(path) => Some(PathRef::store(path.path()).spelled()),
      Self::EnclosedByRunningText => None,
    }
  }
}

impl From<&PathRef> for PathAtom {
  fn from(reference: &PathRef) -> Self {
    Self::of(reference)
  }
}

/// What the operator asked for, spelled the way they would type it
/// again.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Installable(String);

impl Installable {
  /// Name an installable.
  #[must_use]
  pub fn of(spelling: impl Into<String>) -> Self {
    Self(spelling.into())
  }

  /// The installable.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Installable {
  const TOKEN: ComponentToken = ComponentToken::AtInstallable;
}

/// A cache or a host, named as a URI.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Remote(String);

impl Remote {
  /// Name a remote.
  #[must_use]
  pub fn of(uri: impl Into<String>) -> Self {
    Self(uri.into())
  }

  /// The URI.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Remote {
  const TOKEN: ComponentToken = ComponentToken::AtRemote;
}

/// What a thing is called.
///
/// The atom the molecule vocabulary has been describing a slot for since
/// it was written: `Qualifier::PARTS` is `[Part::Name, Part::Separator,
/// Part::Target]`, and `Part::Name` is documented as "the thing being
/// qualified" with nothing behind it to resolve. This is what was
/// missing.
///
/// Validated for nothing, deliberately, and this is the one atom where
/// that is a decision rather than laziness. [`Rev`] validates because an
/// unbounded 7-hex run matches inside a store hash; a name has no shape
/// to validate against, which is exactly why its token answers
/// [`Gating::Declared`](crate::Gating). A constructor that rejected
/// something would be inventing the pattern the gate was told it does
/// not have.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name(String);

impl Name {
  /// Name a thing.
  #[must_use]
  pub fn of(name: impl Into<String>) -> Self {
    Self(name.into())
  }

  /// The name.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Name {
  const TOKEN: ComponentToken = ComponentToken::AtName;
}

/// Which build of a thing.
///
/// Separate from [`Name`] because the two resolve differently - a
/// version recedes behind the name it qualifies - and a single atom
/// holding both could not express that. The facade keeps them as two
/// fields for the same reason.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version(String);

impl Version {
  /// Name a version.
  #[must_use]
  pub fn of(version: impl Into<String>) -> Self {
    Self(version.into())
  }

  /// The version.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Version {
  const TOKEN: ComponentToken = ComponentToken::AtVersion;
}

/// How many members something has, and of what.
///
/// The one atom in this module with two fields, and the module's own
/// opening claim - "every type here has exactly one field, and that
/// field holds the value" - is why that needs saying. The claim's
/// purpose is that there is no ink field, no glyph field and no style
/// field, so a renderer cannot pass an ink. That holds here: both fields
/// are the value. A tally is a count AND its noun or it is a bare
/// integer, and `11` on its own is the shape that was being written as
/// `format!("{} {}", count, noun)` at three sites.
///
/// The noun is a `String` rather than `xi-view`'s `Unit`, because an
/// inventory group names its own ("outputs", "checks", "hosts") and a
/// closed enumeration here would be this tier deciding what a consumer's
/// groups may be called.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tally {
  count: usize,
  noun:  String,
}

impl Tally {
  /// Count members.
  #[must_use]
  pub fn of(count: usize, noun: impl Into<String>) -> Self {
    Self {
      count,
      noun: noun.into(),
    }
  }

  /// How many.
  #[must_use]
  pub const fn count(&self) -> usize {
    self.count
  }

  /// Of what.
  #[must_use]
  pub fn noun(&self) -> &str {
    &self.noun
  }

  /// The tally as a reader meets it.
  ///
  /// The spelling is here and not at the call site for the reason
  /// [`PathAtom::spelled`] gives: the parts are reachable, so
  /// `format!("{count} {noun}")` is the obvious thing to write at three
  /// different sites and three chances to write it differently.
  #[must_use]
  pub fn spelled(&self) -> String {
    format!("{} {}", self.count, self.noun)
  }
}

impl Atom for Tally {
  const TOKEN: ComponentToken = ComponentToken::AtTally;
}

/// A measured size.
///
/// Holds a [`ByteSize`] and not a `u64`, which is the module's rule
/// read exactly as it is written: "every atom here is built **from** an
/// `xi-view` value, and the only thing it adds is the one thing
/// `xi-view` must never carry, which is how the value resolves."
/// [`DurationMeasured`] holds a `Duration` for the same reason. The
/// value is the facade's; the resolution is this tier's.
///
/// # Why there is no second atom here
///
/// `at-dur` has [`DurationPredicted`] beside it, because a measurement
/// and an estimate are two claims and a reader has to be able to tell
/// which one they are being given. A size has no estimate: xi never
/// predicts one. The day something does, that is a second atom and a
/// second row, decided the way the duration pair was - not a `bool` on
/// this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Size(ByteSize);

impl Size {
  /// Name a measured size.
  #[must_use]
  pub const fn of(size: ByteSize) -> Self {
    Self(size)
  }

  /// The size.
  #[must_use]
  pub const fn get(self) -> ByteSize {
    self.0
  }

  /// The size as a reader meets it.
  ///
  /// A delegation to [`ByteSize::spelled`], for the reason
  /// [`PathAtom::spelled`] gives one sentence further on: the parts are
  /// reachable, so dividing by 1024 is the obvious thing to write at a
  /// call site and the wrong answer, because WHICH rung the number
  /// lands on has to be the same through both renderers or one closure
  /// reads as two sizes. The atoms name the ink; the facade names the
  /// spelling.
  #[must_use]
  pub fn spelled(self) -> String {
    self.0.spelled()
  }
}

impl Atom for Size {
  const TOKEN: ComponentToken = ComponentToken::AtSize;
}

/// A name an element does not answer to.
///
/// # One field, and the field is a name
///
/// That sentence is the type. `openspec/changes/xi-package-verbs`'s
/// design states the requirement as a structural one - "`AtShadow` is an
/// atom with one field so that is structural rather than a convention" -
/// and the convention it replaces is "remember not to print the
/// priority". A Nix profile priority is an `i64`, and every `i64` in Rust
/// is one `{}` away from a screen, so the rule cannot be kept by
/// remembering.
///
/// It is kept here instead: this holds a `String` that is a binary name,
/// there is no second field, and there is no constructor that takes a
/// number. A surface drawing a shadow has nothing numeric to draw.
///
/// # Why it holds a name rather than two
///
/// The obvious shape is a pair - the name, and the element that answers
/// to it - and it is wrong for the reason the module's own rule gives:
/// "every atom here is built from an `xi-view` value, and the only thing
/// it adds is the one thing `xi-view` must never carry, which is how the
/// value resolves." A name and the target it resolves to is already a
/// shape this tier has, and it is already a MOLECULE:
/// [`Qualifier`](crate::Qualifier) draws `default :: nix-shell` and would
/// draw `fd :: home-manager-path` with nothing added. What had no row is
/// the single value inside it - the name that lost - and that is what
/// this is.
///
/// So a surface showing both sides composes them, exactly as the
/// inventory row composes a name and a version, and the composition
/// cannot smuggle in a third thing because neither half has room for one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shadow(String);

impl Shadow {
  /// Name a name that something else answers to.
  #[must_use]
  pub fn of(name: impl Into<String>) -> Self {
    Self(name.into())
  }

  /// The name.
  #[must_use]
  pub fn name(&self) -> &str {
    &self.0
  }

  /// The shadow as a reader meets it.
  ///
  /// The name, verbatim, and nothing around it. The words that make it a
  /// sentence - "shadowed by", "answers to" - belong to the component
  /// that places it, for the reason [`PathAtom::spelled`] gives about its
  /// own spelling and [`Qualifier::RULE`](crate::Qualifier::RULE) gives
  /// about its separator: a mark whose padding is decided by the caller
  /// aligns differently in two columns, and a column whose label is
  /// decided by the atom cannot be a column at all.
  ///
  /// It is still a method rather than a bare field read, so the one place
  /// a shadow becomes text is here. The day a shadow needs a mark around
  /// it, this is where it goes and no call site changes.
  #[must_use]
  pub fn spelled(&self) -> String {
    self.0.clone()
  }
}

impl Atom for Shadow {
  const TOKEN: ComponentToken = ComponentToken::AtShadow;
}

/// A fact appended to the thing it qualifies, in the pair this tier owns.
///
/// Bead xi-hxja, the half its first pass could not finish. The name and
/// the version each took a row and the two marks between them took
/// neither: they went through the pen method that applies no ink, which
/// is the method for bytes nobody decided. Measured on `xterm-kitty`
/// before this landed, with the escapes written out:
///
/// ```text
/// ESC[38;5;252m xi ESC[0m  " ("  ESC[38;5;245m 1.2.3 ESC[0m  ")"
/// ```
///
/// The name resolves `ansi_256` 252 and the version 245. The marks
/// resolve nothing, and "nothing" is not absence of colour - it is
/// whatever foreground the operator's terminal is set to, so on a dark
/// theme the punctuation was the *loudest* run on the row, brighter than
/// the identity it exists to set off. The group header's `(11 outputs)`
/// had the same two marks for the same reason.
///
/// # Why this is not its own row
///
/// `mol-flag-label` is one, and the difference is a rule rather than an
/// inconsistency. A chevroned flag wraps content that resolves TWO rows,
/// `at-flag-default` being informational and `at-flag-dirty` a warning,
/// so its delimiters cannot take the content's ink without changing
/// colour along with it; they need a row of their own to stay recessed,
/// which is exactly what that molecule's "two inks, one molecule" says.
/// `mol-qualifier` needs one for the mirror-image reason: ` :: ` stands
/// BETWEEN two facts and belongs to neither, so there is no content
/// whose row it could take.
///
/// A pair wrapping ONE fact has neither problem. It takes that fact's
/// row, so `at-version` and `at-tally` draw their own punctuation in
/// their own ink and a reader meets `(1.2.3)` as one receded unit
/// instead of a value in one strength between two marks in another. The
/// delimiter is decided once here, the ink is decided once at the row,
/// and a call site can express neither.
///
/// What a `mol-annotation` row would buy over this is a delimiter whose
/// ink is independent of its content. No surface in this workspace needs
/// that: both sites that draw a pair wrap content on `ink-3`. The day one
/// wraps content on a hue, the rule above is what says to add the row -
/// and the rule, not the row, is the thing worth having now.
///
/// # The spacing is part of the constant
///
/// For the reason [`Qualifier::RULE`](crate::Qualifier::RULE) gives about
/// its own: a mark whose padding is decided by the caller is a mark that
/// aligns differently in two columns. [`Annotation::OPEN`] therefore
/// carries the gap that separates the pair from the word before it, and a
/// caller has nowhere to put a second one.
///
/// Not an [`Atom`], and that is the claim rather than an omission: this
/// resolves no token, because the token it would resolve is already the
/// one its content resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Annotation;

impl Annotation {
  /// The gap and the opening mark.
  pub const OPEN: &'static str = " (";
  /// The closing mark.
  pub const CLOSE: &'static str = ")";

  /// `fact` as a reader meets it, wrapped and spaced.
  ///
  /// The one place the pair is spelled. It hands back a string rather
  /// than writing, because the two halves of an inventory row need it
  /// for different things: a name column is MEASURED over this spelling
  /// and then DRAWN from it, and a surface whose two halves disagreed by
  /// one cell would pad every versioned row wrong and do it invisibly.
  #[must_use]
  pub fn around(fact: &str) -> String {
    let (open, close) = (Self::OPEN, Self::CLOSE);
    format!("{open}{fact}{close}")
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_prediction_and_a_measurement_resolve_one_intention() {
    assert_ne!(DurationMeasured::TOKEN, DurationPredicted::TOKEN);
    assert_eq!(
      DurationMeasured::TOKEN.intention(),
      DurationPredicted::TOKEN.intention(),
      "the `~` already carries the distinction; a second channel repeating it \
       breaks when either is stripped"
    );
  }

  #[test]
  fn a_rev_is_word_shaped_or_it_is_not_a_rev() {
    // `7551caf`, which is what the reference design actually prints.
    // The fixture read `7551calf`, with an l inserted, and l is not a hex
    // digit, so it asserted that a string no git rev can contain is a
    // valid rev.
    //
    // Established by reading the source rather than by guessing a
    // correction: lab/nix-error-dx/design/xi-design-system.html, which
    // tests/corpus/README.md names as where atom-spans.tsv is extracted
    // from, prints exactly two at-rev spans, `7551caf` and `d1187f8`,
    // and zero occurrences of the eight-character form. The vendored
    // snapshot had drifted from its own stated source.
    //
    // `Rev::new`'s contract, 7 to 40 lowercase hex digits, is the half
    // that was right and is not widened here.
    assert!(Rev::new("7551caf").is_ok());
    assert!(Rev::new("0rw4gdh428adakpd9lj18b7jcpx7cq3n").is_err());
    assert!(Rev::new("7551ca").is_err());
  }

  #[test]
  fn an_annotation_carries_its_own_gap_and_both_marks() {
    // The gap is inside the constant, so the two halves of an inventory
    // row cannot spell it differently - which is the failure a measured
    // column and a drawn one invite.
    assert_eq!(Annotation::around("1.2.3"), " (1.2.3)");
    assert_eq!(Annotation::around("11 outputs"), " (11 outputs)");
  }

  #[test]
  fn an_argv_path_resolves_no_token() {
    let reference = PathRef::argv("/nix/store/0rw4-source");
    assert_eq!(PathAtom::of(&reference).token(), None);
  }

  #[test]
  fn a_store_path_is_more_recessed_than_an_openable_one() {
    let store = ComponentToken::AtPathStore.intention();
    let work = ComponentToken::AtPathWork.intention();
    assert!(
      store.recession() > work.recession() || work.is_hue(),
      "ground truth must never compete with the path above it"
    );
  }
}

/// What KIND of thing an output is.
///
/// Wraps the facade's closed set rather than a word, which is the whole
/// answer to the objection that kept this row out of the inventory: a
/// kind is never recovered from output, so no pattern has to
/// distinguish it from an ordinary word.
///
/// Every kind resolves ONE intention. That is the request, exactly as
/// put: a derivation kind is "a component with a constant color, and
/// then it's reused everywhere". A `nixos-module` that read one way in
/// `xi show` and another in a doctor report would be a vocabulary the
/// reader has to learn twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Kind(OutputKind);

impl Kind {
  /// Name a kind.
  #[must_use]
  pub const fn of(kind: OutputKind) -> Self {
    Self(kind)
  }

  /// The word a reader sees, which the facade owns.
  #[must_use]
  pub const fn word(self) -> &'static str {
    self.0.word()
  }
}

impl Atom for Kind {
  const TOKEN: ComponentToken = ComponentToken::AtKind;
}

/// The output a bare invocation would pick.
///
/// A unit struct, like an origin: `default` carries no payload. It is
/// one of two values of a column, and the column is which flags an
/// output has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlagDefault;

impl Atom for FlagDefault {
  const TOKEN: ComponentToken = ComponentToken::AtFlagDefault;
}

/// The tree the artefact was built from had uncommitted changes.
///
/// A SEPARATE type from [`FlagDefault`], not a variant of one `Flag`
/// enum, because the two resolve different intentions: one is
/// informational and one is a warning. A single enum would have made
/// that difference unstateable at the type level and left it to
/// whichever match arm drew the label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlagDirty;

impl Atom for FlagDirty {
  const TOKEN: ComponentToken = ComponentToken::AtFlagDirty;
}

/// Bytes arriving from somewhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TransferPull(u64);

impl TransferPull {
  /// Name a count of arriving items.
  #[must_use]
  pub const fn of(count: u64) -> Self {
    Self(count)
  }

  /// How many.
  #[must_use]
  pub const fn get(self) -> u64 {
    self.0
  }
}

impl Atom for TransferPull {
  const TOKEN: ComponentToken = ComponentToken::AtTransferPull;
}

/// Bytes leaving for somewhere else.
///
/// Its own type rather than a direction field, for the reason
/// [`FlagDirty`] is its own type: a renderer that took a direction
/// would be a renderer deciding which arrow to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TransferPush(u64);

impl TransferPush {
  /// Name a count of departing items.
  #[must_use]
  pub const fn of(count: u64) -> Self {
    Self(count)
  }

  /// How many.
  #[must_use]
  pub const fn get(self) -> u64 {
    self.0
  }
}

impl Atom for TransferPush {
  const TOKEN: ComponentToken = ComponentToken::AtTransferPush;
}

/// A heading, carrying its own level.
///
/// # Why there is no level argument
///
/// Because the failure this layer exists to prevent is six callers
/// rounding one threshold six ways, and a `level: u8` is that threshold
/// handed back to them. The two constructors name what KIND of heading
/// a caller has, and the level follows: a view answers to one name, and
/// a group inside it is one of several.
///
/// The trailing colon is the row's too, for the same reason. `xi show`
/// prints `packages` with no colon and `Dependency Graph:` with one, and
/// which gets a colon is a convention rather than a decision a caller
/// should be making line by line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Title {
  text:  String,
  group: bool,
}

impl Title {
  /// The name a whole view answers to.
  #[must_use]
  pub fn view(text: impl Into<String>) -> Self {
    Self {
      text:  text.into(),
      group: false,
    }
  }

  /// The name of a group inside a view.
  #[must_use]
  pub fn group(text: impl Into<String>) -> Self {
    Self {
      text:  text.into(),
      group: true,
    }
  }

  /// The heading text, without its punctuation.
  #[must_use]
  pub fn text(&self) -> &str {
    &self.text
  }

  /// Whether a colon follows it.
  ///
  /// A view's name takes one because it introduces everything below it.
  /// A group name does not, because it IS one of the things below.
  #[must_use]
  pub const fn takes_a_colon(&self) -> bool {
    !self.group
  }

  /// How much vertical space precedes it.
  ///
  /// Owned here rather than at the call site, which is the half of the
  /// requirement that is easiest to lose: a heading drawn with the right
  /// ink and the wrong spacing still reads as the wrong level.
  #[must_use]
  pub const fn space_before(&self) -> VerticalSpace {
    if self.group {
      VerticalSpace::SECTION
    } else {
      VerticalSpace::GROUP
    }
  }

  /// The token this heading's level resolves.
  #[must_use]
  pub const fn token(&self) -> ComponentToken {
    if self.group {
      ComponentToken::AtTitleH2
    } else {
      ComponentToken::AtTitleH1
    }
  }
}

/// A sentence a reader reads rather than scans.
///
/// Wraps rather than being wrapped: the measure and the indent are the
/// component's, and what this carries is only the claim that the text is
/// PROSE and therefore takes the body ink. A caller cannot pick that ink
/// because there is no argument to pick it with.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Prose(String);

impl Prose {
  /// Name a sentence.
  #[must_use]
  pub fn of(text: impl Into<String>) -> Self {
    Self(text.into())
  }

  /// The sentence.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Atom for Prose {
  const TOKEN: ComponentToken = ComponentToken::AtProse;
}

/// A fact that is not there.
///
/// A unit struct: an absence has no payload, and the mark it draws is
/// the row's rather than the caller's. `xi show` ends a row with no
/// description in a bare dash, and before this row existed that dash was
/// a character somebody typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EmptyMarker;

impl EmptyMarker {
  /// The mark an absence draws.
  ///
  /// ASCII, and a row anyway: the vocabulary is the set of marks that
  /// carry a meaning, not the set that happens to be non-ASCII. The
  /// delta markers are in the glyph table on the same argument.
  pub const MARK: &'static str = "-";
}

impl Atom for EmptyMarker {
  const TOKEN: ComponentToken = ComponentToken::AtEmpty;
}
