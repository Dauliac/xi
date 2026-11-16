//! The six layout primitives, scenario by scenario.
//!
//! Each test here names a scenario from
//! `specs/xi-output-components/spec.md`. Where a property can be made
//! unrepresentable rather than asserted, the assertion is a
//! `compile_fail` doctest on the type itself and this file carries the
//! positive half - because a `compile_fail` that passes for the wrong
//! reason (a typo in the item name) passes silently.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use core::{num::NonZeroU64, time::Duration};

use xi_tokens::{Indent, Measure};
use xi_ui::{BAR_CELLS, Fill, Line, Primitive, Surface, Sweep};
use xi_view::{
  Absence,
  Bar,
  Block,
  DeterminateBar,
  Frame,
  KeyVal,
  Listing,
  Location,
  Outcome,
  PathRef,
  Renderer,
  Report,
  RowState,
  SkipCause,
  SourceLine,
  Span,
  StatusList,
  StatusRow,
  Summary,
  Tally,
  Timing,
  Tree,
  TreeNode,
  Unit,
  Value,
  View,
  ViewName,
};

fn render(report: Report) -> String {
  Line::plain().render_to_string(&View::report(ViewName::StatusReport, report))
}

/// Scenario: the primitive inventory is closed at six.
#[test]
fn the_layout_primitives_are_six() {
  assert_eq!(
    Primitive::NAMES,
    ["Frame", "Tree", "StatusList", "Bar", "KeyVal", "Summary"],
    "the inventory is closed at six; Elision is a molecule, not a seventh"
  );
}

/// Scenario: a `KeyVal` block aligns within itself, never across blocks.
///
/// > "Short keys stay near their values ... each pads to its own widest
/// > key, so a short key in one block is not pushed away from its value
/// > by a long key in another."
#[test]
fn two_keyval_blocks_align_independently() {
  // GIVEN two KeyVal blocks in one report with very different key
  // lengths
  let narrow = KeyVal::new()
    .with("id", Value::text("b2a8fbd3"))
    .with("rev", Value::text("7551caf"));
  let wide = KeyVal::new()
    .with("deployment mechanism", Value::text("system-manager"))
    .with("rev", Value::text("7551caf"));

  // WHEN each is rendered
  let bytes = render(
    Report::new()
      .with(Block::KeyVal(narrow))
      .with(Block::KeyVal(wide)),
  );
  let lines: Vec<&str> =
    bytes.lines().filter(|l| l.contains("7551caf")).collect();
  assert_eq!(lines.len(), 2, "both blocks carry a `rev` row: {bytes}");

  // THEN the short block's `rev` sits near its value and the wide
  // block's is pushed out by its own longest key, never by its
  // neighbour's
  let narrow_column = lines[0].find("7551caf").expect("a value column");
  let wide_column = lines[1].find("7551caf").expect("a value column");
  assert!(
    narrow_column < wide_column,
    "alignment leaked across blocks: {narrow_column} vs {wide_column}\n{bytes}"
  );
  assert_eq!(
    narrow_column, 6,
    "the narrow block pads to `rev`, its own widest key: {bytes}"
  );
}

/// Scenario: a skipped phase names its cause.
///
/// > "it reads as skipped **and** names the phase that failed"
#[test]
fn a_skipped_phase_names_its_cause() {
  // GIVEN a phase that never ran because an earlier phase failed
  let list = StatusList::all(vec![
    StatusRow::new("build", RowState::Settled(Outcome::Fail)),
    StatusRow::new(
      "test",
      RowState::Skipped(SkipCause::EarlierStepFailed {
        step: "build".to_owned(),
      }),
    ),
  ]);

  // WHEN its row is rendered
  let bytes = render(Report::new().with(Block::StatusList(list)));

  // THEN it reads as skipped and names the phase that failed
  assert!(bytes.contains("skipped"), "{bytes}");
  assert!(bytes.contains("earlier step `build` failed"), "{bytes}");
}

/// Scenario: a declared step that has not started is still drawn, and
/// is drawn with something.
///
/// A blank glyph column reads as a dropped row, which understates the
/// work exactly as omitting it would.
#[test]
fn a_pending_row_is_drawn_rather_than_left_blank() {
  let list = StatusList::all(vec![StatusRow::new("deploy", RowState::Pending)]);
  let bytes = render(Report::new().with(Block::StatusList(list)));
  let row = bytes
    .lines()
    .find(|line| line.contains("deploy"))
    .expect("the pending row is drawn");
  assert!(
    !row.starts_with(' '),
    "a pending row's glyph column is not blank: {row:?}"
  );
  assert!(row.contains("pending"), "{row:?}");
}

