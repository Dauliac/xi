//! A minimal Rust source classifier.
//!
//! The inventory gate must be able to say "this `println!` is real code" and
//! "this check mark lives inside a string literal". A regex over raw bytes
//! cannot: it counts the `println!` that a doc comment mentions and the arrow
//! that a comment draws. So every file is first split into three disjoint
//! views:
//!
//! * **code** - everything that is not a comment and not the *body* of a
//!   literal. Delimiters (`"`, `'`) stay in the code view so that brace and
//!   semicolon tracking is unaffected.
//! * **literal** - the bodies of string, byte-string, C-string and char
//!   literals, raw forms included.
//! * **comment** - line, block (nested) and doc comments. Never counted.
//!
//! The views are produced per line, so a line count and an occurrence count
//! can both be taken from the same pass.

/// One source line, split into the views the counting rules consume.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineViews {
  /// 1-indexed line number.
  pub number:    usize,
  /// Code text, with comment and literal bodies removed.
  pub code:      String,
  /// Concatenated bodies of every literal that starts, continues or ends on
  /// this line.
  pub literal:   String,
  /// Did this line's literal text begin on an EARLIER line?
  ///
  /// True for the interior and closing lines of a multi-line string, and
  /// false for every line that opens its own literal. The distinction
  /// exists because a counting rule that asks "is this literal WHOLLY a
  /// bracketed token" is asking about a LITERAL, and a line inside a
  /// multi-line string is not one.
  ///
  /// Measured on the case that forced it:
  /// `crates/xi-core/src/installable/mod.rs` documents Nix's installable
  /// grammar in a single `r"..."` help string. Five `[env: VAR={}]` lines
  /// plus `[PATH]` and `[ATTRPATH]` each trim to a whole bracketed token
  /// on their own line, so one literal whose subject is a grammar scored
  /// eight times - which is the same shape the class already excludes
  /// when a bracketed token appears inside a sentence.
  ///
  /// A rule that counts a GLYPH or an SGR escape is asking a different
  /// question, because those bytes are presentation wherever they sit. So
  /// this is offered rather than applied, and each rule decides.
  pub continued: bool,
}

/// Where the scanner currently is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
  Code,
  LineComment,
  /// Nesting depth, which Rust block comments have.
  BlockComment(usize),
  Str,
  /// Number of `#` the opening delimiter carried.
  RawStr(usize),
  Char,
}

/// Split `src` into per-line code / literal views.
///
/// The classifier understands: `//` and nested `/* */` comments, `"..."`
/// with backslash escapes, `r"..."` / `r#"..."#` (any hash count) including
/// the `b`, `br`, `c` and `cr` prefixes, and `'c'` char literals - which it
/// distinguishes from a lifetime by lookahead, because `&'a str` is code
/// while `'\u{2713}'` is a literal.
#[must_use]
pub fn split(src: &str) -> Vec<LineViews> {
  let chars: Vec<char> = src.chars().collect();
  let mut out: Vec<LineViews> = Vec::new();
  let mut line = LineViews {
    number: 1,
    ..LineViews::default()
  };
  let mut state = State::Code;
  let mut i = 0_usize;

  while i < chars.len() {
    let c = chars[i];

    if c == '\n' {
      out.push(std::mem::take(&mut line));
      line.number = out.len() + 1;
      // A string is the only state that survives a newline still
      // carrying literal text. A line comment ends here, and a block
      // comment contributes to neither view.
      line.continued = matches!(state, State::Str | State::RawStr(_));
      if state == State::LineComment {
        state = State::Code;
      }
      i += 1;
      continue;
    }

    match state {
      State::Code => {
        let (next_state, consumed, code_text) = step_code(&chars, i);
        line.code.push_str(&code_text);
        state = next_state;
        i += consumed;
      },
      State::LineComment => i += 1,
      State::BlockComment(depth) => {
        if c == '*' && chars.get(i + 1) == Some(&'/') {
          state = if depth <= 1 {
            State::Code
          } else {
            State::BlockComment(depth - 1)
          };
          i += 2;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
          state = State::BlockComment(depth + 1);
          i += 2;
        } else {
          i += 1;
        }
      },
      State::Str | State::Char => {
        let terminator = if state == State::Str { '"' } else { '\'' };
        if c == '\\' {
          // An escape never terminates a literal, and `\u{2713}` is an
          // escape rather than a glyph: the body keeps the raw text so the
          // glyph rule sees exactly what the author typed.
          line.literal.push(c);
          if let Some(&n) = chars.get(i + 1)
            && n != '\n'
          {
            line.literal.push(n);
            i += 2;
            continue;
          }
          i += 1;
        } else if c == terminator {
          line.code.push(terminator);
          state = State::Code;
          i += 1;
        } else {
          line.literal.push(c);
          i += 1;
        }
      },
      State::RawStr(hashes) => {
        if c == '"' && closes_raw(&chars, i + 1, hashes) {
          line.code.push('"');
          state = State::Code;
          i += 1 + hashes;
        } else {
          line.literal.push(c);
          i += 1;
        }
      },
    }
  }

  out.push(line);
  out
}

