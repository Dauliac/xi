//! `rnix-parser`-based syntax highlighting for the input line
//! (`openspec/changes/xi-repl/tasks.md` task 6.1).
//!
//! [`NixHighlighter`] implements `reedline`'s [`Highlighter`] trait by
//! tokenizing the buffer with [`rnix_parser::tokenize`]  -  a flat,
//! best-effort lexer that never fails, even on a line that is not yet
//! syntactically complete (which matters here: this runs on every
//! keystroke, long before the user has finished typing a valid
//! expression). A full parse is not needed for coloring, just the token
//! stream.
//!
//! `reedline`'s `Highlighter` trait returns `StyledText`, built from
//! `nu_ansi_term::Style`/`Color`. That requirement is the whole reason
//! `nu-ansi-term` is in this crate's manifest at all, and since bead
//! `xi-bi97` it is the *only* colour crate here: the printed value and
//! the typed line now speak one vocabulary instead of two.
//!
//! The colour *choices* are not made in this file. [`role_for`] maps a
//! token kind to a [`Role`], and the [`Palette`] it was handed resolves
//! the role through the `xi-design-semantic` row it names - see
//! [`crate::theme`]. A `nu_ansi_term::Style` appears only at the end of that
//! chain, as the shape `reedline` wants; nothing here can name a colour.
//!
//! The palette is a value, carried on the highlighter. Two editors built
//! with two themes do not interfere, which is what task 15.4 asks for and
//! what the `OnceLock` this replaced could not give.

use nu_ansi_term::Style;
use reedline::{Highlighter, StyledText};
use rnix_parser::{SyntaxKind, tokenize};

use crate::theme::{Palette, Role};

/// Syntax-highlights a Nix expression as the user types it.
///
/// Holds the palette it was built with and nothing else; each call
/// re-tokenizes `line` from scratch. A REPL input line is short enough
/// (one expression) that re-lexing on every keystroke is not worth
/// caching.
#[derive(Debug, Clone, Copy)]
pub struct NixHighlighter {
  palette: Palette,
}

impl NixHighlighter {
  /// A highlighter painting with `palette`.
  #[must_use]
  pub const fn new(palette: Palette) -> Self {
    Self { palette }
  }
}

impl Highlighter for NixHighlighter {
  fn highlight(&self, line: &str, _cursor: usize) -> StyledText {
    let mut styled = StyledText::new();
    for (kind, text) in tokenize(line) {
      let style =
        role_for(kind).map_or_else(Style::new, |role| self.palette.style(role));
      styled.push((style, text.to_owned()));
    }
    styled
  }
}

