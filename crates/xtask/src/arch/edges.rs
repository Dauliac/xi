//! The edge rule: `xi-view` is the only UI crate a consumer may name.
//!
//! This is task 15.2 of `openspec/changes/xi-output-design-system/tasks.md`,
//! and the scenario "The dependency graph is inverted at the facade" in
//! `specs/xi-output-architecture/spec.md`:
//!
//! > consumers depend on `xi-view`, and `xi-design-component`,
//! > `xi-design-semantic` and `xi-live`
//! > also depend on `xi-view`
//! > **AND** no edge runs from a consumer to a renderer, nor from a renderer
//! > to a consumer, so neither can reach the other's internals
//!
//! # Why this was written before the renderers existed
//!
//! When this module landed, the renderer crates were sections 4, 5 and 6
//! of the plan and did not exist, so
//! [`RendererNamesConsumer`](Class::RendererNamesConsumer) and
//! [`RendererSkipsFacade`](Class::RendererSkipsFacade) had nothing to
//! match. A rule written only once its subject exists is a rule the
//! subject got to violate first: the natural way to write a renderer is
//! to reach for `xi-core`'s types, and nothing would have stopped it.
//! Every class here is stated by *name*, exactly as
//! [`crate::inventory::rules`] exempts crates by name, so each one fired
//! on the day its crate landed rather than being retrofitted after the
//! edge was already in the manifest.
//!
//! The renderers exist now: `xi-design-component`, `xi-design-semantic`,
//! `xi-design-primitive` and `xi-live`. Writing the rules first is why
//! the three-crate split of task 1.1 arrived with the edge classes
//! already holding it, and why the one carve-out it needed
//! ([`VALUE_TIER`]) had to be argued in the source rather than discovered
//! as a red build.
//!
//! # What is a violation, and what is only reported
//!
//! The spec sentence has two halves and they are not both enforceable today.
//!
//! * **"No edge runs from a consumer to a renderer or back"** is a negative,
//!   true now and gated now. Every class below fails the build.
//! * **"Consumers depend on `xi-view`"** is a positive, and today exactly zero
//!   consumers do, because the view models they would emit are the per-command
//!   porting work of sections 2 and 10 and of task 15.6. Gating it would fail
//!   the build until that work lands, and the only way to make it pass early is
//!   to add a dependency no code uses - which `cargo clippy` and an
//!   unused-dependency check would each flag, and which would be dishonest
//!   besides. So adoption is [disclosed](Adoption) with a count and a
//!   denominator, never gated. The enabling half of it *is* gated:
//!   [`FacadeNotNameable`](Class::FacadeNotNameable) asserts the facade sits in
//!   `[workspace.dependencies]`, so adopting it is a one-line
//!   `xi-view.workspace = true` and never a version decision taken at a call
//!   site.
//!
//! # Where this stops
//!
//! This module owns *edges* and nothing else. Task 15.5's other two classes
//! of the same requirement live beside it, in [`super::presentation`] and
//! [`super::streams`], and [`super::run`] prints all three as one report.
//! They are not [`Class`] variants: an edge is a relational fact about which
//! side of the facade two crates sit on, decided by [`Role`]; a banned
//! dependency is one manifest against a fixed list; and a stream write is
//! not a manifest fact at all. Only the first can be answered from
//! [`check`]'s argument, so only the first lives behind its signature.

use std::collections::BTreeSet;

use serde::Serialize;

use super::graph::{FACADE, Graph, ROOT, Role, Table, renderers};

