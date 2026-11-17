//! Log selection is semantic, not positional.
//!
//! Task 8.5 of `xi-output-design-system`, bead `xi-l5pq.9.5`. The
//! requirement is in the `xi-output-diagnostics` delta and reads "Lines
//! MUST be selected by matching, not by position", with `b07-long-log`
//! as the measured case: 2 002 lines whose only real error is at line
//! 1 961, seventeen lines outside the last-25 window nix keeps. Test
//! names are the scenario sentences.
//!
//! These tests are *diffs*. Each one asserts what nix's own positional
//! window does to the capture, then asserts the selection does the other
//! thing. A test that only checked the new shape would be a preference
//! with a test attached.
//!
//! The capture is vendored beside this file rather than read out of
//! `lab/`: `lab/` is outside the nix build's source fileset, so a test
//! reading from it aborts inside `nix flake check` while passing on the
//! machine that wrote it.
//!
//! Gated on the default-on `plain` feature, as the sibling suites are,
//! so `--no-default-features` still builds.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, num::NonZeroUsize, path::PathBuf};

use xi_view::{
  ElisionReason,
  Failure,
  Layer,
  LogSelection,
  Outcome,
  OutputSegment,
  Plain,
  Renderer,
  VerbatimOutput,
  View,
};

/// The capture: `b07-long-log`'s 2 002 builder log lines, in order.
const CAPTURE: &str = "nix-b07-build-log.txt";

/// How many lines nix keeps when it truncates a build log.
///
/// Not a knob of xi's; the number nix prints above its own block, and
/// the thing this requirement exists to stop xi copying.
const NIX_TAIL: usize = 25;

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

/// The capture's lines, exactly as the events delivered them.
fn capture() -> Vec<String> {
  let body = fs::read_to_string(corpus_dir().join(CAPTURE))
    .expect("the vendored capture is readable");
  // `lines()` and not `split('\n')`: a trailing newline terminates the
  // last line, it does not add an empty one.
  body.lines().map(ToOwned::to_owned).collect()
}

/// Where the one real error sits in the capture, one-based.
fn error_line(lines: &[String]) -> usize {
  let found: Vec<usize> = lines
    .iter()
    .enumerate()
    .filter(|(_, text)| text.contains("undefined reference to"))
    .map(|(index, _)| index + 1)
    .collect();
  assert_eq!(found.len(), 1, "the capture has one cause, not {found:?}");
  found[0]
}

/// The numbers of every line a window reproduces.
fn shown_numbers(output: &VerbatimOutput) -> Vec<u32> {
  output
    .segments()
    .iter()
    .flat_map(|segment| {
      match segment {
        OutputSegment::Kept(lines) => {
          lines.iter().map(|line| line.number).collect::<Vec<_>>()
        },
        OutputSegment::Gap(_) => Vec::new(),
      }
    })
    .collect()
}

// ---------------------------------------------------------------------
// The capture still carries the defect
// ---------------------------------------------------------------------

#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the capture is read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` or a sibling crate.
  // `lab/` is excluded from the nix build's fileset, so a test reading
  // from it passes here and aborts inside `nix flake check`.
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND the capture is present and is the one the requirement measures.
  let lines = capture();
  assert_eq!(
    lines.len(),
    2002,
    "the capture is b07-long-log's 2 002 lines"
  );
}

#[test]
fn nix_own_window_misses_the_cause() {
  // The defect, measured rather than asserted. GIVEN the capture
  let lines = capture();
  let at = error_line(&lines);

  // WHEN the last 25 lines are kept, which is what nix does
  let first_kept = lines.len() - NIX_TAIL + 1;

  // THEN the cause is outside the window, by seventeen lines
  assert_eq!(at, 1961);
  assert!(at < first_kept, "the cause would be inside nix's window");
  assert_eq!(first_kept - at, 17);
}

// ---------------------------------------------------------------------
// Requirement: log selection is semantic, not positional
// ---------------------------------------------------------------------

