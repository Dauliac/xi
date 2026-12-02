//! Reading a `nix flake show --json` tree for one question: which
//! attribute paths can be realised.
//!
//! # The shape is measured, not assumed
//!
//! `tests/fixtures/PROVENANCE.md` records the capture and the six shapes
//! that surprised it. The two that change the walk itself:
//!
//! * `formatter.<system>` is the leaf. Every other per-system category has a
//!   name level under the system key; this one does not, so the walk has to
//!   notice a leaf where it expected a map.
//! * A flat category Nix could not force is the leaf `{"type": "unknown"}`.
//!   That is not an empty category, and conflating the two is how an operator
//!   gets told their hosts built when nothing was submitted. It is reported as
//!   [`Unenumerated`] instead.
//!
//! # Realisable is not the same as `Derivation`
//!
//! Task 2.3 says to "filter to buildable outputs through
//! `FlakeOutputKind::Derivation`". MEASURED, that drops every NixOS
//! host: `nix flake show` reports `type: "nixos-configuration"` for
//! them, which [`FlakeOutputKind::from_nix_type`] maps to
//! [`FlakeOutputKind::NixosConfiguration`] and not to
//! [`FlakeOutputKind::Derivation`] - while
//! [`FlakeOutput::is_devour_handled`] is true for the category, so the
//! aggregate builds them today.
//!
//! So the filter is [`realisable`], which is three kinds wide, and the
//! path a configuration is realised through needs a suffix the tree does
//! not carry. See [`realisation_suffix`].

use nix_flake_output::{FlakeOutput, FlakeOutputKind, is_hidden_by_default};
use serde_json::{Map, Value};

/// One attribute path `nix build` can be handed, and where it was found.
///
/// `attribute` is relative to the flake reference: a caller writes
/// `format!("{flake_ref}#{attribute}")`, which is the same spelling
/// `xi-deploy`'s discovery already produces.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Buildable {
  /// The top-level flake output category it was found under.
  pub category:  String,
  /// The system, for the categories the taxonomy marks per-system.
  pub system:    Option<String>,
  /// The attribute path, including any [`realisation_suffix`].
  pub attribute: String,
}

/// A category, or a category-and-system, that Nix declined to walk.
///
/// Distinct from "has no outputs", and the distinction is the point: a
/// caller that reports these as empty reports a submission that never
/// happened as a success.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unenumerated {
  /// The attribute path Nix stopped at.
  pub path:   String,
  /// Why, as far as the tree says.
  pub reason: Reason,
}

/// The two ways Nix declines to walk a subtree, as the tree spells them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
  /// A metadata-only leaf stood where a map of entries was expected,
  /// which is what Nix emits for an attribute it could not force.
  /// MEASURED on `lib`, `deploy`, `homeConfigurations`,
  /// `darwinConfigurations` and `diskoConfigurations`.
  NotForced,
  /// An empty map stood there. MEASURED on `legacyPackages.<system>`,
  /// which Nix never descends into because it is too expensive.
  NotDescended,
}

/// Which systems' per-system outputs a walk should collect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Systems {
  /// Every system key the tree carries.
  All,
  /// Only these, in the spelling `nix flake show` uses for its system
  /// keys (`x86_64-linux`, `aarch64-darwin`, ...).
  Only(Vec<String>),
}

impl Systems {
  /// Whether a system key from the tree is wanted.
  #[must_use]
  pub fn wants(&self, system: &str) -> bool {
    match *self {
      Self::All => true,
      Self::Only(ref names) => names.iter().any(|name| name == system),
    }
  }
}

/// The `nix flake show --json` object, borrowed.
///
/// Borrowed rather than owned because `step_eval_all_systems`
/// (`crates/xi-flake/src/ci.rs:205`) already holds the
/// `serde_json::Value` and task 2.2 asks for that value to be used
/// rather than re-evaluated. A tree that took ownership would make the
/// caller clone the thing it was told to stop discarding.
#[derive(Debug, Clone, Copy)]
pub struct Tree<'a> {
  root: &'a Map<String, Value>,
}

