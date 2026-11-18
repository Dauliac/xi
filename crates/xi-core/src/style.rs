//! Status icons, and what is left of the shell the ink used to live in.
//!
//! # The shell is gone
//!
//! Task 14.2 stripped every styling decision taken outside the UI
//! definition, and left this module as identity functions: a `color`
//! module of empty strings, `bold`/`dim`/`colored` returning their input,
//! `Icon::color` returning `""`. The stated reason was that they were
//! "kept as identity functions rather than deleted so that the six
//! consuming crates keep compiling while their own owners remove the call
//! sites".
//!
//! Those owners finished. Measured before deleting: `style::bold`,
//! `style::dim`, `style::colored`, `Icon::color` and all eight `color::*`
//! constants had **zero** call sites outside this file. The sentence had
//! stopped being true and the shell was being maintained for nobody - the
//! same thing that was true of `PackageDiff::to_notification_raw`, found
//! the same way.
//!
//! `style::color` does still appear in `xi-search`'s tests, and
//! deliberately: it is a *banned token* in a list that fails the build if
//! one reappears. A guard naming something that no longer exists is the
//! guard working.
//!
//! # What is left, and what each site is blocked on
//!
//! [`Icon`], its three methods, and two free functions that compose it
//! into a line. The needles `Icon::`, `style::Icon`, `status_line`,
//! `labeled_status` and `render_with_label`, grepped over `crates/` and
//! `design-system/` and then discounting doc comments, prose, and one
//! banned-token list, find **four live call sites, in three files, in two
//! crates**. Two of this module's items are named by none of them.
//!
//! ## The four
//!
//! - `xi-core/src/cache.rs:473` and `:500`, two [`labeled_status`] calls in
//!   `drain_notification`. The view model is buildable out of what the facade
//!   exports today; what is missing is the hand-off. `drain_notification`
//!   returns `Option<String>` and `crates/xi/src/lib.rs:260` writes it with
//!   `sink.line`, so the port is `-> Option<View>` plus a render loop through
//!   `crates/xi/src/live.rs::renderer()` at the root, and both of those files
//!   are outside this crate. While here: that function's own doc still promises
//!   "a rendered, colored string", which 14.2 made false.
//! - `xi-develop/src/daemon/protocol.rs:135`,
//!   [`render_with_label`](Icon::render_with_label) in `Notification::render`.
//!   Blocked on the facade, and the only one of the four that genuinely is. See
//!   *The bracket* below.
//! - `xi-develop/src/lib.rs:285`, `Icon::Info.glyph()` as the header of `fn
//!   list`'s package table. Not blocked on the facade at all: `Inventory` and
//!   `InventoryItem` exist and are the shape. Blocked on scope, because that
//!   glyph is one byte of a table that also measures its own column with
//!   `{:<width$}` and reaches for `glyph::ELISION`, and porting the glyph alone
//!   would leave one table half drawn here and half drawn a tier up.
//!
//! A fifth hit, `xi-develop/src/diff.rs:453`, is not a call site: it is
//! the string `"style::Icon"` in a banned-token list inside that file's
//! own tests. Like `style::color` in `xi-search`, a guard naming this
//! module is the guard working.
//!
//! ## Two items no caller names
//!
//! [`status_line`] and [`Icon::render`] have zero call sites outside this
//! file. The only mention of either anywhere is a doc comment at
//! `xi-develop/src/ui.rs:22`, recording that its own five helpers used to
//! call `status_line` and that a later phase deletes it. They are
//! therefore deletable on their own, ahead of the four call sites above,
//! and this paragraph exists so the next pass does not have to measure
//! again. They survive this one only because it was scoped to deleting the
//! module whole, which those four still prevent.
//!
//! ## Why `Icon` cannot be swapped mechanically
//!
//! Because it fuses three of the facade's vocabularies into one enum, so
//! every call site has to say which of the three it meant.
//!
//! | `Icon` | the facade | what it actually says | live |
//! | ------ | ---------- | --------------------- | ---- |
//! | `Success` | `Outcome::Ok` | a verdict | 2 |
//! | `Error` | `Outcome::Fail` | a verdict | 2 |
//! | `Warn` | `Outcome::Warn` | a verdict | 1 |
//! | `Info` | `Outcome::Info` | a verdict | 2 |
//! | `Loading` | `RowState::Running` | a *state*, not a verdict | 1 |
//! | `Added` | `Change::Added` | a *diff row*, not a verdict | 0 |
//! | `Removed` | `Change::Removed` | a diff row | 0 |
//! | `Changed` | `Change::Changed` | a diff row | 0 |
//!
//! The `Change` column is already dead: three of the eight variants have
//! no caller, so in practice the fusion is two vocabularies deep rather
//! than three. `Loading` is the row with no mechanical answer even in
//! principle. The design system's reply to "in flight" is a frame over a
//! pinned region, not a mark on an append-only line, which is why it maps
//! onto a `RowState` and onto no `Outcome` at all;
//! `crates/xi/src/cache/mod.rs:418` records the same finding from the
//! other side, having had to spell out why a line announcing that work is
//! starting is `Outcome::Info`.
//!
//! ## The bracket
//!
//! [`render_with_label`](Icon::render_with_label) writes `[{label}]`,
//! which is the bracketed-label defect section 8.1 removed from
//! `xi show`. It survives because its replacement does not exist: the
//! facade has no row for a delimited label over arbitrary text.
//! `FlagLabel` is not it, twice over. It wraps a single `bool`, so it has
//! exactly two words, `default` and `dirty`; and it lives in
//! `design-system/semantic`, which a consumer may not name. Inventing the
//! row at a call site is what the rule forbids, so the site waits.
//!
//! Where it survives the label is load bearing, which is what makes this a
//! facade gap rather than a deletion. `Notification::render`'s four
//! callers are all in `xi-develop/src/prompt.rs`, writing asynchronously
//! into a shell prompt interleaved with whatever else writes there, so
//! `[xi]` is the one thing saying who is speaking. No protocol change is
//! needed to finish it: `PromptResponse.notifications` carries
//! `Notification` values and the daemon never calls `render`, so the model
//! already crosses the socket and only the client-side rendering is left.
//!
//! Bead xi-txm6.8.4 owns deleting this module, and closes when the four
//! call sites above are ported.

