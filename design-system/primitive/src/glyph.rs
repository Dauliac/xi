//! The glyph vocabulary, as one table.
//!
//! Task 14.5 of `openspec/changes/xi-output-design-system/tasks.md`:
//! "replace the glyph-literal lines with named constants resolved from one
//! table, so the glyph vocabulary is governed by `audit_glyph_table.py`'s
//! Rust counterpart rather than by whoever typed the character."
//!
//! `lab/nix-error-dx/design/audit_glyph_table.py` is the reference this
//! replaces. It compares the glyphs a page prints against the glyphs the
//! page documents and fails on either gap, because those are two different
//! completeness claims: a page can print a glyph the checker knows and the
//! reader has never been told about. The Rust counterpart is
//! `crates/xi-core/tests/bdd_glyph_table.rs`, which asks the same two
//! questions of the workspace's own sources.
//!
//! # The rules this table exists to make checkable
//!
//! From `openspec/changes/xi-output-design-system/specs/xi-output-tokens/spec.
//! md`:
//!
//! * **One glyph carries one meaning.** A glyph may not serve two unrelated
//!   purposes, "because a checker cannot verify a glyph's intention while the
//!   glyph is overloaded". So a row is keyed by what the glyph *means*, never
//!   by what it looks like: the check mark is [`OUTCOME_OK`], not `CHECK_MARK`.
//!   A name that describes the shape invites a second, unrelated use of the
//!   same shape, and then there is nothing left to check.
//! * **Complete in both directions.** "A glyph with no entry and an entry no
//!   surface prints are both errors." Both directions are tests, not review
//!   opinions.
//! * **No Wide or Fullwidth glyph in an aligned surface.** Those are two cells
//!   under every configuration, so alignment computed in characters is wrong by
//!   one per glyph. [`Width`] is recorded per row and the table is asserted
//!   free of them.
//!
//! # What this table does not carry
//!
//! No ink. A glyph and its ink always agree, per the same spec, but task
//! 14.2 is busy *removing* every colour decision in the workspace and
//! `xi-design-semantic` (task 4.4) is where the pairing lands. A colour field
//! here would be a second, competing palette that 14.2 would then have to come
//! back and delete.
//!
//! # Using it
//!
//! Name the constant, never the character:
//!
//! ```
//! use xi_design_primitive::glyph::{OUTCOME_OK, TRANSITION};
//!
//! let line = format!("{OUTCOME_OK} sources {TRANSITION} working");
//! assert!(line.starts_with(OUTCOME_OK));
//! ```
//!
//! Every constant below is resolved out of [`TABLE`] by [`text_of`], a
//! `const fn`, so a constant naming a row that does not exist fails to
//! compile rather than printing a placeholder. There is one table, and the
//! constants are a view of it.

/// East Asian Width class, which is what decides how many terminal cells
/// a glyph occupies.
///
/// Only the four classes this workspace's vocabulary actually falls into
/// are modelled. `Halfwidth` and `Neutral` collapse into [`Width::Narrow`]:
/// both are one cell everywhere, and the distinction buys an aligned
/// surface nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Width {
  /// One cell under every configuration.
  Narrow,
  /// One cell in a Western locale, two under an East Asian one. Permitted
  /// as a single declared capability dependency rather than per glyph;
  /// see this module's own `open questions` in the task notes.
  Ambiguous,
  /// Two cells under every configuration. Forbidden in an aligned
  /// surface.
  Wide,
  /// Two cells under every configuration, and a compatibility form of a
  /// narrow character. Forbidden in an aligned surface.
  Fullwidth,
}

impl Width {
  /// Is this class safe to put in a surface whose columns are aligned by
  /// counting characters?
  #[must_use]
  pub const fn fits_an_aligned_surface(self) -> bool {
    matches!(self, Self::Narrow | Self::Ambiguous)
  }
}

/// One row: a meaning, the characters that carry it, and how wide they
/// are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
  /// The row key, in kebab-case, naming the *meaning*.
  ///
  /// Also the name of the public constant: `outcome-ok` is
  /// [`OUTCOME_OK`]. The mapping is mechanical so the checker can go from
  /// a row to the identifier a surface would have to mention, with no
  /// second list to keep in step.
  pub name:    &'static str,
  /// What gets printed.
  pub text:    &'static str,
  /// One sentence a reader can look the glyph up by. This is the
  /// "documented" half of `audit_glyph_table.py`'s question.
  pub meaning: &'static str,
  /// Cell width class.
  pub width:   Width,
}

