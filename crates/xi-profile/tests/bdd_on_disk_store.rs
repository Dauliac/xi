//! The one scenario that needs a filesystem.
//!
//! `bdd_provides.rs` drives the expansion against a table, which is where
//! every decision is. This file covers the other half - that [`OnDisk`]
//! reads what is actually there - and it is separate because the two fail
//! for different reasons: a bug here is a wrong directory name, and a bug
//! there is a wrong conclusion.
//!
//! It builds its tree under `CARGO_TARGET_TMPDIR`, which cargo sets for
//! integration tests and which lives inside this worktree's own target
//! directory. No temporary-directory crate, and nothing written outside
//! the build tree.

#![cfg(unix)]
#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  clippy::unwrap_used
)]

use std::{fs, os::unix::fs as unix_fs, path::PathBuf};

use xi_profile::{Executable, OnDisk, Store};

/// A store path under the test's own target directory, built fresh.
fn store_path(name: &str) -> PathBuf {
  let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
    .join("xi-profile-on-disk")
    .join(name);
  if root.exists() {
    fs::remove_dir_all(&root).expect("a stale tree is removable");
  }
  root
}

/// Scenario: a real `bin` directory is read, links and all.
#[test]
fn the_store_reads_bin_and_sbin_with_their_link_targets() {
  // GIVEN a store path with a file in `bin` and a link in `sbin`
  let root = store_path("union");
  fs::create_dir_all(root.join("bin")).expect("bin is creatable");
  fs::create_dir_all(root.join("sbin")).expect("sbin is creatable");
  fs::write(root.join("bin").join("fd"), b"#!/bin/sh\n")
    .expect("a file is writable");
  unix_fs::symlink(
    "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg",
    root.join("bin").join("rg"),
  )
  .expect("a symlink is creatable");
  unix_fs::symlink(
    "/nix/store/aaaa-man-db-2.13.0/sbin/mandb",
    root.join("sbin").join("mandb"),
  )
  .expect("a symlink is creatable");

  // WHEN the store is asked what it provides
  let mut found = OnDisk.executables(&root.to_string_lossy());
  found.sort_by(|a, b| a.name.cmp(&b.name));

  // THEN both directories are read, and a link carries its target
  assert_eq!(found, vec![
    Executable::file("fd"),
    Executable::linking("mandb", "/nix/store/aaaa-man-db-2.13.0/sbin/mandb"),
    Executable::linking(
      "rg",
      "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg"
    ),
  ]);
}

/// Scenario: a store path that is not there answers nothing.
///
/// Rather than refusing. A profile that references a path the garbage
/// collector took is damaged, and the damage is a `xi doctor` finding;
/// it is not a reason for `xi list` to print nothing at all.
#[test]
fn a_store_path_that_is_not_there_answers_nothing() {
  let missing = store_path("never-built");

  assert!(OnDisk.executables(&missing.to_string_lossy()).is_empty());
}

/// Scenario: a store path with no executable directory answers nothing.
#[test]
fn a_store_path_with_no_bin_answers_nothing() {
  let root = store_path("fonts");
  fs::create_dir_all(root.join("share").join("fonts"))
    .expect("share is creatable");

  assert!(OnDisk.executables(&root.to_string_lossy()).is_empty());
}
