//! Task 8.4 on the surface that styles: the gutter grammar, and the
//! four-sided box there is not.
//!
//! The facade decides the grammar - `xi_view::Gutter` is the one place
//! `-->`, `:::`, `|` and `=` are written down - and this crate decides
//! what each row is inked in. So the scenarios here ask the questions
//! that only a *drawn* surface can answer: that the marks survive every
//! tier, that a second location is styled like the first rather than
//! degraded to plain text for being second, and that nothing anywhere in
//! this crate's vocabulary can close a box.
//!
//! The scenario names are the specification's, verbatim:
//! `openspec/changes/xi-output-design-system/specs/xi-output-diagnostics`
//! and `.../xi-output-views`.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

use xi_design_component::{Line, Surface, glyphs};
use xi_design_semantic::{Capabilities, Environment, GlyphRole, Tier};
use xi_view::{
  Block,
  ConfigLocation,
  Frame,
  Gutter,
  Listing,
  Location,
  Renderer as _,
  Report,
  Rung,
  SourceLine,
  StoreRewrite,
  View,
  ViewName,
};

// ---------------------------------------------------------------------
// Surfaces
// ---------------------------------------------------------------------

/// Every environment this crate distinguishes, named by what it is.
///
/// The tier and the colour axis are independent - `isatty` governs the
/// pinned region, `NO_COLOR` and `TERM` govern colour - so "any surface,
/// live or otherwise" is the product of the two, not a walk down one.
fn surfaces() -> Vec<(&'static str, Environment)> {
  let no_color = Environment {
    no_color: true,
    ..Environment::tty("xterm-ghostty")
  };
  vec![
    ("piped", Environment::piped()),
    ("tty dumb", Environment::tty("dumb")),
    ("tty xterm-256color", Environment::tty("xterm-256color")),
    ("tty ghostty", Environment::tty("xterm-ghostty")),
    ("tty ghostty, NO_COLOR", no_color),
  ]
}

fn render(environment: &Environment, block: Block) -> String {
  Line::on(Surface::new(Capabilities::detect(environment))).render_to_string(
    &View::report(ViewName::ReportFailure, Report::new().with(block)),
  )
}

/// Rendered with escape sequences stripped, which is what the gutter
/// assertions are about: the mark, not the ink.
fn bare(environment: &Environment, block: Block) -> String {
  strip(&render(environment, block))
}

/// Everything but the escape sequences.
fn strip(bytes: &str) -> String {
  let mut out = String::with_capacity(bytes.len());
  let mut chars = bytes.chars();
  while let Some(ch) = chars.next() {
    if ch != '\u{1b}' {
      out.push(ch);
      continue;
    }
    // CSI and OSC alike end at the first alphabetic byte, a `\u{7}` or a
    // `\u{1b}\\`. Good enough to read a gutter off, and the scenarios
    // that care about the escapes themselves live in
    // `bdd_tier_fallback.rs`.
    for ch in chars.by_ref() {
      if ch.is_ascii_alphabetic() || ch == '\u{7}' || ch == '\\' {
        break;
      }
    }
  }
  out
}

fn rows_marked<'a>(rendered: &'a str, mark: &str) -> Vec<&'a str> {
  rendered
    .lines()
    .filter(|line| {
      line
        .trim_start()
        .split_once(' ')
        .is_some_and(|(first, _)| first == mark)
    })
    .collect()
}

// ---------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------

/// A build failure whose log line and whose source line are both
/// relevant.
fn two_places() -> Frame {
  Frame::between(
    Location::on_disk("/var/log/nix/b07-long-log.txt", 1961, None),
    StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
      "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/cases/build/\
       b07-long-log.nix",
      11,
      Some(7),
    ),
  )
  .showing(Listing::all(vec![SourceLine {
    number: 1961,
    text:   "error: builder failed with exit code 1".to_owned(),
  }]))
  .noting("buildPhase 1.200s")
}

/// A diagnostic locating a problem in a file xi read from the
/// filesystem.
fn a_config_file() -> Frame {
  Frame::supplied(
    Location::on_disk(".xi.toml", 3, Some(1)),
    Rung::from_file("toml-file", ".xi.toml"),
  )
  .showing(Listing::all(vec![SourceLine {
    number: 3,
    text:   "remote = \"git@github.com:op/x.git\"".to_owned(),
  }]))
}

