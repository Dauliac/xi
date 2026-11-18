//! Task 14.5's checker: `audit_glyph_table.py`'s Rust counterpart.
//!
//! `lab/nix-error-dx/design/audit_glyph_table.py` asks a document two
//! questions, because they are different completeness claims:
//!
//! * every glyph the surfaces print has a row the reader can look up, and
//! * every row has a surface that prints it.
//!
//! "A glyph with no entry and an entry no surface prints are both errors"
//! (`xi-output-tokens`). This asks the same two questions of the
//! workspace's own sources, against [`xi_core::glyph::TABLE`].
//!
//! # Why this re-implements a lexer `xtask` already has
//!
//! On purpose. `crates/xtask/src/inventory/rules.rs` holds the gate's
//! counting rules and `lex.rs` holds its classifier, and this test
//! deliberately does not depend on either: `xtask` is build tooling that
//! a consumer crate must not link, and a checker sharing its subject's
//! implementation checks that the implementation agrees with itself. The
//! two agree on the part that matters (a glyph in a comment is not a use)
//! and this one goes further in one place, stated below.
//!
//! # Where this is stricter than the gate
//!
//! The gate records a blind spot it cannot close: "a glyph written as a
//! `\u{…}` escape is invisible to the glyph rule... Rewriting glyphs as
//! escapes would satisfy the ratchet without doing any of task 14.5's
//! work." This checker decodes `\u{…}` and treats the result as the
//! character it prints, so that route is closed here even though the
//! ratchet cannot see it. `tests/corpus/glyph/escaped-literal.rs` is the
//! fixture.
//!
//! # Where this is deliberately narrower
//!
//! Two of the four scenarios fail only for `xi-core`, which is the
//! reference port, and *report* the rest of the workspace. Task 14.5 is
//! being applied one crate at a time by one agent per crate; a check that
//! failed the build for a crate whose port has not started yet would have
//! to be disabled, and a disabled check is worth nothing. The
//! workspace-wide half that *is* enforced from today is the half that
//! stops new vocabulary getting in: an ungoverned glyph anywhere is an
//! error, in every crate, now.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::{Path, PathBuf},
};

use xi_core::glyph::{self, Glyph};

/// Crates that are not an operator-facing surface, so neither a glyph nor
/// the absence of one in them means anything.
///
/// The same exemption `crates/xtask/src/inventory/rules.rs` applies, by
/// name rather than by existence, and for the same reasons: the UI
/// definition crates are where presentation is allowed to live, and
/// `xtask` is the gate itself plus the manpage generators.
const EXEMPT_CRATES: &[&str] = &[
  "xi-view",
  "xi-design-component",
  "xi-design-semantic",
  "xi-live",
  "xi-nixlog",
  "xtask",
];

/// The crate this port is the reference for, and the only one the two
/// strict scenarios fail for.
const REFERENCE_CRATE: &str = "xi-core";

/// The adversarial fixtures, each naming what it is adversarial about.
const FIXTURES: &[&str] = &[
  "comment-only.rs",
  "typed-literal.rs",
  "ungoverned-literal.rs",
  "named-constant.rs",
  "escaped-literal.rs",
];

// ---------------------------------------------------------------------------
// The scanner: a source file split into the two views the questions need
// ---------------------------------------------------------------------------

/// One place a glyph or an identifier was found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Site {
  file: String,
  line: usize,
}

/// What one file contributes to both questions.
#[derive(Debug, Default)]
struct Scan {
  /// Non-ASCII characters appearing in a string or char literal, with
  /// every place each one appears.
  glyphs: BTreeMap<char, Vec<Site>>,
  /// Identifiers appearing in code, which is how a named constant is
  /// recognised as a use.
  idents: BTreeSet<String>,
}

impl Scan {
  fn absorb(&mut self, other: Self) {
    for (ch, sites) in other.glyphs {
      self.glyphs.entry(ch).or_default().extend(sites);
    }
    self.idents.extend(other.idents);
  }
}

/// Where the classifier currently is.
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