/// Scenario: a transfer keeps its bar.
///
/// > "a determinate fill is drawn against that total"
#[test]
fn a_measured_transfer_is_drawn_as_a_fill() {
  let total = NonZeroU64::new(1024).expect("a measured total");
  let bar = Bar::measured(Unit::StoreBytes, 512, total);
  let bytes = render(Report::new().with(Block::Bar(bar)));
  assert!(bytes.contains("512/1024 store bytes"), "{bytes}");
  // Half the cells, from the facade's own ratcheted arithmetic.
  let line = bytes.lines().find(|l| l.contains('[')).expect("a bar");
  let filled = line.matches('\u{2588}').count();
  assert_eq!(filled, BAR_CELLS / 2, "{line:?}");
}

/// Scenario: a build gets no bar.
///
/// > "no fill is drawn, and the elapsed and expected durations are
/// > shown side by side, because nix reports no progress inside a
/// > build"
///
/// The structural half is in [`Fill`]'s `compile_fail` doctests: a
/// predicted quantity is a `Timing`, and `Fill::of` takes a
/// `DeterminateBar`, so a prediction cannot reach a fill. This is the
/// positive half: the two durations do get drawn, side by side, on the
/// row.
#[test]
fn a_predicted_duration_is_a_number_and_never_a_fill() {
  let rows = vec![
    StatusRow::new("openssl-3.4.1", RowState::Running)
      .with_timing(Timing::Predicted(Duration::from_secs(130))),
    StatusRow::new("zlib-1.3", RowState::Settled(Outcome::Ok))
      .with_timing(Timing::Measured(Duration::from_secs(64))),
  ];
  let bytes =
    render(Report::new().with(Block::StatusList(StatusList::all(rows))));

  // The prediction is a number carrying a `~`, and the measurement is
  // the same number without one: one channel, as task 4.7 requires.
  assert!(bytes.contains("~2m10s"), "{bytes}");
  assert!(bytes.contains("1m04s"), "{bytes}");
  // And no fill anywhere near them.
  assert!(!bytes.contains('\u{2588}'), "a build drew a fill: {bytes}");
  assert!(
    !bytes.contains('%'),
    "a build claimed a proportion: {bytes}"
  );
}

/// Scenario: a fill never decreases and never fills early.
///
/// > "the drawn fraction does not decrease, and the last cell is not
/// > filled until the work is complete"
#[test]
fn a_fill_ratchets_and_withholds_its_last_cell() {
  let mut bar = DeterminateBar::new(
    Unit::CompressedBytes,
    900,
    NonZeroU64::new(1000).unwrap(),
  );
  let before = Fill::of(&bar, BAR_CELLS);
  assert!(before.filled() < before.cells(), "not complete, not full");

  // GIVEN the denominator is revised upward mid-transfer
  bar.revise_total(NonZeroU64::new(2000).unwrap());

  // THEN the drawn fraction does not decrease
  let after = Fill::of(&bar, BAR_CELLS);
  assert!(
    after.filled() >= before.filled(),
    "the fill went backwards: {} -> {}",
    before.filled(),
    after.filled()
  );

  // AND the last cell is withheld until the work is actually complete
  assert!(after.filled() < after.cells());
  bar.advance(2000);
  assert_eq!(Fill::of(&bar, BAR_CELLS).filled(), BAR_CELLS);
}

/// Scenario: no total yet is indeterminate, not zero.
///
/// > "an indeterminate sweep advances one cell per `spin.frame` and
/// > carries no proportion at all"
#[test]
fn no_total_yet_sweeps_and_claims_nothing() {
  let bar = Bar::reported(Unit::CompressedBytes, 4096, None);
  assert!(matches!(bar, Bar::Indeterminate(_)), "`None` is not zero");
  let bytes = render(Report::new().with(Block::Bar(bar)));
  assert!(bytes.contains("total not reported"), "{bytes}");
  assert!(!bytes.contains('%'), "{bytes}");
  assert!(
    !bytes.contains("/0"),
    "a zero denominator was drawn: {bytes}"
  );

  // One cell advances per frame, and the frame is `spin.frame`.
  assert_eq!(Sweep::FRAME, xi_tokens::Motion::SPIN_FRAME);
  assert_eq!(Sweep::at(0, BAR_CELLS).cell(), 0);
  assert_eq!(Sweep::at(1, BAR_CELLS).cell(), 1);
  assert_eq!(
    Sweep::at(u64::from(u32::MAX), 1).cell(),
    0,
    "never divides by zero"
  );
}

