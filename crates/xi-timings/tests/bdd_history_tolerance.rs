//! Task 7.5: a missing or corrupt history degrades every prediction to
//! silence, never to a wrong number.
//!
//! The `xi-output-timings` requirement "History lives outside the store
//! and never blocks a build" carries the two scenarios this file is
//! named after. `tests/bdd_history_home.rs` already owns the sentence's
//! other half, which is where the history lives; this one owns what
//! happens when what is there cannot be believed.
//!
//! # The test that makes the rest of this file mean anything
//!
//! [`a_well_formed_history_is_read`] is the control, and it is the
//! first thing to look at if this file ever goes green against a
//! regression. Every other test here asserts that a reader produced
//! *nothing*, and a reader that always produces nothing passes all of
//! them. The corpus therefore carries a well-formed file whose five
//! samples have a known median, and the suite asserts that one comes
//! back with its number before asserting the other ten do not.
//!
//! # Why the fixtures are files and not strings
//!
//! The parser is private, so the only way in is the public one: a file
//! on disk that [`HistoryStore::load`] is pointed at. A string handed
//! to an exposed parsing function would test a function no caller can
//! reach and would miss the two failures that are not about parsing at
//! all, which are a file that is not UTF-8 and a file too large to read.
//!
//! # Why nothing here changes a permission bit
//!
//! The scenario about a store that cannot be written is produced by
//! putting a **regular file** where a directory has to be, so
//! `create_dir_all` fails with the directory still unmakeable. A
//! `chmod 0o555` would have been the obvious way and is wrong: root
//! ignores the mode, so on any machine that runs its tests as root the
//! write would succeed and the test would assert the opposite of what it
//! reads as.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use core::time::Duration;
use std::{
  fs,
  path::{Path, PathBuf},
};

use xi_timings::{
  Concurrency,
  Filing,
  HistoryHome,
  HistoryKey,
  HistoryStore,
  Sample,
  System,
  Unwritten,
};
use xi_view::Origin;

/// A derivation path whose package name is `hello`.
const HELLO: &str =
  "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv";

/// The same package, rebuilt. A different store path, the same key.
const HELLO_REBUILT: &str =
  "/nix/store/zyxwvsrqpnmlkjihgfdcba9876543210-hello-2.12.1.drv";

/// The system every key here is built for.
const SYSTEM: &str = "x86_64-linux";

/// The cold-cache run, in seconds.
///
/// Named rather than written inline, so this file spells a duration in
/// the seconds the rest of the crate spells them in.
const COLD_CACHE: u64 = 600;

/// Everything in `tests/corrupt` a test names.
///
/// Listed rather than discovered, so a fixture deleted by accident
/// fails the guard below instead of shrinking the suite silently.
const CORPUS: &[&str] = &[
  "well-formed.timings",
  "header-only.timings",
  "truncated-mid-line.timings",
  "truncated-mid-number.timings",
  "one-bad-line.timings",
  "blank-line.timings",
  "missing-column.timings",
  "negative.timings",
  "leading-plus.timings",
  "later-format.timings",
  "not-a-history.timings",
  "not-utf8.timings",
  "empty.timings",
];

/// The files that must read as no history at all.
///
/// `well-formed` and `header-only` are the two members of [`CORPUS`]
/// that are absent from this list, and they are absent for different
/// reasons: one has samples and the other is a filed key that has none.
const CORRUPT: &[&str] = &[
  "truncated-mid-line.timings",
  "truncated-mid-number.timings",
  "one-bad-line.timings",
  "blank-line.timings",
  "missing-column.timings",
  "negative.timings",
  "leading-plus.timings",
  "later-format.timings",
  "not-a-history.timings",
  "not-utf8.timings",
  "empty.timings",
];

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corrupt")
}

/// A directory of this crate's own, emptied first so a previous run
/// cannot be what a test reads.
///
/// `CARGO_TARGET_TMPDIR` rather than `/tmp`: cargo sets it for
/// integration tests, it is inside the build tree, and it costs no
/// dependency. `tests/bdd_manifest_discipline.rs` fails the build if a
/// temporary-directory crate appears in the manifest, and the
/// documentation's claim that this crate's dependency table is empty is
/// worth more than the cleanup a crate would have given.
fn scratch(name: &str) -> PathBuf {
  let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
  drop(fs::remove_dir_all(&dir));
  fs::create_dir_all(&dir).expect("the target tmpdir is writable");
  dir
}

