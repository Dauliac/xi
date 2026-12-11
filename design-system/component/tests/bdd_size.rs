//! The size row, asserted as the bytes an operator receives.
//!
//! Section 2 of `openspec/changes/xi-package-verbs`. A closure size had
//! no value type to land in, so three consumer crates each grew their
//! own formatter and one quantity reached operators three ways:
//!
//! | site | `12_884_901_888` read |
//! | ---- | --------------------- |
//! | `xi_nixos::generations::bytes_to_gb_string` | `12.0 GB` |
//! | `xi_core::sources::deployment::ClosureStats::human_size` | `12.0 GiB` |
//! | `xi_deploy::push::preflight::gib` | `12.0 GiB` |
//!
//! Two unit spellings for one scaling, and all three decisions taken in
//! crates that are not allowed to take them.
//!
//! # Why the assertions are escape bytes and a rung, not a token name
//!
//! The sibling file `bdd_value_list_inks.rs` records what a token-name
//! assertion is worth: four deliberate ink mutations in one function
//! left the workspace pass count unmoved, because what the source says
//! and what a terminal receives had never been compared. So these
//! scenarios read the SGR run back.
//!
//! The second half is this crate's own: there are two renderers, and a
//! duration and a separator are allowed to differ between them because
//! precision and padding are styling. A size's RUNG is not styling.
//! `12.0 GiB` through one renderer and `12884901888 B` through the other
//! are two answers to one question, so the agreement is pinned here -
//! the one crate that may name both renderers.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{Capabilities, Environment, Scheme};
use xi_view::{
  Absence,
  Block,
  ByteSize,
  Inventory,
  InventoryGroup,
  InventoryItem,
  KeyVal,
  Plain,
  Renderer,
  Report,
  Value,
  View,
  ViewName,
};

/// A closure of 2.1 GiB, which is the example `at-size` publishes.
///
/// A real magnitude rather than a round one: `1024` would pass a
/// decimal ladder and a binary one alike, and which of those is in use
/// is half of what this file exists to pin.
const CLOSURE: u64 = 2_254_857_830;

/// One `KeyVal` row carrying `value`, through `renderer`.
fn row(value: Value, render: impl Fn(&View) -> String) -> String {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::KeyVal(KeyVal::new().with("Closure", value))),
  );
  render(&view)
}

/// The row drawn by `Line` on a surface that can colour.
fn inked(value: Value) -> String {
  row(value, |value_view| {
    let capabilities =
      Capabilities::detect(&Environment::tty("xterm-256color"));
    // `.on(Scheme::Dark)` because a `TERM` alone no longer answers which
    // way round the ground is: it resolves to
    // `Ground::Unknown(NothingDeclared)`, and a renderer that does not
    // know the ground will not ink - it cannot tell whether its palette
    // is legible. Declaring the ground is what this scenario means by "a
    // surface that can colour", and Dark is xi's own default.
    Line::on(Surface::new(capabilities).on(Scheme::Dark))
      .render_to_string(value_view)
  })
}

/// The row drawn by `Plain`, which is what thirty production call sites
/// reach.
fn plain(value: Value) -> String {
  row(value, |view| Plain::bare().render_to_string(view))
}

/// Scenario: a size is inked through its own row.
///
/// GIVEN a `Value::Size`, which is a measurement rather than a name or
/// a sentence
/// WHEN it is drawn on a surface that can colour
/// THEN the run is wrapped in the ink `at-size` resolves, which is the
/// same recessed ink every other measurement on the surface wears
///
/// The ink is `ink-3`, deliberately shared with `at-dur`, `at-rate`,
/// `at-rev`, `at-version` and `at-tally`, and the sharing is declared
/// in `design-system/semantic/tests/bdd_corpus_atoms.rs`. A size that
/// stood out from the kernel version beside it on an inventory row
/// would be claiming an importance it does not have.
#[test]
fn a_size_is_inked_through_its_own_row() {
  let drawn = inked(Value::Size(CLOSURE));

  assert!(
    drawn.contains("\u{1b}["),
    "the surface was asked for colour and produced none, so this scenario \
     cannot see the ink it exists to pin:\n{drawn}"
  );
  let inked_run = "\u{1b}[38;5;245m2.1 GiB\u{1b}[0m";
  assert!(
    drawn.contains(inked_run),
    "the size is not wrapped in `at-size`'s ink. A bare `2.1 GiB` here is not \
     \"no ink\": on a dark theme it is the loudest ink the terminal has, \
     which is the defect every formatter this row replaced shipped:\n{drawn}"
  );
}

