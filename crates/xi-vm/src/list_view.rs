//! `xi vm list` as an `inventory.list`.
//!
//! The fourth consumer port, and the one SC-ODS-016 names: `xi vm list`
//! in a flake that declares no VMs must print an empty inventory and
//! exit 0, where today it exits 1 with nix's `does not provide
//! attribute` error naming the internal `xi-vm-manifest` output the
//! operator never asked for.
//!
//! # Why absence is modelled, not formatted
//!
//! There are two different empties here and they are not the same
//! answer:
//!
//! | situation | what it means |
//! | --------- | ------------- |
//! | [`Declared::None`] | this flake declares no VMs at all |
//! | [`Declared::Some`] with no members | VMs are wired up, and none match |
//!
//! `xi-output-state` requires both to exit 0, and requires the group to
//! appear with a count of zero rather than being dropped, "because a
//! dropped group and an unsupported group are indistinguishable to a
//! reader who does not already know the schema". So the group is always
//! present and the distinction is carried in the note.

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

/// One VM, as the operator sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vm {
  /// Its name, as typed after `xi vm start`.
  pub name:    String,
  /// `nixos` or `distro`.
  pub kind:    String,
  /// Whether it is running, or that this kind cannot say.
  pub running: Running,
}

/// Whether a VM is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
  /// It is running.
  Yes,
  /// It is not.
  No,
  /// This kind of VM has no runtime xi can query.
  Unknown,
}

impl Running {
  /// The word, spelled the way the operator reads it.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Yes => "running",
      Self::No => "stopped",
      Self::Unknown => "unknown",
    }
  }
}

/// What the flake had to say about VMs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declared {
  /// The flake wires up `xi.vm`, and these are its VMs (possibly none).
  Some(Vec<Vm>),
  /// The flake declares no VMs at all.
  None,
}

/// Build the `inventory.list` view.
///
/// Pure: same value in, same bytes out. Takes no flake, no store and no
/// terminal.
#[must_use]
pub fn view(flakeref: &str, declared: &Declared) -> View {
  let vms = match declared {
    Declared::Some(vms) => vms.as_slice(),
    Declared::None => &[],
  };

  // A kind and a running state are two facts, and they used to be joined
  // here with a character this file typed: `format!("{} - {}", ...)`
  // into `description`, which is bead xi-0jfi's defect at its second
  // site. Two `stating` calls say both and say nothing about what goes
  // between them; the separator is the component tier's qualifier rule,
  // and `Plain` draws its own.
  //
  // What blocked this until now was `Plain`, which both the golden tests
  // and `Envelope` render through: its inventory row was
  // `- {name} -- {description}` and read nothing else beside the name,
  // so moving these two facts out of `description` would have turned
  // `- web -- nixos - running` into `- web`. `Plain::write_inventory`
  // draws the whole fact list as of section 2 of
  // `openspec/changes/xi-package-verbs`, so the move is safe and the
  // conformance rendering keeps both facts.
  let members: Vec<InventoryItem> = vms
    .iter()
    .map(|vm| {
      InventoryItem::bare(vm.name.clone())
        .stating(vm.kind.clone())
        .stating(vm.running.word())
    })
    .collect();

  // `capped`, not `new`: the component owns both the threshold and the
  // elision, so a long VM list collapses the same way `xi test list`
  // and `xi develop list` do, and the omitted count is stated rather
  // than silently dropped.
  let inventory =
    Inventory::new(vec![InventoryGroup::capped("vms", "VMs", members)]);

  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::Inventory(inventory));

  // The two empties say different things, and the remedy differs too.
  match declared {
    Declared::None => {
      report = report.noting(Note::new(
        Outcome::Info,
        "this flake declares no VMs; see `xi.vm.<name>` in \
         docs/guides/develop/vm.md",
      ));
    },
    Declared::Some(vms) if vms.is_empty() => {
      report = report.noting(Note::new(
        Outcome::Info,
        "this flake wires up `xi.vm`, but declares no VMs under it",
      ));
    },
    Declared::Some(_) => {},
  }

  View::report(ViewName::InventoryList, report)
}
