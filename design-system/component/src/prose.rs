//! Wrapping, counted in display columns, with the limit subtracting the
//! gutter.
//!
//! > "`measure` is one value per surface, and the wrap limit MUST
//! > subtract the indent rather than add it."
//!
//! Adding it is the defect this module exists to prevent: it makes a
//! deeply nested note run off the far side of a terminal while a shallow
//! one does not, so the bug only appears on the lines that already had
//! the most going on. Subtracting puts the right edge on the same
//! column at every depth, and that arithmetic lives in
//! [`Measure::wrap_limit`] in `xi-design-semantic`, not here - this module is
//! what calls it.
//!
//! # Why there is no `textwrap`
//!
//! It is in the banned set, with `unicode-width` beside it, and the ban
//! is load-bearing rather than fussy. Both already have an opinion about
//! how wide a character is, and `xi-design-semantic` is the crate that
//! *decides* that for xi: a second answer in the dependency graph is a second
//! answer, whichever of them is right. So wrapping counts columns with
//! [`columns`](xi_design_semantic::columns) and nothing else.
//!
//! # The case that is not wrapping
//!
//! A single word wider than the whole limit cannot be wrapped; it can
//! only be broken. [`wrap`] breaks it at a column boundary rather than
//! letting it overhang, because a store path is routinely longer than a
//! nested limit and silently overhanging is how the 138-column line in
//! `xi home status` got there. Breaking never drops anything, which is
//! what separates it from [`Fitted`], the type for when content really
//! is being thrown away.

use xi_design_semantic::{AmbiguousPolicy, Indent, Measure, columns};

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

/// Text that was made to fit a column, carrying what it had to drop.
///
/// This is the in-line half of "every truncating component owns an
/// elision", and it is a type rather than a convention for the reason
/// the whole change exists: a `&str` that was silently shortened is
/// indistinguishable from one that was not, so a reviewer cannot tell
/// and neither can a test.
///
/// **Both fields are private and there is exactly one constructor**,
/// [`Fitted::to`], which computes the dropped count itself. So a fit
/// that was asserted rather than measured is not a value that can be
/// built:
///
/// ```compile_fail
/// use xi_design_component::Fitted;
/// // E0451: the fields are private, so a caller cannot claim a fit.
/// let _ = Fitted {
///   kept:    "abc".to_owned(),
///   dropped: None,
/// };
/// ```
///
/// and neither is one that was measured and then quietly replaced:
///
/// ```compile_fail
/// use xi_design_semantic::AmbiguousPolicy;
/// use xi_design_component::Fitted;
/// let mut fitted = Fitted::to("abcdef", 3, AmbiguousPolicy::OneCell);
/// // E0616: `kept` is private, so a caller cannot swap in a string it
/// // shortened itself and keep the measured `dropped` beside it.
/// fitted.kept = "abcdef".to_owned();
/// ```
///
/// The two probes are different properties and both are needed: the
/// first says a `Fitted` cannot be *built* without measuring, the second
/// says one cannot be *edited* out of agreement with its own count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fitted {
  kept:    String,
  dropped: Option<core::num::NonZeroUsize>,
}

impl Fitted {
  /// Fit `text` into `limit` display columns.
  ///
  /// When it does not fit, one column is reserved for the elision glyph
  /// a renderer writes after [`Fitted::kept`], so the marked result is
  /// still `limit` columns wide rather than `limit + 1`. A marker that
  /// pushed the line one column over would be a truncation that caused
  /// the overflow it was fixing.
  #[must_use]
  pub fn to(text: &str, limit: usize, policy: AmbiguousPolicy) -> Self {
    if columns(text, policy) <= limit {
      return Self {
        kept:    text.to_owned(),
        dropped: None,
      };
    }
    // One column for the glyph. At a limit of zero or one there is no
    // room for content at all, so everything is dropped and only the
    // marker remains - which still states the omission, which is the
    // property that matters.
    let room = limit.saturating_sub(1);
    let mut kept = String::new();
    let mut width = 0_usize;
    let mut dropped = 0_usize;
    for ch in text.chars() {
      let ch_width = columns(ch.encode_utf8(&mut [0_u8; 4]), policy);
      if width + ch_width > room {
        dropped += 1;
        continue;
      }
      kept.push(ch);
      width += ch_width;
    }
    Self {
      kept,
      dropped: core::num::NonZeroUsize::new(dropped),
    }
  }

  /// The text to draw.
  #[must_use]
  pub fn kept(&self) -> &str {
    &self.kept
  }

  /// How many characters were dropped, or `None` when none were.
  ///
  /// A [`NonZeroUsize`](core::num::NonZeroUsize) inside the `Option`,
  /// so "truncated by nothing" is not a state: the only two answers are
  /// "nothing was dropped" and "this many were".
  #[must_use]
  pub const fn dropped(&self) -> Option<core::num::NonZeroUsize> {
    self.dropped
  }

  /// Whether anything was dropped.
  #[must_use]
  pub const fn is_truncated(&self) -> bool {
    self.dropped.is_some()
  }
}
