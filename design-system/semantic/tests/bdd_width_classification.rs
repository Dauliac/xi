//! Task 4.5: width classification, and the one declared capability
//! dependency.
//!
//! > "Wide and Fullwidth glyphs are two cells under every configuration,
//! > so a renderer MUST NOT emit one into an aligned surface. Ambiguous
//! > glyphs are permitted as one declared capability dependency, not as a
//! > per-glyph exception."
//!
//! The decision this file is really testing is the one about
//! `unicode-width`. It is banned, so the data lives in
//! `src/width_table.rs`, generated from Unicode rather than typed; and
//! the table covers the whole range rather than the glyph vocabulary,
//! because an aligned surface holds derivation names, flake inputs, nix
//! error text and paths, all of which are operator data and may hold
//! anything at all. A classifier that called every unknown character
//! Narrow would misalign exactly the surfaces that matter.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use xi_design_semantic::{
  AlignedSurface,
  AmbiguousPolicy,
  Refusal,
  UNICODE_VERSION,
  WidthClass,
  classify,
  columns,
};

/// Scenario: measure is counted in display columns.
#[test]
fn width_is_counted_in_columns_not_bytes_or_codepoints() {
  // GIVEN content containing a two-cell glyph and a combining mark
  let wide = "\u{4E00}";
  let combining = "e\u{301}";

  // WHEN the measure is applied
  // THEN width is counted in display columns
  assert_eq!(wide.len(), 3, "three bytes");
  assert_eq!(wide.chars().count(), 1, "one codepoint");
  assert_eq!(columns(wide, AmbiguousPolicy::OneCell), 2, "two columns");

  assert_eq!(combining.chars().count(), 2, "two codepoints");
  assert_eq!(
    columns(combining, AmbiguousPolicy::OneCell),
    1,
    "one column"
  );
}

/// Scenario: no Wide or Fullwidth glyph in an aligned surface.
#[test]
fn an_aligned_surface_refuses_a_two_cell_character() {
  let surface = AlignedSurface::default();
  for text in ["\u{4E00}", "\u{FF21}", "\u{1F600}", "ok \u{3042} no"] {
    let refusal = surface
      .admit(text)
      .expect_err("a two-cell character must be refused");
    assert!(
      matches!(refusal, Refusal::TwoCellCharacter { .. }),
      "{text:?} produced {refusal:?}"
    );
  }
}

/// Scenario: a character that occupies no column cannot be aligned
/// around either.
///
/// The width rule is usually read as "nothing two cells wide", but zero
/// is the other way the count can lie: a tab jumps to a stop the surface
/// never counted and a newline ends the row, while both measure as
/// nothing. `classify` reports them honestly as zero columns, so the
/// refusal has to live in the surface rather than in the classifier.
#[test]
fn an_aligned_surface_refuses_a_zero_cell_character() {
  // GIVEN content carrying a control character
  let surface = AlignedSurface::default();

  // WHEN the surface is asked to admit it
  // THEN it is refused, naming the character
  assert_eq!(
    surface.admit("label\tvalue"),
    Err(Refusal::ControlCharacter { found: '\t' })
  );

  // AND the classifier still answers zero, because that is the truth
  // about the character and the refusal is a decision about the surface
  assert_eq!(classify('\t'), WidthClass::Zero);
  assert_eq!(columns("label\tvalue", AmbiguousPolicy::OneCell), 10);
}

/// Scenario: ambiguous doubling is handled by retirement, not exception.
///
/// "Because in that mode every box-drawing character doubles at once."
/// That sentence is why this is a policy and not a list: there is no
/// glyph to make an exception for, there is a configuration under which
/// the whole surface is wrong.
#[test]
fn ambiguity_retires_the_surface_rather_than_excepting_a_glyph() {
  // GIVEN a terminal configured for double-width ambiguity
  let surface = AlignedSurface::under(AmbiguousPolicy::TwoCells);

  // WHEN an aligned surface would be rendered
  // THEN the surface retires itself, exactly as it already does for a
  // terminal too narrow to hold it
  assert_eq!(
    surface.admit("\u{2500}\u{2500}\u{2500}"),
    Err(Refusal::AmbiguityDoubles)
  );
  assert_eq!(
    surface.admit("\u{2514}\u{2500} child"),
    Err(Refusal::AmbiguityDoubles)
  );

  // AND under the ordinary policy the same content is simply measured
  let ordinary = AlignedSurface::default();
  assert_eq!(ordinary.admit("\u{2500}\u{2500}\u{2500}"), Ok(3));
}

