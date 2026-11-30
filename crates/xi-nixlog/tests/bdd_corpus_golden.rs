//! Task 3.7: golden tests over all 44 corpus captures.
//!
//! "These are the regression suite for every later task", which means
//! they matter more than the parser's internals and they have to fail
//! *usefully*. A golden that says "two blobs differ" costs an afternoon;
//! one that says "`s02-substitute-remote`, line 14: the file-transfer's
//! unit changed from compressed bytes to store bytes" costs a minute.
//!
//! So each capture gets its own digest file under `tests/golden/`, the
//! comparison is line by line, and the failure names the capture, the
//! line number, the expected line and the actual one.
//!
//! # What the digest records
//!
//! Everything a later task could regress and nothing that would churn:
//!
//! * the line census - events, foreign lines, unreadable lines;
//! * every `(action, type)` pair and how many of each, by name, with the action
//!   always written first;
//! * every activity, by ordinal, with its kind, parent, origin or store, phase
//!   and log-line count;
//! * every progress record, with its unit and its peak numbers;
//! * every expectation, with its reporter, its subject and its unit;
//! * every diagnostic, with its position, its frame count and whether `raw_msg`
//!   was styled.
//!
//! Activity ids are replaced by an ordinal in start order. The wire ids
//! are 17-digit numbers allocated by nix; printing them would make the
//! digest unreadable without making it more precise, since each capture
//! is a fixed file.
//!
//! # Regenerating
//!
//! ```sh
//! XI_NIXLOG_BLESS=1 cargo test -p xi-nixlog --test bdd_corpus_golden
//! ```
//!
//! Read the diff before committing it. A golden updated without being
//! read is a test that has been switched off.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use std::{collections::BTreeMap, fmt::Write as _, fs};

use xi_nixlog::{ActivityDetail, ActivityId, Session};
use xi_view::Origin;

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every fixture in this crate. `lab/` is untracked and
/// is outside `nix/crane.nix`'s build fileset, which builds from the git
/// tree, so a fixture reading a capture from there passes on one laptop
/// and aborts inside `nix flake check` - the very build meant to run it.
/// This has already happened twice in this change.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures read from
  let dir = support::corpus_dir();

  // THEN it is under this crate, not under `lab/` or any other sibling
  let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );
  assert!(
    !support::golden_dir().to_string_lossy().contains(".."),
    "the goldens must not climb out of the crate either"
  );

  // AND every capture the fixtures name is present, with every file
  // they read
  assert_eq!(support::CAPTURES.len(), 44, "the corpus is 44 captures");
  for capture in support::CAPTURES {
    // The stream, the invocation and the metadata always say something.
    for file in ["cmd", "meta.json", "internal.jsonl"] {
      let body = support::read(capture, file);
      assert!(
        !body.trim().is_empty(),
        "{capture}/{file} is empty; an empty capture proves nothing"
      );
    }
    // The human transcript is allowed to be empty: `c01-success` is the
    // capture of a build that worked, and a build that works prints
    // nothing. Requiring content here would be requiring noise.
    for file in ["human.ansi", "human.txt"] {
      let _present = support::read(capture, file);
    }
  }

  // AND the directory holds no capture the fixtures do not know about,
  // so a file added by hand cannot sit there untested
  let mut on_disk: Vec<String> = fs::read_dir(&dir)
    .expect("the corpus is readable")
    .flatten()
    .filter(|entry| entry.path().is_dir())
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  on_disk.sort();
  let mut known: Vec<String> =
    support::CAPTURES.iter().map(|c| (*c).to_owned()).collect();
  known.sort();
  assert_eq!(on_disk, known, "CAPTURES and tests/corpus must agree");
}

