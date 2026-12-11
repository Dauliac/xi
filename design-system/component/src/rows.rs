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
  title_span(pen, title)
}

/// Draw a heading's text and punctuation, without its leading space.
///
/// # Why this split exists
///
/// Section 7 found it. A framed block owns where every line STARTS, and a
/// heading owns the blank space BEFORE it; put both in one surface and the
/// title's newlines land after the frame's opening corner, leaving the
/// heading on an unbracketed line of its own. The closure argument caught
/// that on its first run, which is what the closure argument is for.
///
/// So the row splits along the line it was always two things: the span is
/// the heading, and the space is layout. [`title`] draws both, for the
/// common case where nothing else owns the line. A component that DOES
/// own its line starts emits the space itself, in the right place, and
/// calls this.
///
/// This is not the colon question returning. The level still decides the
/// colon and the amount of space; what moved is only WHO PLACES the
/// space, and only for a component that has a structural reason to.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn title_span(pen: &mut Pen<'_>, title: &Title) -> fmt::Result {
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

/// Draw the rule between two tally columns.
///
/// Its spacing is the row's, not the caller's. `write_summary` built it
/// as `plain(" ")`, a glyph, `plain(" ")`, at the one site that needed
/// it; a second site would have had to reproduce that by hand and a
/// third would have got it slightly wrong. The nom-style dependency
/// graph is the second site.
///
/// The ink is the glyph role's, which is why this needs no row of its
/// own: [`GlyphRole::FieldSeparator`] already resolves one intention and
/// a separator carrying a different ink from its own character would be
/// the disagreement the glyph table exists to stop.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn column_rule(pen: &mut Pen<'_>) -> fmt::Result {
  pen.plain(" ")?;
  pen.glyph(GlyphRole::FieldSeparator)?;
  pen.plain(" ")
}

/// Draw one cell of a tally: a glyph, a count, and what is counted.
///
/// # Why this takes a role and not a component token
///
/// Because its ink varies with what it reports, and that is the reason
/// `mol-tally-cell` was proposed as a row and withdrawn. A row resolves
/// exactly ONE intention; a tally cell's glyph is ok, failed, in flight
/// or waiting depending on the tally, so no single intention could agree
/// with all four, and every other molecule agrees with its own glyph.
///
/// The withdrawal was right about the token and wrong to conclude there
/// was no component. The ink simply comes from the GLYPH ROLE rather
/// than from a token: one decision, taken once, varying with the outcome
/// exactly as the glyph does. So the cell is a composition after all,
/// and this is it.
///
/// It replaces a `format!("{} {}", n, label)` inside `write_summary`,
/// which was the component tier breaking the rule the component tier
/// enforces.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn tally(
  pen: &mut Pen<'_>,
  role: GlyphRole,
  count: u64,
  label: &str,
) -> fmt::Result {
  pen.glyph(role)?;
  pen.plain(" ")?;
  pen.roled(role, &count.to_string())?;
  if label.is_empty() {
    return Ok(());
  }
  pen.plain(" ")?;
  pen.roled(role, label)
}

/// Draw the one seam a pinned region is allowed.
///
/// # Why a seam and not a frame
///
/// This started as a five-character bracket - two corners, a vertical
/// side, a branch and a span - modelled on the surface an operator
/// pasted. `xi-output-views` refuses it, and the refusal is reasoned:
///
/// > Only the top edge of a redrawn region is real: the sides belong to
/// > the terminal and the bottom moves every frame. No surface MUST draw
/// > a four-sided border.
///
/// A build graph IS a pinned region, so that requirement lands squarely
/// on it. The bracket was built, `no_glyph_role_resolves_to_box_chrome`
/// rejected it, and reading the spec behind that test showed the test
/// was right: a vertical side is a side, and a side in a region whose
/// bottom moves every frame is a line that stops being true.
///
/// So the region takes a seam across the top and nothing down its left.
/// The characters that carried the bracket are gone from the value
/// tier's table, and `GlyphRole::Rule` - which the vocabulary already
/// governed - carries this.
///
/// # Errors
///
/// Propagates whatever the pen's writer returns.
pub fn seam(pen: &mut Pen<'_>, width: usize) -> fmt::Result {
  for _ in 0..width {
    pen.glyph(GlyphRole::Rule)?;
  }
  pen.newline()
}