/// Split `text` into the literal view (glyphs) and the code view
/// (identifiers), with `#[cfg(test)]` items dropped from both.
///
/// Understands `//`, nested block comments, `"..."` with backslash
/// escapes including `\u{…}`, `r"…"` / `r#"…"#` with any hash count and
/// the `b`, `br`, `c`, `cr` prefixes, and `'c'` char literals as
/// distinguished from a lifetime by lookahead.
///
/// # Why test code is skipped
///
/// The same reason the gate skips it: "an `eprintln!` in a unit test is
/// not an operator-facing stream write". A glyph in a test is either the
/// test's own data (a non-ASCII filename, a captured log line carrying
/// `246µs`) or an assertion about a surface that is itself checked here,
/// and neither is vocabulary a reader of `xi`'s output ever meets.
/// Without this skip the first run of this checker reported ten
/// occurrences, every one of them a fixture, including a Wide emoji in an
/// `xi-remote` test that would have failed the width rule for no reason
/// at all.
fn scan_text(file: &str, text: &str) -> Scan {
  let chars: Vec<char> = text.chars().collect();
  let mut glyph_hits: Vec<(usize, char)> = Vec::new();
  let mut ident_hits: Vec<(usize, String)> = Vec::new();
  // The code view, one entry per line, so `cfg(test)` is looked for
  // where neither a comment nor a string literal can fake it.
  let mut code: Vec<String> = vec![String::new()];
  let mut state = State::Code;
  let mut ident = String::new();
  let mut i = 0_usize;

  macro_rules! flush_ident {
    () => {
      if !ident.is_empty() {
        ident_hits.push((code.len(), std::mem::take(&mut ident)));
      }
    };
  }

  while i < chars.len() {
    let c = chars[i];

    if c == '\n' {
      flush_ident!();
      code.push(String::new());
      if state == State::LineComment {
        state = State::Code;
      }
      i += 1;
      continue;
    }

    match state {
      State::Code => {
        if c == '/' && chars.get(i + 1) == Some(&'/') {
          flush_ident!();
          state = State::LineComment;
          i += 2;
          continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
          flush_ident!();
          state = State::BlockComment(1);
          i += 2;
          continue;
        }
        if let Some((hashes, len)) = raw_opener(&chars, i) {
          flush_ident!();
          state = State::RawStr(hashes);
          i += len;
          continue;
        }
        if c == '"' {
          flush_ident!();
          state = State::Str;
          i += 1;
          continue;
        }
        if c == '\'' {
          // `'a'` and `'\u{2713}'` are literals; `&'a str` is code.
          let escaped = chars.get(i + 1) == Some(&'\\');
          let one_char = chars.get(i + 2) == Some(&'\'');
          if escaped || one_char {
            flush_ident!();
            state = State::Char;
            i += 1;
            continue;
          }
          i += 1;
          continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
          ident.push(c);
        } else {
          flush_ident!();
        }
        if let Some(last) = code.last_mut() {
          last.push(c);
        }
        i += 1;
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
          let (decoded, used) = escape_at(&chars, i);
          if let Some(ch) = decoded
            && !ch.is_ascii()
          {
            glyph_hits.push((code.len(), ch));
          }
          i += used;
        } else if c == terminator {
          state = State::Code;
          i += 1;
        } else {
          if !c.is_ascii() {
            glyph_hits.push((code.len(), c));
          }
          i += 1;
        }
      },
      State::RawStr(hashes) => {
        if c == '"' && (0..hashes).all(|k| chars.get(i + 1 + k) == Some(&'#')) {
          state = State::Code;
          i += 1 + hashes;
        } else {
          if !c.is_ascii() {
            glyph_hits.push((code.len(), c));
          }
          i += 1;
        }
      },
    }
  }
  flush_ident!();

  let skip = test_lines(&code);
  let shipped = |line: usize| !skip.get(line - 1).copied().unwrap_or(false);

  let mut scan = Scan::default();
  for (line, ch) in glyph_hits.into_iter().filter(|&(line, _)| shipped(line)) {
    scan.glyphs.entry(ch).or_default().push(Site {
      file: file.to_owned(),
      line,
    });
  }
  for (_, name) in ident_hits.into_iter().filter(|&(line, _)| shipped(line)) {
    scan.idents.insert(name);
  }
  scan
}

