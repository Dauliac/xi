//! The eight components that carry the surfaces which do not stream:
//! `HealthCheck`, `Inventory`, `ResolvedPlan`, `ConfigLocation`,
//! `StepBoard`, `UsageBlock`, `ReplTurn`, `Envelope`.
//!
//! Each earns its place by a property none of the six layout primitives
//! has. Each is a shape over data another crate computed, which is why
//! none of them reaches for a renderer.
//!
//! Every component has a row type that is not itself a component, the
//! way [`Finding`] belongs to [`HealthCheck`], [`Step`] to [`StepBoard`]
//! and [`PlanRow`] to [`ResolvedPlan`]. [`InventoryGroup`] is
//! [`Inventory`]'s. The spec delta names the inventory component
//! `InventoryGroup`; the code puts the component at the level that owns
//! the group-level elision, because "the inventory states what it hid"
//! is a fact about the set and no single group can carry it. That
//! naming difference wants fixing in the spec delta, not here.

use crate::{
  json::Json,
  primitives::{Summary, Tally, Tree},
  semantics::{
    Elision,
    ElisionReason,
    Listing,
    Outcome,
    OutputKind,
    Remedies,
    Remedy,
    RowState,
    Rung,
    Spelling,
    Value,
  },
};

/// One raw observation, before folding.
///
/// `xi doctor` produces these: eight separate "input X is N days old"
/// lines, each repeating the same `xi update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
  /// The check's stable id, for example `input-freshness`.
  pub check:   String,
  /// The check's human title.
  pub title:   String,
  /// What it found.
  pub outcome: Outcome,
  /// What it found *about this instance*.
  pub detail:  String,
  /// What to do about the finding. Attached here for convenience; after
  /// folding it belongs to the finding, not to the instance.
  pub remedy:  Option<Remedy>,
}

impl Observation {
  /// A raw observation.
  #[must_use]
  pub fn new(
    check: impl Into<String>,
    title: impl Into<String>,
    outcome: Outcome,
    detail: impl Into<String>,
  ) -> Self {
    Self {
      check: check.into(),
      title: title.into(),
      outcome,
      detail: detail.into(),
      remedy: None,
    }
  }

  /// Attach the remedy for this check.
  #[must_use]
  pub fn with_remedy(mut self, remedy: Remedy) -> Self {
    self.remedy = Some(remedy);
    self
  }
}

/// One finding, with its instances folded beneath it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
  /// The check's stable id.
  pub check:     String,
  /// The check's human title.
  pub title:     String,
  /// What it found.
  pub outcome:   Outcome,
  /// Every instance of this finding, capped with a stated elision.
  pub instances: Listing<String>,
  /// What to do about it, printed once however many instances there are.
  pub remedy:    Option<Remedy>,
}

/// One `(check, outcome)` group, mid-fold.
struct Group {
  check:   String,
  outcome: Outcome,
  title:   String,
  details: Vec<String>,
  remedy:  Option<Remedy>,
}

/// Findings, folded, ordered worst first, with a tally last.
///
/// The property no primitive has: it folds instances under one finding,
/// which is what makes "a remedy belongs to the finding, not to the row"
/// a structural fact rather than a convention.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HealthCheck {
  findings: Vec<Finding>,
  summary:  Summary,
}

impl HealthCheck {
  /// How many instances one finding shows before the rest become a
  /// stated count.
  ///
  /// The threshold lives on the component, not in its signature. Every
  /// surface that folds health findings - `doctor.report`,
  /// `status.report` and the four state surfaces that embed a health
  /// block - reads the same number from here, because a `usize`
  /// parameter is how six surfaces become six behaviours with nothing to
  /// hold them together.
  pub const FOLD_LIMIT: usize = 5;

  /// Fold raw observations into findings.
  ///
  /// Observations are grouped by `(check, outcome)`, instances are capped
  /// at [`Self::FOLD_LIMIT`] with the omitted count stated, the group's
  /// remedy is taken once, and findings are ordered worst first with ties
  /// broken by first appearance so the result is deterministic.
  #[must_use]
  pub fn folded(observations: impl IntoIterator<Item = Observation>) -> Self {
    let fold_limit = Self::FOLD_LIMIT;
    let mut groups: Vec<Group> = Vec::new();

    for obs in observations {
      let found = groups
        .iter_mut()
        .find(|g| g.check == obs.check && g.outcome == obs.outcome);
      if let Some(group) = found {
        group.details.push(obs.detail);
        if group.remedy.is_none() {
          group.remedy = obs.remedy;
        }
      } else {
        groups.push(Group {
          check:   obs.check,
          outcome: obs.outcome,
          title:   obs.title,
          details: vec![obs.detail],
          remedy:  obs.remedy,
        });
      }
    }

    let mut tallies = [0_u64; 4];
    for group in &groups {
      let slot = usize::from(group.outcome.rank());
      let n = u64::try_from(group.details.len()).unwrap_or(u64::MAX);
      tallies[slot] = tallies[slot].saturating_add(n);
    }

    let mut findings: Vec<Finding> = groups
      .into_iter()
      .map(|group| {
        Finding {
          check:     group.check,
          title:     group.title,
          outcome:   group.outcome,
          instances: Listing::capped_with(
            group.details,
            fold_limit,
            ElisionReason::FoldedUnderFinding,
          ),
          remedy:    group.remedy,
        }
      })
      .collect();
    findings.sort_by_key(|f| f.outcome.rank());

    let summary = Summary::new(
      [
        (Outcome::Fail, "failing"),
        (Outcome::Warn, "warnings"),
        (Outcome::Info, "notes"),
        (Outcome::Ok, "passing"),
      ]
      .into_iter()
      .filter_map(|(outcome, label)| {
        let n = tallies[usize::from(outcome.rank())];
        (n > 0).then(|| Tally::new(outcome, n, label))
      })
      .collect(),
    );

    Self { findings, summary }
  }

