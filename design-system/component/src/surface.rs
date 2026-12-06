//! The surface a view is drawn on, and the pen that draws on it.
//!
//! # What a surface is
//!
//! Everything a renderer needs that is **not** the view model: what the
//! terminal can be asked to do, which way round its background is - or
//! that nobody knows, which is a third answer and not a missing one -
//! how wide it is, and whether its ambiguous characters are one cell or
//! two.
//! All four come from `xi-design-semantic`, all four are values, and none is
//! read from the process. A [`Surface`] built in a test is indistinguishable
//! from one built at the composition root, which is what lets every
//! scenario in `tests/` assert on bytes with no terminal anywhere.
//!
//! # What a pen is
//!
//! The only thing in this crate that writes. A [`Pen`] offers no method
//! taking a colour, because there is no colour to pass: a caller names a
//! [`ComponentToken`] or a [`GlyphRole`] and the pen resolves it. That
//! is the layering rule arriving at its last link - `xi-design-semantic` makes
//! an [`Intention`](xi_design_semantic::Intention) unnameable, and this makes
//! an [`Ink`](xi_design_semantic::Ink) unconstructable at a call site, so the
//! measured defect (a duration in seven inks, a store path in three)
//! has nowhere left to happen.

use core::fmt;

use xi_design_semantic::{
  AlignedSurface,
  AmbiguousPolicy,
  Capabilities,
  ComponentToken,
  Gap,
  GlyphRole,
  Ground,
  Indent,
  Measure,
  Scheme,
  Tier,
  VerticalSpace,
  columns,
};
use xi_view::{Origin, Outcome, PathKind, PathRef, RowState, Rung, Timing};

use crate::{glyphs, prose::Fitted, sgr};

/// Where a view is being drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
  capabilities: Capabilities,
  ground:       Ground,
  measure:      Measure,
  policy:       AmbiguousPolicy,
}

impl Surface {
  /// A surface with resolved capabilities, on the ground those
  /// capabilities resolved, at the fallback measure, with ambiguous
  /// characters at one cell.
  ///
  /// # What this used to do, which was the whole of bead xi-1kf8
  ///
  /// `scheme: Scheme::Dark`, hardcoded, and the light half of the design
  /// system was complete, contrast-measured, tested and unreachable
  /// because of this one line. Every production construction in the
  /// workspace is `Surface::new(...)` with no `.on(...)`, so the default
  /// at the bottom of the stack was the only answer any operator ever
  /// got: ink chosen to be legible against `p-grey-900` (`#0F1A18`),
  /// emitted onto whatever the reader's terminal actually is.
  ///
  /// The ground now travels inside [`Capabilities`], which is what makes
  /// this a one-line change rather than four. A constructor that still
  /// decided would be the composition root's decision taken at the bottom
  /// of the stack, which is the shape `xi-output-architecture` forbids and
  /// the reason the capabilities are passed in at all.
  #[must_use]
  pub const fn new(capabilities: Capabilities) -> Self {
    Self {
      capabilities,
      ground: capabilities.ground(),
      measure: Measure::FALLBACK,
      policy: AmbiguousPolicy::OneCell,
    }
  }

  /// Tier 0, no colour, no redraw: the surface a golden test wants and
  /// the one a pipe gets.
  #[must_use]
  pub const fn plain() -> Self {
    Self::new(Capabilities::plain())
  }

  /// This surface on the stated ground.
  ///
  /// Kept, and kept taking a [`Scheme`] rather than a [`Ground`], because
  /// naming a scheme *is* declaring a ground: there is no third thing a
  /// caller could mean by it. [`Ground::declared`] is the conversion, and
  /// an override therefore resolves at full depth - a caller who said
  /// which way round the ground is has answered the question the cap
  /// exists to work around.
  ///
  /// This is the seam the scheme tests already use, and the one place a
  /// scheme may still be named. The guard in
  /// `xi-design-semantic`'s `tests/bdd_scheme_has_one_producer.rs` asserts
  /// that no non-test source names a scheme *variant*; the parameter type
  /// here is not a selection and is deliberately not what that guard
  /// looks at.
  #[must_use]
  pub const fn on(mut self, scheme: Scheme) -> Self {
    self.ground = Ground::declared(scheme);
    self
  }

