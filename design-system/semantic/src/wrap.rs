/// Prose wrapping, in display columns.
///
/// # Why this is here and not one tier up
///
/// Because wrapping is a *measure* decision, and this is the tier that
/// owns measure. It counts display columns with
/// [`columns`](crate::columns), against the same Unicode table
/// [`classify`](crate::classify) reads, so a wrapper that disagreed with
/// the width classifier is unrepresentable rather than merely unlikely.
///
/// It lived in `xi-design-component` until task 5.6, which is where the
/// reference change recorded its own unanswered question:
///
/// > NO TASK NAMES THIS ONE. The spec requirement's prose counts
/// > `textwrap`
/// > in 1 crate, but section 14 has tasks for yansi, indicatif, stream
/// > writes, glyphs, inquire and color-eyre and none for textwrap, so no
/// > bead owns it. Wrapping is a measure decision and belongs in the token
/// > layer beside width.
///
/// This module is that sentence.
///
/// # What it does not settle
///
/// `xi-search` still carries a `textwrap` edge, and moving this does not
/// remove it. A consumer may not name a renderer tier, so `xi-search`
/// cannot call this either; the edge goes when `xi-search` stops wrapping
/// at all and emits a view model whose prose the renderer wraps. That is
/// the per-command porting of sections 2 and 10, and the allowlist entry
/// for `xi-8zsl` stays until it lands.
///
/// What the move buys is that there is now exactly one wrapper in the
/// design system, in the tier that counts the columns, so the port has
/// somewhere correct to land.
use crate::{
  space::{Indent, Measure},
  width::{AmbiguousPolicy, columns},
};

/// Wrap `text` to `measure`, under `indent`, in display columns.
///
/// The returned lines carry **no** leading indent: a caller writes the
/// gutter itself, because the gutter on a continuation line is not
/// always the gutter on the first one (a `Frame`'s is `     | `, a
/// note's is two spaces). What this function guarantees is that each
/// line fits in `measure.wrap_limit(indent)` columns, so the caller's
/// gutter plus the line lands inside `measure`.
///
/// An empty `text` wraps to no lines at all, rather than to one empty
/// line: a note with nothing in it should occupy no rows.
#[must_use]
pub fn wrap(
  text: &str,
  measure: Measure,
  indent: Indent,
  policy: AmbiguousPolicy,
) -> Vec<String> {
  // Zero is reachable - `Measure::columns(2).wrap_limit(Indent::EVIDENCE)`
  // is 0 by saturation - and a limit of zero would make every word its
  // own infinite loop. One column is the narrowest surface that can
  // make progress.
  let limit = usize::from(measure.wrap_limit(indent)).max(1);

  let mut lines: Vec<String> = Vec::new();
  let mut line = String::new();
  let mut width = 0_usize;

  for word in text.split_whitespace() {
    for piece in break_word(word, limit, policy) {
      let piece_width = columns(&piece, policy);
      let separator = usize::from(!line.is_empty());
      if !line.is_empty() && width + separator + piece_width > limit {
        lines.push(core::mem::take(&mut line));
        width = 0;
      }
      if !line.is_empty() {
        line.push(' ');
        width += 1;
      }
      line.push_str(&piece);
      width += piece_width;
    }
  }

  if !line.is_empty() {
    lines.push(line);
  }
  lines
}

/// Split one word into pieces no wider than `limit` columns.
///
/// A word that already fits comes back whole, which is the overwhelming
/// case; only a store path or a derivation hash reaches the second arm.
fn break_word(
  word: &str,
  limit: usize,
  policy: AmbiguousPolicy,
) -> Vec<String> {
  if columns(word, policy) <= limit {
    return vec![word.to_owned()];
  }
  let mut pieces = Vec::new();
  let mut piece = String::new();
  let mut width = 0_usize;
  for ch in word.chars() {
    let ch_width = columns(ch.encode_utf8(&mut [0_u8; 4]), policy);
    if width + ch_width > limit && !piece.is_empty() {
      pieces.push(core::mem::take(&mut piece));
      width = 0;
    }
    piece.push(ch);
    width += ch_width;
  }
  if !piece.is_empty() {
    pieces.push(piece);
  }
  pieces
}