  /// The findings, worst first.
  #[must_use]
  pub fn findings(&self) -> &[Finding] {
    &self.findings
  }

  /// The tally.
  #[must_use]
  pub const fn summary(&self) -> &Summary {
    &self.summary
  }

  /// Every distinct remedy, each exactly once, worst finding first.
  #[must_use]
  pub fn remedies(&self) -> Remedies {
    self
      .findings
      .iter()
      .filter_map(|f| f.remedy.clone())
      .collect()
  }

  /// Whether anything failed, which is what decides the exit code.
  #[must_use]
  pub fn has_failure(&self) -> bool {
    self.findings.iter().any(|f| f.outcome.is_failure())
  }
}

/// One named thing in an inventory.
///
/// # Why the facts are fields and not one description
///
/// They were one `Option<String>`, and `xi flake show` built it by
/// space-joining three unrelated things into it: the output's kind
/// (`nix-shell`, `nixos-module`), the word `[default]`, and the prose from
/// the derivation's `meta`. By the time a renderer saw it, there was no
/// way to tell which part was which, so all three got one ink and one
/// spacing - and the brackets around `default` were a delimiter chosen at
/// a call site.
///
/// Each fact is its own field now, which is what lets the tier above give
/// each one its own row: a kind is one constant colour everywhere it
/// appears, a flag's delimiters recede while its word carries its own
/// severity, and what separates two facts is the qualifier rule rather
/// than whichever character the call site typed.
///
/// # What is unrepresentable
///
/// A flag spelled as text. `default` and `dirty` are `bool`s, so no
/// caller can put `[default]` into `description` and have it read as a
/// flag - it would read as prose, which is what it would be.
///
/// A kind spelled as a word. `kind` is the facade's closed
/// [`OutputKind`](crate::OutputKind), so `nix-shel` does not compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
  /// Its name.
  pub name:        String,
  /// Its version, when its name carried one.
  ///
  /// Separate from the name because the name is what a caller asks for and
  /// the version is a fact about what they would get. Joined as
  /// `name (1.2.3)` before this, at three different call sites.
  pub version:     Option<String>,
  /// What kind of output it is, when that is known.
  pub kind:        Option<OutputKind>,
  /// Whether a bare invocation would pick this one.
  pub default:     bool,
  /// Whether the tree it was built from had uncommitted changes.
  pub dirty:       bool,
  /// Statements about it that have no field of their own, each one its
  /// own fact.
  ///
  /// Bead xi-0jfi, and the field that closes it. [`description`] is ONE
  /// string, so a consumer holding *several* facts had to join them
  /// before it could get here, and had to pick the character. Two did:
  /// `xi_nixos::info_view::describe` joined up to six generation cells
  /// with `" - "`, and `xi_vm::list_view::view` joined a VM's kind and
  /// its running state the same way. Both already built an
  /// `InventoryItem` and already went through [`Block::Inventory`]; what
  /// neither had was a field that could hold more than one thing.
  ///
  /// This is that field. Each entry becomes its own `Fact` in
  /// `design-system/component/src/components.rs`, so what goes between
  /// two of them is the qualifier rule - the one separator in this
  /// workspace - chosen by the tier that draws rather than by the caller
  /// that knows. A caller cannot express a separator here at all: it
  /// states facts and the list is what carries "and".
  ///
  /// # Why the entries are [`Value`] and not `String`
  ///
  /// They were `String`, and a `String` is a formatter waiting to be
  /// written. The fact `xi os info` most wanted to state here is a
  /// generation's closure size, and a byte count has to be scaled and
  /// labelled before it can be a `String` - so a consumer putting one in
  /// this list would have had to pick the rung and the unit, which is
  /// exactly the decision the three byte formatters section 2 of
  /// `openspec/changes/xi-package-verbs` deletes were taking. A typed
  /// list makes the fourth one unnecessary rather than forbidden:
  /// `.stating(Value::Size(bytes))` hands over the measurement and lets
  /// [`ByteSize::spelled`](crate::ByteSize::spelled) choose the rung
  /// once, for both renderers.
  ///
  /// `Value` and not a new fact enum, because `Value` is already the
  /// facade's answer to "a typed thing a renderer draws": both renderers
  /// already match it wildcard-free, so a variant added for a row
  /// somewhere else is drawable here the day it lands, and a fact that
  /// is genuinely prose is still one `.stating("kernel 6.12")` away.
  ///
  /// Additive, beside [`description`] rather than replacing it.
  /// `description` is still the right field for the ONE unbounded run of
  /// prose a thing has - `xi flake show` reads it straight out of a
  /// derivation's `meta` - and it is the only fact either renderer
  /// FITS to the width that is left, because it is the only one whose
  /// length is the producer's rather than the schema's.
  ///
  /// [`description`]: InventoryItem::description
  /// [`Block::Inventory`]: crate::Block::Inventory
  pub facts:       Vec<Value>,
  /// Prose about it, where there is any.
  ///
  /// `None` renders as no separator at all, rather than a dangling one with
  /// nothing after it - which is the `nix-lib-docs - ` defect that reached
  /// the screen when a call site appended the separator unconditionally.
  ///
  /// # One string, what it forced, and what is left
  ///
  /// A MEASURED GAP, recorded here rather than guessed at, and now half
  /// closed. `description` is one string, so a consumer holding several
  /// facts had to join them and pick the character; [`facts`] is where
  /// those go now.
  ///
  /// A draft of this note claimed the consequence was two separators on
  /// one rendered row. It is not, and the correction is worth keeping
  /// because the reasoning looks right until you read the renderer:
  /// `InventoryItem::described` leaves `version`, `kind`, `default` and
  /// `dirty` unset, so the component tier's `facts_of` returned exactly
  /// ONE fact and its separator loop - which writes between fact `n-1`
  /// and fact `n` - never fired. The row read
  /// `20 (current)   25.05 - kernel 6.12`: one hand-typed separator
  /// inside the prose, which is the defect, and no tier separator at
  /// all.
  ///
  /// # The two consumers, and what unblocked them
  ///
  /// This section used to say why `xi os info` and `xi vm list` could
  /// NOT be ported: both render through `Plain::bare()` in production,
  /// and `Plain`'s inventory row was `- {name} -- {description}`. It
  /// read THIS field and nothing else beside the name: not `version`,
  /// not `kind`, not `default`, not `dirty`, and not [`facts`]. Moving a
  /// generation's kernel or a VM's state into [`facts`] would have
  /// deleted it from the only rendering an operator actually gets.
  ///
  /// `Plain::write_inventory` draws the whole fact list now, in the
  /// order [`facts`] is drawn in everywhere, so both consumers are
  /// ported and neither types a separator. What is left here is the
  /// unbounded prose, which is what this field was always for.
  ///
  /// [`facts`]: InventoryItem::facts
  pub description: Option<String>,
}

