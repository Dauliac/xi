//! Activities, the graph their `parent` ids make, and what each kind's
//! `fields` array actually says.
//!
//! # Why a graph
//!
//! A line of build log arrives as a `result` against an activity id and
//! nothing else. On its own it is unattributable. The `parent` chain is
//! what turns it into "line 412 of the `checkPhase` of
//! `/nix/store/...-b08-check-phase-0.1.0.drv`", and that attribution is
//! the whole reason a live surface can group output by derivation instead
//! of interleaving twelve builders into one scroll.
//!
//! # Why `fields[1]` of a build is an [`Origin`] and not a boolean
//!
//! `actBuild`'s fields are `[drvPath, machine, round, nrRounds]`. The
//! machine is the empty string for a local build and the builder's name
//! for a delegated one. "Local" and "on `builder-01`" are two values of
//! one column, so the model holds [`xi_view::Origin`], which already says
//! exactly that and which every renderer in the workspace already knows
//! how to draw. A `bool` would lose the name, and a renderer would then
//! have to re-derive it from the presence of a `--builders` flag, which
//! is a guess about the invocation rather than a fact about the build.

use std::collections::BTreeMap;

use xi_view::Origin;

use crate::event::{ActivityKind, ActivityStart, Fields};

/// An activity's id.
///
/// A newtype rather than a bare `u64` so that an id and a count cannot be
/// passed to each other's parameters. The wire's `parent: 0` is the
/// absence of a parent and never reaches this type: it is modelled as
/// `Option<ActivityId>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActivityId(u64);

impl ActivityId {
  /// Wrap a wire id.
  #[must_use]
  pub const fn new(raw: u64) -> Self {
    Self(raw)
  }

  /// The wire id.
  #[must_use]
  pub const fn get(self) -> u64 {
    self.0
  }
}

impl core::fmt::Display for ActivityId {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}", self.0)
  }
}

/// Which store a path came from or went to.
///
/// A substitution and a local copy emit near-identical events; the source
/// store is what tells them apart. `nix copy --to <store> <path>` with no
/// `--from` produces a copy out of the local daemon that looks exactly
/// like a cache hit until this field is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StoreRef {
  /// The machine's own store or daemon. Not a cache.
  LocalDaemon,
  /// A store on this filesystem, including a `file://` binary cache.
  LocalFilesystem(String),
  /// A binary cache reached over the network.
  BinaryCache(String),
  /// A store this model does not classify.
  Other(String),
}

impl StoreRef {
  /// Classify a store URI.
  #[must_use]
  pub fn parse(uri: &str) -> Self {
    let trimmed = uri.trim();
    if trimmed.is_empty()
      || trimmed == "local"
      || trimmed == "daemon"
      || trimmed.starts_with("local://")
      || trimmed.starts_with("daemon://")
      || trimmed.starts_with("local?")
      || trimmed.starts_with("auto")
    {
      return Self::LocalDaemon;
    }
    if trimmed.starts_with("file://") {
      return Self::LocalFilesystem(trimmed.to_owned());
    }
    if trimmed.starts_with("http://")
      || trimmed.starts_with("https://")
      || trimmed.starts_with("s3://")
      || trimmed.starts_with("ssh://")
      || trimmed.starts_with("ssh-ng://")
    {
      return Self::BinaryCache(trimmed.to_owned());
    }
    Self::Other(trimmed.to_owned())
  }

  /// The URI as written, or `local` for the daemon.
  #[must_use]
  pub fn as_str(&self) -> &str {
    match self {
      Self::LocalDaemon => "local",
      Self::LocalFilesystem(uri)
      | Self::BinaryCache(uri)
      | Self::Other(uri) => uri,
    }
  }

  /// Whether a copy *out of* this store is a substitution.
  ///
  /// The local daemon is the one answer that is `false`: a copy from it
  /// is a local copy, however much its events resemble a cache hit.
  #[must_use]
  pub const fn is_substitution_source(&self) -> bool {
    !matches!(self, Self::LocalDaemon)
  }
}