#[test]
fn the_real_error_is_shown_regardless_of_position() {
  // GIVEN the `b07-long-log` corpus case
  let lines = capture();
  let at = error_line(&lines);
  let text = lines[at - 1].clone();

  // WHEN its log window is rendered
  let output = LogSelection::failures().window("build", lines);

  // THEN the error line is included
  assert!(
    shown_numbers(&output).contains(&u32::try_from(at).unwrap()),
    "line {at} is not in the window"
  );
  let rendered = Plain::new().render_to_string(&View::failure(
    Failure::rejected(
      Layer::Build,
      "builder for b07-long-log failed with exit code 1",
    )
    .printing(output.clone()),
  ));
  assert!(
    rendered.contains(&text),
    "the cause is not printed:\n{rendered}"
  );

  // AND the elided counts are stated around it. Both sides, and read off
  // the segments rather than off the totals: a window that elided 1 994
  // lines in one trailing gap would satisfy a total and still be nix's
  // window with a count bolted on.
  let (before, after) = match output.segments() {
    [
      OutputSegment::Gap(before),
      OutputSegment::Kept(_),
      OutputSegment::Gap(between),
      OutputSegment::Kept(_),
    ] => (before, between),
    other => panic!("expected gap, run, gap, run; got {other:?}"),
  };
  assert_eq!(before.omitted(), 1958);
  assert_eq!(before.reason(), &ElisionReason::Unmatched);
  assert_eq!(after.omitted(), 36);
  assert_eq!(after.reason(), &ElisionReason::Unmatched);

  // AND every line is accounted for: shown plus elided is the whole log.
  assert_eq!(output.total(), 2002);
  assert_eq!(output.shown() + output.elided(), output.total());

  // AND the counts reach the page, not merely the model.
  assert!(rendered.contains("1958"), "the count before:\n{rendered}");
  assert!(rendered.contains("36"), "the count after:\n{rendered}");
}

#[test]
fn no_round_trip_to_nix_log() {
  // GIVEN a failure whose log lines already arrived as events. The
  // capture is the `result` / `type: 101` payloads of `b07-long-log`'s
  // `internal.jsonl`, one line per event, which is how nix delivers a
  // builder's output: 2 002 discrete events, not a blob to fetch later.
  let lines = capture();
  assert_eq!(lines.len(), 2002);

  // WHEN the window is rendered
  let output = LogSelection::failures().window("build", lines);

  // THEN no `nix log` subprocess is run. Structurally: the window's
  // total is counted off the lines it was handed, so it never claims a
  // line it has not got, and there is nothing it could go and fetch -
  // the value holds no derivation, no command and no handle.
  assert_eq!(output.total(), 2002, "the total is what arrived");
  assert_eq!(output.shown() + output.elided(), output.total());

  // AND this crate cannot run a subprocess at all. The manifest is empty
  // (`bdd_manifest_discipline.rs`), so the only way one could be spawned
  // is through `std`, by name.
  for (path, text) in source_files() {
    for needle in ["std::process", "process::Command", "Command::new"] {
      assert!(
        !text.contains(needle),
        "{} names `{needle}`: a window that re-fetches is a round trip",
        path.display()
      );
    }
  }
}

/// Every `.rs` file under this crate's `src/`.
fn source_files() -> Vec<(PathBuf, String)> {
  let mut out = Vec::new();
  let mut stack = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
  while let Some(path) = stack.pop() {
    for entry in fs::read_dir(&path).expect("src is readable").flatten() {
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        out.push((
          path.clone(),
          fs::read_to_string(&path).expect("a source file is readable"),
        ));
      }
    }
  }
  assert!(!out.is_empty(), "the crate has sources");
  out
}

// ---------------------------------------------------------------------
// The selection's own invariants
// ---------------------------------------------------------------------

#[test]
fn a_selection_holds_no_position() {
  // The claim the compile_fail entries in the crate documentation make,
  // stated here as prose a reader of this file can check: the only thing
  // a selection holds is a severity. `Debug` is the whole value, so a
  // field holding an offset could not hide from this assertion.
  let shown = format!("{:?}", LogSelection::failures());
  assert_eq!(shown, "LogSelection { keep: Fail }");
}