impl InventoryItem {
  /// An item that is only a name.
  ///
  /// Every other field is added by a builder method, so a caller states
  /// each fact it has and states nothing it does not.
  #[must_use]
  pub fn bare(name: impl Into<String>) -> Self {
    Self {
      name:        name.into(),
      version:     None,
      kind:        None,
      default:     false,
      dirty:       false,
      facts:       Vec::new(),
      description: None,
    }
  }

  /// An item with prose about it.
  #[must_use]
  pub fn described(
    name: impl Into<String>,
    description: impl Into<String>,
  ) -> Self {
    Self {
      description: Some(description.into()),
      ..Self::bare(name)
    }
  }

  /// The same item, at `version`.
  #[must_use]
  pub fn at_version(mut self, version: impl Into<String>) -> Self {
    self.version = Some(version.into());
    self
  }

  /// The same item, known to be `kind`.
  #[must_use]
  pub const fn of_kind(mut self, kind: OutputKind) -> Self {
    self.kind = Some(kind);
    self
  }

  /// The same item, marked as what a bare invocation would pick.
  #[must_use]
  pub const fn defaulted(mut self) -> Self {
    self.default = true;
    self
  }

  /// The same item, built from a tree with uncommitted changes.
  #[must_use]
  pub const fn from_dirty_tree(mut self) -> Self {
    self.dirty = true;
    self
  }

