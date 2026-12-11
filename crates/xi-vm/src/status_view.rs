//! `xi vm status` as a `status.report`.
//!
//! [`view`] is pure: it takes the [`runtime::Status`] records the
//! registry already answered with and returns a [`View`], consulting no
//! registry, no process table and no terminal.
//!
//! # What was here, and what was wrong with it
//!
//! `vm.rs` chose the glyph and the word together:
//!
//! ```text
//! let (icon, running) = if status.running {
//!   (Icon::Success, "running")
//! } else {
//!   (Icon::Info, "stopped")
//! };
//! format_args!("{} {}: {running}", icon.glyph(), status.name)
//! ```
//!
//! The pairing is the defect: a call site holding an icon next to a word
//! is a call site deciding how a severity looks. The severity is now the
//! [`Outcome`] on a [`Value::State`], and the glyph that resolves from it
//! is the renderer's - the same two glyphs `Icon::Success` and
//! `Icon::Info` named, because `Outcome::Ok` and `Outcome::Info` resolve
//! the same two glyph roles.
//!
//! # Why a `KeyVal`, and why `StatusList` could not be used
//!
//! A list of named VMs each carrying a state reads like a
//! [`StatusList`](xi_view::StatusList), and it was tried first.
//! [`RowState`](xi_view::RowState) is a closed set, and a renderer
//! writes `RowState::word()` for every row: a running VM maps to
//! `RowState::Running`, whose word is "running", but a *stopped* VM has
//! no member. `Settled(Outcome::Info)` writes the word "info" where the
//! operator needs "stopped", and `Skipped` would need a cause that would
//! be a lie - nothing skipped this VM. Giving `RowState` a member that
//! says "stopped" is a design-system change, so this surface uses the
//! record shape instead: the state is a value with a severity, and the
//! word is the domain's.
//!
//! A record is not a verdict, which is also correct here: `xi vm status`
//! asks a question, and a stopped VM is an answer to it rather than a
//! failure. `Block::KeyVal` is not a failure for exactly that reason.
//!
//! # What this surface still does not say
//!
//! [`runtime::Status`] carries `ssh_port` and `app_ports`, and only
//! `--json` reports them today. This port is faithful to what the human
//! surface said before it and invents no facts; a [`KeyVal`] cannot nest
//! a VM's ports under the VM, so reporting them is a shape decision and
//! its own piece of work.

use xi_view::{
  Block,
  KeyVal,
  KeyValRow,
  Outcome,
  Report,
  Subject,
  SubjectKind,
  Value,
  View,
  ViewName,
};

use crate::runtime;

/// One VM's state as a labelled value.
///
/// The severity mirrors what the replaced code said with its icons:
/// running is [`Outcome::Ok`], stopped is [`Outcome::Info`] - a VM that
/// is down is a fact, not a fault.
fn row(status: &runtime::Status) -> KeyValRow {
  let (outcome, text) = if status.running {
    (Outcome::Ok, "running")
  } else {
    (Outcome::Info, "stopped")
  };
  KeyValRow {
    key:   status.name.clone(),
    value: Value::State {
      outcome,
      text: text.to_owned(),
    },
  }
}

/// Build the `status.report` view for `statuses`.
///
/// Pure: same records in, same bytes out, on any machine.
#[must_use]
pub fn view(flakeref: &str, statuses: &[runtime::Status]) -> View {
  let rows: Vec<KeyValRow> = statuses.iter().map(row).collect();
  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flakeref))
    .with(Block::KeyVal(KeyVal::from_rows(rows)));
  View::report(ViewName::StatusReport, report)
}
