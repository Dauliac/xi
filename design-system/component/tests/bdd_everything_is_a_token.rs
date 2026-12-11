//! The everything-is-a-token rule, turned inward.
//!
//! # Why this crate needs the rule pointed at itself
//!
//! `formatting-outside-layers`, the architecture gate's fifth class,
//! finds a delimiter or a glyph written into a format string anywhere
//! outside `design-system/`. It cannot find one *inside*, because the
//! design-system tiers are exempt by construction: drawing characters is
//! their job, so a class that flagged them would flag the only crates
//! allowed to do it.
//!
//! That exemption is correct and it leaves a gap. "Everything is a token"
//! does not stop being true at the tier boundary; it changes shape. A
//! component **may** write characters, and must do it through a row:
//! `Pen::glyph`, `Pen::inked`, `Pen::roled`, or one of the composition
//! functions in [`rows`](xi_design_component::rows). What it must not do
//! is assemble text with `format!` and push the result through
//! `Pen::plain`, because that is the same decision taken at a call site
//! that the gate forbids one crate further out.
//!
//! `write_summary` was doing exactly that until task 6.3: a separator
//! built as `plain(" ")`, a glyph, `plain(" ")`, and a cell built as
//! `format!("{} {}", n, label)`. Both are rows now, and the second one
//! is why `tally` takes a `GlyphRole` rather than a `ComponentToken`.
//!
//! # Why this is a ratchet and not a prohibition
//!
//! Thirty sites remain. The thirty-first was an inventory group's
//! header - a name, a count, a noun and a pair of parentheses - ported
//! by bead xi-hxja into `at-title-h2` for the heading and a new
//! `at-tally` row for the count and its noun. It is the shape this
//! module's own paragraph below predicted: "the ones that matter embed
//! punctuation ... a pair of parentheses".
//!
//! Rewriting all of them in one change would be
//! a diff nobody can review against a rule nobody has tested, so the
//! count is pinned instead: it may fall and it may not rise. That is the
//! same shape as `crates/xtask/arch-allowlist.json`, for the same
//! reason, and it is the only form of this rule that is honest while the
//! porting is unfinished.
//!
//! Not every remaining site is a violation. Some interpolate a *value*
//! into a shape the component owns, which is what a component is for.
//! The ones that matter embed punctuation: an `=`, a `|`, a pair of
//! parentheses, a colon. Those are delimiters, and a delimiter is a
//! design decision wherever it is written.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

/// The recorded count of composed-then-plain writes in this crate's src.
///
/// **This number may only go down.** Lower it when a site is ported;
/// never raise it. A new site means a component decided something a row
/// should own, and the fix is the row, not the baseline.
const COMPOSED_WRITES: usize = 30;

/// The needle: text built with `format!` and pushed through the one pen
/// method that applies no ink.
///
/// `Pen::plain` is `pub(crate)` as of task 6.7, so only this crate can
/// reach it at all. That closed the hole for consumers and left this
/// one, which is the same hole one tier in.
const NEEDLE: &str = "plain(&format!(";

fn source_files() -> Vec<(PathBuf, String)> {
  let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
  let mut out = Vec::new();
  let entries = fs::read_dir(&src).expect("this crate has a src/");
  for entry in entries {
    let path = entry.expect("a readable entry").path();
    if path.extension().is_some_and(|e| e == "rs") {
      let text = fs::read_to_string(&path).expect("a readable source file");
      out.push((path, text));
    }
  }
  out.sort_by(|a, b| a.0.cmp(&b.0));
  assert!(!out.is_empty(), "the scan found no source files");
  out
}

/// Scenario: composed-then-plain writes never increase.
#[test]
fn the_count_of_composed_writes_does_not_rise() {
  let mut found = 0_usize;
  let mut per_file = Vec::new();
  for (path, text) in source_files() {
    let n = text.matches(NEEDLE).count();
    if n > 0 {
      per_file.push(format!("{}: {n}", path.display()));
    }
    found += n;
  }

  assert!(
    found <= COMPOSED_WRITES,
    "composed-then-plain writes rose from {COMPOSED_WRITES} to {found}. A \
     component decided something a row should own; add the row rather than \
     the baseline.\n{}",
    per_file.join("\n")
  );
  assert_eq!(
    found,
    COMPOSED_WRITES,
    "composed-then-plain writes FELL from {COMPOSED_WRITES} to {found}, which \
     is the direction this ratchet is for. Lower COMPOSED_WRITES to {found} \
     so the gain cannot be given back.\n{}",
    per_file.join("\n")
  );
}

/// Scenario: the rows that replaced the summary's hand-built shapes are
/// the ones drawing it.
///
/// The positive half. The count above would also pass if `write_summary`
/// had simply stopped drawing anything, so this asserts the composition
/// is really there.
#[test]
fn the_summary_draws_through_the_rows() {
  let primitives = source_files()
    .into_iter()
    .find(|(path, _)| path.ends_with("primitives.rs"))
    .map(|(_, text)| text)
    .expect("this crate has a primitives.rs");

  let summary = primitives
    .split_once("fn write_summary")
    .expect("primitives.rs draws a summary")
    .1;
  let body = summary
    .split_once("\n}")
    .expect("write_summary has a body")
    .0;

  assert!(
    body.contains("column_rule(pen)"),
    "the summary must draw its separator through the row: {body}"
  );
  assert!(
    body.contains("tally(pen,"),
    "the summary must draw its cells through the row: {body}"
  );
  assert!(
    !body.contains("format!"),
    "the summary must not compose text of its own: {body}"
  );
}

/// Scenario: no component reaches a value-tier type.
///
/// The hermetic rule, asserted from the inside as well as from the
/// manifest. `layer-reexport-leak` checks the semantic tier's public
/// API; this checks that this crate's source never names the tier two
/// below it, which is what the absent manifest edge already makes
/// `E0433`. Two mechanisms for one rule, and this one states what it
/// costs: it reads text, so an alias would pass it, which is exactly
/// what the gate class bans outright.
#[test]
fn no_component_source_names_the_value_tier() {
  for (path, text) in source_files() {
    assert!(
      !text.contains("xi_design_primitive"),
      "{} names the value tier, which is two tiers down",
      path.display()
    );
  }
}