  /// The same item, also stating `fact`.
  ///
  /// Chainable, and that is the point: a caller with three things to say
  /// says them three times and never says what goes between any two of
  /// them. The alternative shape - one method taking a joined string -
  /// is the field this one exists to replace.
  ///
  /// `impl Into<Value>` rather than `Value`, so the two call shapes cost
  /// the same to write: `.stating("kernel 6.12")` for a fact that is
  /// genuinely a sentence, `.stating(Value::Size(bytes))` for one that
  /// is a measurement. A typed list whose terse call is the untyped one
  /// would be a type nobody reaches for.
  #[must_use]
  pub fn stating(mut self, fact: impl Into<Value>) -> Self {
    self.facts.push(fact.into());
    self
  }

  /// Whether it carries anything beside its name.
  ///
  /// What the renderer asks before it pads a column: an item that is only a
  /// name needs no second column at all, and padding one into existence is
  /// how a list of bare names comes to have a ragged right edge.
  #[must_use]
  pub const fn has_facts(&self) -> bool {
    self.version.is_some()
      || self.kind.is_some()
      || self.default
      || self.dirty
      || !self.facts.is_empty()
      || self.description.is_some()
  }
}

/// A counted group of named things.
///
/// The property no primitive has: it counts a group. An empty group is
/// still a group: it appears with a count of zero rather than being
/// dropped, because a dropped group and an unsupported one look the same
/// to a reader who does not know the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryGroup {
  /// The group's name.
  pub name:    String,
  /// What its members are, as a noun ("checks", "tests", "hosts").
  pub noun:    String,
  /// Its members, capped with a stated elision when capped.
  pub members: Listing<InventoryItem>,
}

impl InventoryGroup {
  /// How many members a capped group shows before the rest become a
  /// stated count.
  ///
  /// On the component for the same reason [`HealthCheck::FOLD_LIMIT`]
  /// is: `inventory.list` is used by `xi test list`, `xi vm list`,
  /// `xi develop list` and the rest, and they must agree.
  pub const MEMBER_LIMIT: usize = 10;

  /// A group showing every member.
  #[must_use]
  pub fn new(
    name: impl Into<String>,
    noun: impl Into<String>,
    members: Vec<InventoryItem>,
  ) -> Self {
    Self {
      name:    name.into(),
      noun:    noun.into(),
      members: Listing::all(members),
    }
  }

  /// A group showing at most [`Self::MEMBER_LIMIT`] members, with the
  /// rest stated.
  ///
  /// Both halves of the cap live here rather than at the call site: the
  /// elision is computed by the component (so a silent cap is
  /// unreachable - there is no constructor that takes an
  /// already-truncated `Vec`), and the threshold is read from the
  /// component (so every surface that lists an inventory collapses at
  /// the same count).
  #[must_use]
  pub fn capped(
    name: impl Into<String>,
    noun: impl Into<String>,
    members: Vec<InventoryItem>,
  ) -> Self {
    Self {
      name:    name.into(),
      noun:    noun.into(),
      members: Listing::capped(members, Self::MEMBER_LIMIT),
    }
  }

  /// How many members the group has, shown or not.
  #[must_use]
  pub fn count(&self) -> usize {
    self.members.total()
  }
}

/// The groups of one inventory, plus whatever the inventory withheld.
///
/// *This* is the inventory component, and [`InventoryGroup`] is its row
/// type. The property no primitive has: it counts groups, and it states
/// the groups it withheld - a fact about the set, which no single group
/// can carry, and which is what makes "an inventory states what it hid"
/// structural rather than conventional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
  /// The groups, in the order they should be read.
  pub groups: Vec<InventoryGroup>,
  /// Groups withheld, naming the flag that reveals them.
  pub hidden: Option<Elision>,
}

impl Inventory {
  /// An inventory with nothing withheld.
  #[must_use]
  pub const fn new(groups: Vec<InventoryGroup>) -> Self {
    Self {
      groups,
      hidden: None,
    }
  }

  /// Record that `count` groups were withheld unless `flag` is passed.
  #[must_use]
  pub fn hiding(mut self, count: usize, flag: impl Into<String>) -> Self {
    self.hidden =
      Elision::of(count, ElisionReason::HiddenBehindFlag { flag: flag.into() });
    self
  }

  /// Whether the inventory has no members anywhere.
  ///
  /// An empty inventory is an answer, and an answer exits zero.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.groups.iter().all(|g| g.count() == 0)
  }
}

/// What a dry run says would happen.
///
/// The fields are private and the only two constructors are
/// [`Verdict::would_run`] and [`Verdict::would_refuse`], which is what
/// keeps the severity and the sentence from disagreeing. With public
/// fields a consumer could write `Verdict { outcome: Outcome::Warn,
/// statement: "refuse (NotAdopted)" }` - a refusal that exits zero,
/// spelled as a `Debug` variant - and both SC-ODS-018 and the exit-code
/// rule would be enforced by a doc comment rather than by the type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
  outcome:   Outcome,
  statement: String,
}

impl Verdict {
  /// A plan that would run.
  #[must_use]
  pub fn would_run(statement: impl Into<String>) -> Self {
    Self {
      outcome:   Outcome::Ok,
      statement: statement.into(),
    }
  }