#[test]
fn a_line_is_read_by_what_it_announces() {
  // The matcher, over the spellings the corpus and the build tools use.
  for line in [
    "src/link.c:118:7: error: undefined reference to 'xi_session_open'",
    "collect2: error: ld returned 1 exit status",
    "make: *** [Makefile:7: all] Error 1",
    "FAILED: libxi.so",
    "thread 'main' panicked at src/main.rs:4:9",
    "/bin/sh: ./configure: No such file or directory",
  ] {
    assert_eq!(LogSelection::reading(line), Outcome::Fail, "{line}");
  }
  for line in [
    "src/mod.c:3:1: warning: unused variable 'n'",
    "Warning: deprecated option",
    "cmake WARNING: policy CMP0048 is not set",
  ] {
    assert_eq!(LogSelection::reading(line), Outcome::Warn, "{line}");
  }
  for line in [
    "[1961/2000] CC   src/module_1961.o",
    "unpacking sources",
    "src/error_handling.c",
  ] {
    assert_eq!(LogSelection::reading(line), Outcome::Info, "{line}");
  }
}

#[test]
fn a_line_is_as_severe_as_the_worst_thing_it_announces() {
  // Scanned worst-first rather than first-found, so the answer does not
  // depend on the order the marker table happens to be written in.
  let both = "src/x.c:1:1: warning: ignored; error: cannot continue";
  assert_eq!(LogSelection::reading(both), Outcome::Fail);
}

#[test]
fn a_warning_is_kept_only_when_the_selection_asks_for_one() {
  let lines = vec![
    "compiling".to_owned(),
    "src/mod.c:3:1: warning: unused variable 'n'".to_owned(),
    "linking".to_owned(),
    "done".to_owned(),
    "idle".to_owned(),
    "idle".to_owned(),
    "src/mod.c:9:1: error: no".to_owned(),
  ];

  let failures = LogSelection::failures().window("build", lines.clone());
  assert!(
    !shown_numbers(&failures).contains(&2),
    "a warning is not a cause"
  );

  let warnings = LogSelection::at_least(Outcome::Warn).window("build", lines);
  assert!(shown_numbers(&warnings).contains(&2));

  // The two selections differ in what they keep from, and in nothing
  // else: neither holds a bound a window could be cut to.
  assert_eq!(LogSelection::failures().keeps_from(), Outcome::Fail);
  assert_eq!(
    LogSelection::at_least(Outcome::Warn).keeps_from(),
    Outcome::Warn
  );
  assert!(warnings.shown() > failures.shown());
}

#[test]
fn a_match_is_kept_with_enough_around_it_to_be_read() {
  // The context is a radius around a match, never a position in the log.
  let lines: Vec<String> = (1..=100)
    .map(|n| {
      if n == 50 {
        "error: no".to_owned()
      } else {
        format!("line {n}")
      }
    })
    .collect();
  let output = LogSelection::failures().window("build", lines);
  assert_eq!(shown_numbers(&output), vec![48, 49, 50, 51, 52]);
}

#[test]
fn a_match_at_the_first_line_keeps_the_context_that_exists() {
  // The radius is clamped to the log rather than wrapped or padded: a
  // window cannot show a line zero, and must not claim one.
  let lines: Vec<String> = core::iter::once("error: no".to_owned())
    .chain((2..=10).map(|n| format!("line {n}")))
    .collect();
  let output = LogSelection::failures().window("build", lines);
  assert_eq!(shown_numbers(&output), vec![1, 2, 3]);
  assert_eq!(output.elided(), 7);
  assert_eq!(output.shown() + output.elided(), output.total());
}

#[test]
fn a_log_with_no_match_is_handed_over_whole() {
  // The build has already failed and an operator cannot ask for a
  // verbosity flag retroactively, so a log xi could not find a cause in
  // is a log xi hands over. Falling back to the last N lines is the
  // positional selection this type exists to remove.
  let lines: Vec<String> = (1..=100).map(|n| format!("line {n}")).collect();
  let output = LogSelection::failures().window("build", lines);
  assert_eq!(output.shown(), 100);
  assert_eq!(output.elided(), 0);
  assert_eq!(output.total(), 100);
}

#[test]
fn the_kept_lines_are_reproduced_verbatim() {
  // Selection chooses which lines; it never touches what they say.
  let lines = capture();
  let at = error_line(&lines);
  let text = lines[at - 1].clone();
  let output = LogSelection::failures().window("build", lines);
  let found = output
    .segments()
    .iter()
    .filter_map(|segment| {
      match segment {
        OutputSegment::Kept(kept) => Some(kept),
        OutputSegment::Gap(_) => None,
      }
    })
    .flatten()
    .find(|line| line.number == u32::try_from(at).unwrap())
    .expect("the matched line is kept");
  assert_eq!(found.text, text, "verbatim means verbatim");
}