use crate::glyph;

/// Status icons: one meaning each, resolved from [`crate::glyph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
  /// The step finished as asked. See [`glyph::OUTCOME_OK`].
  Success,
  /// The step did not finish. See [`glyph::OUTCOME_FAILED`].
  Error,
  /// Work is still running. See [`glyph::OUTCOME_IN_FLIGHT`].
  Loading,
  /// The operator has to look at this. See [`glyph::NEEDS_ATTENTION`].
  Warn,
  /// A state with no verdict attached. See [`glyph::STATE_STATED`].
  Info,
  /// Present here, absent there. See [`glyph::DELTA_ADDED`].
  Added,
  /// Absent here, present there. See [`glyph::DELTA_REMOVED`].
  Removed,
  /// Present on both sides, and different. See [`glyph::DELTA_CHANGED`].
  Changed,
}

impl Icon {
  /// The glyph this icon means, out of the one table.
  ///
  /// No character is typed here. `crates/xi-core/tests/bdd_glyph_table.rs`
  /// is what stops one from being.
  #[must_use]
  pub const fn glyph(self) -> &'static str {
    match self {
      Self::Success => glyph::OUTCOME_OK,
      Self::Error => glyph::OUTCOME_FAILED,
      Self::Loading => glyph::OUTCOME_IN_FLIGHT,
      Self::Warn => glyph::NEEDS_ATTENTION,
      Self::Info => glyph::STATE_STATED,
      Self::Added => glyph::DELTA_ADDED,
      Self::Removed => glyph::DELTA_REMOVED,
      Self::Changed => glyph::DELTA_CHANGED,
    }
  }

  /// The icon, monochrome: just [`Icon::glyph`].
  ///
  /// Measured at zero call sites outside this file, which makes it
  /// deletable ahead of the rest of the module. It is reached only through
  /// [`status_line`], which has no caller either.
  #[must_use]
  pub fn render(self) -> String {
    self.glyph().to_owned()
  }

  /// The icon followed by a bracketed label.
  ///
  /// The bracket is the defect, and it is the same one section 8.1 removed
  /// from `xi show`: a delimiter chosen at a call site. It survives here
  /// because the replacement is a row that does not exist yet - a delimited
  /// label over arbitrary text, where `FlagLabel` wraps one `bool` and so
  /// has exactly two values - and inventing one at this call site is what
  /// the rule forbids.
  ///
  /// One live caller, `xi-develop/src/daemon/protocol.rs:135`, where the
  /// label is load bearing. The module documentation carries the argument
  /// and the measurement; `protocol.rs` cites this item for the blocker,
  /// so the blocker stays stated here.
  #[must_use]
  pub fn render_with_label(self, label: &str) -> String {
    format!("{} [{label}]", self.glyph())
  }
}