/// Scenario: the policy is one declared capability, not a per-glyph
/// carve-out.
///
/// Stated as a test over the ambiguous characters the glyph vocabulary
/// actually uses: every one of them answers the policy the same way, so
/// there is no glyph for which someone could argue a special case.
#[test]
fn every_ambiguous_character_answers_one_policy() {
  let vocabulary = [
    '\u{25B2}', '\u{25CF}', '\u{2192}', '\u{2026}', '\u{2500}', '\u{2514}',
    '\u{2014}', '\u{00B7}',
  ];
  for ch in vocabulary {
    assert_eq!(
      classify(ch),
      WidthClass::Ambiguous,
      "U+{:04X}",
      u32::from(ch)
    );
    assert_eq!(classify(ch).columns(AmbiguousPolicy::OneCell), 1);
    assert_eq!(classify(ch).columns(AmbiguousPolicy::TwoCells), 2);
  }
}

/// Scenario: the generated table did not regress.
///
/// The retirement path for `src/width_table.rs` is a regenerator rather
/// than a patch, which means the failure mode worth guarding is a bad
/// regeneration landing quietly. These are the classifications the glyph
/// vocabulary and xi's own output actually depend on, pinned by hand.
#[test]
fn the_pinned_classifications_hold() {
  let cases = [
    (' ', WidthClass::Narrow),
    ('x', WidthClass::Narrow),
    ('~', WidthClass::Narrow),
    ('\u{2713}', WidthClass::Narrow),
    ('\u{2717}', WidthClass::Narrow),
    ('\u{27F3}', WidthClass::Narrow),
    ('\u{25B2}', WidthClass::Ambiguous),
    ('\u{2500}', WidthClass::Ambiguous),
    ('\u{00B7}', WidthClass::Ambiguous),
    ('\u{0301}', WidthClass::Zero),
    ('\u{200B}', WidthClass::Zero),
    ('\u{4E00}', WidthClass::Wide),
    ('\u{3042}', WidthClass::Wide),
    ('\u{1F600}', WidthClass::Wide),
    ('\u{FF21}', WidthClass::Fullwidth),
  ];
  for (ch, expected) in cases {
    assert_eq!(
      classify(ch),
      expected,
      "U+{:04X} under Unicode {UNICODE_VERSION}",
      u32::from(ch)
    );
  }
}

/// Scenario: a control character occupies no column.
///
/// It should not reach an aligned surface at all, and counting it as one
/// cell would be a second wrong answer layered on the first. `Zero` is
/// the honest classification; refusing it is a separate job.
#[test]
fn a_control_character_is_zero_columns() {
  assert_eq!(classify('\u{0}'), WidthClass::Zero);
  assert_eq!(classify('\u{7F}'), WidthClass::Zero);
  assert_eq!(columns("a\u{7}b", AmbiguousPolicy::OneCell), 2);
}

/// Scenario: the common case is exact and cheap.
///
/// Printable ASCII is one cell, which is almost all of xi's output, and
/// the classifier answers it without touching a table at all.
#[test]
fn printable_ascii_is_one_cell_each() {
  for cp in 0x20_u32..0x7F {
    let ch = char::from_u32(cp).expect("ASCII is a character");
    assert_eq!(classify(ch), WidthClass::Narrow, "U+{cp:04X}");
  }
  assert_eq!(
    columns("xi deploy --scope system", AmbiguousPolicy::OneCell),
    24
  );
}

