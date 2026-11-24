//! The workspace dependency graph, read from the manifests.
//!
//! "The gate reads the manifests, not the prose." Every fact in this module
//! comes out of a `Cargo.toml`; nothing is inferred from a source file, a
//! comment or a naming convention, because the thing being enforced *is* a
//! manifest edge.
//!
//! # What is read
//!
//! * The root `Cargo.toml`, for `[workspace.dependencies]`. A consumer can only
//!   write `xi-view.workspace = true` if the facade is declared there, so that
//!   table is part of the rule rather than a convenience.
//! * Every `crates/<crate>/Cargo.toml`, for its `[package] name` - the identity
//!   a role is decided from, because it is the name a consumer's manifest has
//!   to spell - and for **all** dependency tables: `[dependencies]`,
//!   `[dev-dependencies]`, `[build-dependencies]` and the
//!   `[target.'cfg(...)'.*]` form of each.
//!
//! Reading the dev table is the one place this module deliberately differs
//! from [`crate::inventory::rules`], which skips it on purpose: a crate that
//! lists `yansi` for its tests only is not a presentation *consumer*, so the
//! inventory does not count it. An edge is not like that. A consumer that
//! names a renderer in `[dev-dependencies]` has compiled the renderer into
//! its own test graph and can reach the renderer's internals from a test,
//! which is exactly what the inversion exists to prevent. The requirement
//! says the renderer crates "MUST NOT appear in any consumer's manifest",
//! and a manifest includes its dev table.
//!
//! # What a renamed dependency does
//!
//! `ui = { package = "xi-design-component" }` declares an edge to
//! `xi-design-component` under the key `ui`. The key is what a reader sees; the
//! `package` value is what cargo links. This module resolves to the `package`
//! value, so a rename cannot hide an edge.
//!
//! That sentence used to end "when one is present", which bd:xi-1hxb MEASURED
//! as imprecise in the direction that bites. A `package =` written beside
//! `workspace = true` is present and is NOT what cargo links: the root entry
//! decides and the local value is discarded. So the precedence, not the
//! presence, is what [`member_package_of`] reads, and that function's doc
//! carries the measurement.
//!
//! A rename has a SECOND spelling, and it used to hide one. Cargo lets the
//! `package =` live in the root `[workspace.dependencies]` while the member
//! writes only `runner.workspace = true`, so the member's own manifest
//! carries no occurrence of the real name anywhere - not as a key, not as a
//! value. [`declared_dependencies`] therefore takes the root's key-to-package
//! map and resolves `workspace = true` through it; see
//! [`workspace_renames`].
//!
//! It is not a hypothetical. The spelling is live in this workspace at
//! `Cargo.toml`'s `rnix-parser = { package = "rnix", ... }`, and it is the
//! spelling that defeated three successive fixes of `crates/nix-facts`'s own
//! manifest guard, each found by attacking the previous fix. It was harmless
//! here only because neither `rnix-parser` nor `rnix` is banned by any class;
//! a `runner = { package = "nix-command" }` would have been invisible to
//! [`super::facts`] for the same reason, which is the scenario
//! `an_inherited_rename_cannot_hide_the_nix_runner` now holds.

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::{Path, PathBuf},
};

use serde::Serialize;

use crate::inventory::rules::UI_DEFINITION_CRATES;

/// The facade crate: the view models and the `Renderer` trait, and nothing
/// else. The one UI crate a consumer may name.
pub const FACADE: &str = "xi-view";

/// The composition root: the binary's entry point, and the only crate that
/// may name a renderer.
///
/// **One name, compared with `==`.** Not a list, not a path prefix, not a
/// marker a manifest can set. Rootness is the single most powerful
/// permission this gate hands out, because it switches off the
/// [`ConsumerNamesRenderer`](super::edges::Class::ConsumerNamesRenderer)
/// class for its holder. A list would let rootness be granted by editing
/// the list, and a prefix would hand it to `xi-anything`, which is the hole
/// that class exists to close reopened under a friendlier name.
///
/// Why this crate and not another: `crates/xi/src/lib.rs` is where
/// `Sink::stdio()` is constructed, `crates/xi/tests/bdd_composition_root.rs`
/// fails the build if a second construction appears anywhere, and
/// [`streams::COMPOSITION_ROOT`](super::streams::COMPOSITION_ROOT) already
/// names `crates/xi/src/` for the stream-write class. The concept was
/// already in this gate, in one direction only.
///
/// `xtask` is **not** a root even though it is also a binary. It generates
/// man pages and completions; it chooses no renderer and constructs no
/// sink, and the spec's requirement is about the composition root, not
/// about every crate with a `main`.
pub const ROOT: &str = "xi";