/// Format a status line: the icon, then the message.
///
/// Measured at zero call sites outside this file. `xi-develop/src/ui.rs`
/// held the last five and ported them to `xi_view::Note` through a
/// renderer; its module doc still names this function as the thing it
/// stopped calling. That makes this, and the [`Icon::render`] it is the
/// only caller of, deletable without waiting for the three ports still
/// outstanding.
#[must_use]
pub fn status_line(icon: Icon, message: &str) -> String {
  format!("{} {message}", icon.render())
}

/// Format a labelled status line: the icon, its label, the message.
#[must_use]
pub fn labeled_status(icon: Icon, label: &str, message: &str) -> String {
  format!("{} {message}", icon.render_with_label(label))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_icon_resolves_through_the_glyph_table() {
    for icon in ICONS {
      assert!(
        glyph::row_for_text(icon.glyph()).is_some(),
        "{icon:?} prints a glyph with no row in glyph::TABLE"
      );
    }
  }

  /// Scenario: every icon still means exactly one thing.
  ///
  /// Eight variants, eight distinct glyphs. The reason this is worth
  /// asserting is the table in this module's documentation: the eight are
  /// three different facade vocabularies fused together, and two of them
  /// collapsing onto one glyph is how that fusion would start to hide.
  #[test]
  fn no_two_icons_share_a_glyph() {
    let glyphs: std::collections::BTreeSet<&str> =
      ICONS.iter().map(|icon| icon.glyph()).collect();
    assert_eq!(glyphs.len(), ICONS.len(), "two icons print one glyph");
  }

  #[test]
  fn render_carries_no_escape() {
    for rendered in [
      Icon::Success.render(),
      Icon::Error.render_with_label("cache"),
      status_line(Icon::Warn, "look here"),
      labeled_status(Icon::Info, "sources", "stated"),
    ] {
      assert!(
        !rendered.contains('\u{1b}'),
        "output went monochrome in 14.2; {rendered:?} still carries an escape"
      );
    }
  }

  #[test]
  fn a_labelled_icon_keeps_its_label() {
    let rendered = Icon::Error.render_with_label("cache");
    assert!(rendered.contains("cache"));
    assert!(rendered.starts_with(Icon::Error.glyph()));
  }

  /// Scenario: the identity shell is gone, not hidden.
  ///
  /// `color`, `bold`, `dim`, `colored` and `Icon::color` were deleted after
  /// being measured at zero call sites outside this file. This reads the
  /// source rather than the API, because a re-added identity function would
  /// compile and would pass every other test here.
  #[test]
  fn no_identity_wrapper_came_back() {
    let source = include_str!("style.rs");
    // The non-test half only. This list of banned strings is itself in
    // this file, so a scan over the whole of it finds every one of them
    // and fails for the wrong reason.
    let body = source
      .split("#[cfg(test)]")
      .next()
      .expect("the file has a non-test half");
    let code: String = body
      .lines()
      .map(|line| line.split("//").next().unwrap_or_default())
      .collect::<Vec<_>>()
      .join("\n");

    for gone in [
      "pub mod color",
      "pub fn bold",
      "pub fn dim",
      "pub fn colored",
      "fn color(self)",
    ] {
      assert!(
        !code.contains(gone),
        "{gone} is back. It was deleted because it decided nothing and had no \
         caller; a reintroduction is a styling decision moving back out of \
         the design system"
      );
    }
  }

  /// Every icon, for the scenarios that have to cover all of them.
  const ICONS: &[Icon] = &[
    Icon::Success,
    Icon::Error,
    Icon::Loading,
    Icon::Warn,
    Icon::Info,
    Icon::Added,
    Icon::Removed,
    Icon::Changed,
  ];
}
