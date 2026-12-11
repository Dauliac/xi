//! `xi vm list` as an `inventory.list`.
//!
//! The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-state/spec.md`.

use xi_view::{Plain, Renderer as _};
use xi_vm::{
  list_view::{Declared, Running, Vm, view},
  manifest::reports_attribute_absent,
};

fn render(declared: &Declared) -> String {
  Plain::bare().render_to_string(&view(".", declared))
}

fn vm(name: &str, kind: &str, running: Running) -> Vm {
  Vm {
    name: name.to_owned(),
    kind: kind.to_owned(),
    running,
  }
}

// ---------------------------------------------------------------------
// Requirement: Absence is an empty result, not a failure
// ---------------------------------------------------------------------

/// Scenario: No VMs declared is an empty inventory.
///
/// "it prints an empty inventory stating that this flake declares none,
/// and exits 0. AND today it exits 1 with nix's `does not provide
/// attribute` error naming the internal `xi-vm-manifest` output."
/// This is SC-ODS-016.
#[test]
fn no_vms_declared_is_an_empty_inventory() {
  let rendered = render(&Declared::None);

  assert!(
    rendered.contains("declares no VMs"),
    "the inventory must state that none are declared:\n{rendered}"
  );
  assert!(
    !view(".", &Declared::None).is_failure(),
    "absence is an answer, and an answer exits zero"
  );
}

/// The other half of the same scenario: the internal output name never
/// reaches the screen. `xi-vm-manifest` is an implementation detail of
/// how xi asks the flake, not something the operator declared.
#[test]
fn the_empty_inventory_names_no_internal_output() {
  for declared in [Declared::None, Declared::Some(Vec::new())] {
    let rendered = render(&declared);
    assert!(
      !rendered.contains("xi-vm-manifest"),
      "an internal output name must not reach the screen:\n{rendered}"
    );
    assert!(
      !rendered.contains("does not provide attribute"),
      "nix's evaluation error is not this surface's vocabulary:\n{rendered}"
    );
    assert!(
      !rendered.contains("crates/"),
      "no user-facing surface names xi's own source:\n{rendered}"
    );
  }
}

/// Scenario: An empty group is stated, not dropped.
///
/// "the group appears with a count of zero rather than being omitted,
/// because a dropped group and an unsupported group are
/// indistinguishable to a reader who does not already know the schema".
#[test]
fn an_empty_group_is_stated_not_dropped() {
  for declared in [Declared::None, Declared::Some(Vec::new())] {
    let rendered = render(&declared);
    assert!(
      rendered.contains("vms (0 VMs)"),
      "the group must appear with a count of zero:\n{rendered}"
    );
  }
}

/// The two empties are different answers and must not render
/// identically: one means "this flake has no VM support wired up", the
/// other means "it has, and declares none under it". Collapsing them
/// would be the dropped-group defect one level up.
#[test]
fn the_two_empties_are_distinguishable() {
  let undeclared = render(&Declared::None);
  let declared_but_empty = render(&Declared::Some(Vec::new()));

  assert_ne!(
    undeclared, declared_but_empty,
    "a flake with no VM support and one with no VMs are different answers"
  );
  assert!(
    declared_but_empty.contains("wires up"),
    "{declared_but_empty}"
  );
}

// ---------------------------------------------------------------------
// The populated inventory
// ---------------------------------------------------------------------

/// Every VM is named, with its kind and its state, and the group counts
/// them.
#[test]
fn a_populated_inventory_counts_and_names_its_members() {
  let rendered = render(&Declared::Some(vec![
    vm("web", "nixos", Running::Yes),
    vm("db", "nixos", Running::No),
    vm("win", "distro", Running::Unknown),
  ]));

  assert!(rendered.contains("vms (3 VMs)"), "{rendered}");
  for (name, state) in
    [("web", "running"), ("db", "stopped"), ("win", "unknown")]
  {
    let line = rendered
      .lines()
      .find(|l| l.contains(name))
      .unwrap_or_else(|| panic!("{name} must be listed:\n{rendered}"));
    assert!(
      line.contains(state),
      "{name} must carry its state, got {line:?}"
    );
  }
}

/// Scenario: A capped result set says how many were dropped.
///
/// The threshold is the component's (`InventoryGroup::MEMBER_LIMIT`),
/// not this call site's, so what is asserted is that whatever it hides
/// it counts.
#[test]
fn a_capped_result_set_says_how_many_were_dropped() {
  let many: Vec<Vm> = (0..25)
    .map(|i| vm(&format!("vm{i}"), "nixos", Running::No))
    .collect();
  let rendered = render(&Declared::Some(many));

  assert!(
    rendered.contains("vms (25 VMs)"),
    "the total is the real total, not the shown count:\n{rendered}"
  );

  let shown = rendered.matches("  - vm").count();
  assert!(shown < 25, "the fixture must exceed the member limit");
  assert!(
    rendered.contains(&format!("... {} more", 25 - shown)),
    "a silent cap misrepresents the result set:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Telling absence from failure
// ---------------------------------------------------------------------

/// The signal that lets absence be an answer: nix reporting that the
/// flake has no such attribute, as opposed to a build that failed.
///
/// Both substrings are required. The phrase alone would swallow a
/// genuine failure that happened to mention a different missing
/// attribute, and the attribute name alone appears in every invocation
/// of this command by construction.
#[test]
fn an_absent_attribute_is_told_apart_from_a_failed_build() {
  let absent = "error: flake 'git+file:///w' does not provide attribute \
                'packages.x86_64-linux.xi-vm-manifest', \
                'legacyPackages.x86_64-linux.xi-vm-manifest' or \
                'xi-vm-manifest'";
  assert!(reports_attribute_absent(absent, "xi-vm-manifest"));

  // A real build failure of the manifest derivation is not absence.
  let failed = "error: builder for '/nix/store/xxx-xi-vm-manifest.drv' failed \
                with exit code 1";
  assert!(!reports_attribute_absent(failed, "xi-vm-manifest"));

  // A different attribute going missing is not this attribute's absence.
  let other = "error: flake 'git+file:///w' does not provide attribute \
               'packages.x86_64-linux.something-else'";
  assert!(!reports_attribute_absent(other, "xi-vm-manifest"));

  // An evaluation error inside the manifest is a failure, not absence.
  let inner =
    "error: attribute 'foo' missing\n  while evaluating xi-vm-manifest";
  assert!(!reports_attribute_absent(inner, "xi-vm-manifest"));

  // The case that made the first cut wrong: a *different* attribute is
  // missing, and a trace line elsewhere in the same stderr happens to
  // name this one. Matching the two halves anywhere in the stream
  // reports "no VMs declared" for a flake that is genuinely broken,
  // which is the failure-as-absence mistake in the other direction.
  let split_across_lines = "error: flake 'git+file:///w' does not provide \
                            attribute 'packages.x86_64-linux.other'\n       \
                            while evaluating xi-vm-manifest";
  assert!(
    !reports_attribute_absent(split_across_lines, "xi-vm-manifest"),
    "the phrase and the attribute must be on one line"
  );
}