/// The value tier: raw values with no meaning, and zero dependencies.
///
/// # Why this needs its own role
///
/// The gate had four roles and the value tier fits none of them. It is not
/// the facade, not the root, not a consumer, and calling it a renderer is
/// what broke: it implements no trait, writes no byte, and holds no
/// opinion about anything.
///
/// The practical consequence was that moving the glyph character table
/// into it - the whole point of the three-crate split - was illegal.
/// `xi-core` and five other consumers name that table in 66 places, and
/// every one of those edges would have tripped
/// [`ConsumerNamesRenderer`](super::edges::Class::ConsumerNamesRenderer).
/// The design already said this should be legal: the zero-edge property
/// "is what makes it safe for a consumer's vocabulary to resolve against
/// the same single table a renderer uses". The gate simply had no way to
/// say it.
///
/// # Why an edge into it is always safe
///
/// Because it names nothing. A crate with an empty `[dependencies]`
/// cannot participate in a cycle, so an edge pointing at it can never
/// invert the inversion. That is the whole argument, and it is checked
/// rather than asserted: `design-system/primitive`'s own manifest test
/// fails the build on any dependency at all, `xi-view` included.
///
/// So every role may name it, and it may name no one. It stays in
/// [`UI_DEFINITION_CRATES`] for the other two gates: it is where the
/// glyph characters live, so the inventory gate and
/// `formatting-outside-layers` must both treat it as a place presentation
/// is allowed to be.
pub const VALUE_TIER: &str = "xi-design-primitive";

/// The renderer crates: the UI definition minus the facade and the value
/// tier.
///
/// Derived from [`UI_DEFINITION_CRATES`] rather than written out again, so
/// the two lists cannot drift. Named rather than detected: a crate in this
/// list need not exist, and the rules below hold from the day it does.
#[must_use]
pub fn renderers() -> Vec<&'static str> {
  UI_DEFINITION_CRATES
    .iter()
    .copied()
    .filter(|name| *name != FACADE && *name != VALUE_TIER)
    .collect()
}

