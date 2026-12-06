//! The one crate that invokes git.
//!
//! Capability `xi-git-one-seam`. Every operation here is a decision
//! already made: callers name what they want (`tip`, `fetch_branch`,
//! `worktree_state`) and never a subcommand, so the architecture gate
//! can grep for the binary's name and find exactly one legitimate home
//! for it (GS-001, GS-002). There is deliberately no argument
//! passthrough: `git(repo, args)` would move the strings without moving
//! the decisions.
//!
//! Every invocation is the same real `git` subprocess the call sites it
//! replaces already ran, with the same arguments. A git library reads
//! less of `~/.gitconfig` (credential helpers, proxy, `insteadOf`) than
//! the binary does, which is why the superseded `gix` draft was
//! abandoned and why `git2` leaves `crates/xi-develop` under this
//! change.
//!
//! # Resolution (GS-003)
//!
//! The binary is resolved, never sampled: `XI_GIT_BIN`, then the
//! directories xi's own packaging declares via `XI_TOOL_PATH`, then an
//! ambient `PATH` search as the honest fallback. The ambient case is
//! permitted (xi must work outside its wrapper) but reportable, because
//! an ambient git is exactly the unreproducible case the policy exists
//! against. The reasoning precedent is recorded in
//! `crates/nix-facts/src/env.rs`: sampling the process once found three
//! nix binaries reachable from one devshell and named the wrong runtime.
//!
//! Unlike the nix resolver, no `#!` rejection is needed: xi ships no
//! git shell wrapper to recurse into, so a script named `git` on the
//! path is whatever the operator put there on purpose. Stated because
//! the absence would otherwise look like an oversight next to
//! `find_real_nix_binary`.

use std::{
  ffi::OsString,
  path::{Path, PathBuf},
  process::{Command, Output},
};

use xi_view::PathRef;

/// A commit id, as git prints it.
///
/// A plain alias rather than a newtype: `xi_core::sources::Sha` is
/// already `String`, and the seam's job is to move invocations, not to
/// force a conversion at every one of their call sites.
pub type Sha = String;

/// Which rung of the resolution order answered (GS-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
  /// `XI_GIT_BIN` named an existing file.
  Override,
  /// Found under a directory xi's packaging declared via `XI_TOOL_PATH`.
  Declared,
  /// Found by walking ambient `PATH`: usable, but the unreproducible
  /// case, so diagnostics can say so.
  Ambient,
}

/// A git invocation failed.
///
/// The same shape as the daemon's `FetchError` it replaces: the repo it
/// ran in, the argv for the error text, and git's stderr (or the spawn
/// error) trimmed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("git {args} failed in {}: {stderr}", repo.display())]
pub struct Error {
  /// The repository the command ran in.
  pub repo:   PathBuf,
  /// The git arguments, space-joined, for the error text.
  pub args:   String,
  /// Git's stderr, trimmed; the OS error when the spawn itself failed.
  pub stderr: String,
}

/// What a worktree is doing, in xi's vocabulary (GS-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorktreeState {
  /// Nothing tracked changed and nothing is untracked.
  Clean,
  /// The paths that differ from HEAD, untracked ones included.
  Dirty(Vec<PathRef>),
}

/// How deep [`Git::clone_config_repo`] clones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
  /// The whole history: what an adopted sources dir needs, because
  /// later fast-forward and ancestry answers read it.
  Full,
}

/// What [`Git::fetch_branch`] brought in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedTip {
  /// The sha `FETCH_HEAD` resolved to.
  pub sha: Sha,
}

/// A resolved git binary and the operations xi performs with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Git {
  binary:     PathBuf,
  provenance: Provenance,
}

impl Git {
  /// Resolve git by the explicit order of GS-003.
  ///
  /// `None` means no rung answered: the bare-host case, where bootstrap
  /// obtains one from the store (GS-005) rather than this crate
  /// inventing a fourth rung.
  #[must_use]
  pub fn resolve() -> Option<Self> {
    Self::resolve_from(&|key: &str| std::env::var_os(key))
  }