/// The vocabulary. One row per meaning, and the only place a glyph
/// character is written down.
///
/// Rows are grouped the way the tokens spec groups them - state, then
/// direction, then structure, then delta - because `audit_glyph_table.py`
/// learned the hard way that reading only the first group reports
/// twenty-seven gaps that were already documented.
pub const TABLE: &[Glyph] = &[
  // -- state ---------------------------------------------------------
  Glyph {
    name:    "outcome-ok",
    text:    "✓",
    meaning: "the step finished as it was asked to",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "outcome-failed",
    text:    "✗",
    meaning: "the step did not finish, and the run has an error to report",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "outcome-in-flight",
    text:    "⟳",
    meaning: "work is still running and no outcome is known yet",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "needs-attention",
    text:    "▲",
    meaning: "the run continued, and the operator has to look at this",
    width:   Width::Ambiguous,
  },
  Glyph {
    name:    "state-stated",
    text:    "●",
    meaning: "a state reported with no verdict attached to it",
    width:   Width::Ambiguous,
  },
  // -- direction -----------------------------------------------------
  Glyph {
    name:    "transition",
    text:    "→",
    meaning: "the left-hand side became the right-hand side",
    width:   Width::Ambiguous,
  },
  // -- structure -----------------------------------------------------
  Glyph {
    name:    "elision",
    text:    "…",
    meaning: "content was dropped here to fit the available width",
    width:   Width::Ambiguous,
  },
  Glyph {
    name:    "rule",
    text:    "─",
    meaning: "one cell of a horizontal rule separating two blocks",
    width:   Width::Ambiguous,
  },
  Glyph {
    name:    "tree-last-child",
    text:    "└",
    meaning: "the final child of a tree node, closing its branch",
    width:   Width::Ambiguous,
  },
  Glyph {
    name:    "aside",
    text:    "—",
    meaning: "an aside inside one line of prose, set off from the clause \
              before it",
    width:   Width::Ambiguous,
  },
  Glyph {
    name:    "field-separator",
    text:    "·",
    meaning: "separates two fields packed into one line",
    width:   Width::Ambiguous,
  },
  // -- delta ---------------------------------------------------------
  //
  // ASCII, and in the table anyway: the vocabulary is the set of glyphs
  // that carry a meaning, not the set that happens to be non-ASCII. A
  // delta marker chosen at a call site is the same defect as an ink
  // chosen at a call site, whichever code point it lands on.
  Glyph {
    name:    "delta-added",
    text:    "+",
    meaning: "present on this side and absent on the other",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "delta-removed",
    text:    "-",
    meaning: "absent on this side and present on the other",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "delta-changed",
    text:    "~",
    meaning: "present on both sides, and different",
    width:   Width::Narrow,
  },
  // -- the five that had no row ---------------------------------------
  //
  // Task 3.3. `xi-tokens` bound each of these an intention and then had
  // to declare, in a constant named `AWAITING_A_ROW`, that `xi-core` had
  // no character for it. A renderer still has to print something, so
  // `xi-ui` invented one and the two tables drifted by construction.
  //
  // The constant existed because `xi-core` was a CONSUMER and this table
  // lived there, so a renderer could not reach it and a consumer had no
  // reason to grow it. Neither is true now: the table is a tier below
  // both. So the five get rows, and `AWAITING_A_ROW` is deleted rather
  // than emptied, because an empty exception list is an invitation.
  //
  // The characters are the ones `xi-ui/src/glyphs.rs` was already
  // printing. Adopting them rather than choosing afresh keeps this a
  // move: no surface changes a byte today, and any repaint is section 4
  // or 6 arriving on purpose.
  Glyph {
    name:    "work-waiting",
    text:    "⏸",
    meaning: "work that has not started, and is not blocked",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "delta-faster",
    text:    "▼",
    meaning: "faster than its usual, by a measured amount",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "transfer-pull",
    text:    "↓",
    meaning: "bytes arriving from somewhere else",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "transfer-push",
    text:    "↑",
    meaning: "bytes leaving for somewhere else",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "elision-column",
    text:    "⋮",
    meaning: "rows omitted, in a column rather than in a line",
    width:   Width::Narrow,
  },
  // -- the label delimiters -------------------------------------------
  //
  // A chevron and not a bracket, and the reason is the one this tier
  // exists for. A bracket is the commonest character in a terminal:
  // `[default]` competes with TOML table headers, Nix list syntax, IPv6
  // hosts and clap's own usage strings, and the `formatting-outside-
  // layers` gate had to be narrowed twice to stop counting all of them.
  // A chevron is this project's and nothing else's, which is what lets
  // a reader learn it once.
  //
  // They are rows rather than constants in the molecule because they
  // are CHARACTERS, and this tier is where characters live. The
  // semantic tier's own test refuses any non-ASCII byte in its source,
  // which is what caught them being declared there first.
  Glyph {
    name:    "label-open",
    text:    "❮",
    meaning: "the character that opens a delimited label",
    width:   Width::Narrow,
  },
  Glyph {
    name:    "label-close",
    text:    "❯",
    meaning: "the character that closes a delimited label",
    width:   Width::Narrow,
  },
];

