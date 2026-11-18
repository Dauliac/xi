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
  if literal.contains("\\x1b[") || literal.contains("\\u{1b}") {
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
    // Not an empty pair: `[]` carries nothing. A placeholder still
    // counts, because `[{section}]` is a decision about brackets and
    // position even when the word is interpolated.
    if !body.is_empty() && !body.contains(*close) {
      count += 1;
    }
  }

  count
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
      let count: usize = lines
        .iter()
        .zip(&test)
        .filter(|(_, in_test)| !**in_test)
        .map(|(view, _)| presentation_in(&view.literal))
        .sum();
      if count == 0 {
        continue;
      }

      findings.push(Finding {
        class: CLASS,
        key: rel.clone(),
        origin: rel,
        detail: format!(
          "{count} presentation byte(s) in string literals; a delimiter, a \
           glyph or an ink is a component's decision, not a call site's"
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
  }

  #[test]
  fn ordinary_prose_is_not_presentation() {
    assert_eq!(presentation_in("Yet another nix cli helper"), 0);
    assert_eq!(presentation_in("could not read {path}"), 0);
  }

  #[test]
  fn an_empty_bracket_pair_carries_no_label() {
    assert_eq!(presentation_in("[]"), 0);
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
  fn a_bracketed_placeholder_is_still_a_label() {
    // The brackets AND the position are decisions, so interpolating the
    // word does not make it the call site's to spell.
    assert_eq!(presentation_in("[{section}]"), 1);
  }
}
