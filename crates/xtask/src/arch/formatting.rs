//! The formatting rule: no presentation byte originates outside the
//! design system.
//!
//! This is task 2.2 of `openspec/changes/xi-ui-design-system-layers`, and
//! the requirement "No presentation byte originates outside the
//! design-system crates".
//!
//! # The hole the other three classes cannot see
//!
//! `xtask arch` checks manifest edges, presentation dependencies above the
//! facade, and stream writes outside the composition root. All three are
//! green over this, in a consumer crate:
//!
//! ```ignore
//! if is_default {
//!   let _ = write!(rendered, " [default]");
//! }
//! ```
//!
//! That is a delimiter, a word and a position, chosen in `xi-core` and
//! returned as a `String` for a caller to place. It is the `xi show`
//! output an operator reads. It is not a manifest edge, not a presentation
//! dependency, and not a stream write, so no class fires. A demolition
//! measured by those three counters reports done while the formatting is
//! still there.
//!
//! # What counts as a presentation byte
//!
//! Read out of **string literals only**, through the same lexer the
//! inventory gate uses. That distinction is load-bearing: `#[default]` is
//! an attribute and lives in the code view, `" [default]"` is a literal
//! and lives in the literal view. A scan over raw lines would report every
//! derive in the workspace.
//!
//! | shape | why it is presentation |
//! | ----- | ---------------------- |
//! | a bracketed or chevroned token | a delimiter is a design decision |
//! | a box-drawing or status glyph | a glyph is vocabulary |
//! | a raw SGR escape | ink, typed by hand |
//!
//! # The third and fourth narrowings
//!
//! Two shapes were removed after each was read against a real site and
//! judged not a violation. Both are *symmetry* repairs rather than
//! exceptions: in each case the class already scored the identical shape
//! as zero one line away, so what landed was one rule where there had
//! been two.
//!
//! * **an ESC with no introducer.** `\x1b` needed the `[` and `\u{1b}` did not,
//!   so which of two equivalent escapes an author typed decided whether the
//!   byte counted. Both now need it. A bare ESC is what a parser compares its
//!   input against - `xi-nixlog/src/ansi.rs` and `xi-repl`'s `strip_ansi` are
//!   the two live cases - and ink is the introducer and the parameters, not the
//!   byte that precedes them. Cost: an OSC escape now scores zero on both
//!   spellings. Named in [`BLIND_SPOTS`] with the one live site.
//! * **a bracket pair that is empty after trimming.** `[]` already scored zero;
//!   `[ ]` did not, and `{ }` four lines from it in the same `xi-repl` function
//!   never could, because braces are not in [`LABEL_DELIMITERS`] and cannot be
//!   while `{name}` is a format placeholder. Blast radius measured before
//!   landing: exactly one production literal in the whole workspace.
//!
//! What was *declined* is a module-level opt-out for a declared parser
//! or interpreter. It would have cleared three more findings - the TOML
//! table headers in `xi-agent/src/validate.rs`,
//! `xi-deploy/src/push/config.rs` and
//! `xi-develop/src/daemon/lifecycle.rs`, each a section name compared
//! against config bytes rather than drawn. The `#[cfg(test)]` skip works
//! because `cfg(test)` is a real attribute with a meaning the compiler
//! enforces; a marker this gate invented would make the cheapest way to
//! clear any finding "type the marker". This class has already been
//! narrowed four times on the argument that a gate red with false
//! positives gets ignored; a gate anybody can silence goes green
//! instead, which is the same failure arriving quietly. Those three stay
//! allowlisted, disclosed as false positives in the entry's own reason.
//!
//! # Why the glyph list is short and named
//!
//! The characters below are the ones the surfaces actually print. The list
//! is not derived from `xi-design-primitive`'s glyph table because that
//! table does not exist yet: moving it down is task 3.1, and a class that
//! waited for it would land after the sites it is meant to catch had
//! already been written. When 3.1 lands, this list becomes a read of that
//! table and the duplication goes.

use std::{fs, path::Path};

use serde::Serialize;

use super::{Finding, graph::Graph};
use crate::inventory::{
  lex,
  rules::{self, rust_sources, test_lines},
};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "formatting-outside-layers";

