//! `xi os info` as an `inventory.list`, and the failure it was named
//! for.
//!
//! Bead `xi-hzi2`, the unfinished half of task 2.3. The requirements are
//! in `openspec/changes/xi-output-design-system/specs/xi-output-state/
//! spec.md`:
//!
//! > An error reaching an operator MUST NOT contain a path into xi's own
//! > crates or a line number within them.
//!
//! > A question about things that do not exist MUST be answered with an
//! > empty result and a zero exit code.
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # Which requirement the missing profile answers
//!
//! The first one, and the spec is explicit about it: the scenario's WHEN
//! clause reads "when it fails". A host with no system profile is not
//! the same shape of absence as `xi vm list` in a flake that declares no
//! VMs. That flake was asked a question about itself and the answer is
//! zero; this host cannot have system generations at all, so the answer
//! is not an empty list but a statement that the question does not apply
//! here. Both requirements are tested below, each against the case that
//! is actually its own.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

use xi_nixos::{
  generations::{Field, GenerationInfo},
  info_view,
};
use xi_view::{Plain, Renderer};

/// The profile `xi os info` looks for by default, as `args.rs` spells
/// it.
const PROFILE: &str = "/nix/var/nix/profiles/system";

fn generation(number: u64, current: bool) -> GenerationInfo {
  GenerationInfo {
    number,
    date: format!("2026-02-0{number}T04:05:06Z"),
    nixos_version: format!("25.05.2026020{number}.bbbbbbb"),
    kernel_version: format!("6.12.{number}"),
    configuration_revision: None,
    specialisations: None,
    current,
    // Bytes, which is what the field carries now. `1.3 GiB` is the
    // spelling `xi_view::ByteSize` chooses for this count, and the
    // scenarios below still assert that spelling: what moved is who
    // decided it.
    closure_size: Some(1_395_864_371),
  }
}

fn rendered(
  generations: &[GenerationInfo],
  fields: Option<&[Field]>,
) -> String {
  Plain::bare().render_to_string(&info_view::view(
    Path::new(PROFILE),
    generations,
    fields,
  ))
}

// ---------------------------------------------------------------------
// Requirement: a user-facing failure never names xi's own source
// ---------------------------------------------------------------------

#[test]
fn a_missing_system_profile_says_what_is_missing() {
  // GIVEN `xi os info` on a host with no NixOS system profile
  // WHEN it fails
  let message = info_view::no_system_profile(Path::new(PROFILE));

  // THEN the output names the profile path it looked for, in full.
  assert!(message.contains(PROFILE), "{message}");

  // AND the fact that this host is not NixOS, which is the whole
  // answer and the half the old message never gave.
  assert!(message.contains("not NixOS"), "{message}");

  // AND contains no `crates/` path, nor a line number within one. The
  // reporter stopped printing the footer in task 14.7; this asserts the
  // message itself does not reintroduce it.
  assert!(!message.contains("crates/"), "{message}");
  assert!(!message.contains(".rs:"), "{message}");

  // AND it is not the old sentence, which named only the file name.
  // `No profile "system" found` told an operator nothing they could act
  // on: every NixOS host's system profile is called `system`.
  assert!(!message.contains("No profile"), "{message}");
}

#[test]
fn the_message_names_the_path_it_was_given_and_not_a_constant() {
  // The positive control. Every assertion above is satisfied by a fixed
  // sentence that happens to mention the default profile, and the
  // defect being fixed is precisely a message that printed
  // `file_name()` and so read the same for every path. Two different
  // profiles must produce two different messages.
  let default = info_view::no_system_profile(Path::new(PROFILE));
  let elsewhere =
    info_view::no_system_profile(Path::new("/var/lib/xi/profiles/system"));

  assert_ne!(default, elsewhere);
  assert!(
    elsewhere.contains("/var/lib/xi/profiles/system"),
    "{elsewhere}"
  );
  assert!(!elsewhere.contains(PROFILE), "{elsewhere}");

  // Both paths end in the same component, which is what makes this a
  // control rather than a coincidence: an implementation printing only
  // the last component would make the two messages identical and fail
  // the first assertion.
  assert_eq!(
    Path::new(PROFILE).file_name(),
    Path::new("/var/lib/xi/profiles/system").file_name()
  );
}

// ---------------------------------------------------------------------
// Requirement: absence is an empty result, not a failure
// ---------------------------------------------------------------------