/// Which side of the facade a crate sits on.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
  /// `xi-view`. Both sides point at it.
  Facade,
  /// [`ROOT`]: the binary's entry point, where composition happens.
  ///
  /// The one role that may name a renderer. That is not an exception
  /// carved out of the edge rule, it is the rule's own scope: the
  /// requirement "Composition happens once, at the binary's root" says
  /// "the concrete renderer MUST be chosen in exactly one place", and the
  /// scenario "A consumer cannot write to a stream" defines the consumer
  /// set as "any crate that is **not** the composition root or the
  /// renderer". The prohibition is on a *consumer's* manifest, and by the
  /// spec's own words the root was never in that set.
  ///
  /// Until bead xi-ksbh this variant did not exist, so [`Role::of`]
  /// classified the root as a [`Consumer`](Self::Consumer) and refused the
  /// one edge the requirement above makes mandatory. A renderer cannot be
  /// chosen without naming the crate that defines it, so the gate was not
  /// merely missing a case: it forbade what a MUST requires.
  ///
  /// What rootness does **not** relax, because removing a crate from the
  /// consumer list removes it from both directions of the edge rule at
  /// once: a renderer still may not name the root. See
  /// [`RendererNamesConsumer`](super::edges::Class::RendererNamesConsumer),
  /// which counts the root alongside the consumers for exactly that
  /// reason.
  Root,
  /// A crate where presentation is allowed to live.
  ///
  /// That sentence is the membership test, and it is the one
  /// [`UI_DEFINITION_CRATES`] already states in its own prose. Checked
  /// against the three crates on the list:
  ///
  /// * `xi-design-component` implements the `Renderer` trait and draws.
  /// * `xi-design-semantic` owns the capability cascade, the ink, the glyphs,
  ///   the space and the width. It *is* the presentation vocabulary.
  /// * `xi-live` emits the escape sequences in its own `csi` module and drives
  ///   a `&dyn Renderer` through `Pinned::rendered`.
  ///
  /// This doc comment used to say "a crate that implements the `Renderer`
  /// trait the facade defines", and bead xi-w0ie quoted that line as
  /// authority for moving `xi-nixlog` off the list. The line is false.
  /// Measured across the workspace, the only production implementors are
  /// `Plain` in the facade and `Json` and `Line` in `xi-design-component`;
  /// `xi-design-semantic` implements none and `xi-live`'s only `impl
  /// Renderer` are test doubles under its `tests/`. Applied honestly the old
  /// test empties this list down to `xi-design-component`, so it cannot be
  /// what separates these crates from a consumer. It was applied to
  /// `xi-nixlog` alone, which is how a rule that is false in general
  /// survives: nobody checks it against the members it would also evict.
  ///
  /// `xi-nixlog` leaves under the real test and the conclusion is
  /// unchanged. It names `Renderer` nowhere in `src/`, its manifest is
  /// `serde`, `serde_json` and `xi-view` for `Origin` and `Unit`, and it
  /// holds facts rather than drawing them. It classifies as a
  /// [`Consumer`](Self::Consumer).
  ///
  /// [`UI_DEFINITION_CRATES`]: crate::inventory::rules::UI_DEFINITION_CRATES
  Renderer,
  /// [`VALUE_TIER`]: raw values with no meaning, and zero dependencies.
  ///
  /// Every other role may name it, and it may name no one, because a
  /// crate that names nothing cannot participate in a cycle. See
  /// [`VALUE_TIER`] for why the gate needed a fifth role rather than a
  /// fifth exemption.
  ValueTier,
  /// Everything else: code that knows *what happened*.
  ///
  /// `xtask` is a consumer here, unlike in the inventory gate, which exempts
  /// it as tooling. That exemption is about *output*: nothing `xtask` prints
  /// reaches a user of `xi`, so its print macros are not operator-facing. An
  /// edge has no such excuse, and the requirement draws its line at "any
  /// crate that is not part of the UI definition".
  ///
  /// `xi-nixlog` is a consumer for a different reason, and the difference
  /// matters: not an exemption, a reclassification. It holds facts rather
  /// than drawing them, so the crates that spawn `nix` may name it and read
  /// the stream they started. Both halves of the edge rule then apply to it
  /// ordinarily - it may name the facade and must not name a renderer.
  Consumer,
}

impl Role {
  /// Classify `name` by the UI-definition list.
  ///
  /// [`ROOT`] is tested first and by equality. The order is not load
  /// bearing today, because package names are unique in a workspace and
  /// `xi` is on neither the facade nor the UI-definition list, but stating
  /// it first keeps the most powerful role the one a reader meets first.
  #[must_use]
  pub fn of(name: &str) -> Self {
    if name == ROOT {
      Self::Root
    } else if name == FACADE {
      Self::Facade
    } else if name == VALUE_TIER {
      // Tested BEFORE the UI-definition list, because the value tier is
      // on that list and would otherwise classify as a renderer, which
      // is the misclassification this role exists to end.
      Self::ValueTier
    } else if UI_DEFINITION_CRATES.contains(&name) {
      Self::Renderer
    } else {
      Self::Consumer
    }
  }

  /// Label used in the rendered report.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Facade => "facade",
      Self::Root => "composition root",
      Self::Renderer => "renderer",
      Self::ValueTier => "value tier",
      Self::Consumer => "consumer",
    }
  }
}

/// Which manifest table an edge was declared in.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Table {
  /// `[dependencies]`, or a `[target.*.dependencies]`.
  Normal,
  /// `[dev-dependencies]`, or a `[target.*.dev-dependencies]`.
  Dev,
  /// `[build-dependencies]`, or a `[target.*.build-dependencies]`.
  Build,
}

impl Table {
  /// Label used in the rendered report, spelled as a manifest spells it.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Normal => "dependencies",
      Self::Dev => "dev-dependencies",
      Self::Build => "build-dependencies",
    }
  }
}

/// One crate in `crates/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CrateNode {
  /// The package name from `[package] name`, which is the name every other
  /// manifest has to spell to declare an edge to it, and therefore the only
  /// name a role can be decided from.
  pub name: String,
  /// Directory name under `crates/`. Used to build the manifest path in a
  /// report, never to decide anything.
  pub dir:  String,
  /// Which side of the facade it sits on.
  pub role: Role,
  /// Every package it names, mapped to the tables that name it.
  pub deps: BTreeMap<String, BTreeSet<Table>>,
}