#[test]
fn overlapping_matches_make_one_run_rather_than_two() {
  // Two matches closer together than twice the radius share context.
  // The window must merge them: a gap of zero lines between two runs is
  // an omission that omits nothing, and `Elision` cannot be built from
  // a count of zero, so a window that split them would print two runs
  // with no stated reason for the break.
  let lines: Vec<String> = (1..=20)
    .map(|n| {
      if n == 8 || n == 10 {
        format!("error: at {n}")
      } else {
        format!("line {n}")
      }
    })
    .collect();
  let output = LogSelection::failures().window("build", lines);
  assert_eq!(shown_numbers(&output), vec![6, 7, 8, 9, 10, 11, 12]);
  assert!(
    matches!(output.segments(), [
      OutputSegment::Gap(_),
      OutputSegment::Kept(_),
      OutputSegment::Gap(_)
    ]),
    "one run, not two: {:?}",
    output.segments()
  );
}

#[test]
fn a_producer_that_printed_nothing_states_nothing() {
  // An empty log is not a window with an empty gap in it: `Elision`
  // holds a `NonZeroUsize`, so "0 lines omitted" is not a value.
  let output = LogSelection::failures().window("build", Vec::new());
  assert_eq!(output.total(), 0);
  assert_eq!(output.shown(), 0);
  assert_eq!(output.elided(), 0);
  assert!(output.segments().is_empty());
}

#[test]
fn the_all_caps_marker_is_broad_on_purpose() {
  // A stated limit rather than a surprise. `ERROR` matches anywhere in a
  // line, so a build that echoes `-DERROR_LEVEL=2` keeps five lines it
  // did not need to. That trade is deliberate and it is not symmetric:
  // a false positive costs five lines of context, a false negative
  // costs the one line the operator needed, which is the defect this
  // requirement exists to remove.
  assert_eq!(
    LogSelection::reading("cc -DERROR_LEVEL=2 -c src/x.c"),
    Outcome::Fail
  );
  // The lower-case spelling is not folded into it, which is what keeps
  // a 2 002 line log from matching on every line that names a file.
  assert_eq!(
    LogSelection::reading("cc -c src/error_level.c"),
    Outcome::Info
  );
}

// ---------------------------------------------------------------------
// A budget bounds the window without restoring the position
// ---------------------------------------------------------------------

/// A budget of one line, which is the smallest a selection can be given.
const fn one() -> NonZeroUsize {
  NonZeroUsize::MIN
}

/// The trailing gap of a window, which is the only one a budget changes.
fn tail(output: &VerbatimOutput) -> &ElisionReason {
  match output.segments().last() {
    Some(OutputSegment::Gap(elision)) => elision.reason(),
    other => panic!("expected a trailing gap; got {other:?}"),
  }
}

#[test]
fn a_budget_of_one_keeps_the_cause_where_nix_keeps_the_tail() {
  // GIVEN the capture, and the line nix's own window misses
  let lines = capture();
  let at = error_line(&lines);
  let text = lines[at - 1].clone();

  // WHEN the window is given a budget of exactly one line
  let output = LogSelection::failures().bounded("build", lines.clone(), one());

  // THEN the one line it spends it on is the cause, not a context line
  // and not the last line of the log.
  assert_eq!(output.shown(), 1, "the budget is a line count");
  assert_eq!(shown_numbers(&output), vec![u32::try_from(at).unwrap()]);

  // AND nix, given the same single line of budget, reproduces the last
  // line of the log and not the cause. The defect is measured here, in
  // the same test, so this is a diff rather than a preference.
  let nix_keeps = lines.last().expect("the capture is not empty");
  assert_ne!(
    nix_keeps, &text,
    "the capture's last line would be nix's answer"
  );
}