/// A way the edge rule can be broken.
///
/// Every variant needs a [`Class::title`] arm and a [`Class::key`] arm;
/// [`Class::ALL`] then drives the report table, the JSON `classes` array and
/// the exit code with no further change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
  /// A consumer names a renderer. The edge the inversion exists to forbid.
  ConsumerNamesRenderer,
  /// A renderer names a consumer, or the composition root. The same edge,
  /// backwards: a renderer that can reach a consumer's types is a renderer
  /// the consumer cannot be changed without.
  ///
  /// The root is counted here deliberately, and it is the half of bead
  /// xi-ksbh that is easy to miss. Giving the root its own
  /// [`Role`](super::graph::Role) takes it out of the consumer list, and
  /// this class was written as "renderers x consumers", so the root would
  /// have silently dropped out of the *reverse* direction at the same
  /// moment it gained the forward one. Nothing about "the root may choose
  /// a renderer" implies "a renderer may reach into the binary", and the
  /// edge is reachable: a renderer naming `xi` is acyclic for as long as
  /// `xi` names no renderer back.
  RendererNamesConsumer,
  /// A renderer exists but does not name the facade. It implements a trait
  /// it does not depend on, which means it is not an implementor at all.
  RendererSkipsFacade,
  /// The facade names a renderer. "A facade that depends on a renderer is
  /// not a facade, it is a re-export."
  FacadeNamesRenderer,
  /// The facade is not in `[workspace.dependencies]`, so a consumer cannot
  /// adopt it without inventing a path or a version of its own.
  FacadeNotNameable,
}

impl Class {
  /// Every class, in report order.
  pub const ALL: &'static [Self] = &[
    Self::ConsumerNamesRenderer,
    Self::RendererNamesConsumer,
    Self::RendererSkipsFacade,
    Self::FacadeNamesRenderer,
    Self::FacadeNotNameable,
  ];

  /// One line naming what the class forbids.
  #[must_use]
  pub const fn title(self) -> &'static str {
    match self {
      Self::ConsumerNamesRenderer => "no consumer names a renderer",
      Self::RendererNamesConsumer => "no renderer names a consumer",
      Self::RendererSkipsFacade => "every renderer names the facade",
      Self::FacadeNamesRenderer => "the facade names no renderer",
      Self::FacadeNotNameable => "the facade is a workspace dependency",
    }
  }

  /// The stable key: the report column, the JSON `key` and the allowlist
  /// key are all this string.
  ///
  /// Spelled out rather than derived from the `Serialize` rename, because
  /// a key that two code paths compute two ways is a key that can drift.
  /// `keys_match_the_serialized_form` below pins the two together.
  #[must_use]
  pub const fn key(self) -> &'static str {
    match self {
      Self::ConsumerNamesRenderer => "consumer-names-renderer",
      Self::RendererNamesConsumer => "renderer-names-consumer",
      Self::RendererSkipsFacade => "renderer-skips-facade",
      Self::FacadeNamesRenderer => "facade-names-renderer",
      Self::FacadeNotNameable => "facade-not-nameable",
    }
  }
}

/// What a manifest cannot reveal about an edge. "The gate reports what it
/// cannot see."
pub const BLIND_SPOTS: &[&str] = &[
  "- a manifest edge is all this reads. Whether a crate USES what it names",
  "  is a source fact; an unused dependency passes here, and is caught by",
  "  clippy and by review rather than by this.",
  "- a [patch] table or a .cargo/config.toml redirect that makes one",
  "  package name resolve to a different crate is not read. A `package =`",
  "  rename inside a dependency entry IS resolved.",
  "- a renderer reached through a re-export of some third crate is an edge",
  "  to that third crate, which this cannot tell from any other edge. The",
  "  renderers exist to be named, so the hole only opens if someone builds",
  "  a crate whose purpose is to launder one.",
  "- a renderer reached TRANSITIVELY THROUGH THE COMPOSITION ROOT. The",
  "  root may name a renderer, and `crates/xi` is a library as well as a",
  "  binary, so any crate naming `xi` links that renderer too.",
  "  `crates/xtask/Cargo.toml` does exactly that, for",
  "  `xi::interface::Main` in its man-page and completion generators, so",
  "  xtask is one such crate today. Only direct edges are read here and",
  "  Cargo.lock is not read, which is the same limit the presentation",
  "  class states for `inquire`->`crossterm`. Closing it would mean",
  "  reading the lockfile and deciding which transitive paths are",
  "  legitimate, which is a different gate; disclosing it is what keeps",
  "  the limit known rather than discovered.",
];

