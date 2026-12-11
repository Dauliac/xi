//! `xi show` renders through the renderer it was handed, and through no
//! other.
//!
//! Bead `xi-nrwd.2.1.2`. The substitution this guards is one expression
//! in [`show::render_flake_outputs`]: the page is built by
//! `show_view::view` and then written with `renderer.render_to_string`,
//! where it used to be written with a `Plain::bare()` constructed inside
//! the function. Reverting that expression changes no signature, breaks
//! no build, and left every test in the workspace passing, because every
//! existing scenario in `bdd_show_view.rs` builds its own `Plain::bare()`
//! and never enters `render_flake_outputs` at all. That is the gap bead
//! `xi-nrwd.11` records for the parse-error path, and this file is the
//! same assertion shape applied to this surface.
//!
//! MEASURED, rather than argued: with the expression reverted, two of
//! the four scenarios below fail and the other 168 tests in the crate
//! pass. With it restored, all four pass.
//!
//! # The verb is `xi show`
//!
//! Not `xi flake show`, which is what the bead and its brief both call
//! it. `xi flake show` is rejected before the parser finishes, with
//! "there is no `xi flake` command". The `clap` variant is named
//! `Commands::FlakeShow`, which is where the wrong spelling comes from;
//! the subcommand an operator types is `show`.
//!
//! # What was measured, from the binary
//!
//! `xi show <flake>` was run with stdout and stderr redirected to
//! separate files and `nix` stubbed through `XI_NIX_BIN`, so the JSON was
//! fixed and the only variable was the environment. Escape (`0x1b`)
//! bytes:
//!
//! | environment | stdout ESC | stderr ESC | stdout bytes |
//! | ----------- | ---------- | ---------- | ------------ |
//! | default, stderr not a tty | 34 | 0 | 573 |
//! | `NO_COLOR=1`              |  0 | 0 | 318 |
//! | `TERM=dumb`               |  0 | 0 | 318 |
//! | `NO_COLOR=` (empty)       | 34 | 0 | 573 |
//! | `CLICOLOR_FORCE=1`        | 34 | 0 | 573 |
//!
//! **No lever was needed to force the styled path.** A piped stderr
//! still colours, by design: `xi-design-semantic`'s
//! `Capabilities::colour_of` says "`isatty` is deliberately absent: a
//! pipe that is not a tty is still read by something that renders SGR",
//! and `tier_of` drops a non-tty to `Tier::Sgr` rather than to
//! `Tier::Bytes`. So the default row above is the honest default and not
//! a forced one. Stripping SGR from the default stdout gives the
//! `NO_COLOR=1` stdout byte for byte, which is what says the suppression
//! removes ink and not content.
//!
//! # Why these scenarios are not the ones that spawn the binary
//!
//! The table above cannot become an assertion in this crate. The three
//! environment answers are produced by `xi::live::renderer`, two crates
//! up, and `xi-flake` can name neither it nor the `Line` renderer it
//! builds: `xi-view` exports only `Renderer` and `Plain`, and the styled
//! renderers live below the facade in `xi-design-component`, which the
//! architecture gate does not let a consumer crate name even for a test.
//! `CARGO_BIN_EXE_xi` is defined only for integration tests of the
//! package that declares the binary, and `cargo nextest run -p xi-flake`
//! does not build that binary at all, so a spawn here would assert
//! against whatever happened to be in `target/` last.
//!
//! So this file guards the half that lives in `xi-flake`: that the
//! renderer parameter is the thing that draws the page. The other half,
//! that the `interface.rs` arm hands it `live::renderer()` and not a
//! hardcoded `Plain`, is only observable from the process bytes and
//! belongs in `crates/xi/tests/`, where `xi-nrwd.11` already scopes the
//! same harness. Recorded as bead xi-3q54, which carries the five
//! measurements above so the assertion does not have to re-derive them.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use core::fmt;

use serde_json::json;
use xi_core::sink::{Sink, Stream};
use xi_flake::show;
use xi_view::{Plain, Renderer, View};

/// The byte that makes colour observable.
const ESC: char = '\u{1b}';

/// A renderer that emits SGR, standing in for `Line`.
///
/// It delegates the words to `Plain` and inks each line, so the only
/// difference between this renderer's bytes and `Plain`'s is the escape
/// sequences. That is deliberate: the last scenario below subtracts the
/// ink and asserts the content survived, which a stand-in that also
/// reworded the page could not support.
///
/// Written here rather than imported because the styled renderers are
/// below the facade and this crate may not name them. The trait is the
/// seam, and a second implementation of it is the honest way to prove a
/// consumer honours whichever one it is given.
///
/// # Why per line, and not once around the page
///
/// This wrapped the whole render in one SGR pair first, and the last
/// scenario failed on it: a reset written *after* the render's trailing
/// newline becomes a final empty line, which `render_flake_outputs`
/// faithfully forwards to the sink as one more `sink.line`. So the
/// styled page was the plain page plus a blank line, and the difference
/// was the stand-in's, not the show path's. Inking per line is also what
/// `Line` does, which is the better reason to do it.
struct Sgr;