  /// This surface at the stated width.
  #[must_use]
  pub const fn measuring(mut self, measure: Measure) -> Self {
    self.measure = measure;
    self
  }

  /// This surface under the stated ambiguity policy.
  #[must_use]
  pub const fn under(mut self, policy: AmbiguousPolicy) -> Self {
    self.policy = policy;
    self
  }

  /// What the terminal can be asked to do.
  #[must_use]
  pub const fn capabilities(self) -> Capabilities {
    self.capabilities
  }

  /// Which way round the ground is.
  ///
  /// This surface's own answer and not `capabilities().ground()`, which
  /// are the same value until [`on`](Self::on) has been called and must
  /// not be confused afterwards: an override that the capabilities
  /// overruled would not be an override.
  #[must_use]
  pub const fn ground(self) -> Ground {
    self.ground
  }

  /// What the terminal can be asked to do, as a tier.
  #[must_use]
  pub const fn tier(self) -> Tier {
    self.capabilities.tier()
  }

  /// How wide the surface is.
  #[must_use]
  pub const fn measure(self) -> Measure {
    self.measure
  }

  /// The declared ambiguity policy.
  #[must_use]
  pub const fn policy(self) -> AmbiguousPolicy {
    self.policy
  }

  /// The narrower of this surface's own width and `preferred`.
  ///
  /// Every wrap and every fit in this crate goes through here rather
  /// than reading a constant directly, and that is what makes
  /// [`Surface::measuring`] mean something. The two halves are both
  /// needed: `preferred` is the editorial limit for the kind of content
  /// (prose reads badly much wider than [`Measure::PROSE`], a frame is
  /// allowed [`Measure::FRAME`]), and the surface's own measure is the
  /// hard edge of the terminal. Taking the preferred one alone is how a
  /// 100-column frame note lands on an 80-column surface; taking the
  /// surface's alone is how prose ends up 200 columns wide on a
  /// maximised window.
  #[must_use]
  pub fn fitting(self, preferred: Measure) -> Measure {
    core::cmp::min(preferred, self.measure)
  }

  /// How many display columns `text` occupies here.
  ///
  /// Display columns, never bytes and never `char`s: `key.len()` is
  /// wrong for every non-ASCII label and `key.chars().count()` is wrong
  /// for every combining mark, and both are wrong silently.
  #[must_use]
  pub fn columns(self, text: &str) -> usize {
    columns(text, self.policy)
  }

  /// This surface as one whose columns line up, and which may therefore
  /// refuse content it cannot align.
  #[must_use]
  pub const fn aligned(self) -> AlignedSurface {
    AlignedSurface::under(self.policy)
  }
}

/// Which glyph says this severity.
///
/// The glyph and the hue are taken from the **same** row, which is the
/// whole of "a renderer owns both the glyph and the hue so the two
/// cannot disagree". A renderer that chose the character here and the
/// colour somewhere else would have two channels to keep in step and no
/// type stopping it.
#[must_use]
pub const fn role_of(outcome: Outcome) -> GlyphRole {
  match outcome {
    Outcome::Fail => GlyphRole::OutcomeFailed,
    Outcome::Warn => GlyphRole::NeedsAttention,
    Outcome::Info => GlyphRole::StateStated,
    Outcome::Ok => GlyphRole::OutcomeOk,
  }
}

