//! `Envelope` does not consult the tier at all (task 5.6, SC-ODS-021).
//!
//! > "Its rendering is byte-identical on a tty, through a pipe, into a
//! > file, and with `NO_COLOR` set or unset, because nothing about it
//! > consults the environment."
//!
//! # Why this is a signature before it is a test
//!
//! [`write_envelope`] takes a [`core::fmt::Write`] and an
//! [`Envelope`]. It takes no `Surface`, no `Capabilities`, no `Tier`
//! and no `Pen`. There is no argument the tier could arrive on, so
//! "ignores the tier" is not a rule a later edit could quietly drop -
//! dropping it would mean widening a signature, which is a decision
//! somebody has to take on purpose.
//!
//! The tests below are the behavioural half, and they are not
//! redundant with the signature: the envelope is reachable through the
//! whole [`Line`] renderer as well, and *that* path does hold a
//! surface. A renderer that wrapped the payload in a coloured header
//! would satisfy the signature and fail here.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface, write_envelope};
use xi_design_semantic::{Capabilities, Environment, Scheme, Tier};
use xi_view::{Block, Envelope, Json, Renderer, Report, View, ViewName};

fn payload() -> Envelope {
  Envelope::ok(
    "agent.context",
    "2026-11-17T00:00:00Z",
    12,
    Json::obj([
      ("ok", Json::Bool(true)),
      ("host", Json::str("builder-01")),
      ("paths", Json::Arr(vec![Json::Uint(3), Json::Int(-1)])),
      ("quote", Json::str("a \"quoted\" value\nwith a newline")),
    ]),
  )
}

/// Every environment the scenario enumerates, plus the four tiers.
fn every_environment() -> Vec<(&'static str, Environment)> {
  let mut tty_no_color = Environment::tty("xterm-kitty");
  tty_no_color.no_color = true;
  let mut piped_forced = Environment::piped();
  piped_forced.clicolor_force = true;
  let mut dumb = Environment::tty("dumb");
  dumb.term_program = None;
  let mut hyperlinks = Environment::tty("xterm-ghostty");
  hyperlinks.term_program = Some("ghostty".to_owned());

  vec![
    ("a pipe", Environment::piped()),
    ("a file", Environment::default()),
    ("a tty", Environment::tty("xterm-256color")),
    ("a tty with NO_COLOR", tty_no_color),
    ("a pipe with CLICOLOR_FORCE", piped_forced),
    ("TERM=dumb", dumb),
    ("a tier 2 tty", Environment::tty("alacritty")),
    ("a tier 3 tty", hyperlinks),
  ]
}

/// Scenario: the same envelope renders byte-identically at every tier.
#[test]
fn the_same_envelope_renders_identically_everywhere() {
  let view = View::report(
    ViewName::MachineJson,
    Report::new().with(Block::Envelope(payload())),
  );

  let mut seen: Option<(String, String)> = None;
  let mut tiers = Vec::new();
  for (name, environment) in every_environment() {
    let capabilities = Capabilities::detect(&environment);
    tiers.push(capabilities.tier());
    for scheme in [Scheme::Dark, Scheme::Light] {
      let bytes =
        Line::on(Surface::new(capabilities).on(scheme)).render_to_string(&view);
      match &seen {
        None => seen = Some((name.to_owned(), bytes)),
        Some((first, expected)) => {
          assert_eq!(
            &bytes, expected,
            "{name} differs from {first}; a machine payload has no tier"
          );
        },
      }
    }
  }

  // AND the environments really did resolve different tiers, so the
  // identity above is a property rather than an accident of a flat
  // cascade.
  assert!(tiers.contains(&Tier::Bytes), "{tiers:?}");
  assert!(tiers.contains(&Tier::Sgr), "{tiers:?}");
  assert!(tiers.contains(&Tier::Synchronised), "{tiers:?}");
  assert!(tiers.contains(&Tier::Hyperlinks), "{tiers:?}");
}