/// Does a run of at least `hashes` `#` start at `at`?
fn closes_raw(chars: &[char], at: usize, hashes: usize) -> bool {
  (0..hashes).all(|k| chars.get(at + k) == Some(&'#'))
}

/// Advance one token from code position `i`.
///
/// Returns the state to continue in, how many chars were consumed, and the
/// text to append to the code view.
fn step_code(chars: &[char], i: usize) -> (State, usize, String) {
  let c = chars[i];

  if c == '/' {
    match chars.get(i + 1) {
      Some(&'/') => return (State::LineComment, 2, String::new()),
      Some(&'*') => return (State::BlockComment(1), 2, String::new()),
      _ => {},
    }
  }

  if c == '"' {
    return (State::Str, 1, '"'.to_string());
  }

  if c == '\'' {
    // `'a'`, `'\n'` and `'\u{2713}'` are literals; `&'a str` and `'static`
    // are code. A char literal is either escaped, or exactly one char
    // followed by the closing quote.
    let escaped = chars.get(i + 1) == Some(&'\\');
    let one_char = chars.get(i + 2) == Some(&'\'');
    if escaped || one_char {
      return (State::Char, 1, '\''.to_string());
    }
    return (State::Code, 1, '\''.to_string());
  }

  if matches!(c, 'r' | 'b' | 'c') && !is_ident_char(prev_char(chars, i)) {
    if let Some((hashes, len)) = raw_opener(chars, i) {
      return (
        State::RawStr(hashes),
        len,
        chars[i..i + len].iter().collect(),
      );
    }
    if c == 'b' && chars.get(i + 1) == Some(&'\'') {
      return (State::Char, 2, "b'".to_owned());
    }
    if matches!(c, 'b' | 'c') && chars.get(i + 1) == Some(&'"') {
      return (State::Str, 2, format!("{c}\""));
    }
  }

  (State::Code, 1, c.to_string())
}

/// If a raw-string opener starts at `i`, return its hash count and the
/// length of the opener (prefix + hashes + `"`).
fn raw_opener(chars: &[char], i: usize) -> Option<(usize, usize)> {
  let prefix = match (chars[i], chars.get(i + 1)) {
    ('r', _) => 1,
    ('b' | 'c', Some(&'r')) => 2,
    _ => return None,
  };
  let mut k = i + prefix;
  let mut hashes = 0_usize;
  while chars.get(k) == Some(&'#') {
    hashes += 1;
    k += 1;
  }
  if chars.get(k) == Some(&'"') {
    Some((hashes, k + 1 - i))
  } else {
    None
  }
}

/// The char before `i`, or `None` at the start of the file.
fn prev_char(chars: &[char], i: usize) -> Option<char> {
  if i == 0 {
    None
  } else {
    chars.get(i - 1).copied()
  }
}

/// Is `c` part of an identifier? Keeps the `r` of `super` from looking like
/// a raw-string prefix.
fn is_ident_char(c: Option<char>) -> bool {
  c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
  use super::*;

  fn code_of(src: &str) -> String {
    split(src)
      .iter()
      .map(|l| l.code.clone())
      .collect::<Vec<_>>()
      .join("\n")
  }

  fn literal_of(src: &str) -> String {
    split(src).iter().map(|l| l.literal.clone()).collect()
  }

  #[test]
  fn line_comments_are_not_code() {
    assert_eq!(code_of("let a = 1; // println!(\"x\")"), "let a = 1; ");
  }

  #[test]
  fn block_comments_nest() {
    assert_eq!(code_of("a /* b /* c */ d */ e"), "a  e");
  }

  #[test]
  fn string_bodies_leave_the_code_view() {
    assert_eq!(code_of("f(\"println!\")"), "f(\"\")");
    assert_eq!(literal_of("f(\"println!\")"), "println!");
  }

  #[test]
  fn escaped_quotes_do_not_end_a_string() {
    assert_eq!(literal_of("\"a\\\"b\""), "a\\\"b");
  }

  #[test]
  fn raw_strings_honour_their_hash_count() {
    let src = "let s = r#\"a \"quoted\" b\"#;";
    assert_eq!(literal_of(src), "a \"quoted\" b");
    assert_eq!(code_of(src), "let s = r#\"\";");
  }

  #[test]
  fn byte_and_c_string_prefixes_are_recognised() {
    assert_eq!(literal_of("let b = b\"ok\"; let c = c\"ok2\";"), "okok2");
  }

  #[test]
  fn lifetimes_are_code_and_char_literals_are_not() {
    assert_eq!(
      code_of("fn f<'a>(x: &'a str) {}"),
      "fn f<'a>(x: &'a str) {}"
    );
    assert_eq!(literal_of("let c = '\u{2713}';"), "\u{2713}");
  }

  #[test]
  fn line_numbers_are_one_indexed_and_contiguous() {
    let v = split("a\nb\nc");
    assert_eq!(v.len(), 3);
    assert_eq!(v[0].number, 1);
    assert_eq!(v[2].number, 3);
  }

  #[test]
  fn a_string_spanning_lines_contributes_to_each_line() {
    let v = split("let s = \"a\n\u{2713}\nb\";");
    assert_eq!(v[0].literal, "a");
    assert_eq!(v[1].literal, "\u{2713}");
  }
}
