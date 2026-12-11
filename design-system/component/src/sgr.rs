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

use xi_design_semantic::{Capabilities, Ink, Tier};

/// Return to the terminal's own colours.
///
/// Written after every inked run rather than once at the end of a line,
/// so a line interleaved with another writer's output cannot leak a
/// colour into it.
const RESET: &str = "\u{1b}[0m";

/// Write `text` in `ink`, or plainly when the capabilities forbid SGR.
///
/// # Errors
///
/// Propagates whatever `out` returns.
pub fn inked(
  out: &mut dyn fmt::Write,
  capabilities: Capabilities,
  ink: Ink,
  text: &str,
) -> fmt::Result {
  if !capabilities.may_emit_sgr() {
    return out.write_str(text);
  }
  // The 256-colour form at every tier that permits SGR. See the crate
  // documentation's "What this crate asked for and did not get": no
  // capability axis distinguishes a 16-colour terminal from a 24-bit
  // one, so `Ink::rgb` and `Ink::ansi_16` have no condition to be
  // selected under and picking between them here would be a renderer
  // inventing an axis.
  write!(out, "\u{1b}[38;5;{}m", ink.ansi_256())?;
  out.write_str(text)?;
  out.write_str(RESET)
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
