//! A size nobody could measure, and a list that showed only some of it.
//!
//! Task 2.9 of `openspec/changes/xi-package-verbs`: a capped or absent
//! size renders as an absence with a reason, not as a blank. Two
//! different silences, both reached through `xi os info`, which is the
//! one surface in the workspace that lists closure sizes.
//!
//! # The two silences, and why they are one scenario family
//!
//! A generation whose closure size could not be read used to reach the
//! operator as the word `Unknown` in a size column, which is a value
//! that looks like an answer: a reader cannot tell it from a generation
//! whose closure is genuinely called that, and nothing says who failed
//! to measure it or why. A host with more generations than the inventory
//! shows used to be the other kind: rows simply stopped, and a list that
//! stops is indistinguishable from a list that ended.
//!
//! Both are the same requirement one layer apart. `Absence` carries a
//! reason because "the fact is not there" is itself a fact about the
//! subject; `Listing::capped_with` carries an `Elision` for the same
//! reason about the set. What this file refuses is the version of either
//! that renders as nothing at all.
//!
//! # Why only one renderer here
//!
//! `Plain` is the only renderer this crate may name. `xi-nixos` is a
//! consumer, and a consumer that took `xi-design-component` even as a
//! dev-dependency would be naming the tier below the facade, which is
//! the leak `crates/xtask/tests/bdd_architecture_layers.rs` exists to
//! catch - `xi-live`'s manifest records the same rule about
//! dev-dependencies, "a test that needs a dependency to assert on bytes
//! is a test in the wrong crate".
//!
//! So the half that needs both renderers lives where naming both is
//! legal: `design-system/component/tests/bdd_size.rs`, scenarios
//! `an_absent_size_states_its_reason_through_both_renderers` and
//! `a_capped_list_of_sizes_states_what_it_did_not_show`. What is here is
//! what only this crate can assert: that `info_view::view` builds the
//! absence at all, and that `--fields size` is what reaches it.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

use xi_nixos::{
  generations::{Field, GenerationInfo},
  info_view,
};
use xi_view::{Plain, Renderer};

/// The profile `xi os info` looks for by default.
const PROFILE: &str = "/nix/var/nix/profiles/system";

/// One generation, with `closure_size` as given.
fn generation(number: u64, closure_size: Option<u64>) -> GenerationInfo {
  GenerationInfo {
    number,
    date: "2026-02-01T04:05:06Z".to_owned(),
    nixos_version: "25.05".to_owned(),
    kernel_version: "6.12".to_owned(),
    configuration_revision: None,
    specialisations: None,
    current: number == 1,
    closure_size,
  }
}

/// The view, as `Plain` draws it.
fn drawn(generations: &[GenerationInfo], fields: Option<&[Field]>) -> String {
  Plain::bare().render_to_string(&info_view::view(
    Path::new(PROFILE),
    generations,
    fields,
  ))
}

/// Scenario: a size that could not be measured is an absence with a
/// reason.
///
/// GIVEN a generation whose closure size `nix path-info` did not report
/// WHEN `xi os info --fields size` renders it
/// THEN the row says the size is absent and says why
///
/// The word `Unknown` is asserted against explicitly, because that is
/// what this replaced and because it is the shape the defect would come
/// back in: a sentinel string in a value column reads as a value.
#[test]
fn a_size_that_could_not_be_measured_is_an_absence_with_a_reason() {
  let output = drawn(&[generation(1, None)], Some(&[Field::Id, Field::Size]));

  assert!(
    output.contains("absent"),
    "a size nobody could measure rendered as something other than an \
     absence:\n{output}"
  );
  assert!(
    output.contains("closure size"),
    "the absence carries no reason naming what was not measured, so a reader \
     is told a fact is missing and nothing about which fact or why:\n{output}"
  );
  assert!(
    !output.contains("Unknown"),
    "the sentinel word is back. A word in a size column is a value that looks \
     like an answer:\n{output}"
  );
}

/// Scenario: an absent size is not a blank cell.
///
/// GIVEN the same generation
/// WHEN only its id and its size are selected
/// THEN the row is longer than the id alone, so the column was stated
/// rather than dropped
///
/// The assertion above would pass over a rendering that printed the word
/// `absent` somewhere else entirely. This one measures the ROW: a
/// dropped column and a column nobody could fill look the same to a
/// reader who does not know the schema, and the whole point of selecting
/// `--fields size` is that the reader is asking about this column.
#[test]
fn an_absent_size_is_not_a_blank_cell() {
  let plain = drawn(&[generation(1, None)], Some(&[Field::Id, Field::Size]));
  let row = plain
    .lines()
    .find(|line| line.trim_start().starts_with("- 1"))
    .unwrap_or_else(|| panic!("no generation row at all:\n{plain}"));

  let bare = drawn(&[generation(1, None)], Some(&[Field::Id]));
  let bare_row = bare
    .lines()
    .find(|line| line.trim_start().starts_with("- 1"))
    .unwrap_or_else(|| panic!("no generation row at all:\n{bare}"));

  assert!(
    row.len() > bare_row.len(),
    "selecting the size column added nothing to the row, so the absence was \
     dropped rather than stated:\n{row}\n{bare_row}"
  );
}

/// Scenario: a measured size is still a measurement.
///
/// GIVEN a generation whose closure size was read
/// WHEN it renders
/// THEN it spells the rung the facade chose and does not say `absent`
///
/// The negative half. Every assertion above would also pass over a
/// surface that had stopped reporting sizes at all, which is the
/// cheapest way to make an absence test green.
#[test]
fn a_measured_size_is_still_a_measurement() {
  let output = drawn(
    &[generation(1, Some(1_395_864_371))],
    Some(&[Field::Id, Field::Size]),
  );

  assert!(
    output.contains("1.3 GiB"),
    "the size is not on the rung the facade chose:\n{output}"
  );
  assert!(
    !output.contains("absent"),
    "a size that WAS measured rendered as an absence:\n{output}"
  );
}

/// Scenario: a capped generation list states what it did not show.
///
/// GIVEN a host with more generations than the inventory draws
/// WHEN `xi os info` renders them
/// THEN the omitted count is stated
///
/// `info_view::view` builds its group with `InventoryGroup::capped`,
/// which computes the elision itself: there is no constructor taking an
/// already-truncated `Vec`, so a silent cap is unreachable rather than
/// discouraged. This asserts the elision reaches the OUTPUT, which is a
/// different claim - a model that carries an omission nobody draws is
/// the same silence one layer up.
///
/// Thirteen against a limit of ten, so the number omitted is three and a
/// renderer that printed the total or the limit instead would not
/// coincidentally agree with it.
#[test]
fn a_capped_generation_list_states_what_it_did_not_show() {
  let generations: Vec<GenerationInfo> = (1..=13)
    .map(|number| generation(number, Some(1_395_864_371)))
    .collect();

  let output = drawn(&generations, None);

  let shown = output
    .lines()
    .filter(|line| line.trim_start().starts_with("- "))
    .count();
  assert_eq!(
    shown, 10,
    "the cap is the component's, and it drew a different number of \
     rows:\n{output}"
  );
  assert!(
    output.lines().any(|line| {
      line.contains('3')
        && !line.trim_start().starts_with("- ")
        && !line.contains("generations (")
    }),
    "ten of thirteen generations were drawn and nothing said so. A list that \
     stops reads exactly like a list that ended:\n{output}"
  );
}