/// A home under `root`, which is a path and not the state home itself.
///
/// [`HistoryHome::under`] appends `xi/timings`, and the store is passed
/// explicitly so no test depends on the machine's environment.
fn home(root: &Path) -> HistoryHome {
  HistoryHome::under(root, Path::new("/nix/store"))
    .expect("a scratch directory is not the nix store")
}

fn system() -> System {
  System::new(SYSTEM).expect("a system double is one word")
}

fn key_for(path: &str, builder: Origin) -> HistoryKey {
  HistoryKey::of_derivation(path, system(), builder)
    .expect("a store path carries a name")
}

fn hello() -> HistoryKey {
  key_for(HELLO, Origin::Local)
}

/// Put `fixture`'s bytes where the store will look for `key`.
///
/// The layout is reproduced here rather than asked for, because
/// `path_of` is private and a test that asked the store where it files
/// things would agree with the store by construction.
fn plant(root: &Path, fixture: &str) -> PathBuf {
  let path = root
    .join("xi")
    .join("timings")
    .join(SYSTEM)
    .join("local")
    .join("hello.timings");
  fs::create_dir_all(path.parent().expect("the file has a directory"))
    .expect("the scratch tree is writable");
  let bytes = fs::read(corpus_dir().join(fixture)).unwrap_or_else(|e| {
    panic!("the committed fixture {fixture} is there ({e})")
  });
  fs::write(&path, bytes).expect("the scratch tree is writable");
  path
}

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every fixture below. `nix flake check` builds each
/// workspace member from a fileset taken from the git tree, so a
/// fixture read from `lab/` or from a sibling worktree passes here and
/// aborts there.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures are read from
  let dir = corpus_dir();

  // THEN it is under this crate and climbs out of nothing
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every fixture a test names is present
  for name in CORPUS {
    assert!(
      dir.join(name).is_file(),
      "the committed fixture {name} must stay in the tree"
    );
  }

  // AND the corrupt list is a strict subset of it, so a fixture cannot
  // be asserted about without being committed
  for name in CORRUPT {
    assert!(
      CORPUS.contains(name),
      "{name} is asserted but not committed"
    );
  }
}

/// The control: a well-formed history is read, with its number.
///
/// Every other test in this file asserts an absence, and a reader that
/// returned nothing at all would satisfy all of them. This is the one
/// that fails when it does.
#[test]
fn a_well_formed_history_is_read() {
  // GIVEN five committed samples, four typical and one cold cache
  let root = scratch("well-formed");
  plant(&root, "well-formed.timings");

  // WHEN the history is loaded
  let history = HistoryStore::at(&home(&root)).load(&hello());

  // THEN all five are there
  assert_eq!(history.retained(), 5);
  assert!(!history.is_empty());

  // AND the basis is the median, not the outlier and not the mean
  let comparison = history
    .compared_at(Concurrency::Jobs(16))
    .expect("five samples are a history");
  let basis = comparison.basis().expect("the same limit is comparable");
  assert_eq!(basis.previous(), Duration::from_secs(65));
}

/// Scenario: a missing history degrades to silence.
///
/// Three absences, because they fail in different places: no state
/// directory at all, a directory with no file in it, and a file that is
/// there but belongs to another key.
#[test]
fn a_missing_history_degrades_to_silence() {
  // GIVEN no history file
  let root = scratch("missing");
  let store = HistoryStore::at(&home(&root));

  // WHEN a build runs
  let history = store.load(&hello());

  // THEN every prediction and delta is simply absent
  assert!(history.is_empty());
  assert!(history.compared_at(Concurrency::Jobs(16)).is_none());
  assert!(history.compared_at(Concurrency::Unknown).is_none());

  // AND the same holds for a home whose directory was never made
  let never = scratch("missing-never").join("not-made");
  let store = HistoryStore::at(&home(&never));
  assert!(store.load(&hello()).is_empty());

  // AND for a key filed beside one that does exist
  plant(&root, "well-formed.timings");
  let store = HistoryStore::at(&home(&root));
  let elsewhere = key_for(
    "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-goodbye-1.0.drv",
    Origin::Local,
  );
  assert!(store.load(&elsewhere).is_empty());
  assert_eq!(
    store.load(&hello()).retained(),
    5,
    "the neighbour is intact"
  );
}

/// Scenario: a missing history degrades to silence, the corrupt half.
///
/// The requirement's GIVEN is "no history file, **or a corrupt one**",
/// and task 7.5 says to test with a deliberately corrupt file. Eleven of
/// them, each corrupt in a way a real writer could leave behind.
#[test]
fn a_corrupt_history_degrades_to_silence() {
  for fixture in CORRUPT {
    // GIVEN a corrupt history file
    let root = scratch(&format!("corrupt-{fixture}"));
    plant(&root, fixture);

    // WHEN a build runs
    let history = HistoryStore::at(&home(&root)).load(&hello());

    // THEN every prediction and delta is simply absent
    assert!(
      history.is_empty(),
      "{fixture} must read as no history at all"
    );
    assert!(
      history.compared_at(Concurrency::Jobs(16)).is_none(),
      "{fixture} must predict nothing"
    );
  }
}

