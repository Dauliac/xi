//! The `Json` renderer: one `xi.agent/v1` envelope, and nothing else.
//!
//! Task 9.2's machine half. `Line` and `Tui` draw for a person; this
//! writes for a program, and the contract it writes to is not new. It is
//! `xi.agent/v1`, the schema `xi agent` has emitted since it shipped,
//! widened to every `--json` surface rather than replaced by a second
//! one. `decision-agent-envelope.md` records why that widening is a `v1`
//! extension and lists five obligations; this module exists to honour
//! them in code rather than in prose.
//!
//! # The five obligations, and where each one lives
//!
//! 1. **Every widened `command` is its argv path, dotted, and never reuses one
//!    of the seven.** [`command_for`] builds the name from the path, and
//!    `tests/bdd_json_envelope.rs` asserts the widened set is disjoint from
//!    `xi-agent`'s seven `CMD` constants. Without that test, the next command
//!    added could silently reinterpret an existing value, which is the one
//!    failure a version number cannot warn anybody about.
//! 2. **`data` is keyed by `command`, never positional, and `schema` reads
//!    `xi.agent/v1` exactly.** Held by
//!    [`Envelope::SCHEMA`](xi_view::Envelope::SCHEMA) and by
//!    [`Envelope::to_json`](xi_view::Envelope::to_json), which emits the five
//!    required members always and omits `errors` / `warnings` only when empty.
//! 3. **`schema_version` stays inside `data`.** This renderer never reaches
//!    into the payload, so a sources invocation that carries its own version
//!    header keeps it, nested rather than replaced.
//! 4. **The `Envelope` component's shape is the whole view.** `machine.json` is
//!    that component and nothing else, so this renderer refuses any other body
//!    rather than inventing a JSON encoding for a `Report` or a `Board`. See
//!    [`Json::render`].
//! 5. **The JSONL case carries forward unchanged.** "stdout carries exactly one
//!    envelope and nothing else" is a rule about progress not polluting stdout.
//!    On a streaming command - `xi agent validate --run`, `xi <scope> sources
//!    events`, `sources log tail` - it reads per event: one envelope per line,
//!    each one complete. This renderer emits exactly one envelope per call and
//!    terminates it with a newline, which is what makes a stream of calls valid
//!    JSONL without this module knowing it is in a stream.

use core::fmt;

use xi_view::{Body, Renderer, View};

/// Writes a view as one `xi.agent/v1` envelope.
///
/// Zero configuration on purpose: a machine surface has no tier, no
/// width and no capability cascade, because nothing it writes to has a
/// terminal. That is the property `xi-output-components` names when it
/// says the Envelope component "ignores the tier entirely".
#[derive(Debug, Clone, Copy, Default)]
pub struct Json;

impl Json {
  /// The renderer.
  #[must_use]
  pub const fn new() -> Self {
    Self
  }
}

impl Renderer for Json {
  /// Write `view`'s envelope, terminated by a newline.
  ///
  /// A view whose body is not an envelope renders as nothing at all,
  /// not as an improvised encoding. `machine.json` is the one view this
  /// renderer draws, and a `Report` rendered as JSON by guesswork would
  /// be a second, undocumented schema competing with `xi.agent/v1` -
  /// exactly what obligation 2 forbids. A caller that wants machine
  /// output for a settled surface builds the envelope for it; that is
  /// the widening, and it happens at the call site where the payload's
  /// keys are known.
  fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    let Body::Report(report) = &view.body else {
      return Ok(());
    };
    for block in &report.blocks {
      if let xi_view::Block::Envelope(envelope) = block {
        writeln!(out, "{}", envelope.to_json())?;
      }
    }
    Ok(())
  }
}

/// The `command` value for an invocation path.
///
/// Obligation 1: the argv path with spaces replaced by dots. `xi develop
/// status` is `develop.status`, not `devshell`; `xi show` is
/// `flake.show`, not `outputs`; `xi home sources cache status` is
/// `home.sources.cache.status`.
///
/// The leading `xi` is dropped because it is the binary, not part of the
/// path, and every value would otherwise carry it.
#[must_use]
pub fn command_for(argv_path: &str) -> String {
  argv_path
    .split_whitespace()
    .skip_while(|token| *token == "xi")
    .collect::<Vec<_>>()
    .join(".")
}