/// What a build's `fields` said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildDetail {
  /// The derivation being built.
  pub derivation: String,
  /// Where it ran. Read from `fields[1]`, never inferred.
  pub origin:     Origin,
  /// Which round, when the build is being repeated for determinism.
  pub round:      Option<u64>,
  /// How many rounds in total.
  pub rounds:     Option<u64>,
}

/// What a copy's `fields` said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyDetail {
  /// The path being copied.
  pub store_path:  String,
  /// Where it is coming from. This is what distinguishes a substitution
  /// from a local copy.
  pub source:      StoreRef,
  /// Where it is going, when the wire said.
  pub destination: Option<StoreRef>,
}

/// An activity's `fields`, typed by its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivityDetail {
  /// `actBuild`.
  Build(BuildDetail),
  /// `actCopyPath`.
  CopyPath(CopyDetail),
  /// `actSubstitute` and `actQueryPathInfo`, which share a shape.
  PathFromStore(CopyDetail),
  /// `actFileTransfer`.
  FileTransfer {
    /// The URI being fetched.
    uri: String,
  },
  /// `actPostBuildHook`.
  PostBuildHook {
    /// The derivation whose hook is running.
    derivation: String,
  },
  /// An aggregate: no fields, no text, and never a derivation.
  Aggregate,
  /// A kind with no fields to type, or fields that did not have the
  /// shape the kind implies.
  Untyped,
}

impl ActivityDetail {
  /// Type an activity's fields against its kind.
  #[must_use]
  pub fn decode(kind: ActivityKind, fields: &Fields) -> Self {
    match kind {
      ActivityKind::Build => {
        fields.text(0).map_or(Self::Untyped, |drv| {
          Self::Build(BuildDetail {
            // `fields[1]` IS the origin. An absent field is not a local
            // build, it is a build whose origin the stream did not say,
            // and the empty string is how the stream says "local".
            origin:     machine_origin(fields.text(1)),
            derivation: drv.to_owned(),
            round:      fields.int(2),
            rounds:     fields.int(3),
          })
        })
      },
      ActivityKind::CopyPath => {
        fields.text(0).map_or(Self::Untyped, |path| {
          Self::CopyPath(CopyDetail {
            store_path:  path.to_owned(),
            source:      StoreRef::parse(fields.text(1).unwrap_or_default()),
            destination: fields.text(2).map(StoreRef::parse),
          })
        })
      },
      ActivityKind::Substitute | ActivityKind::QueryPathInfo => {
        fields.text(0).map_or(Self::Untyped, |path| {
          Self::PathFromStore(CopyDetail {
            store_path:  path.to_owned(),
            source:      StoreRef::parse(fields.text(1).unwrap_or_default()),
            destination: None,
          })
        })
      },
      ActivityKind::FileTransfer => {
        fields.text(0).map_or(Self::Untyped, |uri| {
          Self::FileTransfer {
            uri: uri.to_owned(),
          }
        })
      },
      ActivityKind::PostBuildHook => {
        fields.text(0).map_or(Self::Untyped, |drv| {
          Self::PostBuildHook {
            derivation: drv.to_owned(),
          }
        })
      },
      ActivityKind::Realise
      | ActivityKind::CopyPaths
      | ActivityKind::Builds => Self::Aggregate,
      ActivityKind::Unknown
      | ActivityKind::OptimiseStore
      | ActivityKind::VerifyPaths
      | ActivityKind::BuildWaiting
      | ActivityKind::FetchTree
      | ActivityKind::Other(_) => Self::Untyped,
    }
  }

  /// The build detail, when this activity is a build.
  #[must_use]
  pub const fn as_build(&self) -> Option<&BuildDetail> {
    match self {
      Self::Build(detail) => Some(detail),
      _ => None,
    }
  }

  /// The copy detail, when this activity moves a path between stores.
  #[must_use]
  pub const fn as_copy(&self) -> Option<&CopyDetail> {
    match self {
      Self::CopyPath(detail) | Self::PathFromStore(detail) => Some(detail),
      _ => None,
    }
  }
}