#[test]
fn a_budget_spends_itself_on_matches_before_context() {
  // GIVEN one match with context on both sides of it
  let lines: Vec<String> = (1..=9)
    .map(|n| {
      if n == 5 {
        "src/link.c:118:7: error: undefined reference".to_owned()
      } else {
        format!("[{n}/9] CC src/module_{n}.o")
      }
    })
    .collect();

  // WHEN the budget grows one line at a time
  let shown = |budget: usize| {
    let limit = NonZeroUsize::new(budget).expect("a budget is not zero");
    shown_numbers(&LogSelection::failures().bounded(
      "build",
      lines.clone(),
      limit,
    ))
  };

  // THEN the match comes first, and the context arrives around it a
  // radius at a time rather than in line order.
  assert_eq!(shown(1), vec![5]);
  assert_eq!(shown(2), vec![4, 5]);
  assert_eq!(shown(3), vec![4, 5, 6]);
  assert_eq!(shown(4), vec![3, 4, 5, 6]);
  assert_eq!(shown(5), vec![3, 4, 5, 6, 7]);
}

#[test]
fn a_budget_that_nothing_exceeds_changes_nothing() {
  // GIVEN a log whose whole window is five lines
  let lines: Vec<String> = (1..=9)
    .map(|n| {
      if n == 5 {
        "error: nope".to_owned()
      } else {
        format!("line {n}")
      }
    })
    .collect();
  let unbounded = LogSelection::failures().window("build", lines.clone());
  assert_eq!(unbounded.shown(), 5);

  // WHEN a budget larger than that window is applied
  let limit = NonZeroUsize::new(100).expect("a budget is not zero");
  let bounded = LogSelection::failures().bounded("build", lines, limit);

  // THEN the window is the same value, down to the reason on its gaps:
  // a bounded window with nothing to bound is not distinguishable from
  // an unbounded one, because nothing was capped.
  assert_eq!(bounded, unbounded);
  assert_eq!(tail(&bounded), &ElisionReason::Unmatched);
}

#[test]
fn a_budget_that_bites_says_so_and_names_itself() {
  // GIVEN a log with more matched lines than the budget allows
  let lines: Vec<String> = (1..=9).map(|n| format!("error: {n}")).collect();

  // WHEN a budget of three is applied
  let limit = NonZeroUsize::new(3).expect("a budget is not zero");
  let output = LogSelection::failures().bounded("build", lines, limit);

  // THEN the trailing gap names the cap rather than claiming the lines
  // did not match, which is what they would be accused of if the
  // unbounded reason were reused.
  assert_eq!(output.shown(), 3);
  assert_eq!(tail(&output), &ElisionReason::Capped { limit: 3 });

  // AND every line is still accounted for.
  assert_eq!(output.total(), 9);
  assert_eq!(output.shown() + output.elided(), output.total());
}

#[test]
fn a_log_with_no_match_is_bounded_too() {
  // The positive control for the budget: a log the selection matched
  // nothing in is handed over whole by `window`, and a recap with a
  // screen budget cannot print 2 002 lines of it above a prompt.
  let lines = capture();
  let whole = LogSelection::failures().window("build", lines.clone());

  // GIVEN a selection that matches nothing in the capture
  let selection = LogSelection::at_least(Outcome::Fail);
  let quiet: Vec<String> = lines
    .iter()
    .map(|_| "[x/y] CC src/m.o".to_owned())
    .collect();
  assert_eq!(
    selection.window("build", quiet.clone()).shown(),
    quiet.len(),
    "an unbounded window over an unmatched log is the whole log"
  );

  // WHEN it is given a budget
  let limit = NonZeroUsize::new(4).expect("a budget is not zero");
  let output = selection.bounded("build", quiet.clone(), limit);

  // THEN the budget still holds, and the cap is still named.
  assert_eq!(output.shown(), 4);
  assert_eq!(tail(&output), &ElisionReason::Capped { limit: 4 });
  assert_eq!(output.shown() + output.elided(), quiet.len());

  // AND the matched capture is still windowed by matching rather than
  // by this fallback: the two paths are not the same path.
  assert!(whole.shown() < lines.len());
}

#[test]
fn a_budget_never_reproduces_more_than_it_was_given() {
  // Over every budget from one to twenty, against the real capture.
  let lines = capture();
  for budget in 1..=20 {
    let limit = NonZeroUsize::new(budget).expect("a budget is not zero");
    let output =
      LogSelection::failures().bounded("build", lines.clone(), limit);
    assert!(
      output.shown() <= budget,
      "budget {budget} reproduced {} lines",
      output.shown()
    );
    assert_eq!(output.total(), lines.len());
    assert_eq!(output.shown() + output.elided(), output.total());
  }
}
