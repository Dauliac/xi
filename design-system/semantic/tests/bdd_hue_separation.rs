//! Bead xi-t1kr: two meanings that must be told apart, pinned to the
//! measurement that says they can be.
//!
//! `accent` and `success` resolved to colours 0.7 CIEDE2000 apart under a
//! tritanopia simulation. A reader with no S cones saw one colour where
//! the token layer had decided two meanings, which is the defect the
//! layer exists to prevent, arriving through the values instead of
//! through a call site.
//!
//! # Why this file pins inputs instead of recomputing distances
//!
//! The honest version of this test would recompute the separation. It
//! cannot, and the reason is the architecture rather than effort. A
//! CIEDE2000 implementation plus the Vienot, Brettel & Mollon (1999)
//! dichromacy projection is colour science, and it would have to land
//! either in `xi-design-primitive`, whose entire argument is raw values
//! with no meaning and no dependencies, or behind a dev-dependency that
//! `bdd_manifest_discipline.rs` fails the build on. Both are worse than
//! the thing they would buy.
//!
//! So this file pins the *inputs* to the measurement: every channel, at
//! every tier, for both entries. Any future move of either one fails
//! here and forces a re-measurement through the one tool that exists,
//! which is the regression the bead actually needs. The numbers in the
//! scenarios below are the measured outputs, recorded as prose because
//! prose is where they can be checked by a human against a re-run.
//!
//! # The method, named so the numbers can be reproduced
//!
//! sRGB -> linear -> XYZ (D65) -> CIE L\*a\*b\*, compared with CIEDE2000.
//! Dichromacy is simulated by projecting linear RGB onto the LMS plane
//! the missing cone type collapses to, after Vienot, Brettel & Mollon
//! (1999). The tool and the caveats are named in
//! `openspec/changes/xi-ui-design-system-layers/measurement-fifth-hue.md`;
//! the one that matters most here is that the simulation models a
//! *complete* dichromat, so every number is a lower bound.
//!
//! ```text
//! measure_hue_separation.py red=FF6B6B amber=FFB340 green=3DDC97 \
//!   cyan=00B0B8 violet=B388FF
//! ```
//!
//! # Why there are three tiers and not one
//!
//! `xi-design-component`'s `sgr.rs` writes `38;5;{ansi_256}` and never
//! the 24-bit value, so the 24-bit separation is not what an operator
//! receives. Measuring only the 24-bit tier is how the incumbent
//! collision read as 0.7 when the bytes on the wire were 0.0. Each
//! scenario therefore pins all three.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use xi_design_semantic::{ComponentToken, GlyphRole, Ink, Intention, Scheme};

/// The dark ink one named intention resolves, reached the only way a
/// consumer can reach it.
///
/// Deliberately indirect. `Intention::ACCENT` is `pub(crate)`, so the
/// route runs through the inventory (which names the palette entry an
/// intention lands on) and then through whichever public type hands back
/// an [`Ink`] for it. The indirection is what makes a *remapping* fail
/// here too: point `accent` at a different entry and the pinned channels
/// below stop matching.
///
/// Both public routes are searched because neither covers the layer on
/// its own, which is itself worth knowing: [`ComponentToken`] reaches
/// seven of the nine intentions, and `danger` and `in-flight` are
/// reachable only through [`GlyphRole`]. A helper that searched only the
/// component tokens would make the second scenario below unwritable and
/// look like a dead palette entry rather than a missing route.
fn dark_ink_of(intention: &str) -> Ink {
  let entry = Intention::inventory()
    .into_iter()
    .find(|row| row.name() == intention)
    .unwrap_or_else(|| panic!("the layer declares an intention {intention}"))
    .palette_name(Scheme::Dark);
  let from_tokens = ComponentToken::ALL
    .iter()
    .map(|token| token.intention().ink(Scheme::Dark));
  let from_glyphs = GlyphRole::ALL
    .iter()
    .map(|role| role.intention().ink(Scheme::Dark));
  from_tokens
    .chain(from_glyphs)
    .find(|ink| ink.palette_name() == entry)
    .unwrap_or_else(|| {
      panic!(
        "no component token and no glyph role resolves {entry}, so either the \
         entry is dead or {intention} has no public route"
      )
    })
}