impl<'a> Tree<'a> {
  /// Read a parsed `nix flake show --json` document.
  ///
  /// `None` when the document is not an object, which is the only
  /// malformation this crate can detect without evaluating anything:
  /// `xi-flake`'s own show walk reports the same condition as
  /// "`nix flake show --json` did not answer with an object".
  #[must_use]
  pub fn read(value: &'a Value) -> Option<Self> {
    value.as_object().map(|root| Self { root })
  }

  /// Every attribute path in the tree that can be realised, sorted.
  ///
  /// Sorted because this is the argv of one `nix build` and a
  /// submission that reorders itself between runs cannot be diffed, and
  /// `[BB-005]` asks for outcomes attributed per derivation against a
  /// recorded stream.
  #[must_use]
  pub fn buildable(&self, systems: &Systems) -> Vec<Buildable> {
    let mut found = Vec::new();
    let mut ignored = Vec::new();
    self.walk(systems, &mut found, &mut ignored);
    found.sort();
    found
  }

  /// Every subtree Nix declined to walk, sorted.
  #[must_use]
  pub fn unenumerated(&self, systems: &Systems) -> Vec<Unenumerated> {
    let mut ignored = Vec::new();
    let mut found = Vec::new();
    self.walk(systems, &mut found, &mut ignored);
    ignored.sort();
    ignored
  }

  /// The top-level category names, in the tree's own order.
  pub fn categories(&self) -> impl Iterator<Item = &'a str> {
    self.root.keys().map(String::as_str)
  }

  /// One pass, feeding both answers, so the two can never disagree
  /// about which categories were visited.
  fn walk(
    self,
    systems: &Systems,
    found: &mut Vec<Buildable>,
    ignored: &mut Vec<Unenumerated>,
  ) {
    for (category, value) in self.root {
      if is_hidden_by_default(category) {
        // `debug` and `allSystems` are flake-parts internals. The
        // taxonomy already owns that list; re-deriving it here is what
        // `[BB-004]` forbids.
        continue;
      }

      let Some(object) = value.as_object() else {
        continue;
      };

      if metadata_type(object).is_some() {
        ignored.push(Unenumerated {
          path:   category.clone(),
          reason: Reason::NotForced,
        });
        continue;
      }

      if FlakeOutput::is_name_per_system(category) {
        walk_per_system(category, object, systems, found, ignored);
      } else {
        walk_flat(category, category, object, found);
      }
    }
  }
}

/// A per-system category: `<category>.<system>` and then, usually, one
/// more level.
fn walk_per_system(
  category: &str,
  object: &Map<String, Value>,
  systems: &Systems,
  found: &mut Vec<Buildable>,
  ignored: &mut Vec<Unenumerated>,
) {
  for (system, by_system) in object {
    if !systems.wants(system) {
      continue;
    }

    let path = format!("{category}.{system}");

    let Some(entries) = by_system.as_object() else {
      continue;
    };

    if entries.is_empty() {
      // MEASURED: `legacyPackages.<system>` is `{}`. Nix does not
      // descend, so this says nothing about what is there.
      ignored.push(Unenumerated {
        path,
        reason: Reason::NotDescended,
      });
      continue;
    }

    if let Some(kind) = metadata_type(entries) {
      // MEASURED: `formatter.<system>` IS the leaf. A walk that always
      // descends one more level finds nothing in this category.
      push_if_realisable(category, Some(system), &path, kind, found);
      continue;
    }

    for (name, leaf) in entries {
      let Some(leaf) = leaf.as_object() else {
        continue;
      };
      if let Some(kind) = metadata_type(leaf) {
        push_if_realisable(
          category,
          Some(system),
          &format!("{path}.{name}"),
          kind,
          found,
        );
      }
    }
  }
}

/// A flat category, of unknown depth: `deploy.nodes.<n>.profiles.<p>` is
/// four levels and `overlays.<n>` is one, so the walk descends until it
/// meets a node carrying a `type`.
fn walk_flat(
  category: &str,
  path: &str,
  object: &Map<String, Value>,
  found: &mut Vec<Buildable>,
) {
  if let Some(kind) = metadata_type(object) {
    push_if_realisable(category, None, path, kind, found);
    return;
  }

  for (name, child) in object {
    if let Some(child) = child.as_object() {
      walk_flat(category, &format!("{path}.{name}"), child, found);
    }
  }
}

