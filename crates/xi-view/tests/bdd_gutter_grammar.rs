//! Task 8.4: the gutter grammar, and the four-sided box there is not.
//!
//! > "Located evidence MUST use a single gutter: `-->` for the location,
//! > `:::` for a second location inside the same diagnostic, `|` for the
//! > body, `=` for a note hanging at the margin. One left edge, so there
//! > is something to scan down."
//!
//! The grammar existed before this task as a convention: the marks were
//! typed as literals in `Plain::write_frame`, again in `xi-design-component`'s
//! `write_frame`, and a third time in `xi-design-component`'s
//! `write_config_location`. Three copies had already produced two shapes for
//! one component - `Plain` packed a config row's rung onto the row as `[from
//! cli-flag]` while `Line` drew `--> cli-flag` beneath it - and the `:::` row
//! could carry only a store path, so a diagnostic with two places in it had
//! nowhere to put the second one but a second frame.
//!
//! The scenario names are the specification's, verbatim:
//! `openspec/changes/xi-output-design-system/specs/xi-output-diagnostics`
//! and `.../xi-output-views`.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test asserting a shape must be allowed to insist on it"
)]

use std::{fs, path::PathBuf};

use xi_view::{
  Bar,
  Beneath,
  Block,
  Board,
  ConfigLocation,
  Elision,
  ElisionReason,
  Envelope,
  Example,
  Failure,
  FlagEntry,
  FlagGroup,
  Frame,
  Gutter,
  HealthCheck,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Json,
  KeyVal,
  Layer,
  Listing,
  Location,
  Note,
  Observation,
  Origin,
  Outcome,
  Plain,
  PlanRow,
  Renderer as _,
  ReplTurn,
  Report,
  ResolvedPlan,
  RowState,
  Rung,
  SourceLine,
  Span,
  Spelling,
  StatusList,
  StatusRow,
  Step,
  StepBoard,
  StoreRewrite,
  Subject,
  SubjectKind,
  Summary,
  Tally,
  Tree,
  TreeNode,
  TurnResult,
  Unit,
  UsageBlock,
  Value,
  Verdict,
  View,
  ViewName,
};

fn plain(view: &View) -> String {
  Plain::new().render_to_string(view)
}

fn frame_block(frame: Frame) -> String {
  plain(&View::report(
    ViewName::ReportFailure,
    Report::new().with(Block::Frame(frame)),
  ))
}

/// The rows of `rendered` carrying `mark` as their first token.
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
// The vocabulary itself
// ---------------------------------------------------------------------

/// The gutter is four marks, each meaning one thing, and the list is
/// closed.
///
/// Complete in both directions, the way the glyph table is: a mark with
/// no meaning and a meaning with no mark are both gaps. The marks are
/// also asserted distinct, because two rows wearing one mark is exactly
/// the overload a single left edge exists to prevent.
#[test]
fn one_gutter_grammar_for_all_located_evidence() {
  assert_eq!(Gutter::ALL.len(), 4);

  let marks: Vec<&str> = Gutter::ALL.iter().map(|g| g.mark()).collect();
  assert_eq!(marks, vec!["-->", ":::", "|", "="]);

  for (index, mark) in marks.iter().enumerate() {
    assert!(!mark.is_empty(), "a mark nobody can see is not a mark");
    assert!(
      !Gutter::ALL[index].meaning().is_empty(),
      "{mark} must carry a meaning a reader can look it up by"
    );
    for other in &marks[index + 1..] {
      assert_ne!(mark, other, "one mark cannot carry two meanings");
    }
  }
}

/// No mark is a piece of box chrome.
///
/// "Only the top edge of a redrawn region is real: the sides belong to
/// the terminal and the bottom moves every frame." The gutter is the one
/// vocabulary a frame draws itself from, so a corner or a vertical rule
/// appearing in it is how a box would get built.
#[test]
fn the_gutter_carries_no_box_chrome() {
  for gutter in Gutter::ALL {
    for ch in gutter.mark().chars() {
      assert!(
        !is_box_drawing(ch),
        "{ch:?} is box chrome and cannot be a gutter mark"
      );
    }
  }
}

// ---------------------------------------------------------------------
// Requirement: one gutter grammar for all located evidence
// ---------------------------------------------------------------------

