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
//! # What is left, and what it is waiting on
//!
//! [`Icon`], and three functions that compose it into a line. `Icon` is
//! the problem: it fuses three of the facade's vocabularies into one enum,
//! which is why its remaining call sites cannot be swapped mechanically.
//! Each one has to say which of the three it meant.
//!
//! | `Icon` | the facade | what it actually says |
//! | ------ | ---------- | --------------------- |
//! | `Success` | `Outcome::Ok` | a verdict |
//! | `Error` | `Outcome::Fail` | a verdict |
//! | `Warn` | `Outcome::Warn` | a verdict |
//! | `Info` | `Outcome::Info` | a verdict |
//! | `Loading` | `RowState::Running` | a *state*, not a verdict |
//! | `Added` | `Change::Added` | a *diff row*, not a verdict |
//! | `Removed` | `Change::Removed` | a diff row |
//! | `Changed` | `Change::Changed` | a diff row |
//!
//! [`render_with_label`](Icon::render_with_label) is the other thing
//! waiting: it writes `[{label}]`, which is the bracketed-label defect
//! section 8.1 removed from `xi show`. The replacement wants a delimited
//! label row over arbitrary text, and `FlagLabel` is not it - that
//! molecule has exactly two values. Bead xi-txm6.8.4 carries both.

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
  #[must_use]
  pub fn render(self) -> String {
    self.glyph().to_owned()
  }

  /// The icon followed by a bracketed label.
  ///
  /// The bracket is the defect, and it is the same one section 8.1 removed
  /// from `xi show`: a delimiter chosen at a call site. It survives here
  /// because the replacement is a row that does not exist yet - a delimited
  /// label over arbitrary text, where `FlagLabel` has exactly two values -
  /// and inventing one at this call site is what the rule forbids.
  #[must_use]
  pub fn render_with_label(self, label: &str) -> String {
    format!("{} [{label}]", self.glyph())
  }
}

/// Format a status line: the icon, then the message.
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