impl CrateNode {
  /// The tables in which this crate names `dep`, empty when it does not.
  #[must_use]
  pub fn tables_naming(&self, dep: &str) -> Vec<Table> {
    self
      .deps
      .get(dep)
      .map(|tables| tables.iter().copied().collect())
      .unwrap_or_default()
  }

  /// Does this crate name `dep` in any dependency table?
  #[must_use]
  pub fn names(&self, dep: &str) -> bool {
    self.deps.contains_key(dep)
  }
}

/// The whole workspace, as the manifests declare it.
#[derive(Debug, Clone, Serialize)]
pub struct Graph {
  /// Every crate under `crates/`, sorted by name.
  pub crates:         Vec<CrateNode>,
  /// Package names declared in the root `[workspace.dependencies]`.
  pub workspace_deps: BTreeSet<String>,
}

impl Graph {
  /// Every crate holding `role`, in name order.
  #[must_use]
  pub fn with_role(&self, role: Role) -> Vec<&CrateNode> {
    self
      .crates
      .iter()
      .filter(|node| node.role == role)
      .collect()
  }

  /// Does the root manifest declare the facade, so a consumer can adopt it
  /// with `xi-view.workspace = true` and no version decision of its own?
  #[must_use]
  pub fn facade_is_nameable(&self) -> bool {
    self.workspace_deps.contains(FACADE)
  }
}

/// The directories a workspace member can live under.
///
/// Two, and the second is not decoration. The design system is three
/// crates under `design-system/`, one per token tier, and they sit beside
/// `crates/` rather than inside it because `crates/*` would match the
/// grouping directory (which holds no manifest) and cargo's `exclude` is
/// prefix-based, so excluding the parent excludes the tiers with it.
///
/// A gate that scanned only `crates/` would therefore stop seeing the
/// renderers entirely, and would **pass by blindness**: a consumer naming
/// `xi-design-semantic` would be an edge to a crate the graph had never
/// heard of, and the `consumer-to-renderer` class would find nothing to
/// report. That is the single worst failure mode a gate has, so the roots
/// are named here rather than assumed, and
/// `tests/bdd_architecture_classes.rs` asserts every workspace member is
/// reachable from one of them.
pub const MEMBER_ROOTS: &[&str] = &["crates", "design-system"];

/// Read the workspace at `root`.
///
/// # Errors
///
/// Fails if the root manifest or any directory in [`MEMBER_ROOTS`] cannot
/// be read, or if any manifest under one of them is not valid TOML.
pub fn read(root: &Path) -> Result<Graph, String> {
  let root_manifest = root.join("Cargo.toml");
  let text = fs::read_to_string(&root_manifest)
    .map_err(|e| format!("read {}: {e}", root_manifest.display()))?;
  let workspace_deps = workspace_dependencies(&text)
    .map_err(|e| format!("{}: {e}", root_manifest.display()))?;
  // Read once, from the root, and handed to every member: a member that
  // inherits a renamed dependency carries the key and not the package, so
  // this map is the only thing that can turn the key back into the name
  // every class is written against.
  let renames = workspace_renames(&text)
    .map_err(|e| format!("{}: {e}", root_manifest.display()))?;

  let mut dirs: Vec<(String, PathBuf)> = Vec::new();
  for member_root in MEMBER_ROOTS {
    let dir = root.join(member_root);
    // A root that is absent is not an error: a synthetic workspace in
    // `crates/xtask/tests/` declares whichever roots its scenario needs,
    // and a scenario about consumer edges has no design system in it.
    if !dir.is_dir() {
      continue;
    }
    let entries =
      fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
      let entry = entry.map_err(|e| format!("read {member_root}/: {e}"))?;
      let path = entry.path();
      if path.is_dir() && path.join("Cargo.toml").is_file() {
        // Stored root-relative, so a report distinguishes
        // `crates/xi-view` from `design-system/semantic` instead of
        // printing a bare directory name that two roots could share.
        let name = entry.file_name().to_string_lossy().into_owned();
        dirs.push((format!("{member_root}/{name}"), path));
      }
    }
  }
  dirs.sort();

  let mut crates = Vec::with_capacity(dirs.len());
  for (dir_name, dir) in dirs {
    let manifest = dir.join("Cargo.toml");
    let text = fs::read_to_string(&manifest)
      .map_err(|e| format!("read {}: {e}", manifest.display()))?;
    let deps = declared_dependencies(&text, &renames)
      .map_err(|e| format!("{}: {e}", manifest.display()))?;
    // The package name, not the directory name. A crate's role is decided
    // by what it IS called, because that is what a consumer's manifest
    // names: a renderer parked in a directory spelled anything else would
    // otherwise be classified a consumer, and every edge out of it into a
    // consumer would pass the rule the inversion exists to enforce.
    let name = package_name(&text)
      .map_err(|e| format!("{}: {e}", manifest.display()))?
      .unwrap_or_else(|| dir_name.clone());
    let role = Role::of(&name);
    crates.push(CrateNode {
      name,
      dir: dir_name,
      role,
      deps,
    });
  }

  Ok(Graph {
    crates,
    workspace_deps,
  })
}

