//! BDD: contract for the `xi-git-one-seam` capability, requirements
//! GS-002 (intent-named operations in xi's vocabulary) and GS-003 (the
//! binary is resolved, never sampled).
//!
//! Resolution scenarios inject the environment through
//! [`Git::resolve_from`], so no test mutates process state and none
//! needs `serial`. Operation scenarios run the real git from `PATH`
//! against throwaway repositories: the seam's promise is "same binary,
//! same arguments", and mocking git would only assert this crate's own
//! idea of what git does.

#![expect(clippy::expect_used, clippy::panic, reason = "Fine in tests")]

use std::{
  collections::HashMap,
  ffi::OsString,
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use tempfile::TempDir;
use xi_git::{Depth, Git, Provenance, WorktreeState};

/// A fake executable named `git` under its own directory.
fn fake_git(dir: &Path) -> PathBuf {
  let path = dir.join("git");
  fs::write(&path, "#!/bin/sh\nexit 0\n").expect("write fake git");
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
      .expect("mark executable");
  }
  path
}

/// An environment made of exactly the given variables.
fn env_of(vars: &[(&str, &Path)]) -> impl Fn(&str) -> Option<OsString> {
  let map: HashMap<String, OsString> = vars
    .iter()
    .map(|(k, v)| ((*k).to_owned(), v.as_os_str().to_owned()))
    .collect();
  move |key: &str| map.get(key).cloned()
}

// ---------------------------------------------------------------------
// Requirement: [GS-003] The git binary is resolved, never sampled
// ---------------------------------------------------------------------

/// Scenario: The override wins.
#[test]
fn the_override_wins() {
  let override_dir = TempDir::new().expect("tempdir");
  let ambient_dir = TempDir::new().expect("tempdir");
  let overridden = fake_git(override_dir.path());
  fake_git(ambient_dir.path());

  let git = Git::resolve_from(&env_of(&[
    ("XI_GIT_BIN", &overridden),
    ("PATH", ambient_dir.path()),
  ]))
  .expect("the override names an existing file");

  assert_eq!(git.binary(), overridden.as_path());
  assert_eq!(git.provenance(), Provenance::Override);
}

/// Scenario: Packaging supplies git without an ambient search.
#[test]
fn packaging_supplies_git_without_an_ambient_search() {
  let declared_dir = TempDir::new().expect("tempdir");
  let ambient_dir = TempDir::new().expect("tempdir");
  let declared = fake_git(declared_dir.path());
  fake_git(ambient_dir.path());

  let git = Git::resolve_from(&env_of(&[
    ("XI_TOOL_PATH", declared_dir.path()),
    ("PATH", ambient_dir.path()),
  ]))
  .expect("the declared tool path has a git");

  assert_eq!(git.binary(), declared.as_path());
  assert_eq!(git.provenance(), Provenance::Declared);
}

/// Scenario: An ambient git is usable and reported.
#[test]
fn an_ambient_git_is_usable_and_reported() {
  let ambient_dir = TempDir::new().expect("tempdir");
  let ambient = fake_git(ambient_dir.path());

  let git = Git::resolve_from(&env_of(&[("PATH", ambient_dir.path())]))
    .expect("the search path has a git");

  assert_eq!(git.binary(), ambient.as_path());
  assert_eq!(
    git.provenance(),
    Provenance::Ambient,
    "the fallback must be reportable, never silent"
  );
}

/// A bare host resolves nothing, rather than inventing a fourth rung:
/// obtaining git there is bootstrap's job (GS-005), not this crate's.
#[test]
fn a_bare_host_resolves_nothing() {
  assert_eq!(Git::resolve_from(&|_| None), None);
}

/// An override naming a missing file falls through to the next rung,
/// exactly as `XI_NIX_BIN` does in `find_real_nix_binary`.
#[test]
fn a_dangling_override_falls_through() {
  let ambient_dir = TempDir::new().expect("tempdir");
  let ambient = fake_git(ambient_dir.path());
  let missing = ambient_dir.path().join("no-such-git");

  let git = Git::resolve_from(&env_of(&[
    ("XI_GIT_BIN", &missing),
    ("PATH", ambient_dir.path()),
  ]))
  .expect("the search path still answers");

  assert_eq!(git.binary(), ambient.as_path());
  assert_eq!(git.provenance(), Provenance::Ambient);
}

// ---------------------------------------------------------------------
// Requirement: [GS-002] The seam names intentions, not subcommands
// ---------------------------------------------------------------------

/// The real git, resolved from the test environment's own `PATH`.
fn real_git() -> Git {
  Git::resolve().expect("the test environment has a git on PATH")
}

/// Raw git, for building fixtures only: the operations under test must
/// go through the seam, but the repository they run against should not.
fn raw(at: &Path, args: &[&str]) {
  let status = Command::new("git")
    .env("GIT_TERMINAL_PROMPT", "0")
    .arg("-C")
    .arg(at)
    .args([
      "-c",
      "user.name=t",
      "-c",
      "user.email=t@example.invalid",
      "-c",
      "commit.gpgsign=false",
    ])
    .args(args)
    .status()
    .expect("spawn fixture git");
  assert!(status.success(), "fixture `git {}` failed", args.join(" "));
}