#[test]
fn an_empty_group_is_stated_not_dropped() {
  // GIVEN an inventory in which one group has no members
  // WHEN it is rendered
  let page = rendered(&[], None);

  // THEN the group appears with a count of zero rather than being
  // omitted, because a dropped group and an unsupported group are
  // indistinguishable to a reader who does not already know the schema.
  assert!(page.contains("generations (0 generations)"), "{page}");
  assert!(page.contains("empty"), "{page}");
  assert!(page.contains("no generations recorded"), "{page}");

  // AND this is a different answer from "there is no profile at all",
  // which is a failure and says so. The two must not read alike.
  let failure = info_view::no_system_profile(Path::new(PROFILE));
  assert!(!page.contains("not NixOS"), "{page}");
  assert!(!failure.contains("no generations recorded"), "{failure}");
}

// ---------------------------------------------------------------------
// The list itself
// ---------------------------------------------------------------------

#[test]
fn the_current_generation_is_marked_and_listed_first() {
  let page = rendered(&[generation(1, false), generation(3, true)], None);

  let first = page
    .lines()
    .find(|line| line.trim_start().starts_with("- "))
    .expect("a generation is listed");
  assert!(first.contains("3 (current)"), "{page}");
  assert!(page.contains("- 1 "), "{page}");

  // The control: the older one is not marked, so the mark means
  // something.
  assert_eq!(page.matches("(current)").count(), 1, "{page}");
}

#[test]
fn a_profile_out_of_sync_says_so_where_an_operator_will_see_it() {
  // `print_info` reported this through `tracing::warn!`, which does not
  // reach an operator who is not running with a filter that shows
  // warnings. It is a note on the view now.
  let page = rendered(&[generation(1, false), generation(2, false)], None);
  assert!(page.contains("out of sync"), "{page}");
  assert!(page.contains("/run/current-system"), "{page}");

  // The control: a profile with a current generation says nothing about
  // being out of sync.
  let healthy = rendered(&[generation(1, true)], None);
  assert!(!healthy.contains("out of sync"), "{healthy}");
}

#[test]
fn fields_select_what_is_said_about_each_generation() {
  let all = rendered(&[generation(1, true)], None);
  assert!(all.contains("6.12.1"), "{all}");
  assert!(all.contains("1.3 GiB"), "{all}");

  // `--fields id,kernel` drops the closure size, which is what the flag
  // is for. Without this the flag could be ignored entirely and every
  // other test here would still pass.
  let narrow =
    rendered(&[generation(1, true)], Some(&[Field::Id, Field::Kernel]));
  assert!(narrow.contains("6.12.1"), "{narrow}");
  assert!(!narrow.contains("1.3 GiB"), "{narrow}");

  // And the id is the member's name in both, never repeated into the
  // description.
  assert!(narrow.contains("- 1 (current)"), "{narrow}");
  assert_eq!(narrow.matches("(current)").count(), 1, "{narrow}");
}

#[test]
fn an_empty_cell_is_not_a_dangling_separator() {
  // Two of the seven fields are optional and absent here. A cell that
  // is not there must not leave a separator with nothing after it,
  // which is the same defect as `xi show`'s `nix-lib-docs - ` pointed
  // at a column instead of at a description.
  let mut generation = generation(1, true);
  generation.configuration_revision = None;
  generation.specialisations = None;
  let page = rendered(&[generation], None);

  for line in page.lines() {
    let trimmed = line.trim_end();
    assert!(
      !trimmed.ends_with('-') && !trimmed.ends_with("--"),
      "a row ends with a dangling separator: {line:?}"
    );
  }
  assert!(!page.contains(" -  - "), "{page}");

  // The control: the fields that are present still reach the page with
  // their separators, so the assertion above is not satisfied by a
  // description that dropped everything.
  assert!(page.contains(" - "), "{page}");
  assert!(page.contains("6.12.1"), "{page}");
}

#[test]
fn the_build_date_is_readable_rather_than_raw() {
  let page = rendered(&[generation(2, true)], None);
  assert!(page.contains("2026-02-02 04:05:06"), "{page}");
  assert!(!page.contains("2026-02-02T04:05:06Z"), "{page}");

  // A timestamp that will not parse is handed back verbatim rather than
  // becoming the unix epoch, which is what `print_info` printed for one
  // it could not read.
  let mut broken = generation(2, true);
  broken.date = "not a timestamp".to_owned();
  let page = rendered(&[broken], None);
  assert!(page.contains("not a timestamp"), "{page}");
  assert!(!page.contains("1970"), "{page}");
}