/// Mark the lines belonging to a `#[cfg(test)]` item.
///
/// Ported from `test_lines` in `crates/xtask/src/inventory/rules.rs`, so
/// the two agree on what "test code" means: the attribute is found in the
/// code view, so a `#[cfg(test)]` written inside a comment or inside a
/// string literal suppresses nothing, and the item it attributes ends at
/// the `}` closing its first brace group, or at the first `;` when it has
/// none.
fn test_lines(code: &[String]) -> Vec<bool> {
  const NEEDLE: &str = "cfg(test)";

  let mut flat: Vec<(usize, char)> = Vec::new();
  for (index, line) in code.iter().enumerate() {
    for ch in line.chars() {
      flat.push((index, ch));
    }
    flat.push((index, '\n'));
  }

  let mut skip = vec![false; code.len()];
  let needle: Vec<char> = NEEDLE.chars().collect();
  let mut k = 0_usize;

  while k < flat.len() {
    let hit = needle
      .iter()
      .enumerate()
      .all(|(off, &c)| flat.get(k + off).is_some_and(|&(_, fc)| fc == c));
    if !hit {
      k += 1;
      continue;
    }

    let start = flat[k].0;
    let mut end = start;
    let mut depth = 0_i32;
    let mut seen_brace = false;
    let mut m = k + needle.len();
    while m < flat.len() {
      let (index, ch) = flat[m];
      end = index;
      match ch {
        '{' => {
          depth += 1;
          seen_brace = true;
        },
        '}' => {
          depth -= 1;
          if seen_brace && depth <= 0 {
            break;
          }
        },
        ';' if !seen_brace => break,
        _ => {},
      }
      m += 1;
    }
    for flag in skip.iter_mut().take(end + 1).skip(start) {
      *flag = true;
    }
    k = m + 1;
  }

  skip
}

/// The character an escape starting at `at` prints, and how many source
/// characters it occupies.
///
/// `\u{2713}` decodes, which is what closes the gate's escape blind spot.
/// Every other escape is ASCII or irrelevant, and is reported as `None`
/// so it cannot be mistaken for a glyph.
fn escape_at(chars: &[char], at: usize) -> (Option<char>, usize) {
  if chars.get(at + 1) != Some(&'u') || chars.get(at + 2) != Some(&'{') {
    // `\n`, `\\`, `\"`, `\x41`: consume the backslash and one char.
    return (None, 2.min(chars.len() - at));
  }
  let mut hex = String::new();
  let mut i = at + 3;
  while let Some(&c) = chars.get(i) {
    if c == '}' {
      i += 1;
      break;
    }
    hex.push(c);
    i += 1;
  }
  let decoded = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
  (decoded, i - at)
}

/// If a raw-string opener starts at `i`, its hash count and total length.
fn raw_opener(chars: &[char], i: usize) -> Option<(usize, usize)> {
  let prev = i.checked_sub(1).and_then(|k| chars.get(k)).copied();
  if prev.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
    return None;
  }
  let prefix = match (chars[i], chars.get(i + 1)) {
    ('r', _) => 1,
    ('b' | 'c', Some(&'r')) => 2,
    _ => return None,
  };
  let mut hashes = 0;
  while chars.get(i + prefix + hashes) == Some(&'#') {
    hashes += 1;
  }
  if chars.get(i + prefix + hashes) == Some(&'"') {
    Some((hashes, prefix + hashes + 1))
  } else {
    None
  }
}

// ---------------------------------------------------------------------------
// The two questions, as pure functions over a table and a scan
// ---------------------------------------------------------------------------

/// Rows no surface prints: neither the row's constant named in code, nor
/// the row's text still typed as a literal.
///
/// Both count as printing it, which is what keeps this question honest
/// mid-port: a row is justified by the workspace printing that glyph,
/// whether by name (ported) or by character (not yet).
fn rows_nothing_prints<'a>(rows: &'a [Glyph], scan: &Scan) -> Vec<&'a str> {
  rows
    .iter()
    .filter(|row| {
      let named = scan.idents.contains(&glyph::constant_ident(row.name));
      let typed = row.text.chars().any(|ch| scan.glyphs.contains_key(&ch));
      !named && !typed
    })
    .map(|row| row.name)
    .collect()
}