// ---------------------------------------------------------------------
// Requirement: one gutter grammar for all located evidence
// ---------------------------------------------------------------------

/// Scenario: A second location shares one diagnostic.
///
/// GIVEN a build failure whose log line and whose source line are both
/// relevant, WHEN the diagnostic is rendered, THEN both appear in one
/// frame, the log under `-->` and the source under `:::`.
///
/// Asked of every surface, because the thing most likely to go wrong is
/// a second location drawn by a second piece of code that forgot one of
/// the axes.
#[test]
fn a_second_location_shares_one_diagnostic() {
  for (what, environment) in surfaces() {
    let rendered = bare(&environment, Block::Frame(two_places()));

    let locations = rows_marked(&rendered, Gutter::Location.mark());
    assert_eq!(
      locations.len(),
      1,
      "{what}: one diagnostic names one place under `-->`:\n{rendered}"
    );
    assert!(
      locations[0].contains("b07-long-log.txt:1961"),
      "{what}: the log is the headline:\n{rendered}"
    );

    let beneath = rows_marked(&rendered, Gutter::Beneath.mark());
    assert_eq!(
      beneath.len(),
      2,
      "{what}: the source and its store copy:\n{rendered}"
    );
    assert!(
      beneath[0].contains("./cases/build/b07-long-log.nix:11:7"),
      "{what}: the source is under `:::`:\n{rendered}"
    );
    assert!(
      beneath[1].contains("/nix/store/"),
      "{what}: and keeps its store path:\n{rendered}"
    );
  }
}

/// A second location is drawn like a location, not like a footnote.
///
/// The leak this closes: a `:::` row written by its own branch gets its
/// own idea of how to ink a path, and the second place in a diagnostic
/// silently loses the hyperlink the first one has. Both rows go through
/// one function, so at Tier 3 both are openable.
#[test]
fn a_second_location_is_inked_and_linked_like_the_first() {
  let rendered = render(
    &Environment::tty("xterm-ghostty"),
    Block::Frame(two_places()),
  );
  assert_eq!(
    Capabilities::detect(&Environment::tty("xterm-ghostty")).tier(),
    Tier::Hyperlinks,
    "this surface is the one that can carry a link"
  );

  // Two OSC 8 openers: the log the headline names, and the source
  // beneath it. A hyperlink opens with `\u{1b}]8;;<uri>` and closes with
  // the same sequence carrying no uri, so openers are what is counted.
  let links = rendered.matches("\u{1b}]8;;file://").count();
  assert_eq!(
    links, 2,
    "both locations are linked, and only those two:\n{rendered:?}"
  );
  assert!(
    rendered.contains("file:///var/log/nix/b07-long-log.txt"),
    "the log is openable:\n{rendered:?}"
  );
  assert!(
    rendered
      .contains("file:///home/op/nix-error-dx/cases/build/b07-long-log.nix"),
    "and so is the source beneath it:\n{rendered:?}"
  );
}

/// Scenario: Notes hang at the margin.
///
/// GIVEN a diagnostic with phase timings and a derivation path, WHEN
/// they are rendered, THEN each is a `=` row at the margin, not indented
/// with the body.
#[test]
fn notes_hang_at_the_margin() {
  for (what, environment) in surfaces() {
    let frame = two_places()
      .noting("/nix/store/qkw8m01vjz8gd8vvbl263c43k0vpbyyq-b07.drv");
    let rendered = bare(&environment, Block::Frame(frame));

    let notes = rows_marked(&rendered, Gutter::Note.mark());
    assert_eq!(notes.len(), 2, "{what}: one `=` row each:\n{rendered}");

    // "At the margin": the `=` starts in the same column the `-->`
    // starts in. Measured on the mark, not on the leading whitespace: a
    // body row begins with its line number, so a four-digit number and a
    // two-digit one indent differently and neither says anything about
    // where a note sits.
    let margin = indent_of(
      rows_marked(&rendered, Gutter::Location.mark())
        .first()
        .expect("the location row"),
    );
    for note in &notes {
      assert_eq!(
        indent_of(note),
        margin,
        "{what}: a note hangs at the margin: {note:?}"
      );
    }

    // "Not indented with the body": the note's prose begins left of
    // where the body's source begins, which is what hanging at the
    // margin buys a reader scanning down the gutter.
    let body = rendered
      .lines()
      .find(|line| line.contains(&format!(" {} ", Gutter::Body.mark())))
      .expect("a body row");
    let body_text = body
      .find(&format!(" {} ", Gutter::Body.mark()))
      .expect("the body mark")
      + Gutter::Body.mark().len()
      + 2;
    let note_text = margin + Gutter::Note.mark().len() + 1;
    assert!(
      note_text < body_text,
      "{what}: a note at column {note_text} is indented with a body at column \
       {body_text}: {body:?}"
    );
  }
}

