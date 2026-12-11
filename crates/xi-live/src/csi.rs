//! The one module in this crate that writes an escape byte, and since
//! bead xi-dqc4 the one that recognises one.
//!
//! The same decision `xi-design-component::sgr` takes, for the same reason and
//! with one extra consequence. `xi-design-component` confines SGR and OSC 8 to
//! one file because "a byte sequence written in six places is six behaviours as
//! soon as one of them is edited". Here the sequences are not independent of
//! each other: hide-cursor without show-cursor leaves the operator's terminal
//! without a cursor after xi exits, and an erase without the matching
//! redraw leaves a hole. The protocol is the unit, not the sequence.
//!
//! So this module is private and nothing in it is re-exported. The items
//! are spelled `pub` because the module they are in is not: a caller
//! outside the crate cannot name `csi` at all, and therefore cannot
//! reach `HIDE_CURSOR` and assemble half of the protocol. That is deliberate
//! and it is the lesson from the bar cells: `xi-design-component` made a
//! fabricated progress fill unrepresentable through `Fill::of` and then
//! exported the cell glyphs, so a caller could draw one anyway. An invariant
//! with a public escape hatch beside it is a comment.
//!
//! # What is here, and what is deliberately not
//!
//! Seven sequences, and they are exactly the steps the requirement
//! names: synchronised begin and end, hide and show cursor, erase line,
//! cursor up, and the carriage return that puts the erase at column
//! zero.
//!
//! And one function that reads rather than writes, [`styled_columns`],
//! which measures a row a renderer has already styled. It is here for
//! the same reason the protocol is: knowing the shape of an escape
//! sequence is this file's job and nowhere else's in the crate. Its own
//! doc records why `xi-design-semantic` refused it, which is the more
//! interesting half of the answer.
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

use xi_design_semantic::{AmbiguousPolicy, classify};

/// The escape byte itself, named once.
///
/// The sequences above spell it `\u{1b}` inline because each of them is a
/// literal protocol step quoted from the requirement. [`styled_columns`]
/// compares against it rather than writing it, which is a different use
/// and reads better with a name.
const ESCAPE: char = '\u{1b}';

/// `BEL`, the older terminator for an OSC sequence.
const BEL: char = '\u{07}';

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