/// Non-ASCII characters printed with no row in the table: invented
/// vocabulary.
fn ungoverned_glyphs(rows: &[Glyph], scan: &Scan) -> Vec<(char, Site)> {
  let governed: BTreeSet<char> =
    rows.iter().flat_map(|row| row.text.chars()).collect();
  let mut out = Vec::new();
  for (&ch, sites) in &scan.glyphs {
    if !governed.contains(&ch) {
      out.extend(sites.iter().map(|site| (ch, site.clone())));
    }
  }
  out
}

/// Characters that *do* have a row but are typed rather than named: the
/// remaining body of task 14.5's work.
fn governed_but_typed(rows: &[Glyph], scan: &Scan) -> Vec<(char, Site)> {
  let governed: BTreeSet<char> =
    rows.iter().flat_map(|row| row.text.chars()).collect();
  let mut out = Vec::new();
  for (&ch, sites) in &scan.glyphs {
    if governed.contains(&ch) {
      out.extend(sites.iter().map(|site| (ch, site.clone())));
    }
  }
  out
}

// ---------------------------------------------------------------------------
// The filesystem shell
// ---------------------------------------------------------------------------

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn corpus_dir() -> PathBuf {
  crate_root().join("tests").join("corpus").join("glyph")
}

fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/crates/<name>")
    .to_path_buf()
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return out;
  }
  let entries = fs::read_dir(dir)
    .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    if path.is_dir() {
      out.extend(rust_sources(&path));
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      out.push(path);
    }
  }
  out.sort();
  out
}

/// Scan `crates/<name>/src/**/*.rs` for every non-exempt member present.
///
/// Present, not expected: the Nix build assembles per-member source trees
/// in which sibling crates are stubs. A question about what the workspace
/// prints stays meaningful over whatever is there.
fn scan_workspace(skip_crate: Option<&str>) -> Scan {
  let crates_dir = workspace_root().join("crates");
  let mut scan = Scan::default();
  let entries =
    fs::read_dir(&crates_dir).expect("the workspace has a crates/ directory");
  for entry in entries {
    let dir = entry.expect("readable directory entry").path();
    if !dir.is_dir() {
      continue;
    }
    let name = dir
      .file_name()
      .map(|n| n.to_string_lossy().into_owned())
      .unwrap_or_default();
    if EXEMPT_CRATES.contains(&name.as_str())
      || skip_crate.is_some_and(|skip| skip == name)
    {
      continue;
    }
    scan.absorb(scan_dir(&dir.join("src")));
  }
  scan
}

fn scan_dir(dir: &Path) -> Scan {
  let root = workspace_root();
  let mut scan = Scan::default();
  for path in rust_sources(dir) {
    let rel = path
      .strip_prefix(&root)
      .unwrap_or(&path)
      .to_string_lossy()
      .replace('\\', "/");
    let text = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    scan.absorb(scan_text(&rel, &text));
  }
  scan
}

fn fixture(name: &str) -> Scan {
  let path = corpus_dir().join(name);
  let text = fs::read_to_string(&path).unwrap_or_else(|e| {
    panic!(
      "the committed fixture {} must stay in the tree: it is what proves the \
       checker catches anything at all ({e})",
      path.display()
    )
  });
  scan_text(name, &text)
}

// ---------------------------------------------------------------------------
// Requirement: the reader's glyph table is complete in both directions
// ---------------------------------------------------------------------------

