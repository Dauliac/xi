//! The decision that replaces `--priority`, as a pure function.
//!
//! # The rule, which is `design.md` section 3's table
//!
//! | situation | passed to nix |
//! | --------- | ------------- |
//! | nothing else provides it | no `--priority` at all |
//! | something else provides it | `--priority min(colliding) - 1` |
//! | `--behind` given | `--priority max(colliding) + 1` |
//! | `--priority N` given | `N`, as nix passthrough |
//!
//! [`ShadowPlan`] has one variant per row, which is what makes the table
//! structural rather than a comment above an `if`. A fifth situation
//! cannot be answered without adding a variant, and a variant cannot be
//! added without saying what nix is passed.
//!
//! # Why this is not a method on a profile
//!
//! Because the specification says so, and the sentence is worth reading
//! twice: resolution "MUST be computed by a pure function from the set of
//! colliding elements to a priority decision, **with no profile, store or
//! terminal required to evaluate it**". This module imports
//! [`Priority`] and nothing else. `tests/bdd_shadow.rs` is a table.
//!
//! That is not purity for its own sake. The rule is the one piece of this
//! change an operator will argue with - it decides which of two installed
//! programs answers to a name they type every day - so it has to be
//! readable, checkable and exercisable without a machine in a particular
//! state.
//!
//! # What is deliberately absent
//!
//! A refusal. "Refusing on collision instead of deciding" is in
//! `design.md` section 7 as a considered alternative: "Safe and annoying.
//! The operator typed the name of the thing they want; every other
//! package manager reads that as intent." So the default row is
//! [`ShadowPlan::TakesTheName`] and the operator who wanted the other
//! answer says `--behind`.
//!
//! And an integer anywhere a reader could meet one. Every priority in
//! this module is a [`Priority`], which has no `Display`; the only route
//! back to a number is `Priority::as_nix_argument`, and the name says
//! where the number may go.

use crate::element::Priority;

/// One element a candidate's files would collide with.
///
/// The element, the name they both ship, and where the collision is on
/// the precedence scale. Enough to compute the decision and enough to
/// state it in words, which is why the two are not separate types: a plan
/// that had to be joined back to its inputs to be printed is a plan a
/// caller would print without them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collision {
  /// The profile element that already ships the name.
  pub element:  String,
  /// The name both of them put on `PATH`.
  pub binary:   String,
  /// The package inside the element, where the element is a union.
  pub package:  Option<String>,
  /// Where the element sits on the precedence scale.
  pub priority: Priority,
}

impl Collision {
  /// A collision with an element that is its own package.
  #[must_use]
  pub fn with(
    element: impl Into<String>,
    binary: impl Into<String>,
    priority: Priority,
  ) -> Self {
    Self {
      element: element.into(),
      binary: binary.into(),
      package: None,
      priority,
    }
  }

  /// The same collision, inside a union, with the package named.
  #[must_use]
  pub fn inside(mut self, package: impl Into<String>) -> Self {
    self.package = Some(package.into());
    self
  }
}

/// Everything a candidate collides with, and nothing else.
///
/// A named type rather than a `Vec<Collision>` parameter, for the reason
/// the whole of this module exists: the input to the rule is "the
/// colliding set", and a function taking a bare vector invites a caller
/// to pass the profile's whole element list and let the rule filter it.
/// The filtering is the caller's question, not the rule's, and
/// `Profile::colliding_with` is where it happens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Colliding(Vec<Collision>);

impl Colliding {
  /// Nothing collides.
  #[must_use]
  pub const fn none() -> Self {
    Self(Vec::new())
  }

  /// The candidate collides with these.
  #[must_use]
  pub const fn of(collisions: Vec<Collision>) -> Self {
    Self(collisions)
  }

  /// What it collides with.
  #[must_use]
  pub fn members(&self) -> &[Collision] {
    &self.0
  }

  /// Whether anything collides at all.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.0.is_empty()
  }

  /// The nearest-to-the-front priority in the set.
  ///
  /// `None` for an empty set, which is the only reason the whole rule
  /// needs a first row: there is no minimum of nothing, and inventing one
  /// would make the rule arithmetic over a sentinel.
  #[must_use]
  pub fn frontmost(&self) -> Option<Priority> {
    self.0.iter().map(|collision| collision.priority).min()
  }

  /// The furthest-back priority in the set.
  #[must_use]
  pub fn hindmost(&self) -> Option<Priority> {
    self.0.iter().map(|collision| collision.priority).max()
  }

  /// The names the candidate and the set both ship, once each, sorted.
  ///
  /// What the confirmation prompt says out loud. Deduplicated because two
  /// elements shipping `fd` is one taken-over name and not two.
  #[must_use]
  pub fn binaries(&self) -> Vec<&str> {
    let mut names: Vec<&str> = self
      .0
      .iter()
      .map(|collision| collision.binary.as_str())
      .collect();
    names.sort_unstable();
    names.dedup();
    names
  }
}

/// What the operator asked for about precedence.
///
/// Three answers and not a `bool` plus an `Option`, because the three are
/// mutually exclusive and a type that allowed `--behind --priority 4`
/// would have made the precedence between them a question somebody had to
/// answer at a call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowRequest {
  /// Nothing was asked. The package just named takes the name.
  ///
  /// The default, and `design.md` section 7 argues for it against the
  /// alternative of refusing: the operator typed the name of the thing
  /// they want, and every other package manager reads that as intent.
  #[default]
  Default,
  /// `--behind`: whatever answers to the name keeps answering to it.
  Behind,
  /// `--priority N`, which is documented nix passthrough and nothing
  /// more.
  ///
  /// It survives because nix has it and an operator who knows the
  /// mechanism should not have to fight xi about it. It is not among the
  /// verb's own flags, and nothing in xi prints the number back.
  Exactly(Priority),
}

