//! `xi vm status` as a `status.report`.
//!
//! The words are asserted, not the glyphs: "running" and "stopped" are
//! the domain's vocabulary and this surface owes them to the operator,
//! while the glyph and the severity word beside them are the
//! component's and move with the surface.

use xi_view::{Plain, Renderer as _};
use xi_vm::{runtime::Status, status_view::view};

fn render(statuses: &[Status]) -> String {
  Plain::bare().render_to_string(&view(".", statuses))
}

fn status(name: &str, running: bool) -> Status {
  Status {
    name: name.to_owned(),
    running,
    ssh_port: None,
    app_ports: Vec::new(),
  }
}

/// Each VM asked about is named, with the word for its state.
#[test]
fn every_vm_is_named_with_the_word_for_its_state() {
  let rendered = render(&[status("web", true), status("db", false)]);

  for (name, word) in [("web", "running"), ("db", "stopped")] {
    let line = rendered
      .lines()
      .find(|l| l.contains(name))
      .unwrap_or_else(|| panic!("{name} must be reported:\n{rendered}"));
    assert!(
      line.contains(word),
      "{name}'s state must be stated in words, got {line:?}"
    );
  }
}

/// A stopped VM is an answer, not a fault: `xi vm status` asks a
/// question, and "it is down" answers it. This is why the state is a
/// value carrying a severity rather than a row carrying a verdict.
#[test]
fn a_stopped_vm_is_not_a_failure() {
  assert!(
    !view(".", &[status("db", false)]).is_failure(),
    "a VM being down is a fact, not a failed command"
  );
}

/// Both states are distinguishable in the rendered bytes - the defect
/// this guards against is a severity that depends on hue alone, where a
/// stripped surface renders the two identically.
#[test]
fn running_and_stopped_do_not_render_alike() {
  assert_ne!(
    render(&[status("web", true)]),
    render(&[status("web", false)]),
    "the two states must differ in the characters, not only in the ink"
  );
}

/// No user-facing surface names xi's own source or the internal output
/// it asks the flake for.
#[test]
fn the_report_names_no_internal_spelling() {
  let rendered = render(&[status("web", true), status("db", false)]);
  for banned in ["crates/", "xi-vm-manifest"] {
    assert!(
      !rendered.contains(banned),
      "an internal spelling must not reach the screen: {banned:?}\n{rendered}"
    );
  }
}