/// Scenario: A second location shares one diagnostic.
///
/// GIVEN a build failure whose log line and whose source line are both
/// relevant, WHEN the diagnostic is rendered, THEN both appear in one
/// frame, the log under `-->` and the source under `:::`, rather than as
/// two stacked frames.
#[test]
fn a_second_location_shares_one_diagnostic() {
  let log = Location::on_disk("/var/log/nix/b07-long-log.txt", 1961, None);
  let source = StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/cases/build/\
     b07-long-log.nix",
    11,
    Some(7),
  );

  let frame =
    Frame::between(log, source).showing(Listing::all(vec![SourceLine {
      number: 1961,
      text:   "error: builder failed with exit code 1".to_owned(),
    }]));
  let rendered = frame_block(frame);

  // One frame, so one `-->`. Two stacked frames would carry two.
  let locations = rows_marked(&rendered, Gutter::Location.mark());
  assert_eq!(
    locations.len(),
    1,
    "one diagnostic names one place under `-->`:\n{rendered}"
  );
  assert!(
    locations[0].contains("b07-long-log.txt:1961"),
    "the log is the headline location:\n{rendered}"
  );

  // And the source is beneath it, under `:::`, together with the store
  // path it was rewritten from: being named second does not cost a
  // location the identity that survives a rebuild.
  let beneath = rows_marked(&rendered, Gutter::Beneath.mark());
  assert_eq!(
    beneath.len(),
    2,
    "the source and its store copy:\n{rendered}"
  );
  assert!(
    beneath[0].contains("./cases/build/b07-long-log.nix:11:7"),
    "the source is under `:::`:\n{rendered}"
  );
  assert!(
    beneath[1].contains("/nix/store/"),
    "and keeps its store path:\n{rendered}"
  );
}

/// A second location that repeats the first is not stated twice.
///
/// The same refusal [`StoreRewrite`] already makes for store paths: a
/// `-->` and a `:::` carrying identical text is the printed-twice defect
/// this whole change exists to remove.
#[test]
fn a_second_location_that_repeats_the_first_is_not_a_second_location() {
  let place = Location::on_disk("flake.nix", 4, Some(3));
  let frame = Frame::between(place.clone(), place);
  assert!(
    frame.beneath().is_empty(),
    "one place, named once: {:?}",
    frame.beneath()
  );
  let rendered = frame_block(frame);
  assert!(
    rows_marked(&rendered, Gutter::Beneath.mark()).is_empty(),
    "nothing stands beneath a location that is its own second \
     copy:\n{rendered}"
  );
}

/// Scenario: Notes hang at the margin.
///
/// GIVEN a diagnostic with phase timings and a derivation path, WHEN
/// they are rendered, THEN each is a `=` row at the margin, not indented
/// with the body.
#[test]
fn notes_hang_at_the_margin() {
  let frame = Frame::at(Location::on_disk("cases/build/b07.nix", 11, None))
    .showing(Listing::all(vec![SourceLine {
      number: 11,
      text:   "  doCheck = true;".to_owned(),
    }]))
    .noting("buildPhase 1.200s, checkPhase 0.040s")
    .noting("/nix/store/qkw8m01vjz8gd8vvbl263c43k0vpbyyq-b07.drv");

  let rendered = frame_block(frame);
  let notes = rows_marked(&rendered, Gutter::Note.mark());
  assert_eq!(notes.len(), 2, "one `=` row each:\n{rendered}");
  assert!(notes[0].contains("buildPhase"), "{rendered}");
  assert!(notes[1].contains(".drv"), "{rendered}");

  // "At the margin": the `=` starts in the same column the `-->` starts
  // in. Measured on the mark, not on the leading whitespace: a body row
  // begins with its line number, so a four-digit number and a two-digit
  // one indent differently and neither tells you anything about a note.
  let margin = indent_of(
    rows_marked(&rendered, Gutter::Location.mark())
      .first()
      .expect("the location row"),
  );
  for note in &notes {
    assert_eq!(
      indent_of(note),
      margin,
      "a note hangs at the margin, not with the body: {note:?}"
    );
  }

  // "Not indented with the body": the note's prose begins left of where
  // the body's source begins.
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
    "a note at column {note_text} is indented with a body at column \
     {body_text}: {body:?}"
  );
}

// ---------------------------------------------------------------------
// Requirement: a location shows both the path and the store path
// ---------------------------------------------------------------------