/// How many display columns `text` occupies once a renderer has styled
/// it.
///
/// `xi_design_semantic::columns` is the measure for *content*: it counts every
/// character, which is right for a value on its way into a layout and is
/// what `AlignedSurface` refuses an escape byte on behalf of. This is
/// the measure for a row a renderer has already finished with, where an
/// escape sequence is present legitimately and occupies no cell.
///
/// # Why this is here and not in `xi-design-semantic`
///
/// It was written there first, and that crate's own gate refused it.
/// `no_source_line_carries_an_escape_sequence` says why: "this crate
/// decides *which* colour. Emitting one is `xi-design-component`'s, and the
/// difference is the boundary." Recognising a sequence is knowing how
/// `xi-design-component` spells a colour, which is the same renderer knowledge
/// pointing the same direction, so the token layer is the wrong home even
/// though width is otherwise its subject.
///
/// This module is the right one by the same argument that put the
/// protocol here: it is this crate's escape vocabulary, and a measure
/// that skips sequences belongs beside the sequences. The module is
/// private, so this is reachable from [`Terminal::admits`] and from
/// nowhere outside the crate, which is the visibility a function with
/// one legitimate caller should have.
///
/// # Why it is needed at all
///
/// Measuring a styled row with `xi_design_semantic::columns` does not overcount
/// by a little. `xi-design-component` writes a 256-colour ink as `ESC [
/// 38;5;240 m` and closes it with `ESC [ 0 m`; the `ESC` classifies `Zero`, but
/// every remaining byte of both sequences is printable ASCII and so
/// classifies `Narrow`. One coloured glyph therefore measures 13 columns
/// wider than it draws, and a fit check over such a row refuses blocks
/// that would have fitted - the more certainly the narrower the
/// terminal, which inverts what an operator on a narrow pane wants.
///
/// # What is skipped, and why only this
///
/// Exactly the shapes `xi-design-component::sgr` can write, because that module
/// is the only place in the workspace that styles a row and it confines itself
/// to three:
///
/// * `ESC [ ... m`, the colour and the reset. Skipped whole. The general CSI
///   form is matched rather than those two literal strings, so a later ink or
///   attribute needs no edit here.
/// * `ESC ] 8 ; ; uri ST`, the OSC 8 hyperlink introducer, and its empty
///   closing twin. Skipped whole, **including the URI**, which is the part a
///   scanner written only against SGR gets wrong: a hyperlink to a store path
///   carries fifty zero-width characters.
/// * The hyperlink's text, which sits between the two OSC sequences and is the
///   one part of a hyperlink that does draw. It is counted, by falling through
///   to `classify` like any other character.
///
/// An unterminated sequence consumes the rest of the row, which is the
/// honest answer: a terminal reading those bytes is also still waiting
/// for the final byte, and draws nothing meanwhile.
///
/// [`Terminal::admits`]: crate::Terminal::admits
pub fn styled_columns(text: &str, policy: AmbiguousPolicy) -> usize {
  let mut total = 0_usize;
  let mut chars = text.chars();
  while let Some(ch) = chars.next() {
    if ch != ESCAPE {
      total += classify(ch).columns(policy);
      continue;
    }
    match chars.next() {
      // CSI: parameter and intermediate bytes, then one final byte in
      // 0x40..=0x7E. `m` is the only final byte `xi-design-component` writes;
      // the range is accepted anyway, so this measures rows correctly
      // rather than measuring only the rows written today.
      Some('[') => {
        for byte in chars.by_ref() {
          if matches!(byte, '\u{40}'..='\u{7e}') {
            break;
          }
        }
      },
      // OSC: terminated by ST (`ESC \`) or by BEL. `xi-design-component` writes
      // ST; BEL is accepted because it is the older spelling of the same
      // terminator and terminals still emit it.
      Some(']') => {
        while let Some(byte) = chars.next() {
          match byte {
            BEL => break,
            ESCAPE => {
              // ST. Consume the backslash. Anything else there was a
              // fresh escape, and the row is malformed either way.
              let _ = chars.next();
              break;
            },
            _ => {},
          }
        }
      },
      // `ESC` followed by anything else is a two-character sequence
      // (`ESC M`, `ESC 7`) or a stray escape. Neither draws a cell, and
      // neither is written by this workspace.
      Some(_) | None => {},
    }
  }
  total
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
  #[test]
  fn a_styled_row_is_measured_by_what_it_draws_not_by_what_it_carries() {
    // The exact sequence `xi-design-component::sgr` writes for a 256-colour
    // ink, around the band rule glyph the live region's block opens with.
    let coloured = "\u{1b}[38;5;240m\u{2500}\u{1b}[0m";

    assert_eq!(styled_columns(coloured, AmbiguousPolicy::OneCell), 1);

    // The positive control, and the reason this function exists. If
    // `xi_design_semantic::columns` had measured a styled row correctly all
    // along, the assertion above would hold for the wrong reason and
    // deleting `styled_columns` would leave the suite green.
    assert_eq!(
      xi_design_semantic::columns(coloured, AmbiguousPolicy::OneCell),
      14
    );
  }

  #[test]
  fn unstyled_text_measures_the_same_under_both() {
    // The guard on the other side: this must not become a second width
    // vocabulary. On text carrying no escape the two are one function.
    for text in ["", "doing: building derivation hello", "\u{2500} building"] {
      assert_eq!(
        styled_columns(text, AmbiguousPolicy::OneCell),
        xi_design_semantic::columns(text, AmbiguousPolicy::OneCell),
        "{text:?}"
      );
    }
  }

  #[test]
  fn a_hyperlink_measures_its_text_and_not_its_target() {
    // `ESC ] 8 ; ; uri ST` around the text, then the empty closing twin.
    // Tier 3 is named for this sequence, and the target xi links is a
    // store path, so a URI an order of magnitude longer than the text it
    // labels is the normal case rather than a corner. The URI here is
    // synthetic and merely that long.
    let uri = format!("file:///{}", "a".repeat(52));
    let linked = format!("\u{1b}]8;;{uri}\u{1b}\\hello\u{1b}]8;;\u{1b}\\");

    assert_eq!(styled_columns(&linked, AmbiguousPolicy::OneCell), 5);
    // Not merely "fewer than all of them": counting the target as cells
    // is the failure mode, so the control shows the naive measure doing
    // exactly that.
    assert!(
      xi_design_semantic::columns(&linked, AmbiguousPolicy::OneCell)
        > uri.len(),
      "the control must show the naive measure counting the target"
    );
  }

  #[test]
  fn an_unterminated_sequence_consumes_the_rest_of_the_row() {
    // Stated rather than discovered. A terminal handed these bytes is
    // also still waiting for the final byte and draws nothing meanwhile,
    // so measuring the tail as zero agrees with the screen.
    let policy = AmbiguousPolicy::OneCell;
    assert_eq!(styled_columns("ab\u{1b}[38;5;240", policy), 2);
    assert_eq!(styled_columns("ab\u{1b}]8;;file:///x", policy), 2);
    // A bare trailing escape is not a panic.
    assert_eq!(styled_columns("ab\u{1b}", policy), 2);
  }

  #[test]
  fn a_bel_terminates_an_osc_as_well_as_an_st() {
    // Both spellings, because a terminal emitting the older one would
    // otherwise have its hyperlink target counted as cells.
    let policy = AmbiguousPolicy::OneCell;
    assert_eq!(styled_columns("\u{1b}]8;;file:///x\u{07}hi", policy), 2);
    assert_eq!(styled_columns("\u{1b}]8;;file:///x\u{1b}\\hi", policy), 2);
  }

  #[test]
  fn an_ambiguous_glyph_inside_a_sequence_still_honours_the_policy() {
    // The policy must reach the characters that are counted rather than
    // being dropped on the way past the ones that are skipped.
    let coloured = "\u{1b}[38;5;240m\u{2500}\u{1b}[0m";
    assert_eq!(styled_columns(coloured, AmbiguousPolicy::TwoCells), 2);
  }
}