/// Which glyph says this row state.
///
/// A pending row takes the waiting glyph rather than a blank: "a
/// declared step that has not started is still shown, because omitting
/// it would understate the work", and a row drawn with nothing in its
/// glyph column reads as a row that was dropped.
#[must_use]
pub const fn role_of_state(state: &RowState) -> GlyphRole {
  match state {
    RowState::Settled(outcome) => role_of(*outcome),
    RowState::Pending => GlyphRole::WorkWaiting,
    RowState::Running => GlyphRole::OutcomeInFlight,
    RowState::Skipped(_) => GlyphRole::StateStated,
  }
}

/// Which token a path reference resolves.
///
/// `None` for a path inside a runnable command line, where "the
/// enclosing construct owns the ink" - the one `PathKind` `xi-design-semantic`
/// deliberately gives no atom.
#[must_use]
pub const fn token_of_path(path: &PathRef) -> Option<ComponentToken> {
  match path.kind() {
    PathKind::Worktree => Some(ComponentToken::AtPathWork),
    PathKind::Input { .. } => Some(ComponentToken::AtPathInput),
    PathKind::Store => Some(ComponentToken::AtPathStore),
    PathKind::Argv => None,
  }
}

/// Which token an origin resolves.
#[must_use]
pub const fn token_of_origin(origin: &Origin) -> ComponentToken {
  match origin {
    Origin::Local => ComponentToken::AtOriginLocal,
    Origin::Remote(_) => ComponentToken::AtOriginRemote,
  }
}

/// Which token a timing resolves.
///
/// Two tokens and one intention, which is task 4.7 arriving at a
/// renderer: the `~` [`show_timing`] puts in front of a prediction is
/// the channel that carries the distinction, and it survives having
/// colour stripped.
#[must_use]
pub const fn token_of_timing(timing: Timing) -> ComponentToken {
  match timing {
    Timing::Measured(_) => ComponentToken::AtDur,
    Timing::Predicted(_) => ComponentToken::AtDurPred,
  }
}

/// A duration, spelled the way the design spells one.
///
/// Under a minute it is seconds with one decimal; above, minutes and
/// whole seconds. A prediction carries a leading `~` and nothing else:
/// see [`token_of_timing`].
#[must_use]
pub fn show_timing(timing: Timing) -> String {
  let tilde = if timing.is_predicted() { "~" } else { "" };
  let total = timing.duration().as_secs();
  let minutes = total / 60;
  let seconds = total % 60;
  if minutes == 0 {
    let tenths = timing.duration().subsec_millis() / 100;
    return format!("{tilde}{seconds}.{tenths}s");
  }
  format!("{tilde}{minutes}m{seconds:02}s")
}

/// A path, spelled by what kind of path it is.
///
/// A delegation on purpose. The prefix rule - `./` for the working
/// tree, the input for a path from an input, never both - belongs to
/// the facade that owns [`PathRef`], and a second copy here is how a
/// path comes to be spelled `./modules/base.nix` through `Plain` and
/// `modules/base.nix` through `Line`. This crate styles the spelling;
/// it does not decide it.
#[must_use]
pub fn show_path(path: &PathRef) -> String {
  path.spelled()
}

/// A rung of the precedence ladder, with the file behind it when it has
/// one.
///
/// One spelling for the crate. It was written twice - once for a plan
/// row and once for a config location - and a frame that carries a rung
/// on its `:::` row would have made three.
#[must_use]
pub fn show_rung(rung: &Rung) -> String {
  rung.source.as_ref().map_or_else(
    || rung.name.clone(),
    |source| format!("{} ({source})", rung.name),
  )
}

/// An origin, spelled as one of two values of one column.
#[must_use]
pub fn show_origin(origin: &Origin) -> String {
  match origin {
    Origin::Local => "local".to_owned(),
    Origin::Remote(host) => format!("@{host}"),
  }
}

/// The only thing in this crate that writes.
pub struct Pen<'a> {
  out:     &'a mut dyn fmt::Write,
  surface: Surface,
}