/// The step finished as it was asked to.
pub const OUTCOME_OK: &str = text_of("outcome-ok");
/// The step did not finish.
pub const OUTCOME_FAILED: &str = text_of("outcome-failed");
/// Work is still running and no outcome is known yet.
pub const OUTCOME_IN_FLIGHT: &str = text_of("outcome-in-flight");
/// The run continued, and the operator has to look at this.
pub const NEEDS_ATTENTION: &str = text_of("needs-attention");
/// A state reported with no verdict attached to it.
pub const STATE_STATED: &str = text_of("state-stated");
/// The left-hand side became the right-hand side.
pub const TRANSITION: &str = text_of("transition");
/// Content was dropped here to fit the available width.
pub const ELISION: &str = text_of("elision");
/// One cell of a horizontal rule separating two blocks.
pub const RULE: &str = text_of("rule");
/// The final child of a tree node.
pub const TREE_LAST_CHILD: &str = text_of("tree-last-child");
/// An aside inside one line of prose.
pub const ASIDE: &str = text_of("aside");
/// Separates two fields packed into one line.
pub const FIELD_SEPARATOR: &str = text_of("field-separator");
/// Present on this side and absent on the other.
pub const DELTA_ADDED: &str = text_of("delta-added");
/// Absent on this side and present on the other.
pub const DELTA_REMOVED: &str = text_of("delta-removed");
/// Present on both sides, and different.
pub const DELTA_CHANGED: &str = text_of("delta-changed");

/// The text of the row named `name`, resolved at compile time.
///
/// # Panics
///
/// At **compile time**, when `name` has no row in [`TABLE`]. That is the
/// point: a constant is a view of the table, so a name the table does not
/// know must not survive into a binary as a placeholder character.
#[must_use]
#[expect(
  clippy::panic,
  reason = "a name with no row must fail the compile, not the run: this is \
            only ever called from a `const` initialiser"
)]
pub const fn text_of(name: &str) -> &'static str {
  let mut index = 0;
  while index < TABLE.len() {
    if same(TABLE[index].name, name) {
      return TABLE[index].text;
    }
    index += 1;
  }
  panic!("glyph::text_of: no row in TABLE carries this name");
}

/// The row named `name`, or `None`.
#[must_use]
pub fn row(name: &str) -> Option<&'static Glyph> {
  TABLE.iter().find(|entry| entry.name == name)
}

/// The row whose text is exactly `text`, or `None`.
///
/// The reverse direction of the reader's question: given a character met
/// in output, which meaning was it carrying?
#[must_use]
pub fn row_for_text(text: &str) -> Option<&'static Glyph> {
  TABLE.iter().find(|entry| entry.text == text)
}

/// The public constant identifier a row's name maps to: `outcome-ok`
/// becomes `OUTCOME_OK`.
///
/// Mechanical on purpose. The checker needs to go from a row to the
/// identifier a surface has to mention, and a second hand-written list
/// mapping one to the other is a third thing to keep in step.
#[must_use]
pub fn constant_ident(name: &str) -> String {
  name.to_uppercase().replace('-', "_")
}

/// Compile-time string equality.
const fn same(left: &str, right: &str) -> bool {
  let (left, right) = (left.as_bytes(), right.as_bytes());
  if left.len() != right.len() {
    return false;
  }
  let mut index = 0;
  while index < left.len() {
    if left[index] != right[index] {
      return false;
    }
    index += 1;
  }
  true
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_constant_resolves_to_its_row() {
    assert_eq!(OUTCOME_OK, "✓");
    assert_eq!(row("outcome-ok").map(|g| g.text), Some(OUTCOME_OK));
    assert_eq!(row_for_text(OUTCOME_OK).map(|g| g.name), Some("outcome-ok"));
  }

  #[test]
  fn one_glyph_carries_one_meaning() {
    for (index, entry) in TABLE.iter().enumerate() {
      for other in &TABLE[index + 1..] {
        assert_ne!(
          entry.text, other.text,
          "{} and {} share one glyph; a checker cannot verify an overloaded \
           glyph's intention",
          entry.name, other.name
        );
        assert_ne!(entry.name, other.name, "duplicate row key");
      }
    }
  }

  #[test]
  fn no_row_is_wide_or_fullwidth() {
    for entry in TABLE {
      assert!(
        entry.width.fits_an_aligned_surface(),
        "{} is {:?}: two cells under every configuration, which breaks every \
         surface that aligns by counting characters",
        entry.name,
        entry.width
      );
    }
  }

  #[test]
  fn a_row_key_is_a_meaning_not_a_shape() {
    // Not a proof, a tripwire: the shapes this vocabulary actually
    // contains, so a future row cannot be keyed by one of them.
    const SHAPES: &[&str] = &[
      "check", "cross", "tick", "ballot", "circle", "triangle", "arrow",
      "dash", "dot", "ellipsis", "box", "corner", "plus", "minus", "tilde",
    ];
    for entry in TABLE {
      for shape in SHAPES {
        assert!(
          !entry.name.contains(shape),
          "row {} is keyed by its shape ({shape}); key it by what it means",
          entry.name
        );
      }
    }
  }

  #[test]
  fn constant_ident_is_mechanical() {
    assert_eq!(constant_ident("outcome-in-flight"), "OUTCOME_IN_FLIGHT");
    assert_eq!(constant_ident("rule"), "RULE");
  }
}