  /// A plan that would refuse, and why.
  #[must_use]
  pub fn would_refuse(statement: impl Into<String>) -> Self {
    Self {
      outcome:   Outcome::Fail,
      statement: statement.into(),
    }
  }

  /// Its severity. A refusal is a failure.
  #[must_use]
  pub const fn outcome(&self) -> Outcome {
    self.outcome
  }

  /// What would happen, in words, not as a variant name.
  #[must_use]
  pub fn statement(&self) -> &str {
    &self.statement
  }

  /// Whether the real run would refuse, which is what makes the dry run
  /// exit non-zero.
  #[must_use]
  pub const fn would_not_run(&self) -> bool {
    self.outcome.is_failure()
  }
}

/// One resolved setting, with the rung that decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
  /// What was resolved.
  pub key:   String,
  /// What it resolved to, in a spelling the operator could type.
  pub value: Spelling,
  /// Which rung of the precedence ladder supplied it. Not optional.
  pub rung:  Rung,
}

impl PlanRow {
  /// A resolved row.
  #[must_use]
  pub fn new(key: impl Into<String>, value: Spelling, rung: Rung) -> Self {
    Self {
      key: key.into(),
      value,
      rung,
    }
  }
}

/// A dry run: the verdict first, then every resolved row with its
/// provenance.
///
/// The property no primitive has: a provenance column on every row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPlan {
  /// What would happen. First, because the rest is moot if it refuses.
  pub verdict: Verdict,
  /// The resolved settings.
  pub rows:    Vec<PlanRow>,
}

/// Where a configuration value came from, and what it shadows.
///
/// The property no primitive has: it carries a rung where a frame would
/// carry a store path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLocation {
  /// The config key.
  pub key:      String,
  /// Its effective value.
  pub value:    String,
  /// The rung that supplied it.
  pub rung:     Rung,
  /// The next rung down, when one exists and is being shadowed.
  pub shadowed: Option<Rung>,
}

/// One host's row on a deploy board.
///
/// Copy and activate are columns, not two rows and not two lists. The
/// spec's "A host past copying is not listed twice" is this struct: a
/// host has one `HostRow`, and both phases are fields on it, so a host
/// appearing twice is not a thing that can be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRow {
  /// The host, as the operator names it.
  pub host:       String,
  /// How the copy phase is going.
  pub copy:       RowState,
  /// How the activate phase is going.
  pub activate:   RowState,
  /// The generation this host is on right now.
  ///
  /// The progress measure. Not the target: the target is stated once,
  /// on the board, and a row that repeated it would be inviting a
  /// reader to diff two strings per row to answer "is this one done".
  pub generation: String,
  /// Service units restarted, when this host is part-way through.
  ///
  /// `Some` only while restarting. A finished host has no count to
  /// show, and a count shown after the fact reads as progress that is
  /// still moving.
  pub units:      Option<UnitProgress>,
  /// Why this host failed, when it did.
  ///
  /// A failed host keeps its row and its reason. The reason lives on
  /// the row rather than in a note below the board, because a fleet of
  /// twenty hosts with three failures would otherwise ask the reader
  /// to match three notes back to three rows.
  pub reason:     Option<String>,
}

impl HostRow {
  /// A host that is being deployed to.
  #[must_use]
  pub fn new(
    host: impl Into<String>,
    copy: RowState,
    activate: RowState,
    generation: impl Into<String>,
  ) -> Self {
    Self {
      host: host.into(),
      copy,
      activate,
      generation: generation.into(),
      units: None,
      reason: None,
    }
  }

  /// Mark this host as part-way through restarting services.
  #[must_use]
  pub const fn restarting(mut self, done: u64, total: u64) -> Self {
    self.units = UnitProgress::of(done, total);
    self
  }

  /// Record why this host failed.
  #[must_use]
  pub fn failed_because(mut self, reason: impl Into<String>) -> Self {
    self.reason = Some(reason.into());
    self
  }

  /// Whether this host is a failure.
  #[must_use]
  pub fn is_failure(&self) -> bool {
    self.copy.outcome().is_some_and(Outcome::is_failure)
      || self.activate.outcome().is_some_and(Outcome::is_failure)
  }
}

/// How far through restarting its services a host is.
///
/// The spec's "A mid-restart host is distinguishable" scenario: the
/// count shows progress rather than a final value, in the warning
/// intention, "because that is the state an operator must not walk away
/// from".
///
/// `done` and `total` are private and the only constructor rejects a
/// finished restart, so a `UnitProgress` that says `8 of 8` cannot be
/// built. A finished host is not mid-restart, and rendering one as
/// though it were would be the warning intention applied to a settled
/// fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitProgress {
  done:  u64,
  total: u64,
}