/// Scenario: both renderers tell the reader one number.
///
/// GIVEN one `Value::Size`
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both carry the same rung and the same digits
///
/// This is the property that decided where the scaling lives. `Plain`
/// and `Line` deliberately differ on a duration's precision and on a
/// list's separator, and both differences are recorded at their sites
/// as styling. A rung is not styling, so `ByteSize::spelled` lives in
/// the facade and both renderers ask it - exactly as both ask
/// `PathRef::spelled` rather than each prefixing a path.
#[test]
fn both_renderers_tell_the_reader_one_number() {
  let through_line = inked(Value::Size(CLOSURE));
  let through_plain = plain(Value::Size(CLOSURE));

  for drawn in [&through_line, &through_plain] {
    assert!(
      drawn.contains("2.1 GiB"),
      "one renderer scaled the closure differently from the other, which is \
       two answers to one question:\n{drawn}"
    );
  }
}

/// Scenario: the ladder is binary, and says so in the unit.
///
/// GIVEN a size of exactly one billion bytes
/// WHEN it is spelled
/// THEN it reads `953.7 MiB` and never `1.0 GB`
///
/// `bytes_to_gb_string` divided by 1024^3 and labelled the result `GB`,
/// which is the single most misleading thing a size formatter can do:
/// the number is binary and the unit claims it is decimal. The store's
/// own numbers are binary, so the ladder is, and the unit says so.
#[test]
fn the_ladder_is_binary_and_the_unit_says_so() {
  let drawn = plain(Value::Size(1_000_000_000));

  assert!(
    drawn.contains("953.7 MiB"),
    "a billion bytes did not land on the binary ladder:\n{drawn}"
  );
  assert!(
    !drawn.contains(" GB"),
    "a binary scaling is wearing a decimal unit, which is the \
     `bytes_to_gb_string` defect:\n{drawn}"
  );
}

/// Scenario: a small size is whole bytes.
///
/// GIVEN a size below a kibibyte
/// WHEN it is spelled
/// THEN it reads as whole bytes with no decimal point
///
/// The next digit of `512 B` would be a fraction of a byte. A reader
/// being told a number this small wants the number, and `0.5 KiB` is
/// the formatter deciding they do not.
#[test]
fn a_size_below_a_kibibyte_is_whole_bytes() {
  assert_eq!(ByteSize::of(0).spelled(), "0 B");
  assert_eq!(ByteSize::of(512).spelled(), "512 B");
  assert_eq!(ByteSize::of(1023).spelled(), "1023 B");
  assert_eq!(ByteSize::of(1024).spelled(), "1.0 KiB");
}

/// Scenario: the top rung is a floor and not a panic.
///
/// GIVEN a size past the top of the ladder
/// WHEN it is spelled
/// THEN it is spelled in the top unit rather than indexing off the end
///
/// A display path that can panic on a large number is a display path
/// that panics on the one machine with a large number. The ladder stops
/// at tebibytes because nothing else in the workspace needs a rung
/// above it; what matters is that stopping is a decision and not an
/// overflow.
#[test]
fn the_top_rung_is_a_floor() {
  assert_eq!(ByteSize::of(2_251_799_813_685_248).spelled(), "2048.0 TiB");
}

/// Scenario: the value crossing the seam is bytes.
///
/// GIVEN a size built from a byte count
/// WHEN the count is read back
/// THEN it is the same count, unscaled
///
/// The scaling is a presentation decision, so it must not be baked into
/// the value a consumer hands over. A consumer that had to pick a rung
/// before it could build the value would be the formatter this row
/// deleted, wearing a type.
#[test]
fn the_value_that_crosses_the_seam_is_bytes() {
  assert_eq!(ByteSize::of(CLOSURE).bytes(), CLOSURE);
}

