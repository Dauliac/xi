//! `xi lib` as an `inventory.list` and two `status.report`s.
//!
//! The third of the three xi-flake consumer ports, and the only one that
//! had no view module at all: `xi lib` printed six raw `sink.line`
//! strings, two of which began with a literal carriage return. Bead
//! xi-nrwd.2.1.4.
//!
//! Every function here is **pure**: it takes what the walk or the
//! evaluation already produced and returns a [`View`], consulting no
//! terminal, no flake and no clock. That is the rule
//! [`crate::doctor_view`] states, and it is what lets the whole of `xi
//! lib`'s layout be asserted from a test with no nix in reach.
//!
//! # Three surfaces, not one
//!
//! `invocation-map.md` gives `xi lib` one row and names `inventory.list`.
//! That row is the *listing*, which is what a bare `xi lib` does, and it
//! is [`listing`]. The command has two further answers the map's single
//! row does not distinguish:
//!
//! - **the flake has no `lib`** - [`absent`]. An absence is an answer and an
//!   answer is a record of one subject, which is `status.report`'s shape: the
//!   `KeyVal`, `Absence` and `Remedies` task 2.1 names.
//! - **`--eval` settled** - [`evaluated`] and [`evaluation_failed`]. One named
//!   piece of work, its state and how long it took, which is a `StatusList` row
//!   with a [`Timing`] - the same block `xi build` is given for the same
//!   reason.
//!
//! Adding the `--eval` row to `invocation-map.md` is a docs edit outside
//! this bead's writable set; it is recorded on the bead instead.
//!
//! # Why there is no `Summary`
//!
//! The map's block column says `Inventory, Summary` for `xi lib`, and it
//! says exactly the same for `xi show` - whose finished port,
//! [`crate::show_view`], emits an `Inventory` and no `Summary`. The
//! omission is deliberate in both places and for one reason: a
//! [`Summary`](xi_view::Summary) is built from
//! [`Tally`](xi_view::Tally)s, every tally carries an
//! [`Outcome`], and a count of lib attributes has no severity. A tally
//! would have to invent one. The count an operator wants is already
//! stated, by the component that owns it: an
//! [`InventoryGroup`] counts its own members, which is
//! the property no primitive has.
//!
//! # Why the carriage returns did not survive
//!
//! Two of the six replaced lines began with `\r`, written by hand to
//! redraw a line this crate had already printed through
//! [`Sink::fragment`](xi_core::sink::Sink::fragment). That is live-region
//! work done ad hoc, and the live region is `xi-live`, which owns the
//! commit protocol - synchronised update, hidden cursor, erase - that a
//! bare carriage return does not perform. `xi-flake` does not depend on
//! `xi-live` and `Sink` has no live-region API, so there was nothing in
//! reach that could have redrawn correctly.
//!
//! A view model settles the question structurally rather than by
//! convention: [`Timing::Measured`] takes a [`Duration`] that has already
//! elapsed, so there is no field an in-flight state could be written
//! into. The progress is reported once, after it settles.
//!
//! The cost is stated rather than hidden: an operator running `xi lib
//! --eval` on a slow flake now sees nothing until the evaluation
//! finishes, where before they saw a `...` placeholder. A real `xi-live`
//! region is the fix and it is its own bead. What the placeholder bought
//! on a terminal it charged for everywhere else: with stdout on a pipe or
//! in a CI log, both halves were written, so the log kept the literal
//! `\r` and the superseded text with it.
//!
//! [`Duration`]: std::time::Duration
//! [`InventoryGroup`]: xi_view::InventoryGroup
//! [`Outcome`]: xi_view::Outcome
//! [`Timing`]: xi_view::Timing
//! [`Timing::Measured`]: xi_view::Timing::Measured

use std::time::Duration;

use xi_view::{
  Absence,
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  KeyVal,
  Note,
  Outcome,
  Remedy,
  Report,
  RowState,
  StatusList,
  StatusRow,
  Subject,
  SubjectKind,
  Timing,
  Value,
  View,
  ViewName,
};