impl UnitProgress {
  /// A restart in progress, or `None` when there is nothing to show.
  ///
  /// `None` when `total` is zero (no units to restart), when `done`
  /// has reached `total` (finished, so not progress), or when `done`
  /// exceeds `total` (not a state that exists).
  #[must_use]
  pub const fn of(done: u64, total: u64) -> Option<Self> {
    if total == 0 || done >= total {
      return None;
    }
    Some(Self { done, total })
  }

  /// How many units have restarted.
  #[must_use]
  pub const fn done(self) -> u64 {
    self.done
  }

  /// How many there are.
  #[must_use]
  pub const fn total(self) -> u64 {
    self.total
  }
}

/// Every host of one deploy, each exactly once.
///
/// The property no primitive has: it holds the target generation once,
/// for the whole board, where a `StatusList` would have to repeat it
/// per row or drop it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBoard {
  /// The generation every host is moving to. Stated once.
  pub target: String,
  /// The hosts, in a stable order.
  pub hosts:  Vec<HostRow>,
}

impl HostBoard {
  /// A board of hosts moving to one target generation.
  #[must_use]
  pub fn new(target: impl Into<String>, hosts: Vec<HostRow>) -> Self {
    Self {
      target: target.into(),
      hosts,
    }
  }

  /// Whether any host failed.
  #[must_use]
  pub fn has_failure(&self) -> bool {
    self.hosts.iter().any(HostRow::is_failure)
  }

  /// How many hosts have reached the target generation.
  ///
  /// A count, never a percentage. "A count may overlap, a bar may not":
  /// the phases have different units, and a fraction across them would
  /// imply a partition that does not exist.
  #[must_use]
  pub fn arrived(&self) -> usize {
    self
      .hosts
      .iter()
      .filter(|host| host.generation == self.target)
      .count()
  }
}

/// One declared step of a pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
  /// Its name.
  pub name:    String,
  /// Its state. A declared step that has not started is `Pending` and is
  /// still shown.
  pub state:   RowState,
  /// The build tree this step expands into, when it is the build step.
  /// The same `Tree` a build draws; there is no second tree layout.
  pub expands: Option<Tree>,
}

impl Step {
  /// A step with no sub-tree.
  #[must_use]
  pub fn new(name: impl Into<String>, state: RowState) -> Self {
    Self {
      name: name.into(),
      state,
      expands: None,
    }
  }
}

/// Progress through a pipeline, as a count.
///
/// There is no `fraction` and no `percent`: the steps are of unequal
/// duration and are not commensurable, so `n of m` is the only honest
/// measure, and the type offers nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepProgress {
  /// How many steps have settled.
  pub done:  usize,
  /// How many steps were declared.
  pub total: usize,
}

/// A pipeline's declared steps.
///
/// The property no primitive has: a membership known before the run
/// starts, which is what lets a waiting step be shown rather than
/// omitted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepBoard {
  /// Every declared step, in declaration order.
  pub steps: Vec<Step>,
}

impl StepBoard {
  /// A board over declared steps.
  #[must_use]
  pub const fn new(steps: Vec<Step>) -> Self {
    Self { steps }
  }

  /// Progress as a count, never as a proportion.
  #[must_use]
  pub fn progress(&self) -> StepProgress {
    StepProgress {
      done:  self
        .steps
        .iter()
        .filter(|s| s.state.outcome().is_some())
        .count(),
      total: self.steps.len(),
    }
  }
}

/// One worked example of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
  /// The invocation, as typed.
  pub command: String,
  /// What it does.
  pub what:    String,
}

/// One flag, what it is for, and what else is true of it.
///
/// # Why the annotations are fields and not prose
///
/// They were neither. `spelling` and `what` were the whole of this type,
/// so `xi_core::usage_view::usage_of` - the clap bridge - read
/// `Arg::get_help` and dropped `Arg::get_env`,
/// `Arg::get_default_values` and `Arg::is_required_set` on the floor:
/// there was no field to put them in. The terminal help page therefore
/// stated none of the three, while the generated man page stated all
/// three, each spelled by hand as a bracketed label in roff, and
/// `xi_core::installable`'s `long_help` spelled five more as bracketed
/// text inside a paragraph. One fact about an argument, drawn two ways
/// and omitted in a third.
///
/// Whether an argument reads an environment variable, what it falls back
/// to, and whether it must be given are facts about the parser, not
/// decisions about appearance - which is the line this crate draws. The
/// bracket is the part that was never a fact: a renderer draws a
/// delimited label from the one character table it owns, and the
/// terminal's delimiter is not the man page's.
///
/// # Why `env` is a list
///
/// `clap::Arg::env` holds one variable, and `xi`'s installable argument
/// resolves five in a documented priority cascade (`XI_FLAKE`,
/// `XI_OS_FLAKE`, `XI_HOME_FLAKE`, `XI_DARWIN_FLAKE`,
/// `XI_SYSTEM_FLAKE`). An `Option` here would have made the one argument
/// that motivated the field the one argument it could not describe, and
/// the cascade would have stayed in prose. The empty `Vec` is the
/// ordinary case, and it renders as nothing at all.
///
/// # What is unrepresentable
///
/// An annotation group with nothing in it. [`FlagEntry::is_annotated`]
/// is what a renderer asks before it opens a delimiter, so a flag with
/// no annotations cannot be drawn with an empty pair of them - which is
/// the `nix-lib-docs - ` defect pointed at a label instead of at a
/// description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagEntry {
  /// Its spelling, including any value placeholder.
  pub spelling: String,
  /// What it does.
  pub what:     String,
  /// Every environment variable it reads, in the order they are
  /// consulted. Empty where it reads none.
  pub env:      Vec<String>,
  /// What it falls back to, where it has a fallback.
  pub default:  Option<String>,
  /// Whether it must be given.
  pub required: bool,
}

