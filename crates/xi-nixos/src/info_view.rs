//! `xi os info` as an `inventory.list`.
//!
//! `invocation-map.md` maps `xi os info` to `inventory.list`, and says
//! why it is not a `status.report`: "`os info` reports generations,
//! which is an inventory rather than a record of one subject".
//!
//! # The failure this surface was named for
//!
//! `xi-output-state` requires that a user-facing failure never names
//! xi's own source, and its measured case is this command:
//!
//! > **GIVEN** `xi os info` on a host with no NixOS system profile
//! > **WHEN** it fails
//! > **THEN** the output names the profile path it looked for and the
//! > fact that this host is not NixOS, and contains no `crates/` path
//! > **AND** today it answers `No profile "system" found` followed by
//! > `Location: crates/xi-nixos/src/nixos.rs:1434`
//!
//! The `Location:` half is already gone: task 14.7 replaced
//! `color-eyre`'s reporter with [`xi_core::failure::FailureReport`],
//! which records no caller, so there is no footer to suppress. What was
//! left is the message, and it was wrong in both of the ways the
//! scenario names. `No profile "system" found` prints
//! [`Path::file_name`], so it names `system` rather than
//! `/nix/var/nix/profiles/system`, which is the one fact an operator
//! could act on; and it says nothing about why the profile is missing,
//! which on a host that is not NixOS is the whole answer.
//!
//! Note that the scenario says **when it fails**. A missing system
//! profile is not the same shape of absence as `xi vm list` in a flake
//! that declares no VMs: that flake was asked a question about itself
//! and the answer is zero, whereas this host cannot have system
//! generations at all. So this stays a failure and the requirement it
//! answers is the one about what a failure may say, not the one about
//! absence being an empty result.

use std::{cmp::Reverse, path::Path};

use chrono::DateTime;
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

use crate::generations::{Field, GenerationInfo};

/// Every field a generation row can carry, in column order.
///
/// The same order `print_info` used for its header, kept in one place
/// so the inventory and the table cannot disagree about it.
pub const FIELD_ORDER: &[Field] = &[
  Field::Id,
  Field::Date,
  Field::Never,
  Field::Kernel,
  Field::Confrev,
  Field::Spec,
  Field::Size,
];

/// What `xi os info` says when there is no system profile to read.
///
/// Returned as a sentence rather than built at the call site, so the
/// three things the requirement asks of it are checkable in one place:
/// it names the path in full, it says what the absence means, and it
/// contains no `crates/` path. `tests/bdd_info_view.rs` asserts all
/// three, including the last one, which is the assertion that would
/// otherwise be satisfied by any message at all.
#[must_use]
pub fn no_system_profile(profile: &Path) -> String {
  format!(
    "no NixOS system profile at {}: this host is not NixOS, so it has no \
     system generations to list",
    profile.display()
  )
}

/// An RFC3339 timestamp as an operator reads it.
///
/// Rendered in the offset the timestamp itself carries, rather than
/// converted to the reader's local zone. For a system profile the two
/// are the same machine, and the embedded offset is what keeps
/// [`view`] pure: a view whose bytes changed with `TZ` could not have a
/// golden test.
///
/// A timestamp that will not parse is handed back verbatim. `print_info`
/// mapped a parse failure to the unix epoch, so a date it could not read
/// reached the operator as `1970-01-01 01:00:00`, which is a wrong
/// answer where the raw string is at worst an ugly one.
fn readable_date(raw: &str) -> String {
  DateTime::parse_from_rfc3339(raw).map_or_else(
    |_| raw.to_owned(),
    |at| at.format("%Y-%m-%d %H:%M:%S").to_string(),
  )
}