/// One line naming what the class forbids.
pub const TITLE: &str = "no presentation byte outside the design system";

/// Glyphs and rules that belong to the design system's vocabulary.
///
/// Box drawing, status glyphs, the transfer arrows, the elision mark and
/// the delta triangles. Spelled here until task 3.1 gives them one home.
pub const GLYPHS: &[char] = &[
  '┏', '┓', '┗', '┛', '┣', '┫', '┳', '┻', '╋', '━', '┃', '┌', '┐', '└', '┘',
  '├', '┤', '┬', '┴', '┼', '─', '│', '✔', '✖', '⏵', '⏸', '⚠', '↓', '↑', '⋮',
  '▲', '▼', '∑', '•',
];
// `❮` and `❯` are deliberately absent: they are in `LABEL_DELIMITERS`,
// and a character in both lists counts twice. `❮default❯` is one
// decision, not three.

/// Delimiter pairs that wrap a token into a label.
///
/// A bracketed word is the shape `xi-core` builds `[default]` and
/// `[dirty]` with, and the shape the operator asked to become
/// `❮default❯`. Either spelling is a component's decision, so either one
/// outside the layers is a finding.
pub const LABEL_DELIMITERS: &[(char, char)] = &[('[', ']'), ('❮', '❯')];

/// "The gate reports what it cannot see."
pub const BLIND_SPOTS: &[&str] = &[
  "- a delimiter assembled from `char` pushes, or arriving through a",
  "  variable. `out.push('[')` reads as code, not as a literal, and a",
  "  delimiter held in a `const` is read where the const is DECLARED,",
  "  not where it is used. What covers this instead is the type: a",
  "  label that can only be built by the component tier cannot be",
  "  assembled anywhere else, which is what task 5.3 is for.",
  "- a glyph written as a \\u{...} escape. The lexer keeps the escape's",
  "  ASCII text, so it reads as ASCII while printing the same byte.",
  "  Shared with the stream class, which names the same hole.",
  "- alignment and wrapping. A `{:>8}` or a manual space-pad is a",
  "  layout decision this class does not read at all. Only ink,",
  "  glyphs and delimiters are counted.",
  "- a label EMBEDDED IN A SENTENCE. Only a literal that is wholly the",
  "  bracketed token counts, because counting every bracketed token",
  "  anywhere found 382 bytes of which the large majority were TOML",
  "  table headers quoted into error messages. Naming a config section",
  "  is not choosing a delimiter. The cost is that a label genuinely",
  "  concatenated into a longer literal is missed; what covers that is",
  "  the type, once a label can only be built by the component tier.",
  "- a label built by CONCATENATION across several literals, for the",
  "  same reason: each piece on its own is not a label.",
  "- TWO LITERALS ON ONE LINE. The lexer's literal view concatenates",
  "  every literal a line holds, so `find(\"[default]\").expect(\"tag\")`",
  "  reads as one run that is not wholly a label. This under-counts;",
  "  it is why the four `[default]`/`[dirty]` literals in nix_value.rs",
  "  report as the two that are outside its test module.",
  "- test code inside src/. `#[cfg(test)]` items are skipped, by the",
  "  same brace-tracking the inventory gate uses. A fixture is an",
  "  input, not a surface: the TOML and Nix literals a parser test",
  "  feeds itself are bracketed by THEIR OWN syntax.",
  "- crates/*/tests/, benches/, examples/ and build.rs. Only",
  "  src/**/*.rs is scanned, the same root the other source-scan class",
  "  uses.",
  "- an OSC escape. Both spellings of ESC are counted only before the",
  "  CSI introducer `[`, so the hyperlink form `\\x1b]8;;` scores zero.",
  "  There is one live site, crates/xi-search/src/render/common.rs:27,",
  "  which is a genuine hand-typed escape in a consumer crate and is",
  "  therefore a FALSE NEGATIVE, not a judgement. Widening the needle",
  "  to `]` would surface it, which is a new finding and so a new",
  "  allowlist entry: a hand edit with a bead, deliberately not made",
  "  here. Recorded so it is a known gap and not a forgotten one.",
];

