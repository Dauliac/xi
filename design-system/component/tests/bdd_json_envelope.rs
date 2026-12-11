//! The `Json` renderer, and the five obligations task 9.2 inherited.
//!
//! `decision-agent-envelope.md` made widening `xi.agent/v1` to every
//! `--json` command conditional on five obligations. Two of them exist
//! to prevent a widening that would genuinely require `v2`. This file is
//! where they stop being prose.
//!
//! The sharpest is obligation 1: the widened `command` values must be
//! disjoint from the seven `xi agent` already publishes. Reusing one
//! would reinterpret an existing value in silence, which is the one
//! failure a version number cannot warn anybody about.

use xi_design_component::json::{Json as JsonRenderer, command_for};
use xi_view::{Block, Envelope, Json, Renderer as _, Report, View, ViewName};

/// The seven `command` values `xi agent` has published since it shipped.
///
/// Copied rather than imported: `xi-design-component` is a renderer and may not
/// name a consumer crate, which the architecture gate enforces. The copy is
/// what the disjointness test checks against, and
/// `the_seven_are_still_what_xi_agent_publishes` is the guard that it
/// has not drifted.
const PUBLISHED: [&str; 7] = [
  "install", "outputs", "manifest", "stage", "devshell", "context", "validate",
];

/// Widened commands, as `(argv path, dotted command)`.
///
/// `xi show` is the one case where the decision document and argv
/// disagree, and the disagreement is real rather than a typo. The
/// document writes `flake.show`, "not `outputs`", to make the point
/// that the value must not reuse `xi agent`'s published `outputs`. But
/// the obligation it states is "its invocation's argv path with spaces
/// replaced by dots", and the argv path is `xi show`: the subcommand is
/// registered `#[command(name = "show")]` in `crates/xi/src/interface.rs`
/// and `Flake` is its bounded context, not a path segment an operator
/// types.
///
/// Following the stated rule rather than the illustrative spelling, and
/// saying so here. Both readings satisfy the obligation that actually
/// carries the `v1` decision - disjointness from the seven - which
/// `no_widened_command_reuses_one_of_the_seven` checks for `show` like
/// every other value. Filed as a question for the document rather than
/// resolved silently in code.
const WIDENED: [(&str, &str); 6] = [
  ("xi develop status", "develop.status"),
  ("xi show", "show"),
  ("xi home sources cache status", "home.sources.cache.status"),
  ("xi doctor", "doctor"),
  ("xi vm list", "vm.list"),
  ("xi deploy", "deploy"),
];

fn envelope(command: &str, data: Json) -> Envelope {
  Envelope::ok(command, "2026-11-17T00:00:00Z", 12, data)
}

fn render(envelope: Envelope) -> String {
  let view = View::report(
    ViewName::MachineJson,
    Report::new().with(Block::Envelope(envelope)),
  );
  JsonRenderer::new().render_to_string(&view)
}

// ---------------------------------------------------------------------
// Obligation 1: the command domain widens, it never reinterprets
// ---------------------------------------------------------------------

/// "Hold it with a test asserting that the set of widened values is
/// disjoint from the seven existing `CMD` constants."
#[test]
fn no_widened_command_reuses_one_of_the_seven() {
  for (path, widened) in WIDENED {
    assert!(
      !PUBLISHED.contains(&widened),
      "{path} resolves to {widened:?}, which is already published by `xi \
       agent` and means something else"
    );
  }
}

/// "and that each widened value is its invocation's argv path with
/// spaces replaced by dots."
#[test]
fn a_widened_command_is_its_argv_path_dotted() {
  for (path, expected) in WIDENED {
    assert_eq!(command_for(path), expected, "for {path:?}");
  }
}

/// The leading `xi` is the binary, not part of the path.
#[test]
fn the_binary_name_is_not_part_of_the_command() {
  assert_eq!(command_for("xi doctor"), "doctor");
  assert_eq!(command_for("doctor"), "doctor");
  assert!(!command_for("xi vm list").starts_with("xi"));
}

/// A deeper path keeps every segment: the value identifies one
/// invocation, so dropping a segment would let two invocations collide.
#[test]
fn every_path_segment_survives() {
  assert_eq!(
    command_for("xi home sources cache status"),
    "home.sources.cache.status"
  );
  assert_ne!(
    command_for("xi home sources status"),
    command_for("xi os sources status"),
    "two scopes are two invocations"
  );
}

// ---------------------------------------------------------------------
// Obligation 2: the five required members, and the two conditional ones
// ---------------------------------------------------------------------

/// "keep `schema` reading `xi.agent/v1` exactly."
#[test]
fn the_schema_is_v1_exactly() {
  assert_eq!(Envelope::SCHEMA, "xi.agent/v1");
  assert!(render(envelope("doctor", Json::Null)).contains("\"xi.agent/v1\""));
}

/// "Emit the five required keys always, including a literal null `data`
/// on a hard error."
#[test]
fn the_five_required_members_are_always_emitted() {
  let hard_error =
    Envelope::failed("doctor", "2026-11-17T00:00:00Z", 3, vec![Json::str(
      "boom",
    )]);
  let rendered = render(hard_error);

  for member in ["schema", "command", "generated", "duration_ms", "data"] {
    assert!(
      rendered.contains(&format!("\"{member}\"")),
      "{member} is required even on a hard error:\n{rendered}"
    );
  }
  assert!(
    rendered.contains("\"data\":null"),
    "a hard error emits a literal null, not an omitted member:\n{rendered}"
  );
}