/// Scenario: the table does not stop at the BMP.
///
/// A generator that walked only the Basic Multilingual Plane leaves
/// 131 217 code points Unicode marks `A` classified as Narrow, and the
/// two supplementary Private Use planes are 131 068 of them. That is
/// where Nerd Fonts v3 puts its icons, so it is exactly the content a
/// prompt-decorated log line or a styled path carries - operator data,
/// which `width_table`'s own preamble gives as the reason the whole
/// range is carried rather than the glyph vocabulary.
///
/// Under `AmbiguousPolicy::OneCell` nothing is visible: Ambiguous and
/// Narrow both count one. Under `TwoCells` the surface counted every
/// one of them one cell short and admitted content it exists to refuse.
#[test]
fn the_ambiguity_table_covers_the_supplementary_planes() {
  // GIVEN code points above the BMP that Unicode gives East Asian
  // Width `A`: supplementary PUA, at both ends of both planes, and the
  // enclosed alphanumerics
  for cp in [
    0x000F_0000_u32,
    0x000F_0001,
    0x000F_FFFD,
    0x0010_0000,
    0x0010_FFFD,
    0x1F100,
    0x1F12D,
    0x1F169,
    0x1F1AC,
  ] {
    let ch = char::from_u32(cp).expect("a scalar value");

    // THEN they are ambiguous, not narrow
    assert_eq!(
      classify(ch),
      WidthClass::Ambiguous,
      "U+{cp:04X} is East Asian Width A"
    );

    // AND a surface configured for double-width ambiguity refuses
    // them, rather than counting them one cell and aligning wrongly
    assert_eq!(
      AlignedSurface::under(AmbiguousPolicy::TwoCells).admit(&ch.to_string()),
      Err(Refusal::AmbiguityDoubles)
    );
    assert_eq!(classify(ch).columns(AmbiguousPolicy::TwoCells), 2);
    assert_eq!(classify(ch).columns(AmbiguousPolicy::OneCell), 1);
  }

  // AND the gap really was a plane boundary rather than a decision: the
  // BMP private use area was already carried, and so were ZERO's own
  // supplementary ranges.
  assert_eq!(classify('\u{E000}'), WidthClass::Ambiguous);
  assert_eq!(classify('\u{F8FF}'), WidthClass::Ambiguous);
  assert_eq!(classify('\u{E0100}'), WidthClass::Zero);
}

/// Scenario: the classifier is total.
///
/// The lookup bisects four sorted range tables. An unsorted or
/// overlapping table would answer some inputs wrongly and others
/// correctly, which is the kind of bug a spot check survives, so this
/// walks the whole scalar range rather than a sample: the width of a
/// column is not a place to be approximately right.
///
/// A sweep and not a property test on purpose - the space is finite and
/// small enough to exhaust, and an exhaustive answer is worth more than
/// a sampled one plus a dependency.
#[test]
fn the_classifier_answers_every_scalar_value() {
  let mut counts = [0_u32; 5];
  for cp in 0_u32..=0x0010_FFFF {
    let Some(ch) = char::from_u32(cp) else {
      continue;
    };
    counts[match classify(ch) {
      WidthClass::Zero => 0,
      WidthClass::Narrow => 1,
      WidthClass::Ambiguous => 2,
      WidthClass::Wide => 3,
      WidthClass::Fullwidth => 4,
    }] += 1;
  }
  // Every class is populated, which is the cheap proof that no table was
  // dropped or emptied by a regeneration.
  for (index, count) in counts.iter().enumerate() {
    assert!(*count > 0, "class {index} has no members at all");
  }
  // And the two-cell classes are a small minority of the range, which is
  // the cheap proof that no table was widened by one.
  let two_cell = counts[3] + counts[4];
  assert!(
    two_cell > 100_000 && two_cell < 300_000,
    "the Wide and Fullwidth tables cover {two_cell} scalar values, which is \
     not the shape of the Unicode {UNICODE_VERSION} data"
  );
}
