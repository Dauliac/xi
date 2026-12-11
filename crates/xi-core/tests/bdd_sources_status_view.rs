//! `xi <scope> sources status` as a `status.report`.
//!
//! The test names are the scenario names from
//! `openspec/changes/xi-output-design-system/specs/xi-output-state/spec.md`,
//! so a reader can go from a failing test to the requirement that
//! justifies it without a second lookup.
//!
//! Every test here renders through [`Plain`], which needs no terminal,
//! no environment variable and no state dir: the whole point of the
//! three-way split in `sources::status_view` is that the half deciding
//! *what to say* is a pure function a fixture can call.

use xi_core::sources::status_view::{
  Adopted,
  Closure,
  Delivery,
  Generation,
  Observed,
  Sources,
  view,
};
use xi_view::{Outcome, Plain, Renderer as _};

/// Render `observed` the way `print_human` does.
fn render(observed: &Observed) -> String {
  Plain::bare().render_to_string(&view(observed))
}

/// A scope with nothing adopted: the `xi home status` capture's shape.
fn unadopted() -> Observed {
  Observed {
    version:            "4.5.0 (unknown)".to_owned(),
    scope:              "user".to_owned(),
    reach:              "per-user".to_owned(),
    deployment:         "system-manager".to_owned(),
    delivery:           Delivery::Manual {
      why: "the gitops daemon is not running; push or switch directly"
        .to_owned(),
    },
    local_path:         None,
    workdir:            None,
    overlap:            Some(
      "home-manager-juliendauliac.service embeds this scope's activation; a \
       standalone `xi home switch` here runs independently of it"
        .to_owned(),
    ),
    signing_unenforced: false,
    sources:            Sources::Missing,
  }
}

/// A scope with everything populated, so the rows that are absent above
/// are present here and the fixed row set can be compared across both.
fn adopted() -> Observed {
  Observed {
    version:            "4.5.0 (abc1234)".to_owned(),
    scope:              "system".to_owned(),
    reach:              "host-wide".to_owned(),
    deployment:         "NixOS".to_owned(),
    delivery:           Delivery::Pull,
    local_path:         Some("/home/op/cfg".to_owned()),
    workdir:            Some("/home/op/cfg".to_owned()),
    overlap:            None,
    signing_unenforced: false,
    sources:            Sources::Adopted(Box::new(Adopted {
      state:           "ready".to_owned(),
      outcome:         Outcome::Ok,
      reason:          None,
      remote:          Some("git@github.com:op/cfg.git".to_owned()),
      head:            Some("deadbeef".to_owned()),
      generation:      Some(Generation {
        path:  "/nix/store/aaaa-system".to_owned(),
        dirty: false,
      }),
      closure:         Some(Closure {
        // Bytes. `1.2 GiB` is what `ByteSize` spells this count as, and
        // the point of the change this fixture follows is that the
        // spelling is no longer a consumer's to write down.
        size_bytes: 1_288_490_189,
        paths:      4821,
      }),
      applied_via:     Some("local".to_owned()),
      applied_at:      Some("2026-11-16T09:00:00Z".to_owned()),
      applied_origin:  Some("daemon".to_owned()),
      inventory_role:  Some("workstation".to_owned()),
      sync_available:  false,
      sync_scope_verb: "system".to_owned(),
    })),
  }
}

/// The label of every `label: value` row in a rendering, in order.
fn labels(rendered: &str) -> Vec<String> {
  rendered
    .lines()
    .filter(|line| line.starts_with("  "))
    .filter_map(|line| line.split_once(':'))
    .map(|(label, _)| label.trim().to_owned())
    .collect()
}

/// The column a row's *value* starts in.
///
/// Not the colon's column: the colon sits right after a label of
/// whatever length, and it is the value that has to line up. Measuring
/// the colon is how an alignment test passes on unaligned output.
fn value_column(line: &str) -> usize {
  let colon = line.find(':').expect("a row separator");
  let rest = &line[colon + 1..];
  colon + 1 + rest.len() - rest.trim_start().len()
}

/// The rendered row carrying `label`.
fn row<'a>(rendered: &'a str, label: &str) -> &'a str {
  rendered
    .lines()
    .find(|line| {
      line.starts_with("  ")
        && line
          .trim_start()
          .split_once(':')
          .is_some_and(|(found, _)| found == label)
    })
    .unwrap_or_else(|| panic!("the {label} row must be present:\n{rendered}"))
}