/// Scenario: A config file carries its rung instead of a store path.
///
/// GIVEN a diagnostic locating a problem in `.xi.toml`, `nix.conf` or
/// `bootstrap-receipt.json`, which xi reads from the filesystem, WHEN it
/// is rendered, THEN it uses the same gutter and carries, in place of the
/// store path, the rung of the precedence ladder that file occupies.
#[test]
fn a_config_file_carries_its_rung_instead_of_a_store_path() {
  for (file, rung) in [
    (".xi.toml", Rung::from_file("toml-file", ".xi.toml")),
    ("/etc/nix/nix.conf", Rung::from_file("nix-conf", "nix.conf")),
    (
      "bootstrap-receipt.json",
      Rung::from_file("state-dir", "bootstrap-receipt.json"),
    ),
  ] {
    let location = Location::on_disk(file, 3, Some(1));
    assert!(
      location.store().is_none(),
      "{file} never passed through the store"
    );

    let frame = Frame::supplied(location, rung.clone());
    let rendered = frame_block(frame);

    // The same gutter: a `-->` row and a `:::` row, exactly as a
    // store-evaluated file gets.
    assert_eq!(
      rows_marked(&rendered, Gutter::Location.mark()).len(),
      1,
      "the same gutter:\n{rendered}"
    );
    let beneath = rows_marked(&rendered, Gutter::Beneath.mark());
    assert_eq!(beneath.len(), 1, "one `:::` row:\n{rendered}");
    assert!(
      beneath[0].contains(&rung.name),
      "the rung stands where a store path would:\n{rendered}"
    );
    assert!(
      !rendered.contains("/nix/store/"),
      "and no store path is invented for it:\n{rendered}"
    );
  }
}