/// Scenario: the fixtures travel with the crate.
///
/// The guard behind every adversarial scenario below. Nothing here reads
/// out of `lab/` or any sibling: the fixtures are in this crate's own
/// `tests/` tree, which is what a fresh clone and `nix flake check`'s
/// per-member fileset both carry.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` or any other sibling
  assert!(
    dir.starts_with(crate_root()),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every fixture a scenario names is present and non-empty
  for name in FIXTURES {
    let path = dir.join(name);
    let body = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("fixture {name} must be present ({e})"));
    assert!(
      !body.trim().is_empty(),
      "fixture {name} is empty; an empty fixture proves nothing"
    );
  }

  // AND no fixture exists that no scenario names, which would be a
  // fixture quietly going stale
  for path in rust_sources(&dir) {
    let name = path
      .file_name()
      .map(|n| n.to_string_lossy().into_owned())
      .unwrap_or_default();
    assert!(
      FIXTURES.contains(&name.as_str()),
      "fixture {name} is in the corpus but no scenario names it"
    );
  }
}

/// Scenario: every row has a surface that prints it.
///
/// `audit_glyph_table.py`'s "documented but never printed" direction. A
/// row nothing prints is dead vocabulary: it tells a reader to expect a
/// glyph they will never meet, and it is one more thing `xi-design-semantic`
/// would have to carry forward for no reason.
#[test]
fn no_row_is_vocabulary_nothing_prints() {
  // GIVEN the one table
  let rows = glyph::TABLE;

  // WHEN every non-exempt crate's sources are read
  let scan = scan_workspace(None);

  // THEN each row is either named by its constant or still typed as its
  // character somewhere
  let dead = rows_nothing_prints(rows, &scan);
  assert!(
    dead.is_empty(),
    "glyph::TABLE has {} row(s) no surface prints: {dead:?}\nEither a surface \
     should be using the constant, or the row should go: a table that \
     documents a glyph the reader will never meet is incomplete in the other \
     direction.",
    dead.len()
  );
}

/// Scenario: no surface prints a glyph the table does not know.
///
/// `audit_glyph_table.py`'s "printed but never documented" direction, and
/// the half that is enforced workspace-wide from today: this is what
/// stops a seventh agent, or a later feature, from typing a new character
/// into a message and inventing vocabulary nobody can look up.
#[test]
fn no_glyph_is_printed_without_a_row() {
  // GIVEN the one table
  let rows = glyph::TABLE;

  // WHEN every non-exempt crate's sources are read
  let scan = scan_workspace(None);

  // THEN every non-ASCII character in a literal has a row
  let ungoverned = ungoverned_glyphs(rows, &scan);
  let report: Vec<String> = ungoverned
    .iter()
    .map(|(ch, site)| {
      format!(
        "U+{:04X} {} at {}:{}",
        u32::from(*ch),
        ch,
        site.file,
        site.line
      )
    })
    .collect();
  assert!(
    ungoverned.is_empty(),
    "{} glyph occurrence(s) are printed with no row in glyph::TABLE:\n  \
     {}\nAdd a row naming what the glyph MEANS, or use an existing one.",
    report.len(),
    report.join("\n  ")
  );
}

/// Scenario: the reference crate types no glyph at all.
///
/// Narrower than the scenario above on purpose: `xi-core` is the worked
/// example the six sibling ports copy, so in this crate the stricter form
/// of 14.5 holds already. Every glyph is named, and the only file in
/// which a character is typed is the table itself.
#[test]
fn the_reference_crate_names_every_glyph_it_prints() {
  // GIVEN this crate's sources, minus the table, which is the one place a
  // character is allowed to be written down
  let table_file = "crates/xi-core/src/glyph.rs";
  let scan = scan_dir(&crate_root().join("src"));

  // WHEN the places a governed glyph is typed are collected
  let typed: Vec<(char, Site)> = governed_but_typed(glyph::TABLE, &scan)
    .into_iter()
    .filter(|(_, site)| site.file != table_file)
    .collect();

  // THEN there are none: the table is the only source of a character
  let report: Vec<String> = typed
    .iter()
    .map(|(ch, site)| {
      format!(
        "U+{:04X} {} at {}:{}",
        u32::from(*ch),
        ch,
        site.file,
        site.line
      )
    })
    .collect();
  assert!(
    typed.is_empty(),
    "{REFERENCE_CRATE} is the reference port for task 14.5, so it must name \
     every glyph rather than type it. {} site(s) still type one:\n  {}",
    report.len(),
    report.join("\n  ")
  );
}