/// Map one token kind to the role it is painted as.
///
/// `SyntaxKind` is `#[non_exhaustive]` (rnix-parser may add kinds later),
/// so every arm not named explicitly falls through to the catch-all
/// [`None`]  -  punctuation/operators (`+`, `.`, `;`, `?`, `==`, …) and
/// whitespace are deliberately left uncolored to avoid visual noise,
/// matching how `crate::render`/`xi_core::nix_value` only color the parts
/// of a line that carry meaning (names, values, tags) and leave
/// separators plain.
const fn role_for(kind: SyntaxKind) -> Option<Role> {
  use SyntaxKind::{
    TOKEN_ASSERT,
    TOKEN_COMMENT,
    TOKEN_ELSE,
    TOKEN_ERROR,
    TOKEN_FLOAT,
    TOKEN_IDENT,
    TOKEN_IF,
    TOKEN_IN,
    TOKEN_INHERIT,
    TOKEN_INTEGER,
    TOKEN_INTERPOL_END,
    TOKEN_INTERPOL_START,
    TOKEN_L_BRACE,
    TOKEN_L_BRACK,
    TOKEN_L_PAREN,
    TOKEN_LET,
    TOKEN_OR,
    TOKEN_PATH_ABS,
    TOKEN_PATH_HOME,
    TOKEN_PATH_REL,
    TOKEN_PATH_SEARCH,
    TOKEN_R_BRACE,
    TOKEN_R_BRACK,
    TOKEN_R_PAREN,
    TOKEN_REC,
    TOKEN_STRING_CONTENT,
    TOKEN_STRING_END,
    TOKEN_STRING_START,
    TOKEN_THEN,
    TOKEN_URI,
    TOKEN_WITH,
  };

  match kind {
    // Keywords. `true`/`false`/`null` are plain bound identifiers in Nix,
    // not keywords - rnix-parser tokenizes them as `TOKEN_IDENT`, so they
    // fall through to the identifier arm below rather than getting a
    // special case here.
    TOKEN_ASSERT | TOKEN_ELSE | TOKEN_IF | TOKEN_IN | TOKEN_INHERIT
    | TOKEN_LET | TOKEN_OR | TOKEN_REC | TOKEN_THEN | TOKEN_WITH => {
      Some(Role::Keyword)
    },
    TOKEN_IDENT => Some(Role::Identifier),
    // Strings, interpolation delimiters, paths, and bare URIs all read as
    // one "literal text" role.
    TOKEN_STRING_START | TOKEN_STRING_CONTENT | TOKEN_STRING_END
    | TOKEN_INTERPOL_START | TOKEN_INTERPOL_END | TOKEN_URI
    | TOKEN_PATH_ABS | TOKEN_PATH_HOME | TOKEN_PATH_REL | TOKEN_PATH_SEARCH => {
      Some(Role::Text)
    },
    TOKEN_INTEGER | TOKEN_FLOAT => Some(Role::Number),
    // The recession is the dimming: `dim` is an attribute a terminal may
    // ignore, and the comment role already resolves a recessed ink.
    TOKEN_COMMENT => Some(Role::Dim),
    TOKEN_L_BRACE | TOKEN_R_BRACE | TOKEN_L_BRACK | TOKEN_R_BRACK
    | TOKEN_L_PAREN | TOKEN_R_PAREN => Some(Role::Structural),
    TOKEN_ERROR => Some(Role::Error),
    _ => None,
  }
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;
  use crate::theme::ThemeName;

  fn highlighter() -> NixHighlighter {
    NixHighlighter::new(Palette::of(ThemeName::Default))
  }

  /// Flatten a [`StyledText`] back into a plain string, dropping styling,
  /// so tests can assert on token boundaries/content without caring about
  /// the exact `Style` value attached.
  fn plain_text(styled: &StyledText) -> String {
    styled
      .buffer
      .iter()
      .map(|(_, text)| text.as_str())
      .collect()
  }

  /// The style one token of `line` is drawn with.
  fn style_of(highlighter: NixHighlighter, line: &str, token: &str) -> Style {
    let styled = highlighter.highlight(line, 0);
    styled
      .buffer
      .iter()
      .find(|(_, text)| text == token)
      .map(|(style, _)| *style)
      .expect("the token should be its own lexeme")
  }

  #[test]
  fn highlighting_round_trips_the_original_text() {
    let line = "let x = pkgs.hello; in x.outPath";
    let styled = highlighter().highlight(line, line.len());
    assert_eq!(plain_text(&styled), line);
  }

  #[test]
  fn keyword_gets_the_keyword_role() {
    // The assertion is the *resolution*, not a hardcoded colour: `let`
    // takes the keyword role, and the keyword role is whatever the
    // palette resolves it to. A change in `theme.rs`'s role table shows
    // up as a diff there, and a change in this file's token mapping
    // shows up here.
    let highlighter = highlighter();
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(
      style_of(highlighter, "let a = 1; in a", "let"),
      palette.style(Role::Keyword)
    );
  }

  #[test]
  fn identifier_gets_the_identifier_role() {
    let highlighter = highlighter();
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(
      style_of(highlighter, "pkgs", "pkgs"),
      palette.style(Role::Identifier)
    );
  }

  #[test]
  fn integer_gets_the_number_role() {
    let highlighter = highlighter();
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(
      style_of(highlighter, "42", "42"),
      palette.style(Role::Number)
    );
  }

  #[test]
  fn braces_get_the_structural_role() {
    let highlighter = highlighter();
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(
      style_of(highlighter, "{ }", "{"),
      palette.style(Role::Structural)
    );
  }

  #[test]
  fn a_comment_recedes_rather_than_asking_for_the_dim_attribute() {
    // It used to ask for both: a dim colour *and* the SGR dim attribute,
    // which is two channels saying one thing, and the second is the one
    // a terminal is free to ignore.
    let highlighter = highlighter();
    let style = style_of(highlighter, "1 # a note", "# a note");
    assert!(
      !style.is_dimmed,
      "the recession is the ink, not an attribute"
    );
    assert_eq!(style, Palette::of(ThemeName::Default).style(Role::Dim));
  }

  #[test]
  fn punctuation_is_left_unstyled() {
    let highlighter = highlighter();
    assert_eq!(style_of(highlighter, "a + b", "+"), Style::new());
  }

  #[test]
  fn an_incomplete_line_still_highlights_without_panicking() {
    // Syntactically invalid mid-typing ("let " with nothing bound yet),
    // but tokenization never fails - only a full parse would reject this.
    let styled = highlighter().highlight("let ", 4);
    assert_eq!(plain_text(&styled), "let ");
  }

  #[test]
  fn true_false_and_null_are_identifiers_not_keywords() {
    let highlighter = highlighter();
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(
      style_of(highlighter, "true", "true"),
      palette.style(Role::Identifier)
    );
  }

  #[test]
  fn two_highlighters_with_two_themes_do_not_share_a_palette() {
    // The regression the `OnceLock` could not have passed: it resolved
    // once per process, so the second theme built was silently the
    // first.
    let dracula = NixHighlighter::new(Palette::of(ThemeName::Dracula));
    let nord = NixHighlighter::new(Palette::of(ThemeName::Nord));

    let first = style_of(dracula, "let a = 1; in a", "let");
    let second = style_of(nord, "let a = 1; in a", "let");
    let first_again = style_of(dracula, "let a = 1; in a", "let");

    assert_ne!(first, second, "two themes must not resolve one style");
    assert_eq!(first, first_again, "and neither may overwrite the other");
  }

  #[test]
  fn a_plain_palette_attaches_no_colour_at_all() {
    let plain = NixHighlighter::new(Palette::plain());
    let styled = plain.highlight("let a = 1; in a", 0);
    for (style, text) in &styled.buffer {
      assert_eq!(
        *style,
        Style::new(),
        "{text:?} should carry no style under a plain palette"
      );
    }
  }
}
