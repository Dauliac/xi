//! The depth cap, measured on the bytes rather than on the type.
//!
//! `openspec/changes/xi-output-scheme-axis`'s central claim is that an
//! unknown ground is not a synonym for a dark one: it constrains colour
//! *depth* instead of picking a scheme. Every assertion below is about
//! what `sgr::inked` actually wrote, because the claim is about bytes on
//! a reader's terminal and a test that only asked `Ground::resolution`
//! would pass over a renderer that ignored it.
//!
//! The module is in `xi-design-component` and not beside the cascade
//! scenarios for the reason the crate split exists: `xi-design-semantic`
//! decides WHICH colour and may not write an escape byte, so the half of
//! the requirement that says "and no 24-bit or 256-colour sequence is
//! emitted" is only statable here.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Pen, Surface};
use xi_design_semantic::{
  Capabilities,
  ComponentToken,
  Environment,
  GlyphRole,
  Scheme,
};

/// The five hues, each reached through the glyph role that carries it.
///
/// Roles rather than component tokens because the glyph table is where
/// all five are assigned - `danger` and `in-flight` have no component
/// token at all - and because a role and its ink are decided in one
/// place, so a scenario naming a role cannot pick up the wrong ink.
const HUES: &[GlyphRole] = &[
  GlyphRole::OutcomeFailed,   // danger
  GlyphRole::NeedsAttention,  // warning
  GlyphRole::OutcomeOk,       // success
  GlyphRole::TransferPull,    // accent
  GlyphRole::OutcomeInFlight, // in-flight
];

/// The four recession levels, each reached through a component token.
const LEVELS: &[ComponentToken] = &[
  ComponentToken::AtTitleH1,   // ink-1, body text
  ComponentToken::AtName,      // ink-2
  ComponentToken::AtDur,       // ink-3
  ComponentToken::AtPathStore, // ink-4
];

/// A tty at the stated tier that declares nothing about its ground.
///
/// `xterm-256color` is Tier 1 and `xterm-ghostty` is Tier 3; neither
/// says which way round its background is, which is the ordinary case
/// and the one this change exists for.
fn unknown_ground(term: &str) -> Capabilities {
  Capabilities::detect(&Environment::tty(term))
}

/// A tty at Tier 3 that declares its ground outright.
fn declared_ground(theme: &str) -> Capabilities {
  Capabilities::detect(&Environment {
    xi_theme: Some(theme.to_owned()),
    ..Environment::tty("xterm-ghostty")
  })
}

/// What a pen writes for one role on one surface.
fn roled(capabilities: Capabilities, role: GlyphRole, text: &str) -> String {
  let mut out = String::new();
  Pen::new(&mut out, Surface::new(capabilities))
    .roled(role, text)
    .expect("a string writer does not fail");
  out
}

/// What a pen writes for one token on one surface.
fn inked(
  capabilities: Capabilities,
  token: ComponentToken,
  text: &str,
) -> String {
  let mut out = String::new();
  Pen::new(&mut out, Surface::new(capabilities))
    .inked(token, text)
    .expect("a string writer does not fail");
  out
}

/// Scenario: an unknown ground emits indexed colour.
///
/// The requirement's own words: "output MUST be restricted to the
/// 16-colour ANSI representation of each palette entry ... It MUST NOT
/// fall back to the dark scheme's 24-bit or 256-colour values."
///
/// Both halves are asserted. The second is the one a half-finished
/// implementation passes without: a renderer that wrote
/// `38;5;{ansi_16}` would select the right colour through a 256-colour
/// sequence, which is the byte this requirement forbids.
#[test]
fn an_unknown_ground_emits_a_sixteen_colour_index_and_nothing_wider() {
  let capabilities = unknown_ground("xterm-ghostty");
  assert!(
    !capabilities.ground().is_known(),
    "the fixture declares no ground, so the cascade must not know one"
  );

  let bytes = roled(capabilities, GlyphRole::OutcomeFailed, "failed");

  // THEN the emitted SGR selects a 16-colour ANSI index. 31 is the
  // foreground parameter for index 1, which is what the light half
  // resolves `danger` to and what the reader's own theme calls red.
  assert!(
    bytes.starts_with("\u{1b}[31m"),
    "danger did not arrive as a 16-colour index: {bytes:?}"
  );
  // AND no 24-bit or 256-colour sequence is emitted.
  assert!(
    !bytes.contains("38;5;"),
    "a 256-colour form survived: {bytes:?}"
  );
  assert!(
    !bytes.contains("38;2;"),
    "a 24-bit form survived: {bytes:?}"
  );
  assert!(bytes.ends_with("failed\u{1b}[0m"), "{bytes:?}");
}