// ---------------------------------------------------------------------
// Requirement: A status report is a record of one subject
// ---------------------------------------------------------------------

/// Scenario: Labels share one column.
///
/// The replaced code wrote each line with its own `format_args!` and
/// hand-typed padding, and the `xi home status` capture shows the
/// result: `xi 4.5.0`, `scope:`, `system deployment:` and `sync mode:`
/// each started their value wherever the label happened to end. One
/// `KeyVal` computes the column from its own rows, so this holds by
/// construction - and the only way to break it again is to split the
/// rows across two blocks.
#[test]
fn labels_share_one_column() {
  for observed in [unadopted(), adopted()] {
    let rendered = render(&observed);
    let columns: Vec<usize> = rendered
      .lines()
      .filter(|line| line.starts_with("  ") && line.contains(':'))
      .map(value_column)
      .collect();

    assert!(
      columns.len() >= 15,
      "expected the fixed row set: {rendered}"
    );
    let first = columns[0];
    assert!(
      columns.iter().all(|c| *c == first),
      "every value must begin in the same column, got {columns:?} \
       in:\n{rendered}"
    );
  }
}

/// Scenario: A finding is not wrapped into a value.
///
/// The measured defect: `xi home status` emitted the home-manager
/// overlap warning as a single 138-column value hanging off the
/// `system deployment` row.
#[test]
fn a_finding_is_not_wrapped_into_a_value() {
  let rendered = render(&unadopted());

  let line = rendered
    .lines()
    .find(|line| line.contains("embeds this scope's activation"))
    .expect("the finding survived the port");

  assert!(
    line.starts_with("warn: "),
    "the finding must be a note below the record, not a value: {line:?}"
  );

  // And it is not *also* hanging off a row, which is the regression a
  // "contains the text somewhere" assertion would miss.
  assert!(
    !rendered.contains("system deployment: system-manager\n  home-manager"),
    "the finding must not be re-attached to a row:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Requirement: Absence is an empty result, not a failure
// ---------------------------------------------------------------------

/// Scenario: A missing optional fact is rendered absent.
///
/// "the sources row is present and marked absent, rather than the row
/// being omitted". The replaced code emitted the seven sources rows only
/// in the adopted arms, so an unadopted scope printed four rows and an
/// adopted one printed eleven.
#[test]
fn a_missing_optional_fact_is_rendered_absent() {
  let rendered = render(&unadopted());

  let sources = row(&rendered, "sources");
  assert!(
    sources.ends_with("absent -- not configured for this scope"),
    "the sources row must state its own absence, got {sources:?}"
  );

  // Every row an adopted repo would have supplied says why it has none,
  // rather than vanishing.
  for label in [
    "remote",
    "sources head",
    "active generation",
    "applied via",
    "applied origin",
  ] {
    let line = row(&rendered, label);
    assert!(
      line.contains("absent -- "),
      "the {label} row must state why it is absent, got {line:?}"
    );
  }
}

/// Scenario: An empty group is stated, not dropped.
///
/// The row *set* is fixed, not merely the rows that happen to have
/// facts: a reader who does not know the schema cannot tell a dropped
/// row from an unsupported one, so both renderings carry the same
/// labels in the same order.
#[test]
fn the_row_set_does_not_depend_on_what_was_found() {
  assert_eq!(
    labels(&render(&unadopted())),
    labels(&render(&adopted())),
    "the fixed row set must not vary with what was observed"
  );
}

// ---------------------------------------------------------------------
// Requirement: A remedy belongs to the finding, not to the row
// ---------------------------------------------------------------------

/// The replaced code spliced ``xi <scope> sources sync` to apply` into
/// the `sync` row's value. A remedy is a remedy: it belongs below the
/// record, where `Remedies` deduplicates it.
#[test]
fn a_remedy_is_not_spliced_into_a_value() {
  let mut observed = adopted();
  let Sources::Adopted(adopted) = &mut observed.sources else {
    unreachable!("the fixture is adopted")
  };
  adopted.sync_available = true;

  let rendered = render(&observed);

  let line = row(&rendered, "sync");
  assert!(
    !line.contains("sources sync"),
    "the row states the fact, not the command: {line:?}"
  );
  assert!(
    line.contains("available"),
    "the row must still state the fact: {line:?}"
  );
  assert!(
    rendered.contains("xi system sources sync"),
    "the remedy must be printed, once, below the record:\n{rendered}"
  );
  assert_eq!(
    rendered.matches("xi system sources sync").count(),
    1,
    "a remedy is printed once:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Requirement: A user-facing failure never names xi's own source
// ---------------------------------------------------------------------

/// SC-ODS-015, on a surface that is not a failure. The rule is about
/// what an operator can act on, and a `crates/` path is never that.
#[test]
fn no_rendering_names_xis_own_source() {
  for observed in [unadopted(), adopted()] {
    let rendered = render(&observed);
    assert!(
      !rendered.contains("crates/"),
      "a user-facing surface must not name xi's own source:\n{rendered}"
    );
  }
}

// ---------------------------------------------------------------------
// Requirement: A printed value is a value the operator could type
// ---------------------------------------------------------------------

/// No `Debug`-spelled variant reaches the screen. `SystemDeploymentKind`
/// already had a `label()`; this asserts the port kept using it rather
/// than reaching for `{:?}`.
#[test]
fn no_debug_spelled_variant_reaches_the_screen() {
  let rendered = render(&adopted());
  for variant in [
    "NixOs",
    "SystemManager",
    "Ready {",
    "Pending {",
    "Missing {",
  ] {
    assert!(
      !rendered.contains(variant),
      "{variant:?} is a Rust spelling, not an operator's:\n{rendered}"
    );
  }
}

// ---------------------------------------------------------------------
// Requirement: An inventory states what it hid
// ---------------------------------------------------------------------

/// Scenario: An absent description is not a dangling separator.
///
/// Found by running the port against `bdd_sources_deployment_status`'s
/// `Pending` machine: a scope can have a sources dir but no recorded
/// `remote-url`, and the first cut rendered `remote: ` with nothing
/// after it - the same defect the spec names on `xi show`'s
/// `nix-lib-docs - `. An unrecorded remote is an absence and says so.
#[test]
fn an_absent_value_is_not_a_dangling_separator() {
  let mut observed = adopted();
  let Sources::Adopted(a) = &mut observed.sources else {
    unreachable!("the fixture is adopted")
  };
  a.remote = None;

  let rendered = render(&observed);

  let line = row(&rendered, "remote");
  assert!(
    line.contains("absent -- "),
    "an unrecorded remote must state its absence, got {line:?}"
  );

  for line in rendered.lines().filter(|l| l.starts_with("  ")) {
    assert!(
      !line.trim_end().ends_with(':'),
      "no row may be a label with nothing after it: {line:?}"
    );
  }
}

// ---------------------------------------------------------------------
// Requirement: [SS-002] A requirement that cannot be enforced warns
// (openspec/changes/xi-signed-sources)
// ---------------------------------------------------------------------

/// Scenario: The operator is told the setting is not being honoured.
///
/// `verify_tip`'s only caller is the gitops daemon's tick, so a scope
/// that requires signed sources while delivery is manual activates with
/// no check at all. The cause-specific marker is the setting's own name:
/// a warning that does not say `require-signed` would not tell the
/// operator which knob is being ignored.
#[test]
fn a_required_signature_with_no_enforcing_path_reports_unenforced() {
  let mut observed = unadopted();
  observed.signing_unenforced = true;

  let rendered = render(&observed);

  let note = rendered
    .lines()
    .find(|l| l.contains("require-signed"))
    .unwrap_or_else(|| {
      panic!("the unenforced requirement must be reported:\n{rendered}")
    });
  assert!(
    note.starts_with("warn: "),
    "a finding is a note below the record, not a value: {note:?}"
  );
  assert!(
    note.contains("not enforced"),
    "the note must say the requirement is not enforced, got {note:?}"
  );
}

/// Scenario: An enforced or absent requirement stays silent.
///
/// The warning is for the inert case only: a daemon-delivered scope and
/// a scope that never set `require-signed` both print nothing about it,
/// so the note cannot become background noise an operator learns to
/// skip.
#[test]
fn an_enforced_or_absent_requirement_prints_no_signing_note() {
  for observed in [unadopted(), adopted()] {
    let rendered = render(&observed);
    assert!(
      !rendered.contains("require-signed"),
      "no signing note may appear when nothing is unenforced:\n{rendered}"
    );
  }
}