/// Scenario: a machine payload carries no escape byte, ever.
#[test]
fn an_envelope_never_carries_an_escape_byte() {
  let view = View::report(
    ViewName::MachineJson,
    Report::new().with(Block::Envelope(payload())),
  );
  for (name, environment) in every_environment() {
    let capabilities = Capabilities::detect(&environment);
    let bytes = Line::on(Surface::new(capabilities)).render_to_string(&view);
    assert!(
      !bytes.contains('\u{1b}'),
      "{name} put an escape byte in a machine payload: {bytes:?}"
    );
  }
}

/// Scenario: the payload is the product, and it is well-formed JSON on
/// one line.
#[test]
fn an_envelope_is_one_json_object_per_line() {
  let mut out = String::new();
  write_envelope(&mut out, &payload()).expect("a String cannot fail");

  assert_eq!(out.lines().count(), 1, "{out:?}");
  assert!(
    out.ends_with('\n'),
    "a machine payload ends its line: {out:?}"
  );
  assert!(
    out.starts_with(r#"{"schema":"xi.agent/v1","command":"#),
    "{out}"
  );
  // Control characters are escaped rather than emitted, which is what
  // keeps "one object per line" true of operator data too.
  assert!(out.contains(r"with a newline"), "{out}");
  assert!(out.contains(r"\n"), "the newline is escaped: {out}");
  assert_eq!(
    out.matches('\n').count(),
    1,
    "the only newline is the terminator: {out:?}"
  );
}

/// Scenario: an envelope renders the same bytes twice.
#[test]
fn an_envelope_is_deterministic() {
  let envelope = payload();
  let mut first = String::new();
  let mut second = String::new();
  write_envelope(&mut first, &envelope).unwrap();
  write_envelope(&mut second, &envelope).unwrap();
  assert_eq!(first, second);
}

/// Scenario: a caller-supplied schema cannot break the framing.
///
/// The schema is a `String` the consumer chose and the framing this
/// block promises is one well-formed JSON object per line. Interpolated
/// into a string literal, a schema carrying a quote injects a top-level
/// member and one carrying a newline splits a record in two for every
/// NDJSON reader. Both are silent: the reader fails, not the writer.
/// The payload has always gone through `Json`'s escaping, and so does
/// the schema now, so there is one escaping rule rather than two.
#[test]
fn a_caller_string_cannot_inject_a_member_or_a_line() {
  for hostile in [
    "xi.agent/v1\" , \"injected\":\"yes",
    "xi.agent\nv1",
    "xi.agent\\v1",
    "xi.agent\tv1",
    "xi.agent\u{1}v1",
  ] {
    let mut out = String::new();
    write_envelope(
      &mut out,
      &Envelope::ok(
        hostile,
        "2026-11-17T00:00:00Z",
        12,
        Json::obj([("ok", Json::Bool(true))]),
      ),
    )
    .expect("a String cannot fail");

    assert_eq!(
      out.lines().count(),
      1,
      "{hostile:?} split the record: {out:?}"
    );
    assert_eq!(
      out.matches('\n').count(),
      1,
      "the only newline is the terminator: {out:?}"
    );
    // The schema is one escaped string value and the object has exactly
    // the two members it is supposed to have.
    assert!(out.starts_with(r#"{"schema":""#), "{hostile:?} -> {out:?}");
    assert_eq!(
      out.matches(r#","data":"#).count(),
      1,
      "{hostile:?} -> {out:?}"
    );
    assert!(
      !out.contains(r#""injected""#),
      "{hostile:?} injected a member: {out}"
    );
    // AND nothing was dropped: the hostile text is still recoverable,
    // with every escape spelled the way `Json` spells it.
    //
    // Assembled from parts rather than written as one long format
    // string: rustfmt wraps a long literal, and a wrap that lands on
    // the `\n` escape silently changes what is being asserted.
    let expected = [
      r#"{"schema":"xi.agent/v1","command":"#.to_owned(),
      Json::str(hostile).to_string(),
      r#","generated":"2026-11-17T00:00:00Z","#.to_owned(),
      r#""duration_ms":12,"data":{"ok":true}}"#.to_owned(),
      "\n".to_owned(),
    ]
    .concat();
    assert_eq!(
      out, expected,
      "{hostile:?} is not escaped the way every other string is"
    );
  }
}
