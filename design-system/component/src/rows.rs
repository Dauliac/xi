//! The rows section 5 added, drawn.
//!
//! # Why these are free functions and not `Pen` methods
//!
//! A [`Pen`] method is a *primitive* operation: write text in an ink,
//! write a glyph, pad, break the line. These are *compositions* of those,
//! and the composition is the thing worth naming: a flag label is two
//! delimiters and a word in three inks, and the point of the row is that
//! nobody assembles it a second way.
//!
//! Keeping them out of `Pen` also keeps `Pen`'s surface honest. A pen
//! with a `flag` method invites a pen with a `title` method and a pen
//! with a `diff` method, and then the pen is the component layer rather
//! than the tool the component layer writes with.
//!
//! # What each one replaces
//!
//! | this | replaced |
//! | ---- | -------- |
//! | [`flag`] | `" [default]"` and `" [dirty]"`, built with `write!` in `xi-core` |
//! | [`qualified`] | the ` :: ` typed as text at six sites in `xi show` alone |
//! | [`kind`] | a bare word, inked differently in each view that printed it |
//! | [`pulled`] / [`pushed`] | an arrow and a count, with no row to agree with |
//!
//! Every one of those was invisible to the architecture gate's first
//! three classes: a delimiter written into a `String` is not a manifest
//! edge, not a presentation dependency and not a stream write.

use core::fmt;

use xi_design_semantic::{
  Atom,
  ComponentToken,
  EmptyMarker,
  FlagLabel,
  GlyphRole,
  Kind,
  Prose,
  Qualifier,
  Title,
  TransferPull,
  TransferPush,
};

use crate::Pen;

/// Draw a delimited flag.
///
/// Two inks, and neither is the caller's: the delimiters recede because
/// they are structure, and the word carries its own row's intention, so
/// `dirty` is a warning where `default` is merely stated. A caller
/// chooses *which* flag and nothing else.
///
/// The delimiters are [`GlyphRole::LabelOpen`] and
/// [`GlyphRole::LabelClose`], resolved from the one character table, so
/// the chevrons are checked by the same completeness test as every other
/// glyph rather than living as constants here.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn flag(pen: &mut Pen<'_>, label: FlagLabel) -> fmt::Result {
  pen.glyph(GlyphRole::LabelOpen)?;
  pen.inked(label.word_token(), label.word())?;
  pen.glyph(GlyphRole::LabelClose)
}

/// Draw a name, the rule, and the kind it resolves to.
///
/// `default :: nix-shell`. The rule and its spacing come from
/// [`Qualifier::RULE`], which is the whole reason this exists: the
/// separator was typed as text at every site that needed one, six in
/// `xi show` alone, and six copies of a separator are six chances for
/// one of them to be spelled `->` on a Tuesday.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn qualified(
  pen: &mut Pen<'_>,
  name: &str,
  name_token: ComponentToken,
  target: Kind,
) -> fmt::Result {
  pen.inked(name_token, name)?;
  pen.inked(ComponentToken::MolQualifier, Qualifier::RULE)?;
  kind(pen, target)
}

/// Draw what kind of thing something is.
///
/// One ink for every kind, which is the request as it was put: a
/// derivation kind is "a component with a constant color, and then it's
/// reused everywhere". A `nixos-module` that read one way in `xi show`
/// and another in a doctor report would be a vocabulary the reader has
/// to learn twice.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn kind(pen: &mut Pen<'_>, kind: Kind) -> fmt::Result {
  pen.inked(ComponentToken::AtKind, kind.word())
}

/// Draw an arriving transfer count.
///
/// The direction is the glyph's and the number is the atom's, so neither
/// is spelled at a call site. Both resolve the accent, because the arrow
/// and the count are one statement and a glyph disagreeing with the ink
/// beside it is the defect the glyph table exists to stop.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn pulled(pen: &mut Pen<'_>, count: TransferPull) -> fmt::Result {
  pen.glyph(GlyphRole::TransferPull)?;
  pen.plain(" ")?;
  pen.inked(ComponentToken::AtTransferPull, &count.get().to_string())
}

/// Draw a departing transfer count. See [`pulled`].
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn pushed(pen: &mut Pen<'_>, count: TransferPush) -> fmt::Result {
  pen.glyph(GlyphRole::TransferPush)?;
  pen.plain(" ")?;
  pen.inked(ComponentToken::AtTransferPush, &count.get().to_string())
}

/// Draw a heading, with its own ink, punctuation and spacing.
///
/// Three things a call site used to decide and no longer can: which ink
/// the level takes, whether a colon follows, and how much blank space
/// precedes. The last is the one easiest to lose - a heading with the
/// right ink and the wrong spacing still reads as the wrong level - so
/// it is drawn here rather than left to whoever calls this.
///
/// `xi show` is the surface this is measured against: its operation line
/// is a view heading and `packages`, `devShells`, `checks`, `formatter`,
/// `overlays`, `nixosModules` and `homeManagerModules` are group
/// headings.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn title(pen: &mut Pen<'_>, title: &Title) -> fmt::Result {
  pen.vertical(title.space_before())?;
  pen.inked(title.token(), title.text())?;
  if title.takes_a_colon() {
    pen.inked(title.token(), ":")?;
  }
  Ok(())
}

/// Draw a sentence in the body ink.
///
/// The ink is the row's and there is no argument to override it, which
/// is the whole of the row: a description at full strength competes with
/// the name it describes, and that is the wrong way round.
///
/// Wrapping is not done here. A sentence that needs to fit a measure
/// goes through [`wrap`](crate::wrap) first, and this draws the result;
/// the measure belongs to the surface and not to the sentence.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn prose(pen: &mut Pen<'_>, prose: &Prose) -> fmt::Result {
  pen.inked(Prose::TOKEN, prose.as_str())
}

/// Draw the mark that says a fact is not there.
///
/// A row with no description still needs its column to line up, so
/// something must be drawn, and whatever is drawn must not read as
/// content. Before this row existed that mark was a hyphen somebody
/// typed at each of the sites that needed one.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn empty(pen: &mut Pen<'_>) -> fmt::Result {
  pen.inked(EmptyMarker::TOKEN, EmptyMarker::MARK)
}