/// A file cut off at a line boundary keeps the lines it kept.
///
/// Stated as a test because it is the limit of the trailing-newline
/// guard and the one thing it cannot see. Every surviving sample was
/// measured, so the cost is a shorter window rather than a number no
/// run took, which is the trade the module documents.
#[test]
fn a_truncation_at_a_line_boundary_costs_samples_and_not_truth() {
  // GIVEN a well-formed file with its last two lines gone
  let root = scratch("truncated-clean");
  let path = plant(&root, "well-formed.timings");
  let text = fs::read_to_string(&path).expect("the fixture is text");
  let mut kept = String::new();
  for line in text.lines().take(4) {
    kept.push_str(line);
    kept.push('\n');
  }
  fs::write(&path, kept).expect("the scratch tree is writable");

  // WHEN it is read
  let history = HistoryStore::at(&home(&root)).load(&hello());

  // THEN the three samples that survived are the three that were
  // written, and the median is over those rather than over five
  assert_eq!(history.retained(), 3);
  let basis = history
    .compared_at(Concurrency::Jobs(16))
    .expect("three samples are a history")
    .basis()
    .expect("the same limit is comparable");
  assert_eq!(basis.previous(), Duration::from_secs(63));
}

/// A filed key with no samples is not corrupt, and says the same thing.
#[test]
fn a_filed_key_with_no_samples_predicts_nothing() {
  // GIVEN a history file holding a header and nothing else
  let root = scratch("header-only");
  plant(&root, "header-only.timings");

  // WHEN it is read
  let history = HistoryStore::at(&home(&root)).load(&hello());

  // THEN it is empty, which is the same answer a corrupt file gives
  assert!(history.is_empty());
  assert!(history.compared_at(Concurrency::Jobs(16)).is_none());
}

/// A file too large to be a history is corrupt by size alone.
///
/// Generated rather than committed, because its length is the point.
/// "Never blocks a build" has to survive a multi-megabyte file under
/// this crate's own name, and reading one to discover it is malformed
/// is the block the contract forbids.
#[test]
fn an_oversized_history_is_not_read() {
  // GIVEN a file far larger than any history
  let root = scratch("oversized");
  let path = plant(&root, "well-formed.timings");
  let mut bulk = String::from("xi-timings 1\n");
  while bulk.len() < 5 * 1024 * 1024 {
    bulk.push_str("62000000000 16\n");
  }
  fs::write(&path, &bulk).expect("the scratch tree is writable");

  // WHEN a build runs
  let history = HistoryStore::at(&home(&root)).load(&hello());

  // THEN it predicts nothing, having declined to read it
  assert!(history.is_empty());
}

/// Scenario: history is never the reason a build fails.
///
/// The directory cannot be made because a regular file is sitting where
/// it has to go. See this file's note on why that, and not a permission
/// bit.
#[test]
fn history_is_never_the_reason_a_build_fails() {
  // GIVEN a history store that cannot be written
  let root = scratch("unwritable");
  let blocked = root.join("xi").join("timings").join(SYSTEM);
  fs::create_dir_all(blocked.parent().expect("it has a parent"))
    .expect("the scratch tree is writable");
  fs::write(&blocked, "not a directory").expect("the scratch tree is writable");

  let store = HistoryStore::at(&home(&root));
  let sample = Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));

  // WHEN a build completes
  let filing = store.record(&hello(), sample);

  // THEN the failure is a value the caller may write down, and nothing
  // else: there is no panic, no process exit and no error to raise
  assert!(!filing.is_kept());
  let why = filing.dropped().expect("a dropped filing says why");
  assert!(
    matches!(why, Unwritten::NoDirectory(_) | Unwritten::NotWritten(_)),
    "{why:?}"
  );

  // AND it renders as prose a debug note could carry, with no severity
  // word in it: the requirement caps this below the quietest severity
  // the facade has, so the crate states none
  let note = why.to_string();
  assert!(!note.is_empty());
  for severity in ["fail", "warn", "info", "ok"] {
    assert!(
      !note.split_whitespace().any(|word| word == severity),
      "a write refusal must not name a severity: {note}"
    );
  }

  // AND the next run is unaffected: it reads nothing and carries on
  assert!(store.load(&hello()).is_empty());

  // The other half of this scenario, "the build's own exit code is
  // unchanged", is not assertable from inside a test: nothing here can
  // observe a process that did not exit. It is a compile_fail in the
  // crate documentation instead, where `store.record(..)?` inside a
  // `main` returning `Result` is shown not to compile. That is the
  // stronger statement of the two, because it holds at every call site
  // rather than at this one.
}

