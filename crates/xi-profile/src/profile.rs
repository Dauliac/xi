//! A profile, already reconciled, and the question it exists to answer.
//!
//! # "When I type `fd`, what runs"
//!
//! That is the question. It is not "which symlink wins inside the union",
//! which is what a priority answers and what nobody has ever asked. The
//! difference matters because the two have different *shapes*: a priority
//! is a number per element, and what runs is one element out of several
//! plus the ones that lost.
//!
//! [`Provision`] is that shape. Three variants, because a caller does
//! three different things with the answer - nothing to report, a resolved
//! take-over to report, or a profile nix would refuse to rebuild.
//!
//! # Lower wins, and this module is where that is written down once
//!
//! A Nix profile priority is a precedence where the *lower* number wins.
//! Every comparison in this crate flows from that sentence:
//! [`Provision`] picks the minimum, and the shadow rule takes one off the
//! minimum to get in front. It is stated here, in the module that does
//! the comparing, rather than inferred at four call sites.

use std::path::{Path, PathBuf};

use crate::{
  element::{Element, Priority},
  error::Unreadable,
  manifest::{self, ManifestKind},
  provides::{OnDisk, Store},
  shadow::{Colliding, Collision},
};

/// One element's claim on a name.
///
/// Carries the element, the package inside it and the priority, which is
/// everything a caller needs and nothing a caller has to look up again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answering {
  /// The profile element that ships the name.
  pub element:  String,
  /// The package inside the element the name resolves into, where the
  /// element is a union and the link says which.
  ///
  /// `None` where the element is the package, which is every element
  /// installed by `nix profile add`.
  pub package:  Option<String>,
  /// Which symlink wins, as nix records it.
  ///
  /// Kept so a caller can compute without asking the profile again. It
  /// is a [`Priority`], so it is still not printable.
  pub priority: Priority,
}

/// What the profile does when a name is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provision {
  /// Nothing in the profile puts this name on `PATH`.
  ///
  /// Which is the answer `xi search` needs in order to say "not
  /// installed" and mean it.
  Nothing,
  /// Something does, and this is what runs.
  Answered {
    /// The element that answers to the name.
    answers: Answering,
    /// Everything else that ships the name and does not answer to it,
    /// nearest first.
    ///
    /// Empty when nothing else ships it, which is the ordinary case and
    /// is deliberately not its own variant: a caller that wanted "is
    /// anything shadowed" asks whether this is empty, and a caller that
    /// wanted "what runs" reads `answers` either way.
    behind:  Vec<Answering>,
  },
  /// Several elements ship the name at one priority.
  ///
  /// Which one answers is then not a fact this profile records, and xi
  /// will not guess. This is reachable, and what it means is worth
  /// knowing: nix's `buildEnv` refuses to build a union with a file
  /// collision at equal priority, so a profile in this state is one nix
  /// would decline to rebuild. It is a `xi doctor` finding rather than
  /// an answer, which is why it is a variant and not a silently picked
  /// winner.
  Tied(Vec<Answering>),
}

impl Provision {
  /// Whether anything at all puts the name on `PATH`.
  ///
  /// `true` for [`Self::Tied`] as well, and that is the point: the name
  /// is installed either way, and only *which* of them answers is in
  /// doubt. A search that reported "not installed" for a tie would be
  /// wrong in the direction this crate exists to fix.
  #[must_use]
  pub const fn is_provided(&self) -> bool {
    !matches!(self, Self::Nothing)
  }

  /// What runs, where that is decided.
  #[must_use]
  pub const fn answers(&self) -> Option<&Answering> {
    match self {
      Self::Answered { answers, .. } => Some(answers),
      Self::Nothing | Self::Tied(_) => None,
    }
  }

  /// Everything that ships the name and does not answer to it.
  ///
  /// Empty for [`Self::Nothing`], and empty for [`Self::Tied`] too,
  /// because nothing in a tie is behind anything: they are level, which
  /// is the whole problem with them.
  #[must_use]
  pub fn behind(&self) -> &[Answering] {
    match self {
      Self::Answered { behind, .. } => behind,
      Self::Nothing | Self::Tied(_) => &[],
    }
  }
}

/// One Nix profile, read and expanded.
///
/// The type `design.md` section 2 calls for, with the four questions it
/// names: [`Self::elements`], [`Self::provides`], and
/// [`Self::open`] plus the shadow decision, which is a free function
/// because it needs no profile at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
  path:     PathBuf,
  kind:     ManifestKind,
  elements: Vec<Element>,
}

impl Profile {
  /// Read the profile at `path` off this machine.
  ///
  /// # Errors
  ///
  /// Whatever [`manifest::read`] answers: a directory with no manifest,
  /// a manifest that will not open, one that is malformed, or one whose
  /// version this build does not read.
  pub fn open(path: &Path) -> Result<Self, Unreadable> {
    Self::open_with(path, &OnDisk)
  }