/// The name of the one group every discovered attribute goes into, and
/// the key the absence is filed under.
///
/// One spelling, here, because the listing's group header and the
/// absence's row label are the same word about the same thing, and an
/// operator reading one after the other must not be told the output has
/// two names.
pub const GROUP: &str = "lib";

/// What the group's members are, as a noun.
///
/// `InventoryGroup` writes `{count} {noun}` without pluralising, so the
/// rendered header is `lib (123 attrs)` - byte-for-byte the line the
/// replaced `format_args!("lib ({count} attrs)")` produced.
pub const NOUN: &str = "attrs";

/// The name of the piece of work `--eval` reports on.
pub const EVALUATION: &str = "lib (deepSeq)";

/// What to run when the flake has no `lib` to inspect.
///
/// One spelling, because it is the remedy an operator reads and the
/// command they would type.
pub const SHOW_OUTPUTS: &str = "xi show";

/// Every leaf the attribute walk found, as a dotted path under `lib`.
///
/// # Why paths and not a tree
///
/// The replaced code indented each level by two spaces per depth, which
/// is a consumer choosing a glyph and a width - the ad-hoc presentation
/// this port exists to remove - and the indent was the *only* thing
/// carrying the nesting. A dotted path carries the same nesting in a
/// spelling the operator could type at `nix eval`, and
/// [`Block::Inventory`] is two levels deep by construction, so an
/// arbitrarily nested tree has to be projected somehow. This is the
/// projection that loses nothing.
///
/// [`xi_view::Tree`] is the block for a hierarchy and is the wrong one
/// here: every [`xi_view::TreeNode`] carries a [`RowState`], and a
/// library function is not work that passed, failed or was skipped.
/// Filling that field in would be inventing a severity for 123 rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attrs {
  /// The leaf paths, in the order the walk produced them.
  pub paths: Vec<String>,
}

impl Attrs {
  /// Whether the walk found nothing.
  ///
  /// `lib` declared as an empty attribute set is not the same answer as a
  /// flake with no `lib` at all, which is why this is distinct from
  /// [`absent`] rather than folded into it.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.paths.is_empty()
  }

  /// How many attributes the walk found.
  #[must_use]
  pub const fn count(&self) -> usize {
    self.paths.len()
  }
}

/// Build the `inventory.list` view for a flake that has a `lib`.
///
/// Pure: same value in, same bytes out.
///
/// # Why the group shows every member
///
/// [`InventoryGroup::new`] rather than
/// [`capped`](InventoryGroup::capped), which is where this deviates from
/// [`crate::show_view`] and the deviation is the point. `xi show` lists
/// *categories* of a flake's outputs and each one is short; `xi lib`'s
/// entire product is the list, and nixpkgs' `lib` has several hundred
/// attributes. Capping at [`InventoryGroup::MEMBER_LIMIT`] would elide
/// the answer and state that it had, which is honest but useless. Both
/// constructors are sanctioned - `new` exists precisely for a group that
/// shows every member - so this is a choice between two provided shapes
/// and not a cap worked around.
#[must_use]
pub fn listing(flakeref: &str, attrs: &Attrs) -> View {
  let members: Vec<InventoryItem> = attrs
    .paths
    .iter()
    .map(|path| InventoryItem::bare(path.as_str()))
    .collect();

  let inventory =
    Inventory::new(vec![InventoryGroup::new(GROUP, NOUN, members)]);

  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::Inventory(inventory));

  if attrs.is_empty() {
    // The group already renders `lib (0 attrs) -- empty`. The note says
    // which of the two emptinesses this is, because `lib = {}` and a
    // flake with no `lib` are different facts and the operator cannot
    // tell them apart from a count of zero.
    report = report.noting(Note::new(
      Outcome::Info,
      "this flake declares `lib` but it has no attributes",
    ));
  }

  View::report(ViewName::InventoryList, report)
}