impl fmt::Debug for Pen<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Pen")
      .field("surface", &self.surface)
      .finish()
  }
}

impl<'a> Pen<'a> {
  /// A pen writing into `out` on `surface`.
  pub fn new(out: &'a mut dyn fmt::Write, surface: Surface) -> Self {
    Self { out, surface }
  }

  /// The surface being drawn on.
  #[must_use]
  pub const fn surface(&self) -> Surface {
    self.surface
  }

  /// Write text that carries no meaning of its own: a separator, a
  /// label the enclosing component owns, a run of padding.
  ///
  /// # Crate-private, and that is the everything-is-a-token rule at this
  /// joint
  ///
  /// This crate's own documentation used to record `plain` as the hole in
  /// its guarantee:
  ///
  /// > What it cannot stop is a consumer typing the character itself into
  /// > `Pen::plain` ... so the claim is "no path through this crate's
  /// > API", not "no bytes in that shape can ever be emitted".
  ///
  /// The plan was to narrow it to a `Prose` newtype whose constructor
  /// refused glyphs and delimiters. Measured before building that:
  /// `plain` has **zero** callers outside
  /// `design-system/component/src/`. All eighty-five call sites are this
  /// crate's own primitives and components, no test outside reaches it,
  /// and neither `xi` nor `xi-live` names [`Pen`] at all.
  ///
  /// So the newtype was unnecessary, and `pub(crate)` is strictly
  /// stronger than it would have been: a wrapper still lets a caller
  /// write arbitrary prose through a constructor, where this lets them
  /// write nothing. The hole the documentation described had in fact
  /// been closed by the tier split, which put `Pen` out of every
  /// consumer's reach; what remained was to stop advertising it.
  ///
  /// `Prose` still exists and is still right, as the *atom* that says a
  /// sentence takes the body ink. Who may write bytes is a different
  /// question from what a sentence resolves to.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub(crate) fn plain(&mut self, text: &str) -> fmt::Result {
    self.out.write_str(text)
  }

  /// Write `text` as the value `token` names.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn inked(&mut self, token: ComponentToken, text: &str) -> fmt::Result {
    let (scheme, depth) = self.surface.ground.resolution();
    let ink = token.intention().ink(scheme);
    sgr::inked(self.out, self.surface.capabilities, depth, ink, text)
  }

  /// Write `text` in the ink `role` resolves, without the glyph.
  ///
  /// For the channel that sits *beside* a glyph and must agree with it:
  /// the severity word on a status row, the carets under a span, the
  /// prose of a note. The ink comes from the same row the glyph comes
  /// from, so the two cannot be chosen in two places and therefore
  /// cannot disagree - which is the property [`Pen::glyph`] exists for,
  /// applied to the text channel.
  ///
  /// This is also the only way to put a severity hue on arbitrary text
  /// from outside `xi-design-semantic`:
  /// [`Intention`](xi_design_semantic::Intention) has no public constructor
  /// and [`ComponentToken`](xi_design_semantic::ComponentToken) has no
  /// severity row, so a meaning is reached through the glyph table or not at
  /// all.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn roled(&mut self, role: GlyphRole, text: &str) -> fmt::Result {
    let (scheme, depth) = self.surface.ground.resolution();
    let ink = role.intention().ink(scheme);
    sgr::inked(self.out, self.surface.capabilities, depth, ink, text)
  }

  /// Write the glyph that carries `role`, in the ink that role resolves.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn glyph(&mut self, role: GlyphRole) -> fmt::Result {
    self.roled(role, glyphs::text(role))
  }

  /// Write `text` as a link to `uri`, falling back to plain text below
  /// [`Tier::Hyperlinks`].
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn linked(
    &mut self,
    token: ComponentToken,
    uri: &str,
    text: &str,
  ) -> fmt::Result {
    if self.surface.capabilities.tier() < Tier::Hyperlinks {
      return self.inked(token, text);
    }
    // The ink is still the token's: a hyperlink changes how the bytes
    // are delimited, never what the value means.
    let (scheme, depth) = self.surface.ground.resolution();
    let ink = token.intention().ink(scheme);
    let mut inner = String::new();
    sgr::inked(&mut inner, self.surface.capabilities, depth, ink, text)?;
    sgr::linked(self.out, self.surface.capabilities, uri, &inner)
  }

  /// Open a line at `indent`.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn indent(&mut self, indent: Indent) -> fmt::Result {
    self.spaces(usize::from(indent.get()))
  }

  /// Separate two things on one line.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn gap(&mut self, gap: Gap) -> fmt::Result {
    self.spaces(usize::from(gap.get()))
  }

  /// Pad `written` columns out to `width`.
  ///
  /// Exactly `width` columns are occupied when it returns, and no
  /// separator is written: a caller that wants one asks for it with
  /// [`Pen::gap`], because the gap between two columns is the enclosing
  /// component's decision and not this function's.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn pad_to(&mut self, written: usize, width: usize) -> fmt::Result {
    self.spaces(width.saturating_sub(written))
  }

  /// Write `text` into whatever columns remain after `used`, stating the
  /// omission when it did not all fit.
  ///
  /// The in-line half of "every truncating component owns an elision",
  /// and the only way to put caller-supplied text into a column in this
  /// crate. [`Fitted`] measures the drop itself and reserves one column
  /// for the marker, so the marked result is exactly as wide as the room
  /// it was given; the marker is
  /// [`GlyphRole::ColumnElision`](xi_design_semantic::GlyphRole), which means
  /// "this line was cut short" rather than the `...` that would claim a
  /// *sequence* was capped.
  ///
  /// `used` is how many columns this line has already spent - its indent,
  /// its key column, its gaps. The budget is the surface's own measure minus
  /// that, which is why a narrow surface truncates where a wide one does
  /// not.
  ///
  /// # Why it takes a token
  ///
  /// Because it is "the only way to put caller-supplied text into a column
  /// in this crate", and for a while it wrote that text through
  /// [`Pen::plain`] - so every fitted column was the one run of bytes on
  /// the surface wearing no ink at all. An inventory member's description,
  /// a key/value row's text, a frame's note and a flag's explanation were
  /// all drawn with whatever ink the escape before them happened to leave
  /// set.
  ///
  /// Found by a test asserting that every fact in an inventory row is
  /// preceded by an SGR. Three of the four were; the description was not,
  /// and it was the one the reader spends the most time on.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn fitted(
    &mut self,
    token: ComponentToken,
    text: &str,
    used: usize,
  ) -> fmt::Result {
    let room = usize::from(self.surface.measure.get()).saturating_sub(used);
    let fitted = Fitted::to(text, room, self.surface.policy);
    self.inked(token, fitted.kept())?;
    if fitted.is_truncated() {
      self.glyph(GlyphRole::ColumnElision)?;
    }
    Ok(())
  }

  /// End the line.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn newline(&mut self) -> fmt::Result {
    self.out.write_str("\n")
  }

  /// Leave vertical space between two blocks.
  ///
  /// # Errors
  ///
  /// Propagates whatever the underlying writer returns.
  pub fn vertical(&mut self, space: VerticalSpace) -> fmt::Result {
    for _ in 0..space.get() {
      self.newline()?;
    }
    Ok(())
  }

  /// The underlying writer.
  ///
  /// Crate-private, and the one place it is used is
  /// [`write_envelope`](crate::write_envelope): a machine payload is the
  /// one block that must not consult the surface, so it is handed the
  /// writer and nothing else.
  pub(crate) fn writer(&mut self) -> &mut dyn fmt::Write {
    self.out
  }

  fn spaces(&mut self, n: usize) -> fmt::Result {
    for _ in 0..n {
      self.out.write_str(" ")?;
    }
    Ok(())
  }
}
