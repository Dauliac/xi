//! `xi vm check` as a `status.report`.
//!
//! What is asserted is what the operator must be able to read off the
//! surface and what the exit code must agree with - never the glyph, the
//! padding or the delimiter, which are the component's and change with
//! the surface it was handed.

use xi_view::{Plain, Renderer as _};
use xi_vm::{build::CheckOutcome, check_view::view};

fn render(outcomes: &[CheckOutcome]) -> String {
  Plain::bare().render_to_string(&view(".", outcomes))
}

fn ok(name: &str) -> CheckOutcome {
  CheckOutcome {
    name:   name.to_owned(),
    status: "ok",
    reason: None,
    detail: None,
  }
}

fn failed(name: &str, reason: &str, detail: Option<&str>) -> CheckOutcome {
  CheckOutcome {
    name:   name.to_owned(),
    status: "failed",
    reason: Some(reason.to_owned()),
    detail: detail.map(str::to_owned),
  }
}

/// Every VM checked is named, with its verdict, because SC-VM-004 asks
/// for each individually rather than for a fold.
#[test]
fn every_checked_vm_is_named_with_its_verdict() {
  let rendered = render(&[ok("web"), failed("db", "build failed", None)]);

  for (name, word) in [("web", "ok"), ("db", "fail")] {
    let line = rendered
      .lines()
      .find(|l| l.contains(name))
      .unwrap_or_else(|| panic!("{name} must be reported:\n{rendered}"));
    assert!(
      line.contains(word),
      "{name}'s row must carry its verdict, got {line:?}"
    );
  }
}

/// A failing check says what it failed under. The reason is the whole
/// point of the row: a bare `fail` sends the operator back to nix.
#[test]
fn a_failing_check_carries_its_reason() {
  let rendered = render(&[failed("db", "build failed", None)]);
  assert!(rendered.contains("build failed"), "{rendered}");
}

/// Both halves of a failure reach the surface when both arrived. The
/// detail used to be appended behind a hand-rolled `"\n  "`; it is a
/// note on the row now, so the renderer is what fits it.
#[test]
fn a_failing_check_carries_its_detail_too() {
  let rendered =
    render(&[failed("db", "build failed", Some("no such attribute"))]);
  assert!(rendered.contains("build failed"), "{rendered}");
  assert!(rendered.contains("no such attribute"), "{rendered}");
}

/// The property the `bail!` in `vm.rs` depends on: the view is a failure
/// exactly when some VM failed. A view claiming success next to a
/// non-zero exit code is the mismatch worth pinning.
#[test]
fn the_view_is_a_failure_exactly_when_a_check_failed() {
  assert!(
    !view(".", &[]).is_failure(),
    "nothing checked, nothing failed"
  );
  assert!(!view(".", &[ok("web"), ok("db")]).is_failure());

  let mixed = [ok("web"), failed("db", "build failed", None)];
  assert!(view(".", &mixed).is_failure());
}

/// Twenty-five verdicts are twenty-five rows. An elided verdict is a
/// failure hidden, and `Block::is_failure` only sees the rows a list
/// shows, so a capped list could report success while the command
/// exits 1.
#[test]
fn no_verdict_is_elided() {
  let many: Vec<CheckOutcome> = (0..25)
    .map(|i| {
      if i == 24 {
        failed("vm24", "build failed", None)
      } else {
        ok(&format!("vm{i}"))
      }
    })
    .collect();

  let rendered = render(&many);
  for i in 0..25 {
    assert!(
      rendered.contains(&format!("vm{i}")),
      "vm{i} must be reported:\n{rendered}"
    );
  }
  assert!(
    view(".", &many).is_failure(),
    "a failure in the tail is still a failure"
  );
}

/// No user-facing surface names xi's own source or the internal output
/// it asks the flake for.
#[test]
fn the_report_names_no_internal_spelling() {
  let rendered =
    render(&[ok("web"), failed("db", "build failed", Some("boom"))]);
  for banned in ["crates/", "xi-vm-manifest"] {
    assert!(
      !rendered.contains(banned),
      "an internal spelling must not reach the screen: {banned:?}\n{rendered}"
    );
  }
}