/// Scenario: what the six sibling ports have left to do, measured.
///
/// Not an assertion about the siblings, a disclosure. Task 14.5 is being
/// applied one crate at a time; a count that nobody prints is a count
/// nobody acts on, and this is the number that has to reach zero before
/// the scenario above can widen from one crate to the workspace.
#[test]
fn the_remaining_typed_glyphs_are_reported_per_crate() {
  let scan = scan_workspace(Some(REFERENCE_CRATE));
  let typed = governed_but_typed(glyph::TABLE, &scan);

  let mut by_crate: BTreeMap<String, usize> = BTreeMap::new();
  for (_, site) in &typed {
    let krate = site
      .file
      .strip_prefix("crates/")
      .and_then(|rest| rest.split('/').next())
      .unwrap_or("?")
      .to_owned();
    *by_crate.entry(krate).or_default() += 1;
  }

  println!(
    "task 14.5: {} governed glyph(s) still typed outside {REFERENCE_CRATE}",
    typed.len()
  );
  for (krate, count) in &by_crate {
    println!("  {krate:<12} {count}");
  }

  // The one thing this does assert: every remaining site is a glyph the
  // table already governs, so each is a rename rather than a design
  // decision. A site that was NOT governed would have failed
  // `no_glyph_is_printed_without_a_row` already.
  assert!(
    typed
      .iter()
      .all(|(ch, _)| glyph::TABLE.iter().any(|row| row.text.contains(*ch))),
    "a remaining site prints a glyph with no row, which the previous scenario \
     should have caught first"
  );
}

// ---------------------------------------------------------------------------
// Requirement: the checker catches what it claims to
// ---------------------------------------------------------------------------

/// Scenario: a glyph in a comment is not a use.
///
/// The failure mode that makes a naive checker useless. The deletions in
/// section 14 leave behind comments saying which glyph was replaced and
/// why, and a rule that forbade naming the thing you replaced would force
/// those comments to be vague.
#[test]
fn a_glyph_in_a_comment_does_not_count_as_printing_it() {
  // GIVEN a fixture whose only glyphs are in line, block, nested-block
  // and doc comments
  let scan = fixture("comment-only.rs");

  // THEN the literal view is empty
  assert!(
    scan.glyphs.is_empty(),
    "a glyph in a comment was counted as printed: {:?}",
    scan.glyphs.keys().collect::<Vec<_>>()
  );

  // AND so no row is justified by it: against a one-row table whose
  // constant the fixture never names, the row reads as dead
  let rows = &glyph::TABLE[..1];
  assert_eq!(
    rows_nothing_prints(rows, &scan),
    vec![rows[0].name],
    "a comment mentioning the glyph must not justify its row"
  );
}

/// Scenario: a row nothing prints is caught.
#[test]
fn an_entry_no_surface_prints_is_an_error() {
  // GIVEN a surface that names one constant and prints one glyph
  let scan = fixture("named-constant.rs");

  // WHEN the table also holds a row for a glyph that surface never
  // touches
  let rows: Vec<Glyph> = glyph::TABLE
    .iter()
    .filter(|row| {
      matches!(row.name, "outcome-ok" | "transition" | "field-separator")
    })
    .copied()
    .collect();

  // THEN only the untouched row is reported
  assert_eq!(rows_nothing_prints(&rows, &scan), vec!["field-separator"]);
}

/// Scenario: a non-ASCII literal with no row is caught.
#[test]
fn a_literal_not_in_the_table_is_an_error() {
  // GIVEN a surface printing two characters the table does not know
  let scan = fixture("ungoverned-literal.rs");

  // WHEN the table is consulted
  let found = ungoverned_glyphs(glyph::TABLE, &scan);

  // THEN both are reported, and the comment above them that names their
  // code points in ASCII is not
  let chars: BTreeSet<char> = found.iter().map(|(ch, _)| *ch).collect();
  assert_eq!(
    chars,
    BTreeSet::from(['\u{2039}', '\u{203A}']),
    "the ungoverned glyphs were not reported exactly"
  );
}

