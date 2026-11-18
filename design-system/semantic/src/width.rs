//! Width classification, counted in display columns.
//!
//! > "Wide and Fullwidth glyphs are two cells under every configuration,
//! > so a renderer MUST NOT emit one into an aligned surface. Ambiguous
//! > glyphs are permitted as one declared capability dependency, not as a
//! > per-glyph exception."
//!
//! Two decisions are worth stating, because both went against the easy
//! answer.
//!
//! **No `unicode-width`.** It is in the banned set, and the ban is not
//! squeamishness: this is the crate that *defines* how wide a character
//! is for xi, and a dependency that already decided would be deciding it
//! instead. The data lives in [`xi_design_primitive::width_table`], generated
//! rather than typed.
//!
//! **Ambiguous is one policy, not a list of exceptions.** A terminal
//! configured for double-width ambiguity doubles *every* box-drawing
//! character at once, so a per-glyph carve-out would have to be made for
//! all of them and would still be wrong for the next one. Instead
//! [`AmbiguousPolicy`] is a single declared capability, and when it says
//! two cells an aligned surface **retires itself**, exactly as it
//! already does for a terminal too narrow to hold it. That is the
//! retirement path the requirement asks for.

use xi_design_primitive::width_table::{AMBIGUOUS, FULLWIDTH, WIDE, ZERO};

/// How many terminal cells a character occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WidthClass {
  /// No cell of its own: a combining mark or a formatting character.
  Zero,
  /// One cell under every configuration.
  Narrow,
  /// One cell in a Western locale, two under an East Asian one.
  Ambiguous,
  /// Two cells under every configuration.
  Wide,
  /// Two cells, and a compatibility form of a narrow character.
  Fullwidth,
}

impl WidthClass {
  /// Is this class safe in a surface whose columns are aligned?
  ///
  /// `Ambiguous` is, under the declared policy; `Wide` and `Fullwidth`
  /// never are.
  #[must_use]
  pub const fn fits_an_aligned_surface(self) -> bool {
    matches!(self, Self::Zero | Self::Narrow | Self::Ambiguous)
  }

  /// How many cells, under a stated ambiguity policy.
  #[must_use]
  pub const fn columns(self, policy: AmbiguousPolicy) -> usize {
    match self {
      Self::Zero => 0,
      Self::Narrow => 1,
      Self::Ambiguous => {
        match policy {
          AmbiguousPolicy::OneCell => 1,
          AmbiguousPolicy::TwoCells => 2,
        }
      },
      Self::Wide | Self::Fullwidth => 2,
    }
  }
}

/// The one declared capability dependency this crate takes on the
/// terminal's configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AmbiguousPolicy {
  /// The ordinary case: ambiguous characters are one cell.
  #[default]
  OneCell,
  /// An East Asian locale, where every box-drawing character doubles at
  /// once. Aligned surfaces retire under this policy.
  TwoCells,
}

/// Classify one character.
///
/// `char` and not grapheme cluster, stated rather than assumed: a
/// cluster's width is the width of its base character plus zero for each
/// combining mark, which is exactly what summing over `char` gives,
/// because every combining mark classifies [`WidthClass::Zero`].
#[must_use]
pub const fn classify(ch: char) -> WidthClass {
  let cp = ch as u32;
  // The common case first, and exactly: printable ASCII is one cell and
  // everything xi prints is mostly this.
  if cp >= 0x20 && cp < 0x7F {
    return WidthClass::Narrow;
  }
  // A control character occupies no column. It should not reach an
  // aligned surface at all, and `AlignedSurface` refuses it separately;
  // counting it as one cell here would be a second wrong answer.
  if cp < 0x20 || cp == 0x7F {
    return WidthClass::Zero;
  }
  if in_table(ZERO, cp) {
    return WidthClass::Zero;
  }
  if in_table(FULLWIDTH, cp) {
    return WidthClass::Fullwidth;
  }
  if in_table(WIDE, cp) {
    return WidthClass::Wide;
  }
  if in_table(AMBIGUOUS, cp) {
    return WidthClass::Ambiguous;
  }
  WidthClass::Narrow
}

/// Bisection over a sorted, non-overlapping range table.
const fn in_table(table: &[(u32, u32)], cp: u32) -> bool {
  let (mut lo, mut hi) = (0_usize, table.len());
  while lo < hi {
    let mid = lo + (hi - lo) / 2;
    let (start, end) = table[mid];
    if cp < start {
      hi = mid;
    } else if cp > end {
      lo = mid + 1;
    } else {
      return true;
    }
  }
  false
}

/// How many display columns `text` occupies.
///
/// > "Width is counted in display columns, never bytes or codepoints."
///
/// For *content*, on its way into a layout, which is why
/// [`AlignedSurface`] refuses an escape byte rather than measuring one.
/// A row a renderer has already styled is a different measure and is
/// deliberately not this crate's: every byte of an SGR sequence but the
/// `ESC` is printable ASCII, so this function counts a coloured glyph as
/// fourteen cells. Recognising the sequence means knowing how
/// `xi-design-component` spells a colour, which is the renderer knowledge
/// `no_source_line_carries_an_escape_sequence` keeps out of here. It
/// lives in `xi_live::csi`, beside the escape vocabulary it is about.
#[must_use]
pub fn columns(text: &str, policy: AmbiguousPolicy) -> usize {
  text.chars().map(|ch| classify(ch).columns(policy)).sum()
}