/// Scenario: a recession level is left to the reader's foreground.
///
/// The requirement derived from the palette rather than from the
/// proposal, and the reason the cap is safe instead of harmful: the
/// light half resolves `ink-1` and `ink-2` both to index 0, which is
/// black, and the dark half resolves them to 15 and 7. Either set makes
/// body text invisible against one of the two grounds, so under an
/// unknown ground a level is emitted as no colour at all.
#[test]
fn a_recession_level_is_left_to_the_readers_own_foreground() {
  let capabilities = unknown_ground("xterm-ghostty");

  for token in LEVELS {
    let bytes = inked(capabilities, *token, "body");
    // THEN no SGR colour sequence is emitted for it
    assert!(
      !bytes.contains('\u{1b}'),
      "{token:?} carried an escape under an unknown ground, and an index for \
       a recession level is black on black or white on white: {bytes:?}"
    );
    // AND the text is still written
    assert_eq!(bytes, "body", "{token:?} lost its text with its ink");
  }
}

/// Scenario: a hue is still indexed under the same ground.
///
/// The other half of the scenario above, and the reason the cap is a
/// cap rather than a surrender: an index IS what the reader's theme
/// calls that colour, so a hue keeps one.
#[test]
fn a_hue_is_still_indexed_and_the_five_stay_five() {
  let capabilities = unknown_ground("xterm-ghostty");

  let mut seen = Vec::new();
  for role in HUES {
    let bytes = roled(capabilities, *role, "marker");
    let sequence = bytes
      .strip_suffix("marker\u{1b}[0m")
      .unwrap_or_else(|| panic!("{role:?} did not draw its text: {bytes:?}"));
    assert!(
      sequence.starts_with("\u{1b}[") && sequence.ends_with('m'),
      "{role:?} carries no colour at all under an unknown ground: {bytes:?}"
    );
    assert!(
      !sequence.contains("38;5;") && !sequence.contains("38;2;"),
      "{role:?} was emitted wider than the cap: {bytes:?}"
    );
    seen.push(sequence.to_owned());
  }

  // AND the hues remain distinct indices. The point of keeping them
  // indexed is that a reader can still tell failure from success, which
  // is false the moment two of them collapse onto one parameter.
  let mut distinct = seen.clone();
  distinct.sort_unstable();
  distinct.dedup();
  assert_eq!(
    distinct.len(),
    HUES.len(),
    "two hues collapsed onto one index under the cap: {seen:?}"
  );
}

/// Scenario: a known ground may emit full depth.
///
/// Asserted against the entry the light scheme resolves, which is also
/// the scenario "construction carries the resolved ground" - a surface
/// built from light capabilities that resolved ink through the dark
/// scheme would emit the dark entry's number here and pass every other
/// assertion in this file.
#[test]
fn a_known_ground_emits_the_entry_from_its_own_scheme_at_full_depth() {
  let light = declared_ground("light");
  let bytes = roled(light, GlyphRole::OutcomeFailed, "failed");

  let entry = GlyphRole::OutcomeFailed
    .intention()
    .ink(Scheme::Light)
    .ansi_256();
  assert_eq!(
    bytes,
    format!("\u{1b}[38;5;{entry}mfailed\u{1b}[0m"),
    "a declared light ground did not resolve through the light scheme"
  );

  // AND the dark ground resolves the other half, so the assertion above
  // is about which scheme was used rather than about one number.
  let dark = declared_ground("dark");
  let other = GlyphRole::OutcomeFailed
    .intention()
    .ink(Scheme::Dark)
    .ansi_256();
  assert_eq!(
    roled(dark, GlyphRole::OutcomeFailed, "failed"),
    format!("\u{1b}[38;5;{other}mfailed\u{1b}[0m")
  );
  assert_ne!(
    entry, other,
    "the two schemes resolve `danger` to the same number, so this scenario \
     cannot tell them apart and needs a different entry"
  );
}

