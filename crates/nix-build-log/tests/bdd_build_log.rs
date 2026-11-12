//! Behaviour of `nix-build-log` against a stream recorded from a real
//! nix, exercised only through the public interface.
//!
//! The fixture is the output of
//! `nix build --impure --no-link --file probe.nix --log-format
//! internal-json -v` on Lix 2.95.2, where `probe.nix` is a one-line
//! derivation whose builder is not in the sandbox. It therefore
//! contains the three things worth pinning: one real build-start
//! activity, a pile of `action: "result"` lines that reuse type
//! `105` for download progress, and a failure message.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "Fine in tests"
)]

use std::{fs, path::PathBuf};

use nix_build_log::{
  BuildEvent,
  BuildObserver as _,
  BuildRecord,
  BuildRecordStore as _,
  Collector,
  DrvPath,
  JsonlStore,
  MemoryStore,
  StorePath,
  parse,
};
use subprocess::Exec;

/// The derivation the recorded run tried to build.
const PROBE_DRV: &str =
  "/nix/store/mi89dlpw5ijbqyxn7nnyv8c34694jmfd-xi-cache-probe.drv";

fn fixture() -> String {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("fixtures")
    .join("lix-2.95.2-build-failure.ndjson");

  fs::read_to_string(&path).unwrap_or_else(|err| {
    panic!("fixture {} is readable: {err}", path.display())
  })
}

/// A real stream contains many lines whose `type` is 105 but whose
/// `action` is `result`. Exactly one of them is a build.
#[test]
fn a_recorded_stream_yields_one_build_event() {
  let events: Vec<BuildEvent> =
    fixture().lines().filter_map(parse::decode_line).collect();

  assert_eq!(
    events,
    vec![BuildEvent::Building {
      drv: DrvPath::new(PROBE_DRV).expect("the probe path ends in .drv"),
    }],
    "the recorded run built exactly one derivation"
  );
}

/// The fixture is worth keeping only if it still contains the trap it
/// was recorded for.
#[test]
fn the_fixture_still_contains_the_colliding_result_lines() {
  let colliding = fixture()
    .lines()
    .filter(|line| line.contains(r#""action":"result""#))
    .filter(|line| line.contains(r#""type":105"#))
    .count();

  assert!(
    colliding > 0,
    "the fixture must keep the result-type-105 lines that a naive decoder \
     would misread as builds"
  );
}

/// Feeding the decoded stream to the collector is how a caller gets
/// the set of derivations realised locally.
#[test]
fn the_collector_reduces_a_recorded_stream_to_its_derivations() {
  let mut collector = Collector::new();

  for event in fixture().lines().filter_map(parse::decode_line) {
    collector.observe(&event);
  }

  assert_eq!(collector.built(), [
    DrvPath::new(PROBE_DRV).expect("the probe path ends in .drv")
  ]);
}

fn sample_record() -> BuildRecord {
  BuildRecord {
    started_unix: 1_762_900_000,
    duration_ms:  1234,
    exit_code:    Some(0),
    succeeded:    true,
    built:        vec![
      DrvPath::new(PROBE_DRV).expect("the probe path ends in .drv"),
    ],
    realised:     vec![StorePath::new(
      "/nix/store/srliwx7ndbaxqiv406291awk7f3182nx-xi-cache-probe",
    )],
  }
}

/// Both stores are adapters at the same seam, so a record put through
/// either comes back identical.
#[test]
fn a_record_survives_both_stores_unchanged() {
  let record = sample_record();

  let memory = MemoryStore::new();
  memory.put(&record).expect("in-memory put cannot fail");

  let dir = tempfile::tempdir().expect("a temp dir");
  let jsonl = JsonlStore::new(dir.path().join("builds.jsonl"));
  jsonl.put(&record).expect("writes the record");

  assert_eq!(memory.last(1).expect("reads back"), vec![record.clone()]);
  assert_eq!(jsonl.last(1).expect("reads back"), vec![record]);
}

/// The whole runner against the real thing: spawn nix, read the
/// stream, resolve the outputs, reduce to a record.
///
/// Ignored by default because it needs a nix daemon and a writable
/// store. Run it with `cargo test -p nix-build-log -- --ignored`.
#[test]
#[ignore = "needs a real nix and a writable store"]
fn a_real_nix_invocation_records_the_derivation_it_built() {
  // Overridable because a wrapped `nix` on PATH (xi ships one) can
  // intercept `build` and never reach the real implementation.
  let nix = std::env::var("XI_TEST_NIX").unwrap_or_else(|_| "nix".to_owned());
  let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());

  // A fresh name every run, so nix has to build instead of reporting
  // the output as already valid and emitting no build activity at all.
  let nonce = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .expect("the clock is after 1970")
    .as_nanos();

  let dir = tempfile::tempdir().expect("a temp dir");
  let probe = dir.path().join("probe.nix");
  fs::write(
    &probe,
    format!(
      "derivation {{ name = \"xi-build-log-probe-{nonce}\"; system = \
       builtins.currentSystem; builder = \"{shell}\"; args = [ \"-c\" \"echo \
       hi > $out\" ]; }}\n"
    ),
  )
  .expect("writes the probe derivation");

  let cmd = Exec::cmd(nix)
    .args(["build", "--impure", "--no-link", "--file"])
    .arg(&probe);

  let run = nix_build_log::run_quiet(cmd).expect("nix starts and is read");

  assert_eq!(
    run.record.built.len(),
    1,
    "exactly one derivation entered a build, got {:?}",
    run.record.built
  );
  assert!(
    run.record.built[0]
      .as_str()
      .contains(&format!("xi-build-log-probe-{nonce}")),
    "the recorded derivation is this run's probe: {:?}",
    run.record.built[0]
  );
  // A run that worked realises its output; one that failed leaves
  // the declared output invalid, so nothing is realised.
  assert_eq!(run.record.succeeded, !run.record.realised.is_empty());
}

/// The file store is meant to be greppable by an operator, so the
/// on-disk shape is part of the contract.
#[test]
fn the_file_store_writes_one_json_object_per_line() {
  let dir = tempfile::tempdir().expect("a temp dir");
  let path = dir.path().join("builds.jsonl");
  let store = JsonlStore::new(&path);

  store
    .put(&sample_record())
    .expect("writes the first record");
  store.put(&sample_record()).expect("appends the second");

  let written = fs::read_to_string(&path).expect("the log is readable");
  let lines: Vec<&str> = written.lines().collect();

  assert_eq!(lines.len(), 2);
  for line in lines {
    let parsed: serde_json::Value =
      serde_json::from_str(line).expect("each line is a JSON object");
    assert!(parsed.get("built").is_some(), "the record keeps its shape");
  }
}