impl FlagEntry {
  /// A flag that is only a spelling and a sentence.
  ///
  /// A constructor rather than a struct literal, so the next fact an
  /// argument turns out to carry is a builder method instead of a
  /// breaking change at every call site. The three annotations below
  /// arrived exactly that way, and broke four literals doing it.
  #[must_use]
  pub fn new(spelling: impl Into<String>, what: impl Into<String>) -> Self {
    Self {
      spelling: spelling.into(),
      what:     what.into(),
      env:      Vec::new(),
      default:  None,
      required: false,
    }
  }

  /// The same flag, reading `vars` in the order they are consulted.
  ///
  /// The order is the caller's because it is the cascade's: the first
  /// variable that is set wins, and a renderer that sorted them would
  /// state a different rule from the one the parser follows.
  #[must_use]
  pub fn reading_env<I, S>(mut self, vars: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<String>,
  {
    self.env = vars.into_iter().map(Into::into).collect();
    self
  }

  /// The same flag, falling back to `value`.
  #[must_use]
  pub fn defaulting_to(mut self, value: impl Into<String>) -> Self {
    self.default = Some(value.into());
    self
  }

  /// The same flag, which must be given.
  #[must_use]
  pub const fn demanded(mut self) -> Self {
    self.required = true;
    self
  }

  /// Whether it carries any annotation beside its sentence.
  #[must_use]
  pub const fn is_annotated(&self) -> bool {
    !self.env.is_empty() || self.default.is_some() || self.required
  }
}

/// A labelled group of flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagGroup {
  /// The group's label, unbracketed.
  pub label: String,
  /// Its flags, capped with a stated elision when capped.
  pub flags: Listing<FlagEntry>,
}

/// A command's usage.
///
/// The property no primitive has: it groups commands and flags, and it
/// puts examples above the flag list because that is the order a reader
/// needs them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageBlock {
  /// The one-line synopsis.
  pub synopsis: String,
  /// What the command is for.
  pub about:    String,
  /// Worked examples, above the flags.
  pub examples: Vec<Example>,
  /// The flag groups.
  pub groups:   Vec<FlagGroup>,
  /// Groups withheld behind a flag, with the count stated.
  pub hidden:   Option<Elision>,
}

/// What a repl turn evaluated to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnResult {
  /// It produced a value of a named type.
  Value {
    /// The type's name, as a word, so the classification survives having
    /// colour stripped.
    type_name: String,
    /// The value, rendered by the evaluator.
    ///
    /// # The one place a consumer still hands over bytes
    ///
    /// A MEASURED GAP. This is a `String`, so a derivation's name, its
    /// version and its prose have to be joined before they can be put
    /// in it, and `xi-repl` joins them THREE times, differently. A
    /// draft of this note said twice and named the wrong two, so the
    /// count and the liveness are both recorded here:
    ///
    /// | site | spelling | reached by an operator |
    /// | ---- | -------- | ---------------------- |
    /// | `xi_repl::render::render_derivation` | `hello (2.12)  -  a friendly program` | yes, `session::evaluate` |
    /// | `xi_repl::doc::render_package_doc` | `hello (2.12)` then the prose on its own dim line | yes, `session` dispatches `:doc` |
    /// | `xi_repl::turn::body_text` | `hello-2.12 (a friendly program)` | no, nothing in `crates/` calls it |
    ///
    /// The component tier, over the same three facts as an
    /// [`InventoryItem`], spells `hello (2.12) :: a friendly program`.
    /// So one value has four spellings in this workspace, and the only
    /// one that builds a `TurnResult` at all is the one no operator
    /// sees.
    ///
    /// That last row is why re-typing this field is not on its own the
    /// fix. `body_text` is the only producer, so changing `String` to a
    /// fact list would correct a spelling nobody reads while both live
    /// spellings keep composing bytes from a `Palette` and handing them
    /// straight to a sink. The facade is not between `xi repl` and the
    /// screen yet; see `xi_repl::render`'s note for what is missing on
    /// that side.
    ///
    /// Exporting a separator constant through this facade would make
    /// those three agree on a character while leaving all three joins
    /// in place, which is why that is not what happened: the rule this
    /// crate states is that a consumer emits a view model and never
    /// formatted bytes, and a `&'static str` a consumer concatenates is
    /// the rule inverted, not applied. What this field wants instead is
    /// the treatment [`InventoryItem`] got - the facts as fields, and
    /// the tier above choosing what goes between them - and that needs
    /// `write_repl_turn` in
    /// `design-system/component/src/components.rs` to move in the same
    /// commit, because it is what reads this string today.
    rendered:  String,
  },
  /// It failed, at one indent rather than as a full report.
  Failed {
    /// What went wrong, in one line.
    summary: String,
  },
}