/// The description cell for one generation, built from `fields`.
///
/// A generation's facts were seven padded columns. An inventory member
/// is a name and a description, so the id becomes the name and the rest
/// become the description, which keeps `--fields` meaning what it meant:
/// it selects what is said about each generation.
///
/// # The join is still here, and this is the measurement that kept it
///
/// Bead xi-0jfi: a cell is a fact, so up to six of them joined with a
/// character this function typed is the call site choosing a separator.
/// `InventoryItem` now carries a `facts` list for exactly this, and the
/// port reads `fields.iter().fold(item, |item, f| item.stating(cell))`
/// with no `join` anywhere - the component tier puts its qualifier rule
/// between each pair, and `xi os info` renders `25.05 :: kernel 6.12`.
///
/// It is still not applied, and the reason narrowed rather than went
/// away. `render` no longer calls `Plain::bare()`: bead xi-dqc4 threaded
/// the composition root's `&dyn Renderer` down through `OsArgs::run`, so
/// an operator's terminal now reaches the component tier, which does
/// draw a fact list. But `Plain` is still what the golden tests and
/// `Envelope` render through, and `Plain`'s inventory row is
/// `- {name} -- {description}`: it reads `description` and nothing else
/// beside the name. Moving these cells into `facts` would turn
/// `- 20 (current) -- 25.05 - kernel 6.12` into `- 20 (current)` there,
/// deleting every selected field from the conformance surface. That was
/// rendered through both renderers before it was believed.
///
/// So the order is unchanged: `Plain::write_inventory` in
/// `crates/xi-view/src/renderers.rs` has to draw the fact list (bead
/// xi-xoz7), and this function moves in the commit after. Porting first
/// would be a regression wearing a cleanup's clothes.
#[must_use]
fn describe(generation: &GenerationInfo, fields: &[Field]) -> String {
  let mut parts: Vec<String> = Vec::new();
  for field in fields {
    let cell = match field {
      // The id is the member's name, never its description: a
      // description that repeated the name would print it twice.
      Field::Id => continue,
      Field::Date => readable_date(&generation.date),
      Field::Never => generation.nixos_version.clone(),
      Field::Kernel => format!("kernel {}", generation.kernel_version),
      Field::Confrev => {
        generation
          .configuration_revision
          .clone()
          .unwrap_or_default()
      },
      Field::Spec => {
        generation
          .specialisations
          .as_ref()
          .map(|specs| {
            specs
              .iter()
              .map(|s| format!("*{s}"))
              .collect::<Vec<_>>()
              .join(" ")
          })
          .unwrap_or_default()
      },
      Field::Size => generation.closure_size.clone(),
    };
    // An empty cell is dropped rather than joined, because a cell that
    // is not there must not leave a separator with nothing after it.
    // That is the same defect as `xi show`'s `nix-lib-docs - `, pointed
    // at a column instead of at a description.
    if !cell.trim().is_empty() {
      parts.push(cell);
    }
  }
  parts.join(" - ")
}

/// One generation, as an inventory member.
#[must_use]
fn member(generation: &GenerationInfo, fields: &[Field]) -> InventoryItem {
  let name = if generation.current {
    format!("{} (current)", generation.number)
  } else {
    generation.number.to_string()
  };

  let description = describe(generation, fields);
  if description.is_empty() {
    InventoryItem::bare(name)
  } else {
    InventoryItem::described(name, description)
  }
}

/// Build the `inventory.list` view for a profile's generations.
///
/// Pure: same value in, same bytes out. Takes no profile directory, no
/// store and no terminal.
///
/// `fields` is what `--fields` selected, or [`FIELD_ORDER`] when it
/// selected nothing.
#[must_use]
pub fn view(
  profile: &Path,
  generations: &[GenerationInfo],
  fields: Option<&[Field]>,
) -> View {
  let fields = fields.unwrap_or(FIELD_ORDER);

  // Newest first. `print_info` sorted ascending and then iterated in
  // reverse; one ordering, stated once, so the view and whatever reads
  // it cannot differ about which end "first" is.
  let mut ordered: Vec<&GenerationInfo> = generations.iter().collect();
  ordered.sort_by_key(|generation| Reverse(generation.number));

  let members: Vec<InventoryItem> =
    ordered.iter().map(|g| member(g, fields)).collect();

  // `capped`, not `new`: a host with ninety generations collapses the
  // same way every other inventory does, and the omitted count is
  // stated rather than silently dropped.
  let inventory = Inventory::new(vec![InventoryGroup::capped(
    "generations",
    "generations",
    members,
  )]);

  let mut report = Report::new()
    .about(Subject::new(
      SubjectKind::Host,
      profile.display().to_string(),
    ))
    .with(Block::Inventory(inventory));

  // The profile exists and holds nothing, which is a different answer
  // from "this host is not NixOS" and reads differently.
  if generations.is_empty() {
    report = report.noting(Note::new(
      Outcome::Info,
      "this profile has no generations recorded",
    ));
  } else if !generations.iter().any(|g| g.current) {
    // `print_info` warned about this through `tracing::warn!`, which
    // does not reach an operator who is not running with a log filter
    // that shows warnings. It is a note on the view instead.
    report = report.noting(Note::new(
      Outcome::Warn,
      "no generation is marked current: the profile is out of sync with \
       /run/current-system, which happens when a switch failed during \
       activation",
    ));
  }

  View::report(ViewName::InventoryList, report)
}