fn push_if_realisable(
  category: &str,
  system: Option<&str>,
  path: &str,
  kind: FlakeOutputKind,
  found: &mut Vec<Buildable>,
) {
  if !realisable(kind) {
    return;
  }

  let suffix =
    FlakeOutput::from_nix_name(category).map_or("", realisation_suffix);

  found.push(Buildable {
    category:  category.to_owned(),
    system:    system.map(str::to_owned),
    attribute: format!("{path}{suffix}"),
  });
}

/// The `type` of a metadata-only leaf, or `None` if this object has
/// children.
///
/// "Metadata-only" is the same three keys `xi-flake`'s show walk calls a
/// leaf: `type`, `name`, `description`. An object carrying anything else
/// is a level to descend, and the check has to be on the whole key set
/// rather than on the presence of `type`, or a category literally named
/// `type` would terminate the walk.
fn metadata_type(object: &Map<String, Value>) -> Option<FlakeOutputKind> {
  if object.is_empty() {
    return None;
  }
  if !object
    .keys()
    .all(|key| matches!(key.as_str(), "type" | "name" | "description"))
  {
    return None;
  }
  object
    .get("type")
    .and_then(Value::as_str)
    .map(FlakeOutputKind::from_nix_type)
}

/// Whether an output of this kind can be handed to `nix build`.
///
/// Three kinds, not one. See this module's docs: task 2.3's
/// `FlakeOutputKind::Derivation` alone drops every NixOS host, because
/// `nix flake show` gives hosts their own `type`.
///
/// [`FlakeOutputKind::Unknown`] is NOT realisable, and that is the
/// decision most likely to be wrong later. It is what Nix reports for
/// everything it could not force, which includes opaque functions, and
/// also - MEASURED - for `nixos-module` and `template`, two strings
/// [`FlakeOutputKind::from_nix_type`] does not recognise. Submitting an
/// unforced attribute would fail the whole invocation, and `[BB-004]`
/// says a non-buildable output's "presence does not fail the run".
#[must_use]
pub const fn realisable(kind: FlakeOutputKind) -> bool {
  matches!(
    kind,
    FlakeOutputKind::Derivation
      | FlakeOutputKind::NixosConfiguration
      | FlakeOutputKind::Configuration
  )
}

/// The attribute a category's entries are realised **through**.
///
/// A host is not itself a derivation; its `toplevel` is. These
/// spellings are not invented here - they are the ones
/// `crates/xi-deploy/src/push/discover.rs` already builds, and
/// `crates/xi-deploy/src/backend/builtin.rs:104` repeats one of them.
///
/// That duplication is the argument for this function existing, and
/// arguably for it living one crate further down in
/// `nix-flake-output` beside the categories themselves. It is not moved
/// there by this task: that file belongs to task 5.1, which has landed,
/// and widening its interface is a separate change with its own
/// consumers to update.
///
/// `SystemConfigs` is NOT among them, and used to be: it claimed
/// `.config.system.build.toplevel`, which nothing else in this
/// workspace agrees with. `discover.rs` builds the bare
/// `systemConfigs.<name>` under a comment saying the entry evaluates
/// directly to the toplevel, `crates/xi/src/system/mod.rs` passes an
/// empty `build_path` to `resolve_toplevel` for it, and the measurement
/// on bead `xi-9lgm` found `config.system.build` EMPTY on
/// `github:numtide/system-manager`, so the suffix removed here THROWS
/// rather than resolving. Unreachable today, because `nix flake show`
/// reports `systemConfigs` as an unforced leaf and the walk never gets
/// this far; but this function is `pub`, and a wrong exported answer
/// waiting for its first caller is worse than no answer.
#[must_use]
pub const fn realisation_suffix(output: FlakeOutput) -> &'static str {
  match output {
    FlakeOutput::NixosConfigurations | FlakeOutput::DarwinConfigurations => {
      ".config.system.build.toplevel"
    },
    FlakeOutput::HomeConfigurations => ".activationPackage",
    _ => "",
  }
}