/// Turn `fields[1]` of a build start into an [`Origin`].
///
/// The empty string means the build ran here. Any other value is the name
/// of the machine it was delegated to, and is carried verbatim: the model
/// never decides what a builder is called.
fn machine_origin(machine: Option<&str>) -> Origin {
  match machine {
    Some(name) if !name.is_empty() => Origin::Remote(name.to_owned()),
    _ => Origin::Local,
  }
}

/// One node of the activity graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityNode {
  /// The event that opened it.
  pub start:    ActivityStart,
  /// Its children, in the order they started.
  pub children: Vec<ActivityId>,
  /// The phase it last reported, when it reports phases.
  pub phase:    Option<String>,
  /// Whether a `stop` has arrived for it.
  pub stopped:  bool,
  /// The lines a builder wrote against it, in order.
  pub log:      Vec<String>,
}

impl ActivityNode {
  /// Its kind.
  #[must_use]
  pub const fn kind(&self) -> ActivityKind {
    self.start.kind
  }

  /// Its id.
  #[must_use]
  pub const fn id(&self) -> ActivityId {
    self.start.id
  }
}

/// What a line of output belongs to.
///
/// Every field is an answer to "which derivation, and which phase". A
/// consumer that needs to group output by build asks for this and gets
/// the same answer for a `result` on the build itself and for one on any
/// activity beneath it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribution<'graph> {
  /// The activity the line arrived on.
  pub activity:   ActivityId,
  /// The nearest build at or above it, when there is one.
  pub build:      Option<ActivityId>,
  /// That build's derivation.
  pub derivation: Option<&'graph str>,
  /// That build's phase, when it has reported one.
  pub phase:      Option<&'graph str>,
  /// Where that build ran.
  pub origin:     Option<&'graph Origin>,
}

/// The activities of one invocation and the `parent` edges between them.
///
/// Insertion order is kept alongside the map so that iteration is
/// deterministic in *stream* order, not in id order: ids are large and
/// allocated by nix, and sorting by them would reorder a capture's
/// activities for no reason a reader could follow.
#[derive(Debug, Clone, Default)]
pub struct ActivityGraph {
  nodes:   BTreeMap<ActivityId, ActivityNode>,
  order:   Vec<ActivityId>,
  roots:   Vec<ActivityId>,
  /// Children whose `start` arrived before their parent's, keyed by the
  /// parent they named. Drained into the parent the moment it opens.
  orphans: BTreeMap<ActivityId, Vec<ActivityId>>,
}

impl ActivityGraph {
  /// An empty graph.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Record an activity start, attaching it to its parent.
  ///
  /// A parent that has not been seen is not invented, and a parent that
  /// has not been seen *yet* is not given up on either. A child naming
  /// an unknown parent is held aside and attached when that parent
  /// opens, so walking the tree downward from [`roots`](Self::roots)
  /// and walking it upward from `start.parent` describe the same graph.
  /// Without that, a stream that happened to emit a child first would
  /// leave the child hanging at top level *and* leave the parent
  /// childless, which is one edge recorded in neither direction.
  pub fn open(&mut self, start: ActivityStart) {
    let id = start.id;
    let parent = start.parent;
    if self.nodes.contains_key(&id) {
      return;
    }
    self.nodes.insert(id, ActivityNode {
      start,
      children: Vec::new(),
      phase: None,
      stopped: false,
      log: Vec::new(),
    });
    self.order.push(id);
    match parent {
      Some(parent) if self.nodes.contains_key(&parent) => {
        if let Some(node) = self.nodes.get_mut(&parent) {
          node.children.push(id);
        }
      },
      // Named a parent this stream has not carried a `start` for. It
      // may still arrive; until it does the child is a root, because a
      // node reachable from nothing would be worse than one reachable
      // from the top.
      Some(parent) => {
        self.orphans.entry(parent).or_default().push(id);
        self.roots.push(id);
      },
      None => self.roots.push(id),
    }
    // And now the other side of the same edge: anything that named THIS
    // id before it existed.
    if let Some(waiting) = self.orphans.remove(&id) {
      self.roots.retain(|root| !waiting.contains(root));
      if let Some(node) = self.nodes.get_mut(&id) {
        node.children.extend(waiting);
      }
    }
  }