/// The `[package] name` of one crate manifest, when it has one.
///
/// `None` for a manifest that declares only a `[workspace]` table. Read
/// rather than inferred from the directory: cargo links by package name,
/// so the package name is the identity every rule in this module is about.
///
/// # Errors
///
/// Fails if `text` is not valid TOML.
pub fn package_name(text: &str) -> Result<Option<String>, String> {
  let doc: toml_edit::DocumentMut =
    text.parse().map_err(|e| format!("parse TOML: {e}"))?;
  Ok(
    doc
      .get("package")
      .and_then(toml_edit::Item::as_table_like)
      .and_then(|package| package.get("name"))
      .and_then(|name| name.as_str())
      .map(ToOwned::to_owned),
  )
}

/// The package names declared in a root manifest's
/// `[workspace.dependencies]`.
///
/// # Errors
///
/// Fails if `text` is not valid TOML.
pub fn workspace_dependencies(text: &str) -> Result<BTreeSet<String>, String> {
  let doc: toml_edit::DocumentMut =
    text.parse().map_err(|e| format!("parse TOML: {e}"))?;
  // Resolved against an empty rename map on purpose: this reads the ROOT
  // manifest, which is where a rename is declared, so there is no outer
  // table left for one of its own keys to inherit from.
  let mut out = BTreeSet::new();
  if let Some(table) = doc
    .get("workspace")
    .and_then(toml_edit::Item::as_table_like)
    .and_then(|ws| ws.get("dependencies"))
    .and_then(toml_edit::Item::as_table_like)
  {
    for (key, item) in table.iter() {
      out.insert(package_of(key, item));
    }
  }
  Ok(out)
}

/// Every key the root's `[workspace.dependencies]` renames, mapped to the
/// package it renames to.
///
/// Only the entries where the two differ, because the rest are the identity
/// and a member inheriting one of those already resolves to its own key.
/// This is what makes the inherited spelling of a rename visible to a member
/// manifest that never mentions the real name; see the module documentation.
///
/// # Errors
///
/// Fails if `text` is not valid TOML.
pub fn workspace_renames(
  text: &str,
) -> Result<BTreeMap<String, String>, String> {
  let doc: toml_edit::DocumentMut =
    text.parse().map_err(|e| format!("parse TOML: {e}"))?;
  let mut out = BTreeMap::new();
  if let Some(table) = doc
    .get("workspace")
    .and_then(toml_edit::Item::as_table_like)
    .and_then(|ws| ws.get("dependencies"))
    .and_then(toml_edit::Item::as_table_like)
  {
    for (key, item) in table.iter() {
      let package = package_of(key, item);
      if package != key {
        out.insert(key.to_owned(), package);
      }
    }
  }
  Ok(out)
}