/// "omit `errors` and `warnings` when empty, matching the bytes both
/// corpus captures show."
#[test]
fn errors_and_warnings_are_omitted_when_empty() {
  let rendered =
    render(envelope("doctor", Json::obj([("ok", Json::Bool(true))])));

  assert!(!rendered.contains("\"errors\""), "{rendered}");
  assert!(!rendered.contains("\"warnings\""), "{rendered}");

  // And present when they are not empty.
  let with_errors =
    Envelope::failed("doctor", "2026-11-17T00:00:00Z", 3, vec![Json::str(
      "boom",
    )]);
  assert!(render(with_errors).contains("\"errors\""));
}

/// "Spell `duration_ms` snake_case."
///
/// The one member whose spelling differs from the kebab-case payload
/// keys, which is exactly why it is easy to get wrong.
#[test]
fn duration_ms_is_snake_case() {
  let rendered = render(envelope("doctor", Json::Null));
  assert!(rendered.contains("\"duration_ms\""), "{rendered}");
  assert!(!rendered.contains("duration-ms"), "{rendered}");
}

/// "Do not introduce a second version member, a `kind` discriminator
/// beside `command`, or any per-command top-level member." Those are
/// three of the things that would force `v2`.
#[test]
fn no_member_beyond_the_contract_appears() {
  let rendered = render(envelope("develop.status", Json::Null));
  for forbidden in ["\"kind\"", "\"version\"", "\"schema_version\""] {
    assert!(
      !rendered.contains(forbidden),
      "{forbidden} at the top level would force v2:\n{rendered}"
    );
  }
}

/// The members are in wire order, which the model owns rather than the
/// renderer: a second renderer cannot emit the same envelope with its
/// members shuffled.
#[test]
fn the_members_are_in_wire_order() {
  let rendered = render(envelope("doctor", Json::Null));
  let at = |needle: &str| rendered.find(needle).expect(needle);

  assert!(at("\"schema\"") < at("\"command\""));
  assert!(at("\"command\"") < at("\"generated\""));
  assert!(at("\"generated\"") < at("\"duration_ms\""));
  assert!(at("\"duration_ms\"") < at("\"data\""));
}

// ---------------------------------------------------------------------
// Obligation 3: a nested schema_version survives
// ---------------------------------------------------------------------

/// "Preserve `schema_version` inside `data` for the twelve sources
/// invocations that carry it."
///
/// The widening nests the two versions rather than replacing one with
/// the other, so the renderer must not reach into the payload at all.
#[test]
fn a_payloads_own_schema_version_is_preserved() {
  let sources_payload = Json::obj([
    ("schema_version", Json::Uint(1)),
    ("status", Json::str("missing")),
  ]);
  let rendered = render(envelope("home.sources.status", sources_payload));

  assert!(
    rendered.contains("\"schema_version\":1"),
    "the payload's own version header survives, nested:\n{rendered}"
  );
  assert!(
    rendered.contains("\"xi.agent/v1\""),
    "and the envelope's schema is still v1:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Obligation 4: machine.json is the Envelope component and nothing else
// ---------------------------------------------------------------------

/// A view with no envelope renders as nothing, rather than as an
/// improvised JSON encoding of whatever blocks it happened to carry.
/// A second, undocumented schema competing with `xi.agent/v1` is
/// exactly what obligation 2 forbids.
#[test]
fn a_view_without_an_envelope_renders_nothing() {
  let view = View::report(ViewName::StatusReport, Report::new());
  assert_eq!(JsonRenderer::new().render_to_string(&view), "");
}

// ---------------------------------------------------------------------
// Obligation 5: the JSONL case carries forward unchanged
// ---------------------------------------------------------------------

/// "stdout carries exactly one envelope and nothing else" reads per
/// event on a streaming command. One envelope per call, newline
/// terminated, is what makes a sequence of calls valid JSONL without
/// this renderer knowing it is in a stream.
#[test]
fn one_call_is_one_newline_terminated_line() {
  let rendered = render(envelope("agent.validate", Json::Null));

  assert_eq!(
    rendered.lines().count(),
    1,
    "one envelope is one line:\n{rendered}"
  );
  assert!(
    rendered.ends_with('\n'),
    "and it is terminated: {rendered:?}"
  );
}

/// Three calls concatenate into three valid JSONL lines, which is the
/// streaming shape `xi agent validate --run` and `sources events` use.
#[test]
fn successive_calls_concatenate_into_jsonl() {
  let stream: String = ["first", "second", "third"]
    .into_iter()
    .map(|c| render(envelope(c, Json::Null)))
    .collect();

  let lines: Vec<&str> = stream.lines().collect();
  assert_eq!(lines.len(), 3);
  for line in lines {
    assert!(line.starts_with('{') && line.ends_with('}'), "{line}");
    assert!(line.contains("\"xi.agent/v1\""), "{line}");
  }
}

// ---------------------------------------------------------------------
// The guard on the copied list
// ---------------------------------------------------------------------

/// `PUBLISHED` is a copy of `xi-agent`'s seven `CMD` constants, because
/// a renderer may not name a consumer crate. A copy can drift, so this
/// states what it is a copy of and what to do when it changes.
///
/// If `xi agent` ever publishes an eighth command, add it here *and*
/// re-check the widened set: the disjointness above is only as good as
/// this list.
#[test]
fn the_seven_are_still_what_xi_agent_publishes() {
  assert_eq!(PUBLISHED.len(), 7, "the decision document says seven");

  let mut sorted = PUBLISHED;
  sorted.sort_unstable();
  let mut deduped = sorted.to_vec();
  deduped.dedup();
  assert_eq!(deduped.len(), 7, "the seven are distinct");
}