/// Scenario: every capture still folds to the model it folded to before.
///
/// The regression suite. One assertion per capture, each naming the
/// capture, the line and the two values.
#[test]
fn every_capture_folds_to_its_recorded_model() {
  let bless = std::env::var_os("XI_NIXLOG_BLESS").is_some();
  let mut failures: Vec<String> = Vec::new();

  for capture in support::CAPTURES {
    // GIVEN one capture, folded
    let digest = digest_of(capture, &support::session(capture));
    let path = support::golden_dir().join(format!("{capture}.txt"));

    if bless {
      fs::create_dir_all(support::golden_dir()).expect("golden dir");
      fs::write(&path, &digest).expect("the golden is writable");
      continue;
    }

    // WHEN it is compared to its recorded digest
    let Ok(recorded) = fs::read_to_string(&path) else {
      failures.push(format!(
        "{capture}: no golden at {path:?}. Run `XI_NIXLOG_BLESS=1 cargo test \
         -p xi-nixlog --test bdd_corpus_golden` and read the diff."
      ));
      continue;
    };

    // THEN every line agrees, and a disagreement names which
    let mine: Vec<&str> = digest.lines().collect();
    let theirs: Vec<&str> = recorded.lines().collect();
    for index in 0..mine.len().max(theirs.len()) {
      let actual = mine.get(index).copied();
      let expected = theirs.get(index).copied();
      if actual != expected {
        failures.push(format!(
          "{capture}: line {} disagrees\n    recorded: {}\n    now:      {}",
          index + 1,
          expected.unwrap_or("<end of file>"),
          actual.unwrap_or("<end of file>"),
        ));
        break;
      }
    }
  }

  assert!(
    failures.is_empty(),
    "{} capture(s) no longer fold to their recorded model:\n{}",
    failures.len(),
    failures.join("\n")
  );
  assert!(
    !bless,
    "goldens were rewritten; unset XI_NIXLOG_BLESS and read the diff"
  );
}

/// Scenario: every capture is readable end to end.
///
/// A golden proves the model did not *change*. This proves it did not
/// give up: every `@nix` line decoded, on all 44 captures, including the
/// 812 KiB one.
#[test]
fn no_nix_line_in_the_corpus_is_unreadable() {
  let mut events = 0_usize;
  let mut foreign = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);
    events += session.events();
    foreign += session.foreign().len();
    assert!(
      session.unreadable().is_empty(),
      "{capture}: {} line(s) did not decode, first: {:?}",
      session.unreadable().len(),
      session.unreadable().first()
    );
  }

  // AND the census matches the corpus: 7219 events, plus the stdout
  // lines `nix flake show` writes alongside them on the same pipe
  assert_eq!(events, 7219, "the corpus carries 7219 events");
  assert_eq!(foreign, 21, "`nix flake show` writes 21 lines to stdout");
}

// ---------------------------------------------------------------------
// the digest
// ---------------------------------------------------------------------

/// Ordinals for a capture's activity ids, in start order.
fn ordinals(session: &Session) -> BTreeMap<ActivityId, usize> {
  session
    .graph()
    .in_stream_order()
    .enumerate()
    .map(|(index, node)| (node.id(), index + 1))
    .collect()
}

/// The ordinal of an id, or its raw value when it never started.
fn ordinal(map: &BTreeMap<ActivityId, usize>, id: ActivityId) -> String {
  map
    .get(&id)
    .map_or_else(|| format!("unstarted:{id}"), |n| format!("a{n}"))
}