/// Scenario: a governed glyph typed instead of named is caught.
///
/// The body of task 14.5: the character is in the table, and the call
/// site typed it anyway.
#[test]
fn a_governed_glyph_typed_at_a_call_site_is_caught() {
  // GIVEN a surface that formats the transition arrow as a character
  let typed = fixture("typed-literal.rs");

  // THEN it is reported as typed, not as ungoverned
  assert!(ungoverned_glyphs(glyph::TABLE, &typed).is_empty());
  assert_eq!(
    governed_but_typed(glyph::TABLE, &typed)
      .iter()
      .map(|(ch, _)| *ch)
      .collect::<Vec<_>>(),
    vec!['\u{2192}']
  );

  // AND the same surface written with the constant is reported as
  // neither
  let named = fixture("named-constant.rs");
  assert!(governed_but_typed(glyph::TABLE, &named).is_empty());
  assert!(named.idents.contains("TRANSITION"));
  assert!(named.idents.contains("OUTCOME_OK"));
}

/// Scenario: a glyph written as a `\u{…}` escape is still a glyph.
///
/// The gate's own documented blind spot, closed here. `rules.rs`: "the
/// lexer keeps the escape's raw ASCII text, so `"\u{2713}"` counts zero
/// while emitting the same byte at runtime as the character. Rewriting
/// glyphs as escapes would satisfy the ratchet without doing any of task
/// 14.5's work."
#[test]
fn a_glyph_written_as_an_escape_is_not_a_way_out() {
  // GIVEN a surface printing U+2713 as an escape
  let scan = fixture("escaped-literal.rs");

  // THEN the checker sees the character it prints
  assert_eq!(
    scan.glyphs.keys().copied().collect::<Vec<_>>(),
    vec!['\u{2713}'],
    "an escaped glyph was not decoded"
  );
  assert_eq!(
    governed_but_typed(glyph::TABLE, &scan)
      .iter()
      .map(|(ch, _)| *ch)
      .collect::<Vec<_>>(),
    vec!['\u{2713}']
  );
}

// ---------------------------------------------------------------------------
// Requirement: Wide and Fullwidth glyphs are forbidden in aligned surfaces
// ---------------------------------------------------------------------------

/// Scenario: no row is two cells wide, and each row's recorded width is
/// the real one.
///
/// The width class is data, so it can rot. These are the eleven non-ASCII
/// code points the vocabulary actually contains, with the East Asian
/// Width class Unicode assigns each, written out so a row that changed
/// character without changing class fails here rather than in an
/// operator's terminal.
#[test]
fn every_row_is_one_cell_and_says_so_truthfully() {
  use glyph::Width;

  const EXPECTED: &[(&str, char, Width)] = &[
    ("outcome-ok", '\u{2713}', Width::Narrow),
    ("outcome-failed", '\u{2717}', Width::Narrow),
    ("outcome-in-flight", '\u{27F3}', Width::Narrow),
    ("needs-attention", '\u{25B2}', Width::Ambiguous),
    ("state-stated", '\u{25CF}', Width::Ambiguous),
    ("transition", '\u{2192}', Width::Ambiguous),
    ("elision", '\u{2026}', Width::Ambiguous),
    ("rule", '\u{2500}', Width::Ambiguous),
    ("tree-last-child", '\u{2514}', Width::Ambiguous),
    ("aside", '\u{2014}', Width::Ambiguous),
    ("field-separator", '\u{00B7}', Width::Ambiguous),
  ];

  for (name, expected_char, expected_width) in EXPECTED {
    let row = glyph::row(name)
      .unwrap_or_else(|| panic!("glyph::TABLE lost its {name} row"));
    assert_eq!(
      row.text.chars().collect::<Vec<_>>(),
      vec![*expected_char],
      "row {name} no longer carries U+{:04X}",
      u32::from(*expected_char)
    );
    assert_eq!(
      row.width,
      *expected_width,
      "row {name}'s recorded width is not the one Unicode assigns U+{:04X}",
      u32::from(*expected_char)
    );
  }

  for row in glyph::TABLE {
    assert!(
      row.width.fits_an_aligned_surface(),
      "row {} is {:?}: two cells under every configuration, which breaks \
       every surface that aligns by counting characters",
      row.name,
      row.width
    );
  }
}
