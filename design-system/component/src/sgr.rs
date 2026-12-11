//! The one module in this crate that writes an escape byte.
//!
//! Every other file here writes text and names a meaning. Confining the
//! escapes to one place is the same decision `xi-design-semantic` takes about
//! colour values and `xi-core::glyph` takes about glyph characters: a
//! byte sequence written in six places is six behaviours as soon as one
//! of them is edited.
//!
//! # What is here, and what is deliberately not
//!
//! Two sequences, and they are the two the capability cascade actually
//! resolves an answer for:
//!
//! * **SGR colour**, gated by [`Capabilities::may_emit_sgr`], which is the
//!   single question a renderer asks instead of reconciling the colour axis and
//!   the tier axis for itself.
//! * **OSC 8 hyperlinks**, gated by [`Tier::Hyperlinks`]. This is the one place
//!   in `xi-design-component` where the tier changes the *bytes* rather than
//!   only the ink, and it is what makes "a component owns its own tier
//!   fallback" a fact with observable output behind it.
//!
//! There is no cursor movement, no erase, no synchronised-update bracket
//! and no alternate screen. Those belong to a live region, which is
//! `xi-live`'s (section 6); a settled report never moves the cursor, and
//! a crate that could would have to be trusted not to.

use core::fmt;

use xi_design_semantic::{Capabilities, Depth, Ink, Tier};

/// Return to the terminal's own colours.
///
/// Written after every inked run rather than once at the end of a line,
/// so a line interleaved with another writer's output cannot leak a
/// colour into it.
const RESET: &str = "\u{1b}[0m";

/// Write `text` in `ink` at `depth`, or plainly when the capabilities
/// forbid SGR.
///
/// # The two gates, and why they are two
///
/// The tier and the depth compose rather than overriding one another,
/// and the matrix below is written down because this is precisely where
/// a second rule would quietly contradict the first. The tier answers
/// *may any escape sequence be written* - [`Capabilities::may_emit_sgr`]
/// is the one question that reconciles it with the colour axis. The
/// depth answers *which representation of this entry is still correct*,
/// and it is asked only after the first has said yes.
///
/// | tier | ground | what is written |
/// | ---- | ------ | --------------- |
/// | 0 (`dumb`) | any | the text, no escape |
/// | 1+, colour suppressed | any | the text, no escape |
/// | 1+ | dark or light | `38;5;{ansi_256}` from that scheme |
/// | 1+ | unknown, hue | the entry's 16-colour index |
/// | 1+ | unknown, recession level | the text, no escape |
///
/// Each cell has one answer. There is no combination in which the tier
/// and the depth both want to decide: below Tier 1 the depth is never
/// consulted, and at Tier 1 and above the tier has no further opinion
/// about *which* colour.
///
/// # Why a recession level drops out entirely under a capped depth
///
/// Because an ANSI index is ground-correct for a hue and is not
/// ground-correct for recession. [`Ink::is_hue`] carries the whole
/// argument and the measurement behind it; the short form is that
/// recession means *nearer the ground* and indices 0 and 15 **are** the
/// two grounds, so the palette's own `ansi_16` field would put body text
/// at black on black or white on white depending on which resolution was
/// picked. The reader's default foreground is the one ink whose
/// relationship to their background they have already configured.
///
/// # Errors
///
/// Propagates whatever `out` returns.
pub fn inked(
  out: &mut dyn fmt::Write,
  capabilities: Capabilities,
  depth: Depth,
  ink: Ink,
  text: &str,
) -> fmt::Result {
  if !capabilities.may_emit_sgr() {
    return out.write_str(text);
  }
  match depth {
    // The 256-colour form, which is what every surface got
    // unconditionally before the ground axis existed. The crate
    // documentation's "What this crate asked for and did not get" said
    // no capability axis distinguished a 16-colour terminal from a
    // 24-bit one, "so `Ink::rgb` and `Ink::ansi_16` have no condition to
    // be selected under and picking between them here would be a
    // renderer inventing an axis". There is now an axis, and it is not
    // this renderer's invention: it arrives on `Capabilities` from the
    // cascade, resolved by its own rule from its own two variables.
    Depth::Ansi256 => write!(out, "\u{1b}[38;5;{}m", ink.ansi_256())?,
    Depth::Ansi16 if ink.is_hue() => {
      write!(out, "\u{1b}[{}m", foreground_index(ink.ansi_16()))?;
    },
    // No sequence at all, and therefore no RESET either: the reader's own
    // default foreground is the answer, and a reset written around text
    // that was never coloured would be two escapes claiming a colour
    // change that did not happen.
    Depth::Ansi16 => return out.write_str(text),
  }
  out.write_str(text)?;
  out.write_str(RESET)
}

/// An ANSI colour index as the SGR parameter that selects it as a
/// foreground.
///
/// `30..=37` for the normal half and `90..=97` for the bright half -
/// the two ranges SGR gives the 16 indices, which are not contiguous.
/// Written here rather than at the one call site above so the arithmetic
/// has a name: `38;5;{index}` would also select these colours, and using
/// it would be a 256-colour sequence carrying a 16-colour value, which is
/// exactly the byte the unknown-ground requirement says must not be
/// emitted.
const fn foreground_index(index: u8) -> u8 {
  if index < 8 { 30 + index } else { 82 + index }
}

/// Write `text` as a hyperlink to `uri`, or as plain text below
/// [`Tier::Hyperlinks`].
///
/// The text is written either way: a tier fallback makes a surface
/// plainer and never makes it say less.
///
/// # Errors
///
/// Propagates whatever `out` returns.
pub fn linked(
  out: &mut dyn fmt::Write,
  capabilities: Capabilities,
  uri: &str,
  text: &str,
) -> fmt::Result {
  if capabilities.tier() < Tier::Hyperlinks {
    return out.write_str(text);
  }
  write!(out, "\u{1b}]8;;{uri}\u{1b}\\{text}\u{1b}]8;;\u{1b}\\")
}