/// One expression and what it evaluated to.
///
/// The property no primitive has: it pairs an expression with a typed
/// value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplTurn {
  /// What was typed.
  pub input:  String,
  /// What came back.
  pub result: TurnResult,
}

/// A machine payload.
///
/// The property no primitive has: it ignores the tier entirely. Its
/// rendering is byte-identical on a tty, through a pipe, into a file, and
/// with `NO_COLOR` set or unset, because nothing about it consults the
/// environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
  /// The schema name. Always [`Envelope::SCHEMA`].
  pub schema:      String,
  /// Which invocation produced this, as its argv path with spaces
  /// replaced by dots: `develop.status`, not `devshell`.
  pub command:     String,
  /// When it was produced, as an RFC 3339 string.
  ///
  /// A string rather than a timestamp type: the facade takes no
  /// dependency, and the one caller that knows the clock already has
  /// `chrono`.
  pub generated:   String,
  /// How long the invocation took.
  pub duration_ms: u64,
  /// The payload, keyed by `command`. `None` renders as a literal
  /// `null`, which is what a hard error emits.
  pub data:        Option<Json>,
  /// Errors. Omitted from the rendering when empty.
  pub errors:      Vec<Json>,
  /// Warnings. Omitted from the rendering when empty.
  pub warnings:    Vec<Json>,
}

impl Envelope {
  /// The one schema name, spelled exactly.
  ///
  /// `decision-agent-envelope.md`'s obligation 2: widening the
  /// `command` domain to every `--json` surface is a `v1` extension,
  /// so there is no second version member and no `kind` discriminator
  /// beside `command`. Renaming or re-typing any of the five required
  /// members is what would force `v2`.
  pub const SCHEMA: &'static str = "xi.agent/v1";

  /// A successful envelope.
  #[must_use]
  pub fn ok(
    command: impl Into<String>,
    generated: impl Into<String>,
    duration_ms: u64,
    data: Json,
  ) -> Self {
    Self {
      schema: Self::SCHEMA.to_owned(),
      command: command.into(),
      generated: generated.into(),
      duration_ms,
      data: Some(data),
      errors: Vec::new(),
      warnings: Vec::new(),
    }
  }

  /// An envelope for an invocation that produced no data.
  ///
  /// `data` is a literal `null` rather than an omitted member: the five
  /// required keys are always emitted, which is the shape both corpus
  /// captures show.
  #[must_use]
  pub fn failed(
    command: impl Into<String>,
    generated: impl Into<String>,
    duration_ms: u64,
    errors: Vec<Json>,
  ) -> Self {
    Self {
      schema: Self::SCHEMA.to_owned(),
      command: command.into(),
      generated: generated.into(),
      duration_ms,
      data: None,
      errors,
      warnings: Vec::new(),
    }
  }

  /// Attach warnings.
  #[must_use]
  pub fn warning(mut self, warnings: Vec<Json>) -> Self {
    self.warnings = warnings;
    self
  }

  /// The envelope as one `Json` object, in wire order.
  ///
  /// The five required members always, `errors` and `warnings` only
  /// when non-empty. Building the object here rather than in the
  /// renderer is what keeps the ordering a property of the model: a
  /// second renderer cannot emit the same envelope with its members in
  /// a different order.
  #[must_use]
  pub fn to_json(&self) -> Json {
    let mut pairs: Vec<(String, Json)> = vec![
      ("schema".to_owned(), Json::str(&self.schema)),
      ("command".to_owned(), Json::str(&self.command)),
      ("generated".to_owned(), Json::str(&self.generated)),
      ("duration_ms".to_owned(), Json::Uint(self.duration_ms)),
      ("data".to_owned(), self.data.clone().unwrap_or(Json::Null)),
    ];
    if !self.errors.is_empty() {
      pairs.push(("errors".to_owned(), Json::Arr(self.errors.clone())));
    }
    if !self.warnings.is_empty() {
      pairs.push(("warnings".to_owned(), Json::Arr(self.warnings.clone())));
    }
    Json::Obj(pairs)
  }
}