/// Why an aligned surface refused content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
  /// A character that is two cells under every configuration.
  TwoCellCharacter {
    /// The offending character.
    found: char,
    /// What it classified as.
    class: WidthClass,
  },
  /// A control character, which occupies no column and therefore
  /// cannot be aligned around. A newline or a tab inside a row is a
  /// layout defect, and an escape byte is a renderer that reached into
  /// the token layer.
  ControlCharacter {
    /// The offending character.
    found: char,
  },
  /// The terminal doubles ambiguous characters, so every box-drawing
  /// character in the surface doubles at once and no per-glyph fix
  /// exists.
  AmbiguityDoubles,
}

impl core::fmt::Display for Refusal {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::TwoCellCharacter { found, class } => {
        write!(
          f,
          "U+{:04X} is {class:?}: two cells under every configuration, which \
           breaks a surface that aligns by counting columns",
          u32::from(*found)
        )
      },
      Self::ControlCharacter { found } => {
        write!(
          f,
          "U+{:04X} is a control character: it occupies no column, so a \
           surface that aligns by counting columns cannot place it",
          u32::from(*found)
        )
      },
      Self::AmbiguityDoubles => {
        f.write_str(
          "the terminal doubles ambiguous characters, so this surface retires \
           rather than misaligning every row at once",
        )
      },
    }
  }
}

impl core::error::Error for Refusal {}

/// A surface whose columns line up, and which therefore gets to refuse
/// content it cannot align.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignedSurface {
  policy: AmbiguousPolicy,
}

impl AlignedSurface {
  /// A surface under a stated ambiguity policy.
  #[must_use]
  pub const fn under(policy: AmbiguousPolicy) -> Self {
    Self { policy }
  }

  /// Measure `text`, or refuse it.
  ///
  /// # Errors
  ///
  /// [`Refusal::AmbiguityDoubles`] when the declared policy says
  /// ambiguous characters are two cells, because then the surface cannot
  /// be aligned at all and retiring is the correct answer;
  /// [`Refusal::TwoCellCharacter`] when the text carries a `Wide` or
  /// `Fullwidth` character, which is two cells under every
  /// configuration; [`Refusal::ControlCharacter`] when it carries a
  /// control character, which is zero cells and so cannot be aligned
  /// around either.
  pub fn admit(self, text: &str) -> Result<usize, Refusal> {
    if self.policy == AmbiguousPolicy::TwoCells
      && text.chars().any(|ch| classify(ch) == WidthClass::Ambiguous)
    {
      return Err(Refusal::AmbiguityDoubles);
    }
    for ch in text.chars() {
      if ch.is_control() {
        return Err(Refusal::ControlCharacter { found: ch });
      }
      let class = classify(ch);
      if !class.fits_an_aligned_surface() {
        return Err(Refusal::TwoCellCharacter { found: ch, class });
      }
    }
    Ok(columns(text, self.policy))
  }
}

impl Default for AlignedSurface {
  fn default() -> Self {
    Self::under(AmbiguousPolicy::OneCell)
  }
}

#[cfg(test)]
#[expect(
  clippy::expect_used,
  reason = "a test asserting a refusal must be allowed to insist on one"
)]
mod tests {
  use super::*;

  #[test]
  fn ascii_is_one_cell_each() {
    assert_eq!(columns("xi build", AmbiguousPolicy::OneCell), 8);
  }

  #[test]
  fn a_combining_mark_adds_no_column() {
    // "e" followed by U+0301 COMBINING ACUTE ACCENT is one cell.
    assert_eq!(columns("e\u{301}", AmbiguousPolicy::OneCell), 1);
  }

  #[test]
  fn an_aligned_surface_refuses_two_cells() {
    let surface = AlignedSurface::default();
    let refusal = surface.admit("\u{4E00}").expect_err("CJK is two cells");
    assert!(matches!(refusal, Refusal::TwoCellCharacter { .. }));
  }

  #[test]
  fn an_aligned_surface_refuses_a_control_character() {
    // Zero cells is not "harmless": a newline inside a row ends the row
    // and a tab moves to a stop the surface did not count, so both
    // misalign everything after them while measuring as nothing.
    let surface = AlignedSurface::default();
    assert_eq!(
      surface.admit("one\ttwo"),
      Err(Refusal::ControlCharacter { found: '\t' })
    );
    assert_eq!(
      surface.admit("row\n"),
      Err(Refusal::ControlCharacter { found: '\n' })
    );
  }

  #[test]
  fn ambiguity_retires_the_surface_rather_than_excepting_a_glyph() {
    let surface = AlignedSurface::under(AmbiguousPolicy::TwoCells);
    // U+2500 BOX DRAWINGS LIGHT HORIZONTAL, the rule glyph.
    assert_eq!(
      surface.admit("\u{2500}\u{2500}"),
      Err(Refusal::AmbiguityDoubles)
    );
    // And under the ordinary policy the same text is simply two cells.
    assert_eq!(AlignedSurface::default().admit("\u{2500}\u{2500}"), Ok(2));
  }
}