/// What to pass nix, and what to tell the operator.
///
/// One variant per row of the rule. A variant carries the collisions it
/// decided about, so a caller can state the outcome in words without
/// going back to the input: "the closing output states what the name now
/// resolves to and what it resolved to before" is a specification
/// scenario, and a plan that had dropped its inputs could not answer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShadowPlan {
  /// Nothing else provides any of the candidate's names.
  ///
  /// nix is passed no `--priority` at all. Not "the default priority" -
  /// *nothing*, so the element takes whatever nix's default is and xi has
  /// not written a number into a profile on the operator's behalf.
  Unchallenged,
  /// The candidate takes the names, which is the default.
  TakesTheName {
    /// One step in front of the frontmost colliding element.
    priority: Priority,
    /// What it takes them from, nearest first.
    from:     Vec<Collision>,
  },
  /// The candidate declines the names, which is `--behind`.
  GoesBehind {
    /// One step behind the hindmost colliding element.
    priority: Priority,
    /// What keeps answering to them, nearest first.
    behind:   Vec<Collision>,
  },
  /// The operator named a priority and xi passed it on.
  AsAsked {
    /// Exactly what they asked for.
    priority:  Priority,
    /// What they will be resolving against, nearest first. Possibly
    /// empty: an operator may set a priority on a package that collides
    /// with nothing, and xi does not second-guess that either.
    colliding: Vec<Collision>,
  },
}

impl ShadowPlan {
  /// The `--priority` argument, when there is one.
  ///
  /// `None` is the first row and means the flag is not passed. A caller
  /// that turned `None` into nix's default would be writing a number into
  /// the manifest that nobody asked for, and that number is what a later
  /// install's arithmetic is relative to.
  #[must_use]
  pub const fn priority(&self) -> Option<Priority> {
    match self {
      Self::Unchallenged => None,
      Self::TakesTheName { priority, .. }
      | Self::GoesBehind { priority, .. }
      | Self::AsAsked { priority, .. } => Some(*priority),
    }
  }

  /// Everything the decision was about, nearest first.
  #[must_use]
  pub fn colliding(&self) -> &[Collision] {
    match self {
      Self::Unchallenged => &[],
      Self::TakesTheName { from, .. } => from,
      Self::GoesBehind { behind, .. } => behind,
      Self::AsAsked { colliding, .. } => colliding,
    }
  }

  /// Whether the candidate ends up answering to the names.
  ///
  /// The sentence the confirmation prompt needs, and the one place the
  /// three deciding variants are read as one question. `AsAsked` is
  /// answered by comparing, because an operator who passed `--priority`
  /// may have passed either side of the line and xi should say which.
  #[must_use]
  pub fn takes_the_name(&self) -> bool {
    match self {
      Self::Unchallenged | Self::TakesTheName { .. } => true,
      Self::GoesBehind { .. } => false,
      Self::AsAsked {
        priority,
        colliding,
      } => {
        colliding
          .iter()
          .all(|collision| *priority < collision.priority)
      },
    }
  }
}

/// The shadow decision for a candidate that collides with `colliding`.
///
/// Total over its input. Every pairing of the four rows with an empty or
/// non-empty set has an answer, and two of them are worth stating because
/// the table does not:
///
/// * `--behind` with nothing colliding is [`ShadowPlan::Unchallenged`]. There
///   is no maximum of an empty set, and nothing to go behind; an operator who
///   asked to lose a race nobody entered has lost nothing.
/// * `--priority N` with nothing colliding is still [`ShadowPlan::AsAsked`].
///   Passthrough is passthrough: they named a number for nix and nix gets it.
#[must_use]
pub fn shadow_for(colliding: &Colliding, asked: ShadowRequest) -> ShadowPlan {
  let mut members = colliding.0.clone();
  // Nearest first, with the element name breaking ties so the order is
  // the same on every machine.
  members.sort_by(|a, b| {
    a.priority
      .cmp(&b.priority)
      .then_with(|| a.element.cmp(&b.element))
  });

  // Passthrough first, because it is the one row that does not consult
  // the set at all. Reading it last would have made the empty-set
  // shortcut swallow it.
  if let ShadowRequest::Exactly(priority) = asked {
    return ShadowPlan::AsAsked {
      priority,
      colliding: members,
    };
  }

  let (Some(frontmost), Some(hindmost)) =
    (colliding.frontmost(), colliding.hindmost())
  else {
    return ShadowPlan::Unchallenged;
  };

  match asked {
    ShadowRequest::Behind => {
      ShadowPlan::GoesBehind {
        priority: hindmost.behind(),
        behind:   members,
      }
    },
    // Unreachable by the early return above, and spelled as the default
    // arm rather than with a wildcard so a fourth request would not
    // silently land here.
    ShadowRequest::Default | ShadowRequest::Exactly(_) => {
      ShadowPlan::TakesTheName {
        priority: frontmost.in_front_of(),
        from:     members,
      }
    },
  }
}
