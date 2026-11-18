//! Status icons, and the compatibility shell left where the ink used to
//! be.
//!
//! # What changed here, and why it looks half-demolished
//!
//! Task 14.2 strips every styling decision taken outside the UI
//! definition: "output goes deliberately monochrome for the duration;
//! `Plain` is the renderer specified first anyway, so this is the baseline
//! it will be measured against, not a regression."
//!
//! This module was the workspace's second styling vocabulary, built out of
//! raw SGR escapes rather than out of `yansi`. The inventory gate cannot
//! see it - "a raw SGR escape typed into a format string" is on its own
//! list of blind spots - which makes it exactly the kind of thing that
//! survives a demolition measured only by a counter. So the ink is gone
//! from here too:
//!
//! * [`color`]'s constants are now empty strings. The names stay because six
//!   crates still pass them to [`colored`]; the escapes do not.
//! * [`bold`], [`dim`] and [`colored`] return their input unchanged.
//! * [`Icon::render`] returns the glyph and nothing else.
//!
//! They are kept as identity functions rather than deleted so that the
//! six consuming crates keep compiling while their own owners remove the
//! call sites. Nothing here decides anything any more; when the last call
//! site is gone, so is the file.
//!
//! # What did not get demolished
//!
//! [`Icon`] itself. A status glyph is vocabulary, not styling, and task
//! 14.5 gives it one governed home: every variant now resolves through
//! [`crate::glyph`], so the character is chosen by the table rather than
//! by whoever typed it. `xi-design-semantic` (task 4.4) is where the
//! icon-to-ink pairing eventually lands, with the ink attached again on the far
//! side of the capability cascade.

use crate::glyph;

/// Where the ANSI colour codes used to be.
///
/// Every constant is the empty string. The module is retained only so the
/// sibling crates that still write `style::colored(text,
/// style::color::GREEN)` keep compiling until their owners delete the call
/// site; see this module's own documentation.
pub mod color {
  /// Formerly red. Now nothing.
  pub const RED: &str = "";
  /// Formerly green. Now nothing.
  pub const GREEN: &str = "";
  /// Formerly yellow. Now nothing.
  pub const YELLOW: &str = "";
  /// Formerly blue. Now nothing.
  pub const BLUE: &str = "";
  /// Formerly white. Now nothing.
  pub const WHITE: &str = "";
  /// Formerly bold. Now nothing.
  pub const BOLD: &str = "";
  /// Formerly dim. Now nothing.
  pub const DIM: &str = "";
  /// Formerly a reset. Now nothing, because there is nothing to reset.
  pub const RESET: &str = "";
}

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

  /// Formerly this icon's ANSI colour. Now the empty string.
  ///
  /// Retained for the call sites in other crates that still ask; see this
  /// module's own documentation.
  #[must_use]
  pub const fn color(self) -> &'static str {
    ""
  }

  /// The icon, monochrome: just [`Icon::glyph`].
  #[must_use]
  pub fn render(self) -> String {
    self.glyph().to_owned()
  }

  /// The icon followed by a bracketed label: `"✓ [xi]"`.
  #[must_use]
  pub fn render_with_label(self, label: &str) -> String {
    format!("{} [{label}]", self.glyph())
  }
}

/// Formerly bold. Now `text`, unchanged.
#[must_use]
pub fn bold(text: &str) -> String {
  text.to_owned()
}

/// Formerly dim. Now `text`, unchanged.
#[must_use]
pub fn dim(text: &str) -> String {
  text.to_owned()
}

/// Formerly `text` in `ansi_color`. Now `text`, unchanged; the colour
/// argument is ignored.
#[must_use]
pub fn colored(text: &str, _ansi_color: &str) -> String {
  text.to_owned()
}

/// Format a status line: `"{icon} {message}"`.
#[must_use]
pub fn status_line(icon: Icon, message: &str) -> String {
  format!("{} {message}", icon.render())
}

/// Format a labelled status line: `"{icon} [{label}] {message}"`.
#[must_use]
pub fn labeled_status(icon: Icon, label: &str, message: &str) -> String {
  format!("{} {message}", icon.render_with_label(label))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_icon_resolves_through_the_glyph_table() {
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
    for icon in ICONS {
      assert!(
        glyph::row_for_text(icon.glyph()).is_some(),
        "{icon:?} prints a glyph with no row in glyph::TABLE"
      );
    }
  }

  #[test]
  fn render_carries_no_escape() {
    for rendered in [
      Icon::Success.render(),
      Icon::Error.render_with_label("cache"),
      bold("hello"),
      dim("path"),
      colored("text", color::GREEN),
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
  fn the_identity_wrappers_are_the_identity() {
    assert_eq!(bold("hello"), "hello");
    assert_eq!(dim("path"), "path");
    assert_eq!(colored("text", color::RED), "text");
  }

  #[test]
  fn a_labelled_icon_keeps_its_label() {
    let rendered = Icon::Error.render_with_label("cache");
    assert!(rendered.contains("[cache]"));
    assert!(rendered.starts_with(Icon::Error.glyph()));
  }
}