/// One broken edge, named precisely enough to fix without re-deriving it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Violation {
  /// Which rule it breaks.
  pub class:  Class,
  /// The manifest that declares it, or `Cargo.toml` for the root.
  pub origin: String,
  /// What that manifest says, or fails to say.
  pub detail: String,
}

/// How far the positive half of the rule has got.
///
/// Reported, never gated. See this module's documentation for why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Adoption {
  /// Consumers that name the facade.
  pub naming:    Vec<String>,
  /// Consumers in the workspace.
  pub consumers: usize,
}

/// Everything the edge rule found.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
  /// Crates classified as renderers that actually exist today.
  pub renderers_present: Vec<String>,
  /// Renderer crates the rule knows by name but that do not exist yet.
  pub renderers_absent:  Vec<String>,
  /// Whether the facade crate itself is in the tree.
  pub facade_present:    bool,
  /// How far consumer adoption has got. Not a gate.
  pub adoption:          Adoption,
  /// Broken edges, empty when the rule holds.
  pub violations:        Vec<Violation>,
}

impl Report {
  /// The violations of one class, in order.
  #[must_use]
  pub fn of_class(&self, class: Class) -> Vec<&Violation> {
    self
      .violations
      .iter()
      .filter(|found| found.class == class)
      .collect()
  }
}

/// Check every class against `graph`.
#[must_use]
pub fn check(graph: &Graph) -> Report {
  let known: Vec<&str> = renderers();
  let present: BTreeSet<&str> = graph
    .crates
    .iter()
    .filter(|node| node.role == Role::Renderer)
    .map(|node| node.name.as_str())
    .collect();

  let consumers = graph.with_role(Role::Consumer);
  let mut violations = Vec::new();

  // A consumer names a renderer.
  for node in &consumers {
    for renderer in &known {
      for table in node.tables_naming(renderer) {
        violations.push(Violation {
          class:  Class::ConsumerNamesRenderer,
          origin: manifest_of(&node.dir),
          detail: format!(
            "[{}] names the renderer `{renderer}`; a consumer may name \
             `{FACADE}` and nothing else in the UI. Choosing a concrete \
             renderer is `{ROOT}`'s job, and it is the only crate that may do \
             it",
            table.label()
          ),
        });
      }
    }
  }

  // A renderer names a consumer or the composition root, or skips the
  // facade.
  //
  // The root is appended rather than left to fall out of `consumers`,
  // which no longer contains it. See `Class::RendererNamesConsumer`: the
  // forward permission and the reverse prohibition are independent, and
  // only the forward one is what the spec grants.
  let mut consumer_names: Vec<&str> =
    consumers.iter().map(|node| node.name.as_str()).collect();
  consumer_names.extend(
    graph
      .with_role(Role::Root)
      .iter()
      .map(|node| node.name.as_str()),
  );
  for node in graph.with_role(Role::Renderer) {
    for consumer in &consumer_names {
      for table in node.tables_naming(consumer) {
        violations.push(Violation {
          class:  Class::RendererNamesConsumer,
          origin: manifest_of(&node.dir),
          detail: format!(
            "[{}] names the consumer `{consumer}`; a renderer reaches its \
             input through `{FACADE}`",
            table.label()
          ),
        });
      }
    }
    if !node.tables_naming(FACADE).contains(&Table::Normal)
      && node.name != VALUE_TIER
    {
      violations.push(Violation {
        class:  Class::RendererSkipsFacade,
        origin: manifest_of(&node.dir),
        detail: format!(
          "does not name `{FACADE}` in [dependencies]; a renderer that does \
           not depend on the trait it implements is not an implementor"
        ),
      });
    }
  }

  // The facade names a renderer.
  if let Some(facade) = graph.with_role(Role::Facade).first() {
    for renderer in &known {
      for table in facade.tables_naming(renderer) {
        violations.push(Violation {
          class:  Class::FacadeNamesRenderer,
          origin: manifest_of(&facade.dir),
          detail: format!(
            "[{}] names the renderer `{renderer}`; a facade that depends on a \
             renderer is not a facade, it is a re-export",
            table.label()
          ),
        });
      }
    }
  }

  // The facade is nameable in one line.
  if !graph.facade_is_nameable() {
    violations.push(Violation {
      class:  Class::FacadeNotNameable,
      origin: "Cargo.toml".to_owned(),
      detail: format!(
        "[workspace.dependencies] does not declare `{FACADE}`; a consumer \
         adopting it would have to invent a path or a version of its own"
      ),
    });
  }

  let naming: Vec<String> = consumers
    .iter()
    .filter(|node| node.names(FACADE))
    .map(|node| node.name.clone())
    .collect();

  Report {
    renderers_present: present.iter().map(|name| (*name).to_owned()).collect(),
    renderers_absent: known
      .iter()
      .filter(|name| !present.contains(*name))
      .map(|name| (*name).to_owned())
      .collect(),
    facade_present: graph.crates.iter().any(|node| node.role == Role::Facade),
    adoption: Adoption {
      naming,
      consumers: consumers.len(),
    },
    violations,
  }
}