/// Scenario: a recession level keeps its colour when the ground is known.
///
/// The complement of the level scenario above. Dropping the sequence is
/// the *cap's* answer, not the level's, and a renderer that had moved
/// the rule onto `Ink::is_hue` alone would leave body text uncoloured on
/// a terminal that said which way round it is.
#[test]
fn a_recession_level_keeps_its_ink_when_the_ground_is_known() {
  let bytes = inked(declared_ground("light"), ComponentToken::AtTitleH1, "t");
  let entry = ComponentToken::AtTitleH1
    .intention()
    .ink(Scheme::Light)
    .ansi_256();
  assert_eq!(bytes, format!("\u{1b}[38;5;{entry}mt\u{1b}[0m"));
}

/// Scenario: severity survives the depth reduction.
///
/// The scenario that says the cap is a loss of fidelity and not a loss
/// of meaning: with every escape byte stripped, a warning row and a
/// danger row still differ, because the glyph and the word carry the
/// severity and the colour only agrees with them.
#[test]
fn severity_survives_the_depth_reduction() {
  let capabilities = unknown_ground("xterm-ghostty");

  let mut warning = String::new();
  let mut pen = Pen::new(&mut warning, Surface::new(capabilities));
  pen.glyph(GlyphRole::NeedsAttention).expect("writes");
  pen
    .roled(GlyphRole::NeedsAttention, "warning")
    .expect("writes");
  drop(pen);

  let mut danger = String::new();
  let mut pen = Pen::new(&mut danger, Surface::new(capabilities));
  pen.glyph(GlyphRole::OutcomeFailed).expect("writes");
  pen
    .roled(GlyphRole::OutcomeFailed, "failed")
    .expect("writes");
  drop(pen);

  assert_ne!(
    stripped(&warning),
    stripped(&danger),
    "the two rows are the same text once the colour is removed, so the cap \
     took the distinction with it"
  );
}

/// Scenario: the tier and the depth each answer once.
///
/// Task 4.2's matrix, asserted rather than only written down in
/// `sgr::inked`'s documentation. Each row has exactly one answer and the
/// two gates compose: below Tier 1 the depth is never consulted, and at
/// Tier 1 and above the tier has no further opinion about which colour.
#[test]
fn the_tier_and_the_depth_each_answer_once() {
  // Tier 0, any ground: the text, no escape. The ground is declared
  // here on purpose - a tier that deferred to the depth would emit the
  // light entry's 256-colour form.
  let dumb = Capabilities::detect(&Environment {
    xi_theme: Some("light".to_owned()),
    ..Environment::tty("dumb")
  });
  assert_eq!(dumb.tier().number(), 0);
  assert_eq!(roled(dumb, GlyphRole::OutcomeFailed, "failed"), "failed");

  // Tier 1+ with colour suppressed, any ground: the text, no escape.
  let suppressed = Capabilities::detect(&Environment {
    no_color: true,
    xi_theme: Some("light".to_owned()),
    ..Environment::tty("xterm-ghostty")
  });
  assert!(suppressed.tier().number() >= 1);
  assert_eq!(
    roled(suppressed, GlyphRole::OutcomeFailed, "failed"),
    "failed"
  );

  // Tier 1 with a known ground: the 256-colour form from that scheme,
  // which is the lowest tier that permits SGR at all.
  let tier_one = Capabilities::detect(&Environment {
    xi_theme: Some("dark".to_owned()),
    ..Environment::tty("xterm-256color")
  });
  assert_eq!(tier_one.tier().number(), 1);
  assert!(
    roled(tier_one, GlyphRole::OutcomeFailed, "failed").contains("38;5;"),
    "a known ground at the lowest colour tier lost its depth"
  );

  // Tier 3 with an unknown ground: the 16-colour index, which is the
  // highest tier there is. A cap that the tier could outvote would emit
  // the wider form here.
  let tier_three = unknown_ground("xterm-ghostty");
  assert_eq!(tier_three.tier().number(), 3);
  let bytes = roled(tier_three, GlyphRole::OutcomeFailed, "failed");
  assert!(
    !bytes.contains("38;5;"),
    "the highest tier beat the cap: {bytes:?}"
  );
  assert!(bytes.starts_with("\u{1b}[31m"), "{bytes:?}");
}

/// `text` with every escape sequence removed.
fn stripped(text: &str) -> String {
  let mut out = String::new();
  let mut rest = text;
  while let Some(at) = rest.find('\u{1b}') {
    out.push_str(&rest[..at]);
    let tail = &rest[at..];
    let end = tail
      .find('m')
      .expect("every sequence this crate writes ends in `m`");
    rest = &tail[end + 1..];
  }
  out.push_str(rest);
  out
}