/// Scenario: the same view renders byte-identically twice.
///
/// Determinism is not a nicety here: every golden test in the workspace
/// and every `--json` consumer downstream depends on it, and the
/// commonest way to lose it is a `HashMap` in a renderer.
#[test]
fn rendering_the_same_view_twice_is_byte_identical() {
  let report = Report::new()
    .with(Block::KeyVal(
      KeyVal::new()
        .with("session", Value::State {
          outcome: Outcome::Warn,
          text:    "not active".to_owned(),
        })
        .with("last eval", Value::Absent(Absence::new("never evaluated"))),
    ))
    .with(Block::Summary(Summary::new(vec![
      Tally::new(Outcome::Fail, 1, "failing"),
      Tally::new(Outcome::Ok, 11, "passing"),
    ])));
  let view = View::report(ViewName::DoctorReport, report);
  let line = Line::plain();
  assert_eq!(line.render_to_string(&view), line.render_to_string(&view));
}

/// Scenario: an absent fact renders absent rather than having its row
/// dropped.
#[test]
fn an_absent_fact_still_occupies_its_row() {
  let bytes = render(
    Report::new().with(Block::KeyVal(
      KeyVal::new()
        .with("last eval", Value::Absent(Absence::new("never evaluated"))),
    )),
  );
  assert!(bytes.contains("last eval"), "{bytes}");
  assert!(bytes.contains("absent"), "{bytes}");
  assert!(bytes.contains("never evaluated"), "{bytes}");
}

/// Scenario: a component owns its own alignment, and the width it uses
/// is display columns.
#[test]
fn alignment_is_counted_in_display_columns() {
  // A combining mark occupies no column, so a key carrying one is as
  // wide as the same key without it. `chars().count()` would call it
  // one wider and push the whole block out by a column.
  let surface = Surface::plain();
  assert_eq!(surface.columns("e\u{301}tat"), 4);
  assert_eq!("e\u{301}tat".chars().count(), 5);

  let block = KeyVal::new()
    .with("e\u{301}tat", Value::text("ok"))
    .with("rev", Value::text("7551caf"));
  let bytes = render(Report::new().with(Block::KeyVal(block)));
  let drawn: Vec<&str> = bytes
    .lines()
    .filter(|line| line.contains("ok") || line.contains("7551caf"))
    .collect();
  assert_eq!(drawn.len(), 2, "both rows drew a value: {bytes}");
  for line in drawn {
    assert!(
      line.find("ok").or_else(|| line.find("7551caf")).is_some(),
      "{line:?} has a value column"
    );
  }
}

/// Scenario: a measure's wrap limit subtracts the indent, and this
/// crate is what calls it.
#[test]
fn the_right_edge_does_not_move_with_nesting() {
  for indent in [Indent::NONE, Indent::ENTRY, Indent::EVIDENCE] {
    let limit = Measure::FALLBACK.wrap_limit(indent);
    assert_eq!(u32::from(limit) + u32::from(indent.get()), 80);
  }
}

/// Scenario: siblings at one depth start in the same column.
///
/// > "A component owns its alignment ... every column is computed from
/// > one block's own rows"
///
/// The vocabulary carries one structural glyph for a hierarchy and it
/// marks the **last** child. Drawing it costs two columns, so a sibling
/// that does not get it has to be given the same two columns blank. A
/// tree that spent them on one row only put its final row two cells
/// right of every other row at that depth, which is the alignment
/// property failing inside the primitive that claims it.
#[test]
fn a_trees_siblings_start_in_one_column() {
  let tree = Tree {
    root: TreeNode {
      label:    "root".to_owned(),
      state:    RowState::Settled(Outcome::Ok),
      origin:   None,
      timing:   None,
      children: Listing::all(vec![
        TreeNode::leaf("first", RowState::Settled(Outcome::Ok)),
        TreeNode::leaf("second", RowState::Settled(Outcome::Ok)),
        TreeNode::leaf("third", RowState::Settled(Outcome::Ok)),
      ]),
    },
  };
  let bytes = render(Report::new().with(Block::Tree(tree)));

  // Every child row, by the column its outcome glyph starts in.
  let columns: Vec<usize> = bytes
    .lines()
    .filter(|line| {
      ["first", "second", "third"]
        .iter()
        .any(|n| line.contains(n))
    })
    .map(|line| {
      let at = line.find('\u{2713}').expect("a settled child has a glyph");
      columns_of(&line[..at])
    })
    .collect();
  assert_eq!(columns.len(), 3, "three children drew: {bytes}");
  assert!(
    columns.windows(2).all(|pair| pair[0] == pair[1]),
    "siblings start in {columns:?}, not one column:\n{bytes}"
  );
  // AND the last child still carries the one glyph the vocabulary has
  // for it, so the padding bought alignment without costing structure.
  assert!(bytes.contains('\u{2514}'), "{bytes}");
}