impl Renderer for Sgr {
  fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    for line in Plain::bare().render_to_string(view).lines() {
      writeln!(out, "\u{1b}[1m{line}\u{1b}[0m")?;
    }
    Ok(())
  }
}

/// A flake with two categories an operator asked about and two the
/// default withholds, which is the fixture `bdd_show_view.rs` uses.
///
/// The same shape on purpose: a renderer seam proven on a page with no
/// rows in it would be proven on a page with nothing to draw.
fn flake_with_internals() -> serde_json::Value {
  json!({
    "packages": {
      "x86_64-linux": {
        "hello": {
          "type": "derivation",
          "name": "hello-2.12",
          "description": "a greeting",
        },
      },
    },
    "devShells": {
      "x86_64-linux": {
        "default": { "type": "derivation", "name": "xi-shell" },
      },
    },
    "debug": { "type": "unknown" },
    "allSystems": { "type": "unknown" },
  })
}

/// Run the real production path and hand back what reached stdout.
fn page_through(renderer: &dyn Renderer) -> String {
  let sink = Sink::capture();
  show::render_flake_outputs(
    &flake_with_internals(),
    ".",
    false,
    &sink,
    renderer,
  );
  sink.captured(Stream::Out)
}

fn escapes(page: &str) -> usize {
  page.chars().filter(|&c| c == ESC).count()
}

/// Remove every SGR sequence, leaving the characters a reader sees.
fn strip_sgr(page: &str) -> String {
  let mut out = String::with_capacity(page.len());
  let mut rest = page;
  while let Some(at) = rest.find(ESC) {
    out.push_str(&rest[..at]);
    match rest[at..].find('m') {
      Some(end) => rest = &rest[at + end + 1..],
      None => return out,
    }
  }
  out.push_str(rest);
  out
}

// ---------------------------------------------------------------------
// The fixture is the shape that makes the seam worth asserting on
// ---------------------------------------------------------------------

#[test]
fn the_fixture_really_produces_a_page_with_rows_and_an_elision() {
  // Without this, every scenario below could pass on an empty page,
  // where no renderer has anything to decide.
  let outputs = show::collect_outputs(&flake_with_internals(), false);
  assert_eq!(outputs.hidden, 2, "{outputs:#?}");
  assert!(!outputs.categories.is_empty(), "{outputs:#?}");

  let page = page_through(&Plain::bare());
  assert!(page.contains("packages (1 derivations)"), "{page}");
  assert!(page.contains("hello"), "{page}");
  assert!(page.contains("group(s) hidden"), "{page}");
}

// ---------------------------------------------------------------------
// Requirement: the renderer handed in is the renderer that draws
// ---------------------------------------------------------------------

#[test]
fn a_styling_renderer_reaches_the_sink_as_escape_bytes() {
  // GIVEN the show path is handed a renderer that emits SGR
  // WHEN the flake's outputs are rendered
  let page = page_through(&Sgr);

  // THEN the escape bytes are on the sink. This is the assertion the
  // revert fails: a `render_flake_outputs` that builds its own
  // `Plain::bare()` writes a page with none, whatever it was handed.
  assert!(
    escapes(&page) > 0,
    "the renderer's escape bytes never reached the sink: {page:?}"
  );
}

#[test]
fn a_plain_renderer_reaches_the_sink_with_no_escape_bytes() {
  // The other direction, and the reason one scenario is not enough.
  // Asserting only that colour appears would still pass if the show
  // path had been hardcoded to a styling renderer, or if it decorated
  // the renderer's bytes on the way to the sink. Both are regressions,
  // in the direction `NO_COLOR=1` and `TERM=dumb` exist to rule out.
  let page = page_through(&Plain::bare());

  assert_eq!(
    escapes(&page),
    0,
    "the show path added ink of its own: {page:?}"
  );
}

#[test]
fn the_two_renderers_differ_in_ink_and_in_nothing_else() {
  // The scenario that says the *whole* page goes through the renderer.
  // A show path that drew the header itself and only delegated the
  // inventory would satisfy both scenarios above and still have a
  // surface no renderer could suppress, which is exactly what the
  // hand-assembled "N internal output(s) hidden" sentence used to be.
  let styled = page_through(&Sgr);
  let plain = page_through(&Plain::bare());

  assert!(escapes(&styled) > 0, "{styled:?}");
  assert_eq!(
    strip_sgr(&styled),
    plain,
    "the two renderers disagree about content, not just ink"
  );
}