/// Scenario: The exemption is anchored on the location, not the line.
///
/// GIVEN a store-evaluated file that happens to be named `.xi.toml`,
/// WHEN its location line is checked, THEN it is still held to the
/// store-path rule.
///
/// Asked of the constructor rather than of a checker: the rung does not
/// displace a store path a location actually has, so passing a rung is
/// not a route around "both, never one".
#[test]
fn the_exemption_is_anchored_on_the_location_not_the_line() {
  let location = StoreRewrite::local_tree("/home/op/project").locate(
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/.xi.toml",
    3,
    None,
  );
  assert!(location.store().is_some(), "this one did pass through");

  let frame = Frame::supplied(location, Rung::from_file("toml", ".xi.toml"));
  let beneath = frame.beneath();
  assert!(
    matches!(beneath.first(), Some(Beneath::Store(_))),
    "the store path keeps the first `:::` row: {beneath:?}"
  );
  assert!(
    matches!(beneath.get(1), Some(Beneath::Rung(_))),
    "and the rung follows rather than replacing it: {beneath:?}"
  );

  let rendered = frame_block(frame);
  assert!(
    rendered.contains("/nix/store/"),
    "a file named `.xi.toml` is not exempt by its name:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// Requirement: a tty view marks its pinned region with one seam, never a
// box
// ---------------------------------------------------------------------

/// Scenario: Zero boxes anywhere.
///
/// GIVEN every block this facade can carry, WHEN each is rendered, THEN
/// zero four-sided boxes are found on any surface, live or otherwise.
///
/// `audit_frames.py`'s question, asked of the renderings rather than of
/// a document. "Live or otherwise" is covered here by the settled
/// [`Report`] and the streaming [`Board`], which are the two bodies a
/// view can have.
#[test]
fn zero_boxes_anywhere() {
  for (what, rendered) in every_surface() {
    assert_no_box(&what, &rendered);
  }
}

/// The census covers every block, so a fifteenth cannot be added without
/// being asked the same question.
///
/// A census that silently stopped covering a block would report success
/// about a surface nobody rendered, which is the failure mode the
/// vendored-corpus guard exists to prevent, pointed at coverage instead
/// of at files.
///
/// Held in both directions, and the forcing half is [`kind`]: its match
/// is exhaustive and wildcard-free, so a fifteenth [`Block`] fails to
/// compile until it is named, and naming it fails this scenario until it
/// is rendered.
#[test]
fn the_census_covers_every_block() {
  let covered: Vec<&str> = census().iter().map(|(what, ..)| *what).collect();
  for kind in EVERY_KIND {
    assert!(
      covered.contains(&kind),
      "the census renders no {kind}: {covered:?}"
    );
  }
  for (index, kind) in covered.iter().enumerate() {
    assert!(
      EVERY_KIND.contains(kind) || BODIES.contains(kind),
      "{kind} is in the census and in neither list"
    );
    for other in &covered[index + 1..] {
      assert_ne!(kind, other, "one surface, rendered once");
    }
  }
}

/// Scenario: zero boxes in the sources that draw them either.
///
/// The rendered census can only speak for the models it builds. This
/// asks the complementary question of this crate's own source: no box
/// chrome is written down at all, except the two characters the glyph
/// vocabulary governs and which this crate does not print.
///
/// Comment lines are skipped, for the reason `audit_glyph_table.py`'s
/// Rust counterpart skips them: a character in a comment is not a use.
/// This crate's module diagram draws an ASCII box in prose, and a
/// checker that failed on it would be checking documentation.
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
      let trimmed = line.trim_start();
      if trimmed.starts_with("//") {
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
// The box detector, and the surfaces it is pointed at
// ---------------------------------------------------------------------

/// The Unicode Box Drawing block, minus the two characters the glyph
/// vocabulary governs and assigns a non-chrome meaning.
///
/// `─` is one cell of a seam and `└` closes a tree branch. Neither can
/// make a box on its own: a box needs a vertical side and a top corner,
/// and the vocabulary has no row for either.
const GOVERNED: [char; 2] = ['\u{2500}', '\u{2514}'];

/// Corners and edges an ASCII box is made of.
///
/// A box drawn in ASCII evades a Unicode scan entirely, and `+---+` is
/// exactly what the module diagram in this crate's own prose uses.
const ASCII_BOX_EDGES: [&str; 2] = ["+--", "--+"];

fn is_box_drawing(ch: char) -> bool {
  ('\u{2500}'..='\u{257F}').contains(&ch) && !GOVERNED.contains(&ch)
}

/// How many columns of leading whitespace a line has.
fn indent_of(line: &str) -> usize {
  line.len() - line.trim_start().len()
}

/// Assert `rendered` contains no box, by either spelling.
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
    // A `|` is the body mark and legitimate at the head of a row; it is
    // a box side only when a second one closes the line.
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

/// Every kind of block, by the name [`kind`] gives it.
const EVERY_KIND: [&str; 14] = [
  "frame",
  "tree",
  "status",
  "bar",
  "keyval",
  "summary",
  "health",
  "inventory",
  "plan",
  "config",
  "steps",
  "usage",
  "repl",
  "envelope",
];

/// The two bodies a view can have, which are not blocks.
const BODIES: [&str; 2] = ["failure", "board"];

/// What kind of block this is.
///
/// Exhaustive and wildcard-free on purpose: an eighteenth variant must be
/// named here to compile, which is what makes the census's completeness
/// a property of the type rather than of whoever last edited the list.
const fn kind(block: &Block) -> &'static str {
  match block {
    Block::Frame(_) => "frame",
    Block::Tree(_) => "tree",
    Block::StatusList(_) => "status",
    Block::Bar(_) => "bar",
    Block::KeyVal(_) => "keyval",
    Block::Summary(_) => "summary",
    Block::HealthCheck(_) => "health",
    Block::Inventory(_) => "inventory",
    Block::ResolvedPlan(_) => "plan",
    Block::ConfigLocation(_) => "config",
    Block::StepBoard(_) => "steps",
    Block::Usage(_) => "usage",
    Block::ReplTurn(_) => "repl",
    Block::Envelope(_) => "envelope",
    Block::HostBoard(_) => "host-board",
    Block::DependencyGraph(_) => "graph",
    Block::Diff(_) => "diff",
  }
}

/// One rendering per surface, with the name it was classified under.
fn every_surface() -> Vec<(String, String)> {
  census()
    .into_iter()
    .map(|(what, _, rendered)| (what.to_owned(), rendered))
    .collect()
}

/// One rendering per block this facade can carry, plus the two bodies a
/// view can have.
fn census() -> Vec<(&'static str, bool, String)> {
  // The name comes from the classifier, never from the call site: a
  // census that let each entry label itself can claim coverage of a
  // block it did not render.
  let report = |block: Block| {
    (
      kind(&block),
      true,
      plain(&View::report(
        ViewName::StatusReport,
        Report::new()
          .about(Subject::new(SubjectKind::Flake, "."))
          .with(block)
          .noting(Note::new(Outcome::Warn, "a note, wrapped at the margin")),
      )),
    )
  };

  let tree = Tree {
    root: TreeNode::leaf("xi", RowState::Running),
  };

  vec![
    report(Block::Frame(
      Frame::between(
        Location::on_disk("/var/log/nix/b07.txt", 1961, None),
        StoreRewrite::local_tree("/home/op/project").locate(
          "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/b07.nix",
          11,
          Some(7),
        ),
      )
      .showing(Listing::all(vec![SourceLine {
        number: 1961,
        text:   "error: builder failed".to_owned(),
      }]))
      .underlining(Span {
        line:    1961,
        start:   0,
        width:   5,
        message: "here".to_owned(),
      })
      .noting("buildPhase 1.200s"),
    )),
    report(Block::Tree(tree.clone())),
    report(Block::StatusList(StatusList::all(vec![
      StatusRow::new("treefmt", RowState::Settled(Outcome::Ok)),
      StatusRow::new("clippy", RowState::Settled(Outcome::Fail)),
    ]))),
    report(Block::Bar(Bar::measured(
      Unit::StoreBytes,
      512,
      1024.try_into().expect("a non-zero total"),
    ))),
    report(Block::KeyVal(
      KeyVal::new()
        .with("scope", Value::text("user"))
        .with("where", Value::Origin(Origin::Remote("b-01".to_owned()))),
    )),
    report(Block::Summary(Summary::new(vec![
      Tally::new(Outcome::Ok, 3, "checks"),
      Tally::new(Outcome::Fail, 1, "checks"),
    ]))),
    report(Block::HealthCheck(HealthCheck::folded(vec![
      Observation::new(
        "input-freshness",
        "inputs are current",
        Outcome::Warn,
        "nixpkgs is 41 days old",
      ),
    ]))),
    report(Block::Inventory(Inventory::new(vec![InventoryGroup::new(
      "packages",
      "packages",
      vec![InventoryItem::described("xi", "a nix cli helper")],
    )]))),
    report(Block::ResolvedPlan(ResolvedPlan {
      verdict: Verdict::would_refuse("the remote is not reachable"),
      rows:    vec![PlanRow {
        key:   "remote".to_owned(),
        value: Spelling::new("git+file:///srv/x").expect("a spelling"),
        rung:  Rung::from_file("toml-file", ".xi.toml"),
      }],
    })),
    report(Block::ConfigLocation(ConfigLocation {
      key:      "remote".to_owned(),
      value:    "git@github.com:op/x.git".to_owned(),
      rung:     Rung::named("cli-flag"),
      shadowed: Some(Rung::from_file("toml-file", ".xi.toml")),
    })),
    report(Block::StepBoard(StepBoard::new(vec![
      Step::new("lint", RowState::Settled(Outcome::Ok)),
      Step::new("build", RowState::Running),
    ]))),
    report(Block::Usage(UsageBlock {
      synopsis: "xi flake check [FLAGS]".to_owned(),
      about:    "run the flake's checks".to_owned(),
      examples: vec![Example {
        command: "xi flake check".to_owned(),
        what:    "run them all".to_owned(),
      }],
      groups:   vec![FlagGroup {
        label: "selection".to_owned(),
        // This file is a `Plain`-only census: it is
        // `#![cfg(feature = "plain")]` and renders through `fn plain`,
        // and `xi-view` may never name `xi-design-component`, so it
        // cannot draw `Line` at all. A draft of this comment said it
        // "catches `Plain` and `Line` disagreeing about where a fact
        // goes" and left the new `FlagEntry` fields out of the fixture
        // on that basis. Both halves were wrong: the census is
        // single-renderer, so annotating the fixture would have
        // recorded nothing cross-renderer either way. The real
        // cross-renderer comparison is
        // `design-system/component/tests/bdd_corpus_surfaces.rs`, which
        // vendors this crate's `tests/corpus/*.out`.
        flags: Listing::all(vec![FlagEntry::new(
          "--system <SYSTEM>",
          "which system to check",
        )]),
      }],
      hidden:   Elision::of(2, ElisionReason::HiddenBehindFlag {
        flag: "--help-all".to_owned(),
      }),
    })),
    report(Block::ReplTurn(ReplTurn {
      input:  "builtins.currentSystem".to_owned(),
      result: TurnResult::Value {
        type_name: "string".to_owned(),
        rendered:  "\"x86_64-linux\"".to_owned(),
      },
    })),
    report(Block::Envelope(Envelope::ok(
      "agent.context",
      "2026-11-17T00:00:00Z",
      12,
      Json::Obj(vec![("ok".to_owned(), Json::Bool(true))]),
    ))),
    (
      "failure",
      false,
      plain(&View::failure(
        Failure::rejected(
          Layer::Build,
          "builder for b07 failed with exit code 1",
        )
        .at(
          Frame::supplied(
            Location::on_disk(".xi.toml", 3, Some(1)),
            Rung::from_file("toml-file", ".xi.toml"),
          )
          .noting("the rung a config file carries"),
        ),
      )),
    ),
    (
      "board",
      false,
      plain(&View::board(ViewName::BuildTty, Board {
        bands: vec![xi_view::Band {
          label:  "build".to_owned(),
          blocks: vec![Block::Tree(tree)],
        }],
      })),
    ),
  ]
}
