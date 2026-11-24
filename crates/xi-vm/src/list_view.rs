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

  // A kind and a running state are two facts, and this joins them with a
  // character typed here - bead xi-0jfi, and `InventoryItem::facts` is
  // the field that ends it: `.stating(&vm.kind).stating(running.word())`
  // says both and says nothing about what goes between them, which is
  // the component tier's qualifier rule.
  //
  // Still not applied, and the reason narrowed rather than went away.
  // `vm::write` no longer renders through `Plain::bare()`: bead xi-dqc4
  // threaded the composition root's `&dyn Renderer` down through
  // `vm::run`, so an operator's terminal reaches the component tier,
  // which does draw a fact list. But `Plain` is still what the golden
  // tests and `Envelope` render through, and `Plain`'s inventory row is
  // `- {name} -- {description}` - it reads `description` and nothing
  // else beside the name, so moving these two facts out of it turns
  // `- web -- nixos - running` into `- web` there. The kind and the
  // state would vanish from the conformance rendering. The unblock is
  // unchanged: `Plain::write_inventory` drawing the fact list
  // (`crates/xi-view/src/renderers.rs`, bead xi-xoz7); this call site
  // moves after it, not before.
  let members: Vec<InventoryItem> = vms
    .iter()
    .map(|vm| {
      InventoryItem::described(
        vm.name.clone(),
        format!("{} - {}", vm.kind, vm.running.word()),
      )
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