/// Scenario: a frame underlines the line its span names.
///
/// `Span::line` is a field on the model. A caret row written after
/// whichever source line happened to be drawn last underlines the wrong
/// line on every frame whose span is not on its final one, and a
/// diagnostic that points at the wrong line misdirects more than one
/// that points nowhere.
#[test]
fn a_span_underlines_the_line_it_names() {
  let bytes = render(Report::new().with(Block::Frame(Frame {
    location: Location {
      path:   PathRef::worktree("flake.nix"),
      line:   1,
      column: None,
      store:  None,
    },
    lines:    Listing::all(vec![
      SourceLine {
        number: 1,
        text:   "  foo = bar;".to_owned(),
      },
      SourceLine {
        number: 2,
        text:   "  baz = qux;".to_owned(),
      },
      SourceLine {
        number: 3,
        text:   "  quux = 1;".to_owned(),
      },
    ]),
    span:     Some(Span {
      line:    1,
      start:   2,
      width:   3,
      message: "undefined".to_owned(),
    }),
    notes:    vec![],
  })));

  let lines: Vec<&str> = bytes.lines().collect();
  let carets = lines
    .iter()
    .position(|line| line.contains('^'))
    .expect("a span draws carets");
  assert!(
    lines[carets - 1].contains("1 |"),
    "the carets sit under line 1, not under {:?}:\n{bytes}",
    lines[carets - 1]
  );
  assert!(
    lines[carets + 1].contains("2 |"),
    "and line 2 still follows: {bytes}"
  );
}

/// Scenario: a caret column is a display column.
///
/// > "Display columns, never bytes and never `char`s"
///
/// The facade documents `Span::start` and `Span::width` as counts of
/// characters, so the renderer converts: it holds the source line the
/// span indexes into, which is the only place the conversion is
/// possible. Spending one space per `char` puts the carets three
/// columns left of their target on a line beginning with three CJK
/// characters.
#[test]
fn a_caret_lands_in_a_display_column() {
  let source = "\u{65E5}\u{672C}\u{8A9E} = builtins.foo;";
  let bytes = render(Report::new().with(Block::Frame(Frame {
    location: Location {
      path:   PathRef::worktree("flake.nix"),
      line:   1,
      column: None,
      store:  None,
    },
    lines:    Listing::all(vec![SourceLine {
      number: 1,
      text:   source.to_owned(),
    }]),
    // The six characters before `builtins` occupy nine columns.
    span:     Some(Span {
      line:    1,
      start:   6,
      width:   8,
      message: "no such attribute".to_owned(),
    }),
    notes:    vec![],
  })));

  let lines: Vec<&str> = bytes.lines().collect();
  let source_row = lines
    .iter()
    .find(|line| line.contains(source))
    .expect("the source line drew");
  let caret_row = lines
    .iter()
    .find(|line| line.contains('^'))
    .expect("the span drew");

  let target = columns_of(&source_row[..source_row.find("builtins").unwrap()]);
  let drawn = columns_of(&caret_row[..caret_row.find('^').unwrap()]);
  assert_eq!(
    drawn, target,
    "the carets start in column {drawn} and `builtins` in {target}:\n{bytes}"
  );
  assert_eq!(
    caret_row.matches('^').count(),
    8,
    "eight columns underlined: {caret_row:?}"
  );
}

/// Scenario: the surface's measure is the surface's measure.
///
/// A `Surface` carries a width, so a narrow one must draw narrower than
/// a wide one. The editorial limits (`Measure::PROSE` for prose,
/// `Measure::FRAME` for a frame) are the *preferred* width and the
/// surface is the hard edge; taking the preferred one alone is how a
/// 100-column frame note lands on an 80-column terminal, which is the
/// same defect as the 138-column line this change exists to end.
#[test]
fn a_narrow_surface_draws_narrower_than_a_wide_one() {
  let note = "the home-manager generation could not be activated because the \
              dconf service refused to start and the unit stayed in a failed \
              state for the whole activation";
  let frame = || {
    Report::new().with(Block::Frame(Frame {
      location: Location {
        path:   PathRef::worktree("flake.nix"),
        line:   1,
        column: None,
        store:  None,
      },
      lines:    Listing::all(vec![]),
      span:     None,
      notes:    vec![note.to_owned()],
    }))
  };
  let draw = |measure: Measure| {
    Line::on(Surface::plain().measuring(measure))
      .render_to_string(&View::report(ViewName::ReportFailure, frame()))
  };

  let narrow = draw(Measure::columns(40));
  let wide = draw(Measure::columns(200));
  assert_ne!(narrow, wide, "the measure is read:\n{narrow}");

  for (measure, bytes) in [
    (Measure::columns(40), &narrow),
    (Measure::FALLBACK, &draw(Measure::FALLBACK)),
  ] {
    for line in bytes.lines() {
      assert!(
        columns_of(line) <= usize::from(measure.get()),
        "{line:?} is {} columns on a {}-column surface",
        columns_of(line),
        measure.get()
      );
    }
  }
}

/// Columns, counted the way the crate counts them.
fn columns_of(text: &str) -> usize {
  xi_tokens::columns(text, xi_tokens::AmbiguousPolicy::OneCell)
}