// ---------------------------------------------------------------------
// Requirement: a location shows both the path and the store path
// ---------------------------------------------------------------------

/// Scenario: A config file carries its rung instead of a store path.
///
/// GIVEN a diagnostic locating a problem in `.xi.toml`, WHEN it is
/// rendered, THEN it uses the same gutter and carries, in place of the
/// store path, the rung of the precedence ladder that file occupies.
///
/// Asked of both shapes that carry a rung: the [`Frame`] whose location
/// is such a file, and the [`ConfigLocation`] component that exists
/// because it "carries a rung where a frame would carry a store path".
/// They had drifted into two shapes - this renderer drew the gutter and
/// `Plain` packed the rung onto the row as `[from ...]` - which is what
/// "the same gutter" is a claim about.
#[test]
fn a_config_file_carries_its_rung_instead_of_a_store_path() {
  for (what, environment) in surfaces() {
    for (shape, block) in [
      ("frame", Block::Frame(a_config_file())),
      (
        "component",
        Block::ConfigLocation(ConfigLocation {
          key:      "remote".to_owned(),
          value:    "git@github.com:op/x.git".to_owned(),
          rung:     Rung::from_file("toml-file", ".xi.toml"),
          shadowed: Some(Rung::named("default")),
        }),
      ),
    ] {
      let rendered = bare(&environment, block);
      assert_eq!(
        rows_marked(&rendered, Gutter::Location.mark()).len(),
        1,
        "{what}/{shape}: the same gutter:\n{rendered}"
      );
      let beneath = rows_marked(&rendered, Gutter::Beneath.mark());
      assert_eq!(
        beneath.len(),
        1,
        "{what}/{shape}: one `:::` row:\n{rendered}"
      );
      assert!(
        beneath[0].contains("toml-file") || beneath[0].contains("default"),
        "{what}/{shape}: a rung stands where a store path would:\n{rendered}"
      );
      assert!(
        !rendered.contains("/nix/store/"),
        "{what}/{shape}: no store path is invented:\n{rendered}"
      );
    }
  }
}

// ---------------------------------------------------------------------
// Requirement: a tty view marks its pinned region with one seam, never a
// box
// ---------------------------------------------------------------------

/// Scenario: Zero boxes anywhere.
///
/// GIVEN the surfaces this crate draws, WHEN each is rendered at every
/// tier and with colour both ways, THEN zero four-sided boxes are found
/// on any surface, live or otherwise.
#[test]
fn zero_boxes_anywhere() {
  for (what, environment) in surfaces() {
    for (shape, block) in [
      ("two places", Block::Frame(two_places())),
      ("a config file", Block::Frame(a_config_file())),
    ] {
      assert_no_box(
        &format!("{what}/{shape}"),
        &bare(&environment, block.clone()),
      );
      // And with the escapes left in, because a box assembled out of
      // characters that only appear between escape sequences would pass
      // a stripped scan.
      assert_no_box(
        &format!("{what}/{shape}, styled"),
        &render(&environment, block),
      );
    }
  }
}