/// Scenario: `success` and `accent` are separable under tritanopia.
///
/// GIVEN the two intentions a reader has to tell apart in one frame -
/// "which thing" and "it went well"
/// WHEN their dark inks are measured against each other under a
/// tritanopia simulation, at each of the three tiers a terminal might
/// receive
/// THEN they are at least 11.2 CIEDE2000 apart at every one of them
///
/// The bar is **11.2**, which is what this change actually reached and
/// not an aspiration. It is the weakest of the three tiers, and - this
/// is the part worth keeping - the weakest tier here is the 24-bit one,
/// *not* the one on the wire:
///
/// | tier                      | before | after |
/// |---------------------------|--------|-------|
/// | 24-bit                    | 0.7    | 11.2  |
/// | `ansi_256`, what `sgr.rs` emits | 0.0 | 12.3 |
/// | `ansi_16`                 | 0.0    | 28.8  |
///
/// Why 11.2 and not the conventional 10: 10 is the floor for "different
/// without side-by-side comparison", and 11.2 is the margin above it
/// that the palette could afford without eroding something else. The
/// threshold is stated as the achieved number so that a future drop to
/// 10.4 is a failure here rather than a silent erosion that still
/// technically passes.
///
/// Only the cyan moved. `p-green-d` is pinned too, because the
/// separation is a property of the pair: moving the green would break
/// the measurement just as surely, and a test that pinned one end would
/// not notice.
#[test]
fn success_and_accent_are_separable_under_tritanopia() {
  let success = dark_ink_of("success");
  let accent = dark_ink_of("accent");

  // GIVEN the pair resolves the two entries the measurement was taken on
  assert_eq!(success.palette_name(), "p-green-d");
  assert_eq!(accent.palette_name(), "p-cyan-d");

  // THEN `success` is the green that was measured, unmoved, at all three
  // tiers
  let green = success.rgb();
  assert_eq!(
    (green.r, green.g, green.b),
    (0x3D, 0xDC, 0x97),
    "p-green-d moved; re-measure the pair before changing this"
  );
  assert_eq!(success.ansi_256(), 79);
  assert_eq!(success.ansi_16(), 10);

  // AND `accent` is the repainted cyan, which is the whole of the fix.
  // It was Rgb(0x5A, 0xD8, 0xFF) / 81 / 14, which measured 0.7, 0.0 and
  // 0.0 against the green above.
  let cyan = accent.rgb();
  assert_eq!(
    (cyan.r, cyan.g, cyan.b),
    (0x00, 0xB0, 0xB8),
    "p-cyan-d moved; re-measure the pair before changing this"
  );
  assert_eq!(
    accent.ansi_256(),
    37,
    "the ansi_256 tier is the one sgr.rs emits, so it is the one that decides \
     whether an operator can read the difference"
  );
  assert_eq!(accent.ansi_16(), 6);

  // AND the two are not the same colour at any tier, which is the cheap
  // half of the claim and the only half this crate can compute. The
  // expensive half is the dE above, which lives in the doc comment
  // because the simulation cannot land in this dependency closure.
  assert_ne!(success.rgb(), accent.rgb());
  assert_ne!(success.ansi_256(), accent.ansi_256());
  assert_ne!(success.ansi_16(), accent.ansi_16());
}

/// Scenario: the dark collisions this change does not fix are named.
///
/// GIVEN that the incumbent palette already failed a 10 separation in 3
/// of 8 scheme-by-simulation cells before this change, which is why
/// "every pair clears 10" was never the criterion
/// WHEN the pairs still under 10 are enumerated
/// THEN `danger` against `in-flight` is among them, and is a severity
/// pair
///
/// This scenario exists so the one above cannot be read as "the dark
/// palette clears 10". It does not. Under tritanopia:
///
/// * `danger` `p-red-d` against `in-flight` `p-amber-d` measures **5.5** at
///   24-bit and **5.8** at `ansi_256`. A reader cannot tell "this failed" from
///   "this is running" by hue, which is arguably worse than the pair the bead
///   names, and it is untouchable by moving the cyan: the two are already at
///   opposite ends of every axis tritanopia keeps.
/// * the light scheme is worse still, at `danger` against `in-flight` 0.3 and
///   `success` against `accent` 7.1.
///
/// What makes those survivable is the rule the layer was built on:
/// severity never rides on hue alone. The glyph and the severity word
/// carry it, and Tier 0 carries the whole message with no colour at all.
/// That is a mitigation, not a fix, and it is the reason these are filed
/// rather than shipped silently.
///
/// Pinned through the inventory rather than against the palette, so that
/// remapping `danger` or `in-flight` onto different entries fails here
/// and forces the measurement to be retaken against the new pair.
#[test]
fn the_dark_collisions_this_change_does_not_fix_are_named() {
  /// The pairs measured under 10 in the dark scheme after this change,
  /// as (intention, intention, the entries they resolved when measured).
  const UNDER_TEN: &[(&str, &str, &str, &str)] =
    &[("danger", "in-flight", "p-red-d", "p-amber-d")];

  for (one, other, entry_one, entry_other) in UNDER_TEN {
    assert_eq!(
      dark_ink_of(one).palette_name(),
      *entry_one,
      "{one} no longer resolves {entry_one}, so the separation recorded for \
       {one} against {other} was measured on a pair that no longer exists; \
       re-measure it"
    );
    assert_eq!(
      dark_ink_of(other).palette_name(),
      *entry_other,
      "{other} no longer resolves {entry_other}, so the separation recorded \
       for {one} against {other} was measured on a pair that no longer \
       exists; re-measure it"
    );
  }

  // AND the pair the bead fixed is NOT among them, which is what makes
  // this list a statement about what is left rather than a list of
  // everything.
  assert!(
    !UNDER_TEN
      .iter()
      .any(|(one, other, ..)| [one, other].contains(&&"accent")),
    "accent was separated by this change and must not be listed as an unfixed \
     collision"
  );
}