/// A duration too large for the format is refused, not clamped.
///
/// `Unmeasurable` is reachable from a public constructor -
/// `Duration::from_secs(u64::MAX)` is a `Sample` - so it is a claim
/// with a test rather than a variant nobody has run. The refusal
/// matters more than the arithmetic: a clamped duration is a number no
/// run took, filed as though it had been, which is the one thing this
/// task exists to prevent.
#[test]
fn a_duration_too_large_for_the_format_is_refused() {
  // GIVEN a run whose duration does not fit the file
  let root = scratch("unmeasurable");
  let store = HistoryStore::at(&home(&root));
  let absurd =
    Sample::recorded(Duration::from_secs(u64::MAX), Concurrency::Jobs(16));

  // WHEN it is recorded
  let filing = store.record(&hello(), absurd);

  // THEN it is dropped rather than rounded into the file
  assert_eq!(filing, Filing::Dropped(Unwritten::Unmeasurable));
  assert!(store.load(&hello()).is_empty());

  // AND a history that already had good samples still has them: the
  // whole write is abandoned, so the file on disk is untouched
  let root = scratch("unmeasurable-over-good");
  plant(&root, "well-formed.timings");
  let store = HistoryStore::at(&home(&root));
  assert_eq!(
    store.record(&hello(), absurd).dropped(),
    Some(Unwritten::Unmeasurable)
  );
  assert_eq!(store.load(&hello()).retained(), 5);
}

/// A builder name that cannot be a file name is filed nowhere.
///
/// `Origin::Remote` carries an unvalidated `String`, because
/// `xi-nixlog` reads it verbatim out of a build start's machine field.
/// Joining `../../..` would file this key on top of another one, which
/// is a *hit* against a history belonging to a different derivation and
/// the one outcome worse than no history at all.
#[test]
fn a_builder_that_cannot_be_a_file_name_writes_nothing() {
  let root = scratch("unfilable");
  let store = HistoryStore::at(&home(&root));
  let sample = Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));

  for builder in ["..", ".", "", "../../etc", "a/b", "with\nnewline"] {
    // GIVEN a key whose builder is not one filing component
    let key = key_for(HELLO, Origin::Remote(builder.to_owned()));

    // WHEN a build completes
    let filing = store.record(&key, sample);

    // THEN nothing is written and nothing is predicted
    assert_eq!(
      filing,
      Filing::Dropped(Unwritten::Unfilable),
      "builder {builder:?}"
    );
    assert!(store.load(&key).is_empty(), "builder {builder:?}");
  }

  // AND the tree the escape would have climbed out of is untouched
  assert!(
    !root.join("xi").join("timings").exists(),
    "an unfilable key must not create the tree it cannot be filed in"
  );
}

/// What was recorded is what comes back, across the rebuild.
///
/// The round trip, and the thing a reader that always returned nothing
/// would also fail. The second key is a remote builder and an
/// unrecorded job limit, because both have their own spelling in the
/// file.
#[test]
fn a_recorded_sample_is_there_on_the_next_run() {
  let root = scratch("round-trip");
  let store = HistoryStore::at(&home(&root));

  // GIVEN a run recorded against a key
  assert_eq!(
    store.record(
      &hello(),
      Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16)),
    ),
    Filing::Kept
  );

  // WHEN the same package is rebuilt, which is a different store path
  let rebuilt = key_for(HELLO_REBUILT, Origin::Local);
  let history = store.load(&rebuilt);

  // THEN the sample is found, which is what the key exists for
  assert_eq!(history.retained(), 1);
  let basis = history
    .compared_at(Concurrency::Jobs(16))
    .expect("one sample is a history")
    .basis()
    .expect("the same limit is comparable");
  assert_eq!(basis.previous(), Duration::from_secs(64));

  // AND a remote builder with an unrecorded limit round trips too,
  // suppressing its delta on the way back out rather than on the way in
  let remote = key_for(HELLO, Origin::Remote("builder-01".to_owned()));
  assert_eq!(
    store.record(
      &remote,
      Sample::recorded(Duration::from_secs(30), Concurrency::Unknown),
    ),
    Filing::Kept
  );
  let comparison = store
    .load(&remote)
    .compared_at(Concurrency::Jobs(16))
    .expect("one sample is a history");
  assert!(comparison.is_suppressed());
  assert_eq!(comparison.previous(), Duration::from_secs(30));
}

