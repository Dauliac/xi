//! The one module in this crate that writes an escape byte.
//!
//! The same decision `xi-ui::sgr` takes, for the same reason and with one
//! extra consequence. `xi-ui` confines SGR and OSC 8 to one file because
//! "a byte sequence written in six places is six behaviours as soon as
//! one of them is edited". Here the sequences are not independent of each
//! other: hide-cursor without show-cursor leaves the operator's terminal
//! without a cursor after xi exits, and an erase without the matching
//! redraw leaves a hole. The protocol is the unit, not the sequence.
//!
//! So this module is private and nothing in it is re-exported. The items
//! are spelled `pub` because the module they are in is not: a caller
//! outside the crate cannot name `csi` at all, and therefore cannot
//! reach `HIDE_CURSOR` and assemble half of the protocol. That is deliberate
//! and it is the lesson from the bar cells: `xi-ui` made a fabricated progress
//! fill unrepresentable through `Fill::of` and then exported the cell glyphs,
//! so a caller could draw one anyway. An invariant with a public escape hatch
//! beside it is a comment.
//!
//! # What is here, and what is deliberately not
//!
//! Seven sequences, and they are exactly the steps the requirement
//! names: synchronised begin and end, hide and show cursor, erase line,
//! cursor up, and the carriage return that puts the erase at column
//! zero.
//!
//! There is **no** `CSI r`. The requirement is titled "redrawn by
//! erase-and-rewrite, not a scroll region" and says a DECSTBM scroll
//! region MUST NOT be used; the way that is enforced is that this crate
//! has no bytes to do it with. `tests/bdd_commit_protocol.rs` asserts the
//! absence over the emitted stream as well, because a rule held only by
//! what was not typed is a rule until someone types it.
//!
//! There is no alternate screen either. A build log that vanishes when
//! the program exits is a build log the operator cannot scroll back to,
//! and "the crash frame is evidence" depends on the opposite.

use core::fmt;

/// Begin a synchronised update: `CSI ? 2026 h`.
///
/// A terminal that does not know the private mode drops the sequence,
/// which is why the scenario "A terminal without synchronised output
/// still works" is a statement about these two constants carrying no
/// content rather than about a fallback path.
pub const SYNC_BEGIN: &str = "\u{1b}[?2026h";

/// End a synchronised update: `CSI ? 2026 l`.
pub const SYNC_END: &str = "\u{1b}[?2026l";

/// Hide the cursor: `CSI ? 25 l`.
pub const HIDE_CURSOR: &str = "\u{1b}[?25l";

/// Show the cursor: `CSI ? 25 h`.
pub const SHOW_CURSOR: &str = "\u{1b}[?25h";

/// Erase the whole line the cursor is on: `CSI 2 K`.
///
/// The column-agnostic form on purpose. `CSI 0 K` erases from the cursor
/// rightwards, which leaves whatever was left of the previous frame to
/// the cursor's left on the screen, and the cursor's column after a
/// redraw is the width of the last row written rather than anything this
/// crate decided.
pub const ERASE_LINE: &str = "\u{1b}[2K";

/// Move the cursor up one row: `CSI A`.
pub const CURSOR_UP: &str = "\u{1b}[A";

/// Return to column zero. Not an escape sequence, and listed here anyway
/// because it is a step of the protocol and the protocol lives in one
/// place.
pub const COLUMN_ZERO: &str = "\r";

/// Erase `rows` rows, starting at the one the cursor is on and working
/// upward, leaving the cursor at column zero of the topmost.
///
/// Upward rather than downward because the cursor's resting place after a
/// commit is the end of the **last** row of the block: a block is drawn
/// with no trailing newline, so that the terminal does not scroll a blank
/// row in under it. Erasing from where the cursor already is costs no
/// absolute positioning, which this crate could not do anyway without
/// knowing the screen height.
///
/// `rows == 0` writes nothing, which is the first frame of a run.
///
/// # Errors
///
/// Propagates whatever `out` returns.
pub fn erase_upward(out: &mut dyn fmt::Write, rows: u16) -> fmt::Result {
  if rows == 0 {
    return Ok(());
  }
  out.write_str(COLUMN_ZERO)?;
  out.write_str(ERASE_LINE)?;
  for _ in 1..rows {
    out.write_str(CURSOR_UP)?;
    out.write_str(ERASE_LINE)?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  /// `erase_upward` into a fresh `String`, which cannot fail to be
  /// written to. The same shape `xi_view::Renderer::render_to_string`
  /// uses, and for the same reason: a test should not have to decide
  /// what to do about an error that has no way to occur.
  fn erased(rows: u16) -> String {
    let mut out = String::new();
    let _ = erase_upward(&mut out, rows);
    out
  }

  #[test]
  fn erasing_nothing_writes_nothing() {
    assert!(erased(0).is_empty());
  }

  #[test]
  fn erasing_one_row_does_not_move_the_cursor_up() {
    // The cursor is already on the only row of the block. Moving up
    // would erase a row of the operator's scrollback.
    let out = erased(1);
    assert_eq!(out, format!("{COLUMN_ZERO}{ERASE_LINE}"));
    assert!(!out.contains(CURSOR_UP));
  }

  #[test]
  fn erasing_n_rows_moves_up_n_minus_one_times() {
    let out = erased(4);
    assert_eq!(out.matches(ERASE_LINE).count(), 4);
    assert_eq!(out.matches(CURSOR_UP).count(), 3);
  }
}