/// Scenario: no seam is a box edge.
///
/// A seam is a rule *with a section on it*. A rule row carrying nothing
/// else is the top edge of a box with the sides not drawn yet, and it is
/// the shape a border grows back from.
#[test]
fn a_rule_row_always_names_the_section_it_opens() {
  let rule = glyphs::text(GlyphRole::Rule)
    .chars()
    .next()
    .expect("the rule glyph");
  for (what, environment) in surfaces() {
    for block in [Block::Frame(two_places()), Block::Frame(a_config_file())] {
      let rendered = bare(&environment, block);
      for line in rendered.lines() {
        let trimmed = line.trim();
        let all_rule =
          !trimmed.is_empty() && trimmed.chars().all(|c| c == rule);
        assert!(
          !all_rule,
          "{what}: a bare rule row is a box edge in waiting: {line:?}"
        );
      }
    }
  }
}

/// The vocabulary itself cannot close a box.
///
/// [`glyphs::text`] is exhaustive and wildcard-free, so every role that
/// can reach a terminal is checked here: none of them is a vertical rule
/// or a corner, and the two box-drawing characters that *are* governed -
/// one cell of a seam, and the branch a tree closes with - cannot make a
/// border between them, because a border needs a side and there is no
/// row for one.
#[test]
fn no_glyph_role_resolves_to_box_chrome() {
  for role in GlyphRole::ALL {
    for ch in glyphs::text(*role).chars() {
      assert!(
        !is_box_drawing(ch),
        "{role:?} resolves to box chrome {ch:?}"
      );
    }
  }
}

/// Scenario: zero boxes in the source that draws them either.
///
/// Comment lines are skipped, for the reason `audit_glyph_table.py`'s
/// Rust counterpart skips them: a character in a comment is not a use.
#[test]
fn no_source_in_this_crate_writes_box_chrome() {
  let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
  assert!(root.starts_with(env!("CARGO_MANIFEST_DIR")));

  let mut checked = 0_usize;
  for entry in fs::read_dir(&root).expect("the source directory is readable") {
    let path = entry.expect("a directory entry").path();
    if path.extension().is_none_or(|e| e != "rs") {
      continue;
    }
    checked += 1;
    let body = fs::read_to_string(&path).expect("a source file is readable");
    for (number, line) in body.lines().enumerate() {
      if line.trim_start().starts_with("//") {
        continue;
      }
      for ch in line.chars() {
        assert!(
          !is_box_drawing(ch),
          "{}:{} writes box chrome {ch:?}",
          path.display(),
          number + 1
        );
      }
      assert!(
        !ASCII_BOX_EDGES.iter().any(|edge| line.contains(edge)),
        "{}:{} writes an ASCII box edge: {line:?}",
        path.display(),
        number + 1
      );
    }
  }
  assert!(checked > 0, "the scan found no source to check");
}

// ---------------------------------------------------------------------
// The box detector
// ---------------------------------------------------------------------

/// The Unicode Box Drawing block, minus the two characters the glyph
/// vocabulary governs and assigns a non-chrome meaning.
///
/// Written as escapes rather than as characters so that this file is not
/// itself a counterexample to the scan above, which reads this crate's
/// `src/` and not its `tests/` - but the habit is the point.
const GOVERNED: [char; 2] = ['\u{2500}', '\u{2514}'];

/// Corners and edges an ASCII box is made of.
const ASCII_BOX_EDGES: [&str; 2] = ["+--", "--+"];

fn is_box_drawing(ch: char) -> bool {
  ('\u{2500}'..='\u{257F}').contains(&ch) && !GOVERNED.contains(&ch)
}

fn indent_of(line: &str) -> usize {
  line.len() - line.trim_start().len()
}

fn assert_no_box(what: &str, rendered: &str) {
  for (number, line) in rendered.lines().enumerate() {
    for ch in line.chars() {
      assert!(
        !is_box_drawing(ch),
        "{what} line {} draws box chrome {ch:?}: {line:?}",
        number + 1
      );
    }
    assert!(
      !ASCII_BOX_EDGES.iter().any(|edge| line.contains(edge)),
      "{what} line {} draws an ASCII box edge: {line:?}",
      number + 1
    );
    let trimmed = line.trim_end();
    assert!(
      !(trimmed.starts_with('|')
        && trimmed.len() > 1
        && trimmed.ends_with('|')),
      "{what} line {} is bracketed into a box side: {line:?}",
      number + 1
    );
  }
}