/// One inventory group carrying `members`, capped the way every surface
/// in this workspace caps one.
fn capped(members: Vec<InventoryItem>) -> View {
  View::report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(Inventory::new(vec![
      InventoryGroup::capped("generations", "generations", members),
    ]))),
  )
}

/// Scenario: a size nobody could measure states its reason through both
/// renderers.
///
/// GIVEN a size that could not be read, stated as an absence
/// WHEN it is drawn by `Line` and by `Plain`
/// THEN both say it is absent and both carry the reason
///
/// Task 2.9 of `openspec/changes/xi-package-verbs`. This is here rather
/// than in `xi-nixos`, which is where the view model is built, because
/// naming both renderers is legal in this crate and nowhere above it: a
/// consumer that took `xi-design-component` as a dev-dependency to
/// assert on bytes would be the layer leak
/// `crates/xtask/tests/bdd_architecture_layers.rs` catches. The
/// consumer half is `crates/xi-nixos/tests/bdd_absent_size.rs`.
///
/// The reason is the point. `Absence` carries one because "the fact is
/// not there" is itself a fact about the subject, and a renderer that
/// drew the absence without it would be saying something is missing and
/// nothing about what or why - which is what the sentinel word
/// `Unknown` in a size column did, with the additional defect of looking
/// like an answer.
#[test]
fn an_absent_size_states_its_reason_through_both_renderers() {
  let because = "nix path-info reported no closure size";
  let value = Value::Absent(Absence::new(because));

  for (renderer, drawn) in
    [("Line", inked(value.clone())), ("Plain", plain(value))]
  {
    assert!(
      drawn.contains("absent"),
      "{renderer} did not say the size is absent:\n{drawn}"
    );
    assert!(
      drawn.contains(because),
      "{renderer} drew the absence without its reason:\n{drawn}"
    );
  }
}

/// Scenario: a capped list of sizes states what it did not show.
///
/// GIVEN more rows than the inventory draws, each carrying a size
/// WHEN they are drawn by `Line` and by `Plain`
/// THEN both draw the limit and both state the number omitted
///
/// The other silence task 2.9 names, one layer out from an absent value:
/// a list that stops reads exactly like a list that ended. The cap and
/// its elision are both the component's - `InventoryGroup::capped`
/// computes the omission and there is no constructor taking an
/// already-truncated `Vec`, so a silent cap is unreachable rather than
/// discouraged. What this asserts is that the omission reaches the
/// OUTPUT, which is a different claim: a model carrying an omission
/// nobody draws is the same silence one layer up.
///
/// Thirteen rows against a limit of ten, so the number omitted is three
/// and a renderer printing the total or the limit instead would not
/// coincidentally agree with it.
#[test]
fn a_capped_list_of_sizes_states_what_it_did_not_show() {
  let members: Vec<InventoryItem> = (1..=13)
    .map(|n| InventoryItem::bare(n.to_string()).stating(Value::Size(CLOSURE)))
    .collect();
  let view = capped(members);
  let capabilities = Capabilities::detect(&Environment::tty("xterm-256color"));

  let drawings = [
    (
      "Line",
      Line::on(Surface::new(capabilities)).render_to_string(&view),
    ),
    ("Plain", Plain::bare().render_to_string(&view)),
  ];
  for (renderer, drawn) in drawings {
    let sizes = drawn.matches("2.1 GiB").count();
    assert_eq!(
      sizes, 10,
      "{renderer} drew {sizes} of the ten rows the cap allows:\n{drawn}"
    );
    // Asserted on the REASON line, and deliberately not on either
    // renderer's word for an elision. `Line` writes `3 items elided
    // (capped at 10)` and `Plain` writes `... 3 more (capped at 10)`,
    // which is a styling difference of exactly the kind the two are
    // allowed to have. What they may not differ about is the number.
    let note = drawn
      .lines()
      .find(|line| line.contains("capped at 10"))
      .unwrap_or_else(|| {
        panic!(
          "{renderer} drew ten of thirteen rows and said nothing about the \
           three it dropped. A list that stops reads exactly like a list that \
           ended:\n{drawn}"
        )
      });
    assert!(
      note.contains('3'),
      "{renderer} said the list was capped and did not say how many it \
       dropped, which is the count a reader needs to know whether to ask for \
       more:\n{note}"
    );
  }
}