/// A repository with one commit carrying `greeting.txt`.
fn committed_repo() -> TempDir {
  let dir = TempDir::new().expect("tempdir");
  raw(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
  fs::write(dir.path().join("greeting.txt"), b"hello\n").expect("write");
  raw(dir.path(), &["add", "greeting.txt"]);
  raw(dir.path(), &["commit", "--quiet", "-m", "init"]);
  dir
}

/// Scenario: Results come back in xi's vocabulary - the tip is a sha,
/// not porcelain, and callers never spelled `rev-parse`.
#[test]
fn a_tip_is_a_sha_and_a_missing_repo_is_a_refusal() {
  let git = real_git();
  let repo = committed_repo();

  let sha = git.tip(repo.path()).expect("a committed repo has a tip");
  assert_eq!(sha.len(), 40, "a full sha, not an abbreviation: {sha:?}");

  let empty = TempDir::new().expect("tempdir");
  assert!(
    git.tip(empty.path()).is_err(),
    "a path that is not a clone must refuse, not read as absent"
  );
}

/// Scenario: Results come back in xi's vocabulary - a dirty verdict
/// carries the affected paths, and no caller parses porcelain.
#[test]
fn a_dirty_worktree_names_its_paths_and_a_missing_repo_is_an_error() {
  let git = real_git();
  let repo = committed_repo();

  assert_eq!(
    git.worktree_state(repo.path()).expect("a readable status"),
    WorktreeState::Clean
  );

  fs::write(repo.path().join("greeting.txt"), b"edited\n").expect("write");
  fs::write(repo.path().join("new file.txt"), b"untracked\n").expect("write");
  let WorktreeState::Dirty(paths) =
    git.worktree_state(repo.path()).expect("a readable status")
  else {
    panic!("an edited tree must be dirty");
  };
  let spelled: Vec<&str> = paths.iter().map(xi_view::PathRef::path).collect();
  assert!(
    spelled.iter().any(|p| p.contains("greeting.txt"))
      && spelled.iter().any(|p| p.contains("new file.txt")),
    "the verdict names what changed, got {spelled:?}"
  );

  let not_a_repo = TempDir::new().expect("tempdir");
  assert!(
    git.worktree_state(not_a_repo.path()).is_err(),
    "'not a repository' must never read as 'clean'"
  );
}

/// A committed blob reads back at its sha; an uncommitted path does not.
#[test]
fn a_blob_reads_back_at_its_sha() {
  let git = real_git();
  let repo = committed_repo();
  let sha = git.tip(repo.path()).expect("tip");

  assert_eq!(
    git
      .read_at(repo.path(), &sha, "greeting.txt")
      .expect("a committed blob reads back"),
    b"hello\n".to_vec()
  );
  assert!(
    git.read_at(repo.path(), &sha, "absent.txt").is_err(),
    "a path the commit does not carry must refuse, not read as empty"
  );
}

/// A remote is an answer only once one is tracked.
#[test]
fn a_tracked_remote_is_read_without_porcelain() {
  let git = real_git();
  let repo = committed_repo();

  assert_eq!(git.tracked_remote(repo.path()), None);
  raw(repo.path(), &[
    "remote",
    "add",
    "origin",
    "https://git.example/cfg.git",
  ]);
  assert_eq!(
    git.tracked_remote(repo.path()).as_deref(),
    Some("https://git.example/cfg.git")
  );
}

/// Fetch names the tip it brought in without moving HEAD; a hard reset
/// then advances to it, and a forced branch pins it.
#[test]
fn fetch_reset_and_force_branch_round_trip() {
  let git = real_git();
  let upstream = committed_repo();
  let upstream_path = upstream.path().display().to_string();

  let clone_dir = TempDir::new().expect("tempdir");
  let dest = clone_dir.path().join("clone");
  git
    .clone_config_repo(&upstream_path, "main", &dest, Depth::Full)
    .expect("a local clone succeeds");
  let before = git.tip(&dest).expect("the clone has a tip");

  fs::write(upstream.path().join("second.txt"), b"two\n").expect("write");
  raw(upstream.path(), &["add", "second.txt"]);
  raw(upstream.path(), &["commit", "--quiet", "-m", "second"]);
  let upstream_tip = git.tip(upstream.path()).expect("tip");

  let fetched = git
    .fetch_branch(&dest, &upstream_path, "main")
    .expect("fetch from a path remote");
  assert_eq!(fetched.sha, upstream_tip);
  assert_eq!(
    git.tip(&dest).expect("tip"),
    before,
    "a fetch must not move HEAD"
  );

  git.hard_reset(&dest, &fetched.sha).expect("reset");
  assert_eq!(git.tip(&dest).expect("tip"), upstream_tip);

  git
    .force_branch_to(&dest, "pinned", &before)
    .expect("force branch");
  assert_eq!(git.tip(&dest).expect("tip"), before);
}