/// The one crate in the UI definition that is not an implementor.
///
/// # Why this is an exemption and not an allowlist entry
///
/// The gate's own documentation draws the line: an allowlist entry is a
/// violation that exists today and that some bead will remove, while "an
/// exemption is a statement that a rule does not apply, and those live in
/// the source, named, in each class module". This is the second kind.
///
/// [`RendererSkipsFacade`](Class::RendererSkipsFacade) reasons that "a
/// renderer that does not depend on the trait it implements is not an
/// implementor". `xi-design-primitive` implements no trait and draws
/// nothing. It is the value tier: sixteen palette entries, the Unicode
/// width table, and the space, measure and motion scales. There is no
/// `Renderer` for it to implement and no byte for it to write, so the
/// rule's premise is false here rather than its conclusion being
/// inconvenient.
///
/// Its empty `[dependencies]` is also load-bearing rather than incidental,
/// which is why adding `xi-view` to silence this class would be the wrong
/// repair. A crate that names nothing cannot smuggle anything, and that is
/// what makes it the only legal home for the glyph character table - the
/// table `xi-design-component/src/glyphs.rs` documents as stuck in triplicate
/// precisely because no crate was low enough to hold it. Satisfying this class
/// would cost the property the tier exists for.
///
/// It stays in
/// [`UI_DEFINITION_CRATES`](crate::inventory::rules::UI_DEFINITION_CRATES)
/// because the other classes do apply to it: a consumer must not name it,
/// it must not name a consumer, and the facade must not name it. This
/// exemption is from one class, stated once.
const VALUE_TIER: &str = "xi-design-primitive";

/// Workspace-relative path of a crate's manifest.
///
/// `dir` is already root-relative (`crates/xi-view`,
/// `design-system/semantic`), because the workspace has two member roots
/// and a bare directory name could not say which. Prefixing `crates/`
/// here printed `crates/crates/xi-core/Cargo.toml`, a path that does not
/// exist - which matters more than a cosmetic slip, because the allowlist
/// is keyed on these strings and an entry can only be matched by the path
/// the gate actually reports.
fn manifest_of(dir: &str) -> String {
  format!("{dir}/Cargo.toml")
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Scenario: the key a report prints and the key `serde` emits are the
  /// same string, so the allowlist and the JSON payload can never disagree
  /// about what to call a class.
  #[test]
  fn keys_match_the_serialized_form() {
    for class in Class::ALL {
      let serialized = serde_json::to_value(class)
        .ok()
        .and_then(|value| value.as_str().map(ToOwned::to_owned));
      assert_eq!(serialized.as_deref(), Some(class.key()));
    }
  }
}
