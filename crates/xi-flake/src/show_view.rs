//! `xi show` as an `inventory.list`.
//!
//! `invocation-map.md` maps `xi show` to `inventory.list` with
//! `Inventory` and `Summary`. The walk that classifies a flake's outputs
//! stays in [`crate::show`]; what moved here is the rendering, which is
//! the half that was printing nested categories by hand through
//! `sink.fragment`.
//!
//! # The first consumer of `Inventory::hiding`
//!
//! `xi show` already withheld internal categories and already counted
//! them: it printed `N internal output(s) hidden (use --all to show)` as
//! a sentence it assembled itself. That is
//! [`Inventory::hiding`](xi_view::Inventory::hiding) spelled out by
//! hand, and until this module nothing in the workspace called the real
//! one. A component property with no caller is a property nothing
//! proves, which this change has now been wrong about twice: task 4.3's
//! cascade and section 8's failure renderer both closed green and were
//! wrong, and both were only found when something downstream tried to
//! use them.
//!
//! # Why the count is handed over unguarded
//!
//! [`Inventory::hiding`] is called whether or not anything was hidden,
//! with no `if` in front of it. It computes its [`Elision`] through
//! `Elision::of`, which refuses a count of zero, so "nothing was hidden"
//! is already unrepresentable downstream. A caller-side guard would be a
//! second answer to a question the component has already answered, and
//! the two would be free to drift.
//!
//! [`Elision`]: xi_view::Elision

use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Note,
  Outcome,
  Report,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

/// The flag that reveals what `xi show` withholds.
///
/// One spelling, here, because it is written in two places that must
/// agree: the elision the operator reads, and the `--all` the argument
/// parser accepts.
pub const REVEAL: &str = "--all";

/// One category of a flake's outputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
  /// The attribute name, as it appears in the flake: `packages`,
  /// `devShells`, `nixosConfigurations`.
  pub name:    String,
  /// What its members are, as a noun.
  pub noun:    String,
  /// Its members, in reading order.
  pub members: Vec<InventoryItem>,
}

impl Category {
  /// A category with `members`.
  #[must_use]
  pub fn new(
    name: impl Into<String>,
    noun: impl Into<String>,
    members: Vec<InventoryItem>,
  ) -> Self {
    Self {
      name: name.into(),
      noun: noun.into(),
      members,
    }
  }
}

/// What the walk over `nix flake show --json` found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outputs {
  /// The categories that are shown, in display order.
  pub categories: Vec<Category>,
  /// How many categories were withheld because they are internal.
  pub hidden:     usize,
  /// Whether the JSON was not an object at all.
  pub malformed:  bool,
}

impl Outputs {
  /// Whether the flake declared nothing that is shown.
  ///
  /// Hidden categories do not count as nothing: a flake whose every
  /// output is internal has outputs, and saying "none" there would be
  /// the view contradicting the elision printed beside it.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.categories.iter().all(|c| c.members.is_empty())
  }
}

/// Build the `inventory.list` view.
///
/// Pure: same value in, same bytes out. Takes no flake, no store and no
/// terminal.
#[must_use]
pub fn view(flakeref: &str, outputs: &Outputs) -> View {
  let groups: Vec<InventoryGroup> = outputs
    .categories
    .iter()
    .map(|category| {
      // `capped`, not `new`: the component owns both the threshold and
      // the elision, so a flake with four hundred packages collapses
      // the same way `xi vm list` and `xi test list` do, and the
      // omitted count is stated rather than silently dropped.
      InventoryGroup::capped(
        category.name.clone(),
        category.noun.clone(),
        category.members.clone(),
      )
    })
    .collect();

  let inventory = Inventory::new(groups).hiding(outputs.hidden, REVEAL);

  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::Inventory(inventory));

  if outputs.malformed {
    report = report.noting(Note::new(
      Outcome::Fail,
      "`nix flake show --json` did not answer with an object, so there is \
       nothing to list",
    ));
  } else if outputs.is_empty() && outputs.hidden == 0 {
    report =
      report.noting(Note::new(Outcome::Info, "this flake declares no outputs"));
  } else if outputs.is_empty() {
    // Every output this flake has is internal. Saying "no outputs"
    // would contradict the elision printed beside it, and saying
    // nothing would leave the operator reading an empty list with a
    // count they cannot act on.
    report = report.noting(Note::new(
      Outcome::Info,
      format!(
        "every output this flake declares is internal; `{REVEAL}` shows them"
      ),
    ));
  }

  View::report(ViewName::InventoryList, report)
}