  /// [`Self::resolve`] with the environment handed in, so a test can
  /// exercise the order without mutating process state.
  #[must_use]
  pub fn resolve_from(var: &dyn Fn(&str) -> Option<OsString>) -> Option<Self> {
    if let Some(explicit) = var("XI_GIT_BIN") {
      let path = PathBuf::from(&explicit);
      if path.is_file() {
        return Some(Self {
          binary:     path,
          provenance: Provenance::Override,
        });
      }
    }

    for (rung, provenance) in [
      ("XI_TOOL_PATH", Provenance::Declared),
      ("PATH", Provenance::Ambient),
    ] {
      if let Some(dirs) = var(rung)
        && let Some(binary) = std::env::split_paths(&dirs)
          .map(|dir| dir.join("git"))
          .find(|candidate| is_executable_file(candidate))
      {
        return Some(Self { binary, provenance });
      }
    }
    None
  }

  /// The rung that answered, for the diagnostic GS-003 requires.
  #[must_use]
  pub const fn provenance(&self) -> Provenance {
    self.provenance
  }

  /// The resolved binary, for the receipt that records which git ran.
  #[must_use]
  pub fn binary(&self) -> &Path {
    &self.binary
  }

  /// Clone the config repo's `branch` from `remote` into `dest`.
  ///
  /// The bootstrap form, ported argument for argument: `--` before the
  /// remote so a URL can never be read as an option.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the clone fails (network, auth, unknown
  /// branch, occupied `dest`).
  pub fn clone_config_repo(
    &self,
    remote: &str,
    branch: &str,
    dest: &Path,
    depth: Depth,
  ) -> Result<(), Error> {
    let Depth::Full = depth;
    // No `-C`: clone is the one operation with no repo to run in yet.
    let dest = dest.display().to_string();
    self.run_in(Path::new("."), &[
      "clone", "--branch", branch, "--", remote, &dest,
    ])?;
    Ok(())
  }

  /// Fetch `branch` from `remote` into `repo`'s object database and
  /// name the tip it resolved to.
  ///
  /// Does not move `HEAD`: the caller decides whether advancing is a
  /// fast-forward before anything touches a working tree.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the fetch fails, or when `FETCH_HEAD` does
  /// not resolve afterwards, which is a git-internal inconsistency
  /// surfaced rather than panicked on.
  pub fn fetch_branch(
    &self,
    repo: &Path,
    remote: &str,
    branch: &str,
  ) -> Result<FetchedTip, Error> {
    self.run_in(repo, &["fetch", "--quiet", remote, branch])?;
    let output = self.run_in(repo, &["rev-parse", "FETCH_HEAD"])?;
    Ok(FetchedTip {
      sha: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
    })
  }

