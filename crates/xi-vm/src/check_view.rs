//! `xi vm check` as a `status.report`.
//!
//! [`view`] is pure: it takes the verdicts [`crate::build`] already
//! produced and returns a [`View`], consulting no flake, no store and no
//! terminal. `vm.rs` keeps the half that runs the checks and decides the
//! exit code.
//!
//! # What was here, and what was wrong with it
//!
//! `vm.rs` assembled each verdict itself:
//!
//! ```text
//! format_args!("{} {}: ok", Icon::Success.glyph(), outcome.name)
//! format_args!("{} {}: failed ({reason}){}", Icon::Error.glyph(), ..)
//! ```
//!
//! Three call-site decisions in two lines: the glyph, the `: ` delimiter
//! and the severity word (`ok` / `failed`) spelled as prose. A fourth
//! sat in the failing branch, where the detail was appended as
//! `format!("\n  {d}")` - a hand-rolled indent of two spaces, with
//! nothing counting columns, so a long nix sentence overhung whatever
//! surface it landed on. Each verdict is now a
//! [`StatusRow`](xi_view::StatusRow) and the component owns all four
//! decisions: the glyph comes from the row's state, the severity word is
//! written because "severity never depends on hue alone", and the detail
//! is a note the renderer fits to the surface it measured.
//!
//! # Why a `StatusList`, and not a `Note` or a `HealthCheck`
//!
//! `xi vm check [--all]` answers for each named VM, one verdict per
//! name, which is what [`StatusList`] is: rows of named work, each
//! carrying its state. A [`Note`](xi_view::Note) has no name field, so
//! the VM's identity would come back as `format!("{name}: ok")` - the
//! same call-site delimiter, one layer down. `HealthCheck::folded`
//! groups by `(check, outcome)` and carries its instances as bare
//! strings, which would glue the name into prose again and replace the
//! per-VM reading SC-VM-004 asks for ("the output reports each
//! individually") with a fold.
//!
//! The list is [`StatusList::all`], not `capped`: a verdict elided is a
//! failure hidden, and `Block::is_failure` inspects the rows a list
//! *shows*, so a failure in an elided tail would let the view claim
//! success while `xi vm check` exits non-zero.

use xi_view::{
  Block,
  Outcome,
  Report,
  RowState,
  StatusList,
  StatusRow,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

use crate::build::CheckOutcome;

/// One VM's verdict as a row.
///
/// `reason` is the field that decides, not `status`: `status` is the
/// `--json` envelope's word for the same fact, and reading it would mean
/// this function recognising a string the machine surface owns.
fn row(outcome: &CheckOutcome) -> StatusRow {
  let name = outcome.name.as_str();
  match (outcome.reason.as_deref(), outcome.detail.as_deref()) {
    (None, _) => StatusRow::new(name, RowState::Settled(Outcome::Ok)),
    // One note slot, and two facts to put in it when both arrived: the
    // reason is the short token the check failed under, the detail is
    // whatever nix said underneath it.
    (Some(reason), None) => {
      StatusRow::new(name, RowState::Settled(Outcome::Fail)).with_note(reason)
    },
    (Some(reason), Some(detail)) => {
      StatusRow::new(name, RowState::Settled(Outcome::Fail))
        .with_note(format!("{reason}: {detail}"))
    },
  }
}

/// Build the `status.report` view for `outcomes`.
///
/// Pure: same verdicts in, same bytes out, on any machine.
///
/// [`ViewName`] has no `check.report` and adding one is a facade change
/// this port does not need: [`ViewName::StatusReport`] is "a record of
/// one subject's state", which a set of per-VM verdicts about one flake
/// is. `xi-develop`'s diff view reuses it on the same ground.
#[must_use]
pub fn view(flakeref: &str, outcomes: &[CheckOutcome]) -> View {
  let rows: Vec<StatusRow> = outcomes.iter().map(row).collect();
  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::StatusList(StatusList::all(rows)));
  View::report(ViewName::StatusReport, report)
}