/// Everything the formatting class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per file holding at least one presentation byte, counted.
  pub findings: Vec<Finding>,
  /// Crates exempt because presentation is their job, disclosed so a
  /// reader can tell the scan ran over the rest.
  pub exempt:   Vec<String>,
}

impl Found {
  /// Total presentation bytes outside the layers.
  #[must_use]
  pub fn bytes(&self) -> usize {
    self.findings.iter().map(|found| found.count).sum()
  }
}

/// Presentation bytes in one literal.
///
/// Split out so the decision is testable without a workspace on disk.
#[must_use]
pub fn presentation_in(literal: &str) -> usize {
  let mut count = 0_usize;

  // A raw SGR escape. The stream class names this as one of its own
  // blind spots: it counts the write, never what the write carries.
  //
  // BOTH spellings require the CSI introducer. They did not: `\x1b`
  // needed the `[` and `\u{1b}` did not, so the same byte scored
  // differently depending on which of two equivalent escapes an author
  // typed. That asymmetry was the whole of two findings - a bare
  // `const ESC: char = '\u{1b}';` in `xi-nixlog/src/ansi.rs` and the
  // same constant inline in `xi-repl`'s `strip_ansi` - and in both the
  // char is COMPARED against somebody else's stream, never emitted. A
  // lone ESC with no introducer is a parser's input token; ink is the
  // introducer and the parameters after it.
  if literal.contains("\\x1b[") || literal.contains("\\u{1b}[") {
    count += 1;
  }

  for glyph in GLYPHS {
    if literal.contains(*glyph) {
      count += 1;
    }
  }

  // A label is a literal that IS the bracketed token, not one that
  // mentions a bracketed token inside a sentence.
  //
  // This narrowing is measured rather than guessed. Counting every
  // bracketed token anywhere found 382 bytes across 54 files, and a
  // sample showed the overwhelming majority were TOML table headers
  // quoted back to the operator in an error message:
  // `[sources.secrets.{name}] must be a table of secret settings`.
  // Naming a config section is not choosing a delimiter; the brackets
  // there belong to TOML's syntax, not to this project's vocabulary.
  //
  // A gate that lands red with mostly false positives is the gate that
  // gets ignored, and then the day a real violation arrives nothing
  // happens - which is the only day the rule was ever for. So the rule
  // is the strict one, and the cost is in BLIND_SPOTS.
  let trimmed = literal.trim();
  for (open, close) in LABEL_DELIMITERS {
    let Some(body) = trimmed
      .strip_prefix(*open)
      .and_then(|rest| rest.strip_suffix(*close))
    else {
      continue;
    };
    // Not an empty pair: `[]` carries nothing, and neither does `[ ]`.
    // The trim is the fix for an asymmetry the class could not defend:
    // `[ ]` is how `xi-repl` prints an empty Nix list, it is the value's
    // own syntax rather than a label, and the `{ }` beside it in the
    // same function has the identical shape and never counted - because
    // braces are not in `LABEL_DELIMITERS` and must not be, a format
    // placeholder being `{name}`. One shape, one rule.
    //
    // A placeholder still counts, because `[{section}]` is a decision
    // about brackets and position even when the word is interpolated.
    if !body.trim().is_empty() && !body.contains(*close) {
      count += 1;
    }
  }

  count
}

/// `line 88`, or `lines 12, 40 (2), 55` - the count only where a line
/// carries more than one byte.
///
/// A finding keyed by FILE alone cannot be acted on without re-deriving
/// the scan by hand, and a hand re-derivation is a grep. That is not a
/// hypothetical cost: a brief handing `xi-nixlog/src/ansi.rs` to an agent
/// quoted line 12, a doc comment, while the byte this class counted was
/// the `const ESC` thirty-odd lines further down. The two overlap by zero
/// lines, because a comment never enters the lexer's literal view - so
/// the grep and the gate were looking at different files' worth of text
/// and neither could tell. The class reports the line it actually
/// counted, which is the only number that settles the argument.
fn at_lines(hits: &[(usize, usize)]) -> String {
  let label = if hits.len() == 1 { "line" } else { "lines" };
  let listed: Vec<String> = hits
    .iter()
    .map(|&(number, bytes)| {
      if bytes > 1 {
        format!("{number} ({bytes})")
      } else {
        number.to_string()
      }
    })
    .collect();
  format!("{label} {}", listed.join(", "))
}