  /// The sha `HEAD` resolves to, when it resolves to one.
  ///
  /// Tolerant on purpose: not a repository, a repository with no
  /// commits, and a vanished binary are all `None`, because every
  /// current caller treats "no tip" as an absence rather than a fault.
  #[must_use]
  pub fn tip(&self, repo: &Path) -> Option<Sha> {
    let output = self.run_in(repo, &["rev-parse", "HEAD"]).ok()?;
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!sha.is_empty()).then_some(sha)
  }

  /// The URL `origin` points at, when the repo has one.
  #[must_use]
  pub fn tracked_remote(&self, repo: &Path) -> Option<String> {
    let output = self.run_in(repo, &["remote", "get-url", "origin"]).ok()?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!url.is_empty()).then_some(url)
  }

  /// Whether `repo`'s worktree differs from `HEAD`, and where.
  ///
  /// An error is an error: "not a repository" must never read as
  /// "clean", because a caller gating a destructive step on cleanliness
  /// would then proceed over state it never saw.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `repo` is not a git worktree or the status
  /// read fails.
  pub fn worktree_state(&self, repo: &Path) -> Result<WorktreeState, Error> {
    let output = self.run_in(repo, &["status", "--porcelain=v2"])?;
    let paths: Vec<PathRef> = String::from_utf8_lossy(&output.stdout)
      .lines()
      .filter_map(porcelain_v2_path)
      .map(PathRef::worktree)
      .collect();
    Ok(if paths.is_empty() {
      WorktreeState::Clean
    } else {
      WorktreeState::Dirty(paths)
    })
  }

  /// The bytes of `path` as committed at `sha`, when both exist.
  #[must_use]
  pub fn read_at(&self, repo: &Path, sha: &str, path: &str) -> Option<Vec<u8>> {
    self
      .run_in(repo, &["show", &format!("{sha}:{path}")])
      .ok()
      .map(|output| output.stdout)
  }

  /// Reset `repo`'s worktree and `HEAD` to `sha`.
  ///
  /// `--hard` is for trees xi owns (the daemon's sources clone, a
  /// repair's cleanup), never an operator's working dir; each caller
  /// carries that argument at its own site.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `sha` is not an object `repo` has, or the
  /// reset fails.
  pub fn hard_reset(&self, repo: &Path, sha: &str) -> Result<(), Error> {
    self.run_in(repo, &["reset", "--quiet", "--hard", sha])?;
    Ok(())
  }

  /// Point `branch` at `sha` and check it out, discarding local edits.
  ///
  /// The shadow repo's port: `checkout --force -B`, for clones xi owns.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the checkout fails.
  pub fn force_branch_to(
    &self,
    repo: &Path,
    branch: &str,
    sha: &str,
  ) -> Result<(), Error> {
    self
      .run_in(repo, &["checkout", "--quiet", "--force", "-B", branch, sha])?;
    Ok(())
  }

  /// Run git in `repo` and hand back its output on a zero exit.
  ///
  /// `GIT_TERMINAL_PROMPT=0` always: every ported site set it, because a
  /// daemon or a piped bootstrap has no terminal to answer a prompt on
  /// and a hang is the worst spelling of "authentication required".
  fn run_in(&self, repo: &Path, args: &[&str]) -> Result<Output, Error> {
    let output = Command::new(&self.binary)
      .env("GIT_TERMINAL_PROMPT", "0")
      .arg("-C")
      .arg(repo)
      .args(args)
      .output()
      .map_err(|source| {
        Error {
          repo:   repo.to_path_buf(),
          args:   args.join(" "),
          stderr: source.to_string(),
        }
      })?;
    if output.status.success() {
      Ok(output)
    } else {
      Err(Error {
        repo:   repo.to_path_buf(),
        args:   args.join(" "),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
      })
    }
  }
}

/// The path a `--porcelain=v2` status line is about, if it names one.
///
/// Format pins, from `git-status(1)`: ordinary changes (`1`) and
/// unmerged entries (`u`) carry the path as everything after the eighth
/// and tenth space-separated field respectively; renames (`2`) put the
/// NEW path first with the original after a tab; untracked (`?`) and
/// ignored (`!`) are prefix-plus-path. Headers (`#`) name no path.
fn porcelain_v2_path(line: &str) -> Option<String> {
  let (kind, rest) = line.split_once(' ')?;
  let after = |fields: usize| {
    let mut remainder = rest;
    for _ in 0..fields {
      remainder = remainder.split_once(' ')?.1;
    }
    Some(remainder.to_owned())
  };
  match kind {
    "1" => after(7),
    "u" => after(9),
    "2" => {
      let path = after(8)?;
      Some(path.split('\t').next().unwrap_or(&path).to_owned())
    },
    "?" | "!" => Some(rest.to_owned()),
    _ => None,
  }
}

/// A file that exists and (on unix) has an execute bit.
fn is_executable_file(candidate: &Path) -> bool {
  if !candidate.is_file() {
    return false;
  }
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(candidate)
      .is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
  }
  #[cfg(not(unix))]
  true
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn porcelain_v2_lines_yield_their_paths() {
    let cases = [
      (
        "1 .M N... 100644 100644 100644 aaa bbb src/lib.rs",
        "src/lib.rs",
      ),
      ("? target/new file.txt", "target/new file.txt"),
      ("! ignored.log", "ignored.log"),
      (
        "2 R. N... 100644 100644 100644 aaa bbb R100 new.rs\told.rs",
        "new.rs",
      ),
      (
        "u UU N... 100644 100644 100644 100644 aaa bbb ccc conflicted.rs",
        "conflicted.rs",
      ),
    ];
    for (line, want) in cases {
      assert_eq!(
        porcelain_v2_path(line).expect("a path"),
        want,
        "for {line:?}"
      );
    }
    assert_eq!(porcelain_v2_path("# branch.oid deadbeef"), None);
  }
}