  /// Record that an activity stopped.
  pub fn close(&mut self, id: ActivityId) {
    if let Some(node) = self.nodes.get_mut(&id) {
      node.stopped = true;
    }
  }

  /// Record a phase against an activity.
  pub fn set_phase(&mut self, id: ActivityId, phase: String) {
    if let Some(node) = self.nodes.get_mut(&id) {
      node.phase = Some(phase);
    }
  }

  /// Record a line of builder output against an activity.
  pub fn push_log(&mut self, id: ActivityId, line: String) {
    if let Some(node) = self.nodes.get_mut(&id) {
      node.log.push(line);
    }
  }

  /// One activity.
  #[must_use]
  pub fn get(&self, id: ActivityId) -> Option<&ActivityNode> {
    self.nodes.get(&id)
  }

  /// Every activity, in the order it started.
  pub fn in_stream_order(&self) -> impl Iterator<Item = &ActivityNode> {
    self.order.iter().filter_map(|id| self.nodes.get(id))
  }

  /// The activities with no parent in this stream.
  ///
  /// "No parent" means either `parent: 0` on the wire or a parent whose
  /// `start` this stream never carried. The second case is repaired if
  /// the parent arrives later, so an id leaves this list the moment its
  /// parent is known.
  #[must_use]
  pub const fn roots(&self) -> &[ActivityId] {
    self.roots.as_slice()
  }

  /// How many activities there are.
  #[must_use]
  pub fn len(&self) -> usize {
    self.nodes.len()
  }

  /// Whether there are none.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.nodes.is_empty()
  }

  /// Every build, in the order it started.
  pub fn builds(&self) -> impl Iterator<Item = &ActivityNode> {
    self.in_stream_order().filter(|node| node.kind().is_build())
  }

  /// Every aggregate, in the order it started.
  pub fn aggregates(&self) -> impl Iterator<Item = &ActivityNode> {
    self
      .in_stream_order()
      .filter(|node| node.kind().is_aggregate())
  }

  /// Every activity of one kind.
  pub fn of_kind(
    &self,
    kind: ActivityKind,
  ) -> impl Iterator<Item = &ActivityNode> {
    self
      .in_stream_order()
      .filter(move |node| node.kind() == kind)
  }

  /// The chain from `id` up to its root, `id` first.
  ///
  /// Bounded by the number of nodes, so a stream that managed to describe
  /// a cycle terminates rather than hanging a renderer.
  #[must_use]
  pub fn ancestry(&self, id: ActivityId) -> Vec<ActivityId> {
    let mut chain = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut cursor = Some(id);
    while let Some(current) = cursor {
      if !seen.insert(current) || self.nodes.len() < chain.len() {
        break;
      }
      chain.push(current);
      cursor = self.nodes.get(&current).and_then(|node| node.start.parent);
    }
    chain
  }

  /// What a line arriving on `id` belongs to.
  ///
  /// This is task 3.2's whole point: a `result` carries an id and nothing
  /// else, and the `parent` chain is what turns it into a derivation and
  /// a phase.
  #[must_use]
  pub fn attribution(&self, id: ActivityId) -> Attribution<'_> {
    let build = self.ancestry(id).into_iter().find(|candidate| {
      self
        .nodes
        .get(candidate)
        .is_some_and(|node| node.kind().is_build())
    });
    let node = build.and_then(|b| self.nodes.get(&b));
    let detail = node.and_then(|n| n.start.detail.as_build());
    Attribution {
      activity: id,
      build,
      derivation: detail.map(|d| d.derivation.as_str()),
      phase: node.and_then(|n| n.phase.as_deref()),
      origin: detail.map(|d| &d.origin),
    }
  }
}