/// Everything about one folded capture that a later task could regress.
fn digest_of(capture: &str, session: &Session) -> String {
  let map = ordinals(session);
  let mut out = String::new();
  let _ = writeln!(out, "capture: {capture}");
  let _ = writeln!(out, "lines: {}", session.lines());
  let _ = writeln!(out, "events: {}", session.events());
  let _ = writeln!(out, "foreign: {}", session.foreign().len());
  let _ = writeln!(out, "unreadable: {}", session.unreadable().len());

  let _ = writeln!(out, "shapes:");
  for (shape, count) in session.shapes() {
    let _ = writeln!(out, "  {} {count}", shape.word());
  }

  let _ = writeln!(out, "activities: {}", session.graph().len());
  for node in session.graph().in_stream_order() {
    let parent = node
      .start
      .parent
      .map_or_else(|| "root".to_owned(), |p| ordinal(&map, p));
    let _ = write!(
      out,
      "  {} {} parent={parent} level={} log={}",
      ordinal(&map, node.id()),
      node.kind().word(),
      node.start.level.word(),
      node.log.len()
    );
    if let Some(phase) = &node.phase {
      let _ = write!(out, " phase={phase}");
    }
    match &node.start.detail {
      ActivityDetail::Build(build) => {
        let _ = write!(
          out,
          " drv={} origin={}",
          basename(&build.derivation),
          match &build.origin {
            Origin::Local => "local".to_owned(),
            Origin::Remote(machine) => format!("@{machine}"),
          }
        );
      },
      ActivityDetail::CopyPath(copy) | ActivityDetail::PathFromStore(copy) => {
        let _ = write!(
          out,
          " path={} from={} substitution={}",
          basename(&copy.store_path),
          copy.source.as_str(),
          copy.source.is_substitution_source()
        );
      },
      ActivityDetail::FileTransfer { uri } => {
        let _ = write!(out, " uri={uri}");
      },
      ActivityDetail::PostBuildHook { derivation } => {
        let _ = write!(out, " drv={}", basename(derivation));
      },
      ActivityDetail::Aggregate | ActivityDetail::Untyped => {},
    }
    if !node.start.text.is_empty() {
      let _ = write!(out, " text={:?}", elide(&node.start.text));
    }
    let _ = writeln!(out, " stopped={}", node.stopped);
  }

  let _ = writeln!(out, "progress: {}", session.progress().len());
  for tracked in session.progress().in_stream_order() {
    let _ = writeln!(
      out,
      "  {} {} unit={} reports={} peak={}/{} overflow={}",
      ordinal(&map, tracked.activity()),
      kind_word(tracked.kind()),
      unit_word(tracked.unit()),
      tracked.reports(),
      tracked.peak().done(),
      tracked.peak().expected(),
      tracked.ever_overflowed()
    );
  }

  let _ = writeln!(out, "expectations: {}", session.expectations().len());
  for reported in session.expectations().in_stream_order() {
    let _ = writeln!(
      out,
      "  reporter={} ({}) about={} expected={} unit={} by-aggregate={}",
      ordinal(&map, reported.reporter),
      kind_word(reported.reporter_kind),
      reported.about.word(),
      reported.expected,
      reported.unit().word(),
      reported.is_reported_by_an_aggregate()
    );
  }

  let diagnostics: Vec<_> = session.diagnostics().collect();
  let _ = writeln!(out, "diagnostics: {}", diagnostics.len());
  for diagnostic in diagnostics {
    let position = diagnostic.position.as_ref().map_or_else(
      || "none".to_owned(),
      |p| {
        format!(
          "{}:{}:{}",
          basename(&p.file),
          p.line.unwrap_or(0),
          p.column.unwrap_or(0)
        )
      },
    );
    let trace = diagnostic.trace();
    let _ = writeln!(
      out,
      "  level={} position={position} raw-styled={} frames={} raw={:?}",
      diagnostic.level.word(),
      diagnostic.raw_carries_escapes(),
      trace.frames().map_or_else(
        || "verbatim".to_owned(),
        |frames| frames.len().to_string()
      ),
      elide(&diagnostic.raw_plain().unwrap_or_default())
    );
  }

  let _ = writeln!(out, "messages: {}", session.messages().len());
  out
}

/// The last path component, so a digest does not carry this worktree's
/// absolute path on every line.
fn basename(path: &str) -> &str {
  path.rsplit('/').next().unwrap_or(path)
}

/// One line, capped, so a 400-line build log does not land in a digest.
fn elide(text: &str) -> String {
  let first = text.lines().next().unwrap_or_default();
  if first.chars().count() <= 100 {
    return first.to_owned();
  }
  let head: String = first.chars().take(100).collect();
  format!("{head}...")
}

/// An activity kind, or the word for "this stream never carried the
/// `start` that says what it is".
fn kind_word(kind: Option<xi_nixlog::ActivityKind>) -> String {
  kind.map_or_else(|| "not-started".to_owned(), xi_nixlog::ActivityKind::word)
}

/// A progress unit, or the word for a kind that is not known yet.
fn unit_word(unit: Option<xi_view::Unit>) -> &'static str {
  unit.map_or("not-started", xi_view::Unit::word)
}