/// A local build and a remote builder called `local` are two histories.
///
/// The two directories exist so that one cannot be filed where the
/// other is. A single namespace would have made this a silent hit
/// against the wrong machine's durations.
#[test]
fn a_remote_builder_called_local_is_not_the_local_builder() {
  let root = scratch("local-collision");
  let store = HistoryStore::at(&home(&root));

  // GIVEN one run on this machine and one on a builder called `local`
  let here = hello();
  let there = key_for(HELLO, Origin::Remote("local".to_owned()));
  assert_eq!(
    store.record(
      &here,
      Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16)),
    ),
    Filing::Kept
  );
  assert_eq!(
    store.record(
      &there,
      Sample::recorded(Duration::from_secs(COLD_CACHE), Concurrency::Jobs(16)),
    ),
    Filing::Kept
  );

  // THEN each key reads its own duration back
  for (key, secs) in [(&here, 64), (&there, COLD_CACHE)] {
    let basis = store
      .load(key)
      .compared_at(Concurrency::Jobs(16))
      .expect("one sample is a history")
      .basis()
      .expect("the same limit is comparable");
    assert_eq!(basis.previous(), Duration::from_secs(secs));
  }
}

/// Recording over a corrupt file repairs it.
///
/// The samples it held are gone, which they were anyway: a corrupt file
/// reads as nothing, so nothing is lost that the reader could have had.
/// What is gained is that the *next* run has a file it can read, rather
/// than a history that is silent forever.
#[test]
fn recording_over_a_corrupt_history_repairs_it() {
  // GIVEN a corrupt history file
  let root = scratch("repair");
  plant(&root, "one-bad-line.timings");
  let store = HistoryStore::at(&home(&root));
  assert!(store.load(&hello()).is_empty());

  // WHEN a build completes
  assert_eq!(
    store.record(
      &hello(),
      Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16)),
    ),
    Filing::Kept
  );

  // THEN the file holds this run and nothing from the corrupt one
  let history = store.load(&hello());
  assert_eq!(history.retained(), 1);
}

/// A write leaves no scratch file behind.
///
/// The file is renamed into place from `<pname>.timings.<pid>`, which no
/// history file can be called because a history file ends in `.timings`.
/// A scratch file left in the directory would be read by nothing and
/// would accumulate one per run forever.
#[test]
fn a_write_leaves_one_file_behind() {
  // GIVEN several runs recorded against one key
  let root = scratch("no-scratch");
  let store = HistoryStore::at(&home(&root));
  for secs in 1..=3 {
    assert_eq!(
      store.record(
        &hello(),
        Sample::recorded(Duration::from_secs(secs), Concurrency::Jobs(16)),
      ),
      Filing::Kept
    );
  }

  // THEN the directory holds exactly the history file
  let dir = root.join("xi").join("timings").join(SYSTEM).join("local");
  let names: Vec<String> = fs::read_dir(&dir)
    .expect("the directory was made")
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  assert_eq!(names, vec!["hello.timings".to_owned()], "{names:?}");
}

/// The window on disk is the window in memory.
///
/// The writer emits what the history retained rather than trimming to a
/// count of its own, which is the second declaration the private
/// `RETAINED` exists to prevent.
#[test]
fn the_file_never_holds_more_than_the_window() {
  // GIVEN more runs than the window retains
  let root = scratch("window");
  let store = HistoryStore::at(&home(&root));
  for secs in 1..=12 {
    assert_eq!(
      store.record(
        &hello(),
        Sample::recorded(Duration::from_secs(secs), Concurrency::Jobs(16)),
      ),
      Filing::Kept
    );
  }

  // THEN what comes back is the window and not the twelve runs
  let history = store.load(&hello());
  let retained = history.retained();
  assert!(retained > 0 && retained < 12, "{retained}");

  // AND the median is over the most recent runs rather than the first
  // ones, which is what says the file was written oldest-first. The
  // expectation is derived from `retained` rather than written down,
  // because the window is private and a test that spelled it would be
  // the second declaration of it.
  let mut newest: Vec<u64> = (1..=12).rev().take(retained).collect();
  newest.reverse();
  let expected = newest[(retained - 1) / 2];
  let basis = history
    .compared_at(Concurrency::Jobs(16))
    .expect("a full window is a history")
    .basis()
    .expect("the same limit is comparable");
  assert_eq!(basis.previous(), Duration::from_secs(expected));
}