/// Every package a crate manifest names, mapped to the tables naming it.
///
/// `inherited` is [`workspace_renames`] of the root manifest, which is the
/// only place the second spelling of a rename can be read from: a member
/// writing `runner.workspace = true` holds no occurrence of the package
/// name at all.
///
/// # Errors
///
/// Fails if `text` is not valid TOML.
pub fn declared_dependencies(
  text: &str,
  inherited: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, BTreeSet<Table>>, String> {
  let doc: toml_edit::DocumentMut =
    text.parse().map_err(|e| format!("parse TOML: {e}"))?;
  let mut out: BTreeMap<String, BTreeSet<Table>> = BTreeMap::new();

  let mut collect = |item: Option<&toml_edit::Item>, table: Table| {
    if let Some(deps) = item.and_then(toml_edit::Item::as_table_like) {
      for (key, value) in deps.iter() {
        out
          .entry(member_package_of(key, value, inherited))
          .or_default()
          .insert(table);
      }
    }
  };

  for (key, table) in TABLES {
    collect(doc.get(key), *table);
  }

  if let Some(targets) =
    doc.get("target").and_then(toml_edit::Item::as_table_like)
  {
    for (_, cfg) in targets.iter() {
      if let Some(cfg) = cfg.as_table_like() {
        for (key, table) in TABLES {
          collect(cfg.get(key), *table);
        }
      }
    }
  }

  Ok(out)
}

/// The three dependency tables, and the kind each one is.
const TABLES: &[(&str, Table)] = &[
  ("dependencies", Table::Normal),
  ("dev-dependencies", Table::Dev),
  ("build-dependencies", Table::Build),
];

/// The package a dependency entry resolves to by its own text alone.
///
/// `ui = { package = "xi-design-component" }` is an edge to
/// `xi-design-component`, not to `ui`, so a rename cannot hide one.
fn package_of(key: &str, item: &toml_edit::Item) -> String {
  item
    .as_table_like()
    .and_then(|table| table.get("package"))
    .and_then(toml_edit::Item::as_str)
    .unwrap_or(key)
    .to_owned()
}

/// The package a MEMBER's dependency entry resolves to, inherited renames
/// included.
///
/// `workspace = true` decides FIRST, and it decides alone:
///
/// 1. with `workspace = true`, the answer is the root's for this key - the
///    rename if it has one, otherwise the key. A `package =` written beside it
///    is NOT consulted;
/// 2. without it, the entry speaks for itself, which is [`package_of`].
///
/// THIS ORDER USED TO BE THE OTHER WAY ROUND, and the doc stated it as fact:
/// "a local `package =` wins outright, which is [`package_of`]", with
/// `workspace = true` reached only when no local `package =` was found. That
/// is bd:xi-1hxb, and it was a gate BYPASS rather than a tidiness defect: a
/// member writing both keys took its edge from the root entry while this
/// module reported the name cargo discards, so [`super::facts`] saw an
/// argued-for name over a real forbidden edge. The two manifest guards in
/// `crates/nix-facts` and `crates/xi-fact-store` are copies of this reader
/// and carried it character for character, which is also the one measured
/// counterexample to their standing argument that this gate is "strictly
/// stronger".
///
/// What moved it is measurement, since a sentence about cargo is what failed:
/// under `cargo 1.95.0`, a root `alias = { package = "aaa", path = "aaa" }`
/// with a member `alias = { workspace = true, package = "bbb" }` resolves to
/// `aaa`. Not silently, which bd:xi-1hxb asserted and which is measured
/// FALSE: `cargo check` prints `warning: <manifest>: unused manifest key:
/// dependencies.alias.package`. It is a warning and not an error, so it
/// fails no build and no gate, and `cargo tree` and `cargo metadata` do not
/// print it at all. Written as the identity
/// `aaa = { path = "aaa" }` in the root, the same member still resolves to
/// `aaa` and not to `bbb` - which is why step 1 answers the KEY when there is
/// no rename, instead of falling back to the local value. The two
/// neighbouring cases are not manifests cargo accepts at all: no root entry
/// for an inherited key is an error, and so is `workspace = false`.
/// `a_local_package_field_cannot_override_an_inherited_rename` in
/// `crates/xtask/tests/bdd_architecture_classes.rs` asserts this end to end,
/// and `a_members_own_rename_still_decides_when_nothing_is_inherited` is its
/// control: without that second scenario, ignoring `package =` outright would
/// score as a fix.
///
/// Step 2 is what keeps step 1 from being a lookup on the key alone: a member
/// declaring its own `runner = { path = ... }` beside a root that renames the
/// key `runner` resolves to `runner`, because that member is not inheriting
/// anything.
fn member_package_of(
  key: &str,
  item: &toml_edit::Item,
  inherited: &BTreeMap<String, String>,
) -> String {
  let inherits = item
    .as_table_like()
    .and_then(|entry| entry.get("workspace"))
    .and_then(toml_edit::Item::as_bool)
    .unwrap_or(false);
  if inherits {
    inherited
      .get(key)
      .map_or_else(|| key.to_owned(), String::clone)
  } else {
    package_of(key, item)
  }
}