  /// The same, against any [`Store`].
  ///
  /// The seam the suites use. It is public rather than
  /// `#[cfg(test)]`-only because the develop daemon will eventually hold
  /// a store of its own, and a function that exists only under `cfg`
  /// is a function nothing outside the crate can reuse.
  ///
  /// # Errors
  ///
  /// As [`Self::open`].
  pub fn open_with(
    path: &Path,
    store: &impl Store,
  ) -> Result<Self, Unreadable> {
    let (kind, mut elements) = manifest::read(path)?;
    crate::provides::expand(&mut elements, store);
    Ok(Self {
      path: path.to_path_buf(),
      kind,
      elements,
    })
  }

  /// A profile assembled from elements that are already expanded.
  ///
  /// For a caller that read a profile some other way, and for the suites
  /// that state a profile as a table. It takes the elements whole, so
  /// there is no constructor that can leave `provides` unfilled while
  /// looking complete.
  #[must_use]
  pub fn of(
    path: impl Into<PathBuf>,
    kind: ManifestKind,
    elements: Vec<Element>,
  ) -> Self {
    Self {
      path: path.into(),
      kind,
      elements,
    }
  }

  /// Where it is.
  #[must_use]
  pub fn path(&self) -> &Path {
    &self.path
  }

  /// Which manifest it carries, which is why its absences read as they
  /// do.
  #[must_use]
  pub const fn kind(&self) -> ManifestKind {
    self.kind
  }

  /// What is installed, and from where.
  #[must_use]
  pub fn elements(&self) -> &[Element] {
    &self.elements
  }

  /// What runs when `name` is typed.
  ///
  /// Inactive elements are skipped. nix builds the union out of the
  /// active ones, so an element that is in the manifest and not in the
  /// union does not answer to anything - and reporting it as the winner
  /// would be a confident wrong answer, which is the one kind this crate
  /// must not produce.
  #[must_use]
  pub fn provides(&self, name: &str) -> Provision {
    let mut claims: Vec<Answering> = self
      .elements
      .iter()
      .filter(|element| element.active)
      .filter_map(|element| {
        element.provided(name).map(|provided| {
          Answering {
            element:  element.name.clone(),
            package:  provided.package.clone(),
            priority: element.priority,
          }
        })
      })
      .collect();

    // Lower wins. Ties are broken by element name only to make the ORDER
    // deterministic, never to pick a winner: a tie at the front is
    // reported as a tie.
    claims.sort_by(|a, b| {
      a.priority
        .cmp(&b.priority)
        .then_with(|| a.element.cmp(&b.element))
    });

    let Some(front) = claims.first().map(|claim| claim.priority) else {
      return Provision::Nothing;
    };

    let level = claims
      .iter()
      .filter(|claim| claim.priority == front)
      .count();
    if level > 1 {
      claims.retain(|claim| claim.priority == front);
      return Provision::Tied(claims);
    }

    let behind = claims.split_off(1);
    let mut answers = claims;
    answers.pop().map_or(Provision::Nothing, |answers| {
      Provision::Answered { answers, behind }
    })
  }

  /// What a candidate providing `names` would collide with.
  ///
  /// The bridge between a profile and the rule, and it is here rather
  /// than in `shadow` for the reason that module's documentation gives:
  /// the rule's input is "the colliding set", and a rule that took a
  /// profile would have had to decide what counts as a collision, which
  /// is this type's question.
  ///
  /// What counts is a shared name on `PATH` from an active element.
  /// nix's own collision is per FILE, so this is an over-approximation
  /// in one direction and an under-approximation in another, and both
  /// are stated rather than discovered: two elements shipping `share/man`
  /// collide for nix and not here, and that collision has never been
  /// what the operator asked about; two elements shipping `bin/fd` as
  /// byte-identical files would collide here and nix would resolve it
  /// silently, which costs a `--priority` nobody needed and loses
  /// nothing.
  ///
  /// Detection before evaluation is the point. The specification
  /// requires `xi install` to determine the take-over "before any Nix
  /// evaluation or build is started", which nix cannot do and this can,
  /// because the profile has already been read.
  #[must_use]
  pub fn colliding_with(&self, names: &[&str]) -> Colliding {
    let mut collisions = Vec::new();
    for element in self.elements.iter().filter(|element| element.active) {
      for name in names {
        if let Some(provided) = element.provided(name) {
          collisions.push(Collision {
            element:  element.name.clone(),
            binary:   provided.name.clone(),
            package:  provided.package.clone(),
            priority: element.priority,
          });
        }
      }
    }
    Colliding::of(collisions)
  }

  /// Every name the profile puts on `PATH`, once each, sorted.
  ///
  /// What `xi doctor` walks to find shadows, and what a caller that
  /// wanted to intersect a search result set against the profile needs.
  /// Built rather than held, because it is a derived view and a held copy
  /// is a second thing to keep in step.
  #[must_use]
  pub fn names(&self) -> Vec<&str> {
    let mut names: Vec<&str> = self
      .elements
      .iter()
      .filter(|element| element.active)
      .flat_map(|element| {
        element
          .provides
          .iter()
          .map(|provided| provided.name.as_str())
      })
      .collect();
    names.sort_unstable();
    names.dedup();
    names
  }
}
