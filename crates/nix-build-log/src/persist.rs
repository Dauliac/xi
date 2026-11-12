//! The two record stores that exist today: one in memory for tests
//! and short-lived callers, one append-only file for everything that
//! has to outlive the process.
//!
//! A sqlite adapter belongs behind the same trait and is tracked
//! separately; the point of the seam is that adding it changes no
//! caller.

use std::{
  fs::OpenOptions,
  io::{BufRead as _, BufReader, Write as _},
  path::{Path, PathBuf},
  sync::{Mutex, PoisonError},
};

use crate::{BuildRecord, BuildRecordStore, Error};

/// Keeps records in memory for the life of the process.
#[derive(Debug, Default)]
pub struct MemoryStore {
  records: Mutex<Vec<BuildRecord>>,
}

impl MemoryStore {
  /// An empty store.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// How many records have been put.
  #[must_use]
  pub fn len(&self) -> usize {
    let records = self.records.lock().unwrap_or_else(PoisonError::into_inner);

    records.len()
  }

  /// Whether no record has been put.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }
}

impl BuildRecordStore for MemoryStore {
  fn put(&self, record: &BuildRecord) -> Result<(), Error> {
    self
      .records
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .push(record.clone());

    Ok(())
  }

  fn last(&self, limit: usize) -> Result<Vec<BuildRecord>, Error> {
    let records = self.records.lock().unwrap_or_else(PoisonError::into_inner);

    Ok(records.iter().rev().take(limit).cloned().collect())
  }
}

/// Appends one JSON object per line to a file.
///
/// Newline-delimited JSON rather than a database because a build log
/// is written once and read rarely, and because an operator debugging
/// a cache push should be able to `tail` and `jq` it without a client.
#[derive(Debug, Clone)]
pub struct JsonlStore {
  path: PathBuf,
}

impl JsonlStore {
  /// Records go to `path`, which is created on first write.
  #[must_use]
  pub fn new(path: impl Into<PathBuf>) -> Self {
    Self { path: path.into() }
  }

  /// Where records are written.
  #[must_use]
  pub fn path(&self) -> &Path {
    &self.path
  }
}

impl BuildRecordStore for JsonlStore {
  fn put(&self, record: &BuildRecord) -> Result<(), Error> {
    // serde_json cannot fail on BuildRecord (no maps with non-string
    // keys, no non-finite floats), but a String is cheaper to reason
    // about than an unwrap, so the error path stays explicit.
    let line = serde_json::to_string(record).map_err(|source| {
      Error::QueryDecode {
        program: "serde_json".to_owned(),
        source,
      }
    })?;

    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(Error::Store)?;
    }

    let mut file = OpenOptions::new()
      .create(true)
      .append(true)
      .open(&self.path)
      .map_err(Error::Store)?;

    writeln!(file, "{line}").map_err(Error::Store)
  }

  fn last(&self, limit: usize) -> Result<Vec<BuildRecord>, Error> {
    let file = match std::fs::File::open(&self.path) {
      Ok(file) => file,
      // A store that was never written to has no records, which is
      // not an error any caller can act on.
      Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
        return Ok(Vec::new());
      },
      Err(err) => return Err(Error::Store(err)),
    };

    let mut records: Vec<BuildRecord> = BufReader::new(file)
      .lines()
      .map_while(Result::ok)
      .filter(|line| !line.trim().is_empty())
      // A truncated or hand-edited line is skipped rather than
      // failing the read: a damaged log should still answer "what
      // were the last few builds".
      .filter_map(|line| serde_json::from_str(&line).ok())
      .collect();

    records.reverse();
    records.truncate(limit);

    Ok(records)
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use super::*;
  use crate::DrvPath;

  fn record(exit_code: u32) -> BuildRecord {
    BuildRecord {
      exit_code: Some(exit_code),
      succeeded: exit_code == 0,
      built: vec![DrvPath::new("/nix/store/aaa.drv").expect("ends in .drv")],
      ..BuildRecord::default()
    }
  }

  #[test]
  fn memory_returns_the_newest_record_first() {
    let store = MemoryStore::new();

    store.put(&record(0)).expect("in-memory put cannot fail");
    store.put(&record(1)).expect("in-memory put cannot fail");

    let last = store.last(1).expect("in-memory read cannot fail");
    assert_eq!(last, vec![record(1)]);
    assert_eq!(store.len(), 2);
  }

  #[test]
  fn jsonl_round_trips_through_the_file() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let store = JsonlStore::new(dir.path().join("nested").join("log.jsonl"));

    store.put(&record(0)).expect("writes the first record");
    store.put(&record(2)).expect("appends the second");

    assert_eq!(store.last(2).expect("reads both back"), vec![
      record(2),
      record(0)
    ]);
  }

  #[test]
  fn jsonl_reads_empty_when_nothing_was_ever_written() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let store = JsonlStore::new(dir.path().join("absent.jsonl"));

    assert_eq!(store.last(5).expect("absent is not an error"), Vec::new());
  }

  #[test]
  fn jsonl_skips_a_damaged_line_instead_of_failing_the_read() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let path = dir.path().join("log.jsonl");
    let store = JsonlStore::new(&path);

    store.put(&record(0)).expect("writes a good record");
    let mut file = OpenOptions::new()
      .append(true)
      .open(&path)
      .expect("reopen to append garbage");
    writeln!(file, "{{ truncated").expect("writes the damaged line");
    drop(file);

    assert_eq!(store.last(5).expect("still readable"), vec![record(0)]);
  }
}