/// Build the `status.report` view for a flake that has no `lib` output.
///
/// Pure: same value in, same bytes out.
///
/// # An absence is an answer, and an answer exits zero
///
/// The replaced line was the prose `No lib output found in this flake`,
/// which is the pattern beads xi-skg2 and xi-b676 record as the one that
/// answers with the wrong exit code elsewhere (SC-ODS-016: absence is not
/// failure). `xi lib` was already right about the code - it returned
/// `Ok(())` - and this view keeps it right structurally rather than by
/// habit: every block it carries is one
/// [`Block::is_failure`] answers `false` for, so
/// [`View::is_failure`] cannot report a failure here however the report is
/// later recomposed. `the_absence_of_a_lib_output_is_not_a_failure` in
/// `tests/bdd_flake_lib_view.rs` is the guard.
#[must_use]
pub fn absent(flakeref: &str) -> View {
  // KeyVal, Absence and Remedies: the three task 2.1 names for
  // `status.report`. The absence states its own reason, so there is no
  // note - prose repeating the row would be a second answer to the
  // question the row has already answered.
  let record = KeyVal::new().with(
    GROUP,
    Value::Absent(Absence::new("this flake declares no `lib` output")),
  );

  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::KeyVal(record))
    .remedying(Remedy::always(
      SHOW_OUTPUTS,
      "list the outputs this flake does declare",
    ));

  View::report(ViewName::StatusReport, report)
}

/// Build the `status.report` view for a deep evaluation that succeeded.
///
/// Pure: the duration is handed in, already measured. Nothing here reads
/// a clock, which is what makes the rendered bytes assertable.
#[must_use]
pub fn evaluated(flakeref: &str, elapsed: Duration) -> View {
  settled(
    flakeref,
    StatusRow::new(EVALUATION, RowState::Settled(Outcome::Ok))
      .with_timing(Timing::Measured(elapsed)),
  )
}

/// Build the `status.report` view for a deep evaluation that failed.
///
/// Pure: same value in, same bytes out.
///
/// # Why the failed row carries no timing
///
/// [`crate::flake_lib::eval_lib`] returns its measured [`Duration`] on
/// success and a [`color_eyre`] error on failure, and `xi ci`'s
/// `step_eval_lib` matches on that shape, so widening it is a change to
/// another file. Starting a second [`Instant`](std::time::Instant) here
/// would produce a different number for the same fact, measured over a
/// different span, and two clocks disagreeing about one duration is worse
/// than one duration absent. [`StatusRow::timing`] is an [`Option`] for
/// exactly this: "how long it took, where that applies".
///
/// # Why the cause is not in the view
///
/// The row states that the evaluation failed; the nix error reaches the
/// operator through the `bail!` that follows, on stderr, which is the
/// split the replaced code had. Turning nix's stderr into a
/// [`xi_view::Failure`] with a located [`xi_view::Frame`] is section 8's
/// failure port and is its own bead - a `report.failure` is not a
/// `status.report` with a sentence bolted on.
///
/// [`Duration`]: std::time::Duration
#[must_use]
pub fn evaluation_failed(flakeref: &str) -> View {
  settled(
    flakeref,
    StatusRow::new(EVALUATION, RowState::Settled(Outcome::Fail)),
  )
}

/// The report both evaluation answers share: one subject, one settled
/// row.
///
/// Private, and holding the shape rather than the severity, so the two
/// public constructors differ in exactly the one fact that distinguishes
/// them. That is the reason there are two of them rather than one taking
/// an [`Outcome`]: a caller cannot pass `Outcome::Ok` for an evaluation
/// that failed, the way [`xi_view::Verdict`]'s two constructors keep a
/// refusal from being spelled as a warning.
fn settled(flakeref: &str, row: StatusRow) -> View {
  View::report(
    ViewName::StatusReport,
    Report::new()
      .about(Subject::new(SubjectKind::Flake, flakeref))
      .with(Block::StatusList(StatusList::all(vec![row]))),
  )
}