/// Scan every crate outside the design system for presentation bytes.
///
/// `graph` supplies each crate's `[package] name`, so the exemption is
/// keyed on the identity cargo links by rather than on a directory name.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read.
pub fn check(root: &Path, graph: &Graph) -> Result<Found, String> {
  let mut findings = Vec::new();
  let mut exempt = Vec::new();

  for node in &graph.crates {
    // Presentation is the UI definition's job, and `xtask` is build
    // tooling whose output reaches no user of `xi` - the same dividing
    // line the stream class draws, for the same reason.
    if rules::is_exempt(&node.name) {
      exempt.push(node.name.clone());
      continue;
    }

    // `node.dir` is root-relative; see `edges::manifest_of`.
    let dir = root.join(&node.dir).join("src");
    for path in rust_sources(&dir)? {
      let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;

      // `#[cfg(test)]` items are skipped, by the same brace-tracking the
      // inventory and stream classes use. Measured, this is where the
      // remaining noise lived: TOML stanzas and Nix list literals written
      // as FIXTURES. `[sources.secrets.key]` inside a parser's test is
      // the input being parsed, not a label this project chose to draw.
      let lines = lex::split(&text);
      let test = test_lines(&lines);
      let hits: Vec<(usize, usize)> = lines
        .iter()
        .zip(&test)
        .filter(|(_, in_test)| !**in_test)
        .map(|(view, _)| (view.number, presentation_in(&view.literal)))
        .filter(|&(_, bytes)| bytes > 0)
        .collect();
      if hits.is_empty() {
        continue;
      }
      let count: usize = hits.iter().map(|&(_, bytes)| bytes).sum();

      findings.push(Finding {
        class: CLASS,
        key: rel.clone(),
        origin: rel,
        detail: format!(
          "{count} presentation byte(s) in string literals, at {}; a \
           delimiter, a glyph or an ink is a component's decision, not a call \
           site's",
          at_lines(&hits)
        ),
        count,
        bead: None,
      });
    }
  }

  exempt.sort();
  Ok(Found { findings, exempt })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_site_this_class_was_written_for() {
    // `xi-core/src/nix_value.rs`, the `xi show` output the operator
    // pasted. Green on all three older classes.
    assert_eq!(presentation_in(" [default]"), 1);
    assert_eq!(presentation_in(" [dirty]"), 1);
  }

  #[test]
  fn the_spelling_the_operator_asked_for_is_also_a_decision() {
    // Moving `[default]` to `❮default❯` does not move it into a layer.
    // Both are a component's call, so both are findings outside one.
    assert_eq!(presentation_in("❮default❯"), 1);
  }

  #[test]
  fn a_glyph_is_vocabulary() {
    assert_eq!(presentation_in("✔ 536"), 1);
    assert_eq!(presentation_in("⏵ building"), 1);
  }

  #[test]
  fn a_raw_escape_is_ink() {
    assert_eq!(presentation_in("\\x1b[31m"), 1);
    // The other spelling of the same escape scores the same, which it
    // did not before: `\u{1b}` counted with no introducer at all.
    assert_eq!(presentation_in("\\u{1b}[31m"), 1);
  }

  #[test]
  fn a_lone_esc_with_no_introducer_is_a_parsers_input_token() {
    // `const ESC: char = '\u{1b}';` - what `xi-nixlog/src/ansi.rs` and
    // `xi-repl`'s `strip_ansi` compare a stream somebody else wrote
    // against. Nothing here is emitted, and the byte before an
    // introducer is not yet a decision about ink.
    assert_eq!(presentation_in("\\u{1b}"), 0);
    assert_eq!(presentation_in("\\x1b"), 0);
  }

  #[test]
  fn ordinary_prose_is_not_presentation() {
    assert_eq!(presentation_in("Yet another nix cli helper"), 0);
    assert_eq!(presentation_in("could not read {path}"), 0);
  }

  #[test]
  fn an_empty_bracket_pair_carries_no_label() {
    assert_eq!(presentation_in("[]"), 0);
    // And stays empty when it is spaced, which is how `xi-repl` prints
    // an empty Nix list. The `{ }` beside it in that same function has
    // never counted, so this is the two spellings agreeing rather than
    // a new exception.
    assert_eq!(presentation_in("[ ]"), 0);
    assert_eq!(presentation_in("[   ]"), 0);
  }

  #[test]
  fn a_config_section_named_in_a_sentence_is_not_a_label() {
    // The narrowing that keeps this class worth running. These are TOML
    // headers quoted back to the operator; the brackets are TOML's, not
    // this project's. Counting them found 382 bytes across 54 files and
    // buried the four that matter.
    assert_eq!(
      presentation_in("[sources.secrets.{name}] must be a table"),
      0
    );
    assert_eq!(presentation_in("unknown key(s) in [cache]"), 0);
    assert_eq!(presentation_in("[repl]: {e}"), 0);
  }

  #[test]
  fn surrounding_whitespace_does_not_hide_a_label() {
    // ` [default]` is how the site actually spells it: the leading space
    // is part of the composition, so trimming is what finds it.
    assert_eq!(presentation_in("  [dirty]  "), 1);
  }

  #[test]
  fn the_report_names_the_line_it_counted() {
    // The number a reader needs and the class used to withhold. One hit
    // reads singular; a line carrying two says so, because the file
    // count alone cannot be checked against the source by eye.
    assert_eq!(at_lines(&[(88, 1)]), "line 88");
    assert_eq!(
      at_lines(&[(12, 1), (40, 2), (55, 1)]),
      "lines 12, 40 (2), 55"
    );
  }

  #[test]
  fn a_bracketed_placeholder_is_still_a_label() {
    // The brackets AND the position are decisions, so interpolating the
    // word does not make it the call site's to spell.
    assert_eq!(presentation_in("[{section}]"), 1);
  }
  #[test]
  fn the_narrowings_did_not_take_the_shapes_they_were_aimed_past() {
    // The third and fourth narrowings each removed a shape, and a
    // narrowing with nothing holding its edge is how a class stops
    // counting the thing it was written for. These are the live sites
    // that must still score, read off the tree at the commit that
    // narrowed it:
    //
    // * crates/xi-flake/src/test.rs:1012, a clear-screen - an ESC that DOES
    //   carry the introducer, which is the half the narrowing kept.
    assert_eq!(presentation_in("\\x1b[2J\\x1b[H"), 1);
    // * crates/xi-core/src/installable/mod.rs, eight usage labels - a bracket
    //   pair whose body is whitespace AROUND a word, which the trim must not
    //   swallow along with the pair that is only whitespace.
    assert_eq!(presentation_in("[PATH]"), 1);
    assert_eq!(presentation_in("[ dirty ]"), 1);
  }

  #[test]
  fn a_brace_pair_is_not_a_label_in_either_spelling() {
    // The symmetry the fourth narrowing was taken for. `[ ]` and `{ }`
    // are the same shape four lines apart in `xi-repl`'s renderer, and
    // braces can never join `LABEL_DELIMITERS` while `{name}` is a
    // format placeholder - so the only way the file gets one rule
    // instead of two is for `[ ]` to score what `{ }` scores.
    assert_eq!(presentation_in("{ }"), 0);
    assert_eq!(presentation_in("{}"), 0);
    assert_eq!(presentation_in("{name}"), 0);
  }

  #[test]
  fn an_osc_escape_is_the_blind_spot_this_class_declares() {
    // Pinned rather than left in prose, because a declared gap that
    // nothing asserts is a gap nobody notices closing. `BLIND_SPOTS`
    // names this one with its live site,
    // crates/xi-search/src/render/common.rs:27, as a FALSE NEGATIVE: a
    // hand-typed escape in a consumer crate that scores zero because
    // the needle requires the CSI introducer `[` and OSC-8 opens with
    // `]`. Widening the needle is a new finding and therefore a new
    // allowlist entry, which is a hand edit with a bead; this test is
    // what makes that widening deliberate instead of accidental.
    assert_eq!(presentation_in("\\x1b]8;;{link}\\x1b\\\\"), 0);
    assert!(
      BLIND_SPOTS
        .iter()
        .any(|line| line.contains("an OSC escape")),
      "the gap is reported as well as asserted"
    );
  }
}
