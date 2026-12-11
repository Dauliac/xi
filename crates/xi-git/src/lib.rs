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

mod verify;
pub use verify::{RootCheck, TrustRoots};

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
  /// Handed in explicitly by the caller: the bootstrap's obtained-from-
  /// the-store git (GS-005), whose path no environment names yet.
  Obtained,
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

/// What one changed path is doing (GS-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
  /// Content differs from `HEAD`.
  Modified,
  /// Deleted in the index or the worktree.
  Deleted,
  /// Renamed (or copied); `path` is the new name.
  Renamed,
  /// Not tracked at all.
  Untracked,
  /// Matched by an ignore rule.
  Ignored,
  /// An unmerged entry of an in-progress merge.
  Conflicted,
}

/// One changed path, classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
  /// The path, relative to the repository root.
  pub path:   String,
  /// What happened to it.
  pub kind:   ChangeKind,
  /// Whether the index already carries the change.
  pub staged: bool,
}

/// How [`Git::changes_with`] lists untracked files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UntrackedListing {
  /// Every untracked file individually (`-uall`).
  PerFile,
  /// Git's default: an untracked directory is one entry.
  Collapsed,
}

/// One tracked file of a commit, from [`Git::tracked_tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeFile {
  /// The entry's mode, as git spells it (`100644`, `100755`, `120000`).
  pub mode: String,
  /// The path, relative to the repository root.
  pub path: String,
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

  /// A git at an explicit path, outside the resolution order.
  ///
  /// For the one caller that cannot resolve: bootstrap, after obtaining
  /// a git from the store on a host where no rung answered (GS-005).
  /// Everything else resolves, so the fallback stays visible as
  /// [`Provenance::Obtained`] rather than masquerading as a rung.
  #[must_use]
  pub fn at(binary: impl Into<PathBuf>) -> Self {
    Self {
      binary:     binary.into(),
      provenance: Provenance::Obtained,
    }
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

  /// The sha `HEAD` resolves to.
  ///
  /// Strict, with the refusal's stderr carried: the adoption path must
  /// tell a clone that cannot answer (corrupt, no commits) from a path
  /// that is not a clone at all, and an `Option` erases exactly that.
  /// Callers for whom "no tip" is a plain absence `.ok()` it at the
  /// site, which keeps the distinction available rather than gone.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `repo` is not a repository or `HEAD` does
  /// not resolve to a commit.
  pub fn tip(&self, repo: &Path) -> Result<Sha, Error> {
    let output = self.run_in(repo, &["rev-parse", "HEAD"])?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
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
    let paths: Vec<PathRef> = self
      .changes(repo)?
      .into_iter()
      .map(|change| PathRef::worktree(change.path))
      .collect();
    Ok(if paths.is_empty() {
      WorktreeState::Clean
    } else {
      WorktreeState::Dirty(paths)
    })
  }

  /// Every path that differs from `HEAD`, classified, untracked files
  /// listed individually (`-uall`).
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `repo` is not a git worktree or the status
  /// read fails.
  pub fn changes(&self, repo: &Path) -> Result<Vec<Change>, Error> {
    self.changes_with(repo, UntrackedListing::PerFile)
  }

  /// [`Self::changes`], with the untracked listing chosen by the caller.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `repo` is not a git worktree or the status
  /// read fails.
  pub fn changes_with(
    &self,
    repo: &Path,
    untracked: UntrackedListing,
  ) -> Result<Vec<Change>, Error> {
    let args: &[&str] = match untracked {
      UntrackedListing::PerFile => &["status", "--porcelain=v2", "-uall"],
      UntrackedListing::Collapsed => &["status", "--porcelain=v2"],
    };
    let output = self.run_in(repo, args)?;
    Ok(
      String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(porcelain_v2_change)
        .collect(),
    )
  }

  /// Whether `repo` has the commit named by `rev`.
  ///
  /// Exit-code only, and every can't-tell is `false`: the caller's next
  /// question is always "do I know this ref", never "why not".
  #[must_use]
  pub fn has_commit(&self, repo: &Path, rev: &str) -> bool {
    self
      .run_in(repo, &["cat-file", "-e", &format!("{rev}^{{commit}}")])
      .is_ok()
  }

  /// Whether `ancestor` is an ancestor of `descendant` in `repo`.
  ///
  /// Exit-code only: `merge-base --is-ancestor` answers with its exit
  /// status, and a can't-tell (missing object, not a repository) is
  /// `false`, which callers resolve to their own "unknown" after asking
  /// both directions.
  #[must_use]
  pub fn is_ancestor(
    &self,
    repo: &Path,
    ancestor: &str,
    descendant: &str,
  ) -> bool {
    self
      .run_in(repo, &["merge-base", "--is-ancestor", ancestor, descendant])
      .is_ok()
  }

  /// The textual diff between two commits.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when either object is missing or the diff fails.
  pub fn diff_text(
    &self,
    repo: &Path,
    from: &str,
    to: &str,
  ) -> Result<String, Error> {
    let output = self.run_in(repo, &["diff", from, to])?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
  }

  /// Run `args` in `repo` and return stdout as text.
  ///
  /// THE ONE PASSTHROUGH, and it is a compromise this crate's own
  /// design argues against: every other method here is named for an
  /// intent, so a reader learns what xi asks of git by reading the
  /// surface rather than argv. This exists because
  /// `xi_core::sources::conflict`'s secret-redaction pass needs six
  /// git reads that no intent here names - a tree entry's mode, a
  /// blob at a commit, a file-name grep, a name-status listing, the
  /// commits touching one path, and a pathspec-restricted diff - and
  /// the alternative at merge time was to let that crate invoke git
  /// directly, which is exactly what GS-001 and the xtask seam gate
  /// forbid.
  ///
  /// What it still buys, and why it is not a hole: the binary is
  /// resolved one way, `GIT_TERMINAL_PROMPT` is off, and the
  /// `safe.directory` override applies, because this goes through
  /// [`Git::run_in`] like everything else. What it does not buy is
  /// the readable surface, so it should be replaced by six named
  /// verbs; that is bead xi-seam-verbs-for-redaction.
  ///
  /// # Errors
  ///
  /// The failing argv and git's stderr, as [`Error`].
  pub fn text_from_argv(
    &self,
    repo: &Path,
    args: &[&str],
  ) -> Result<String, Error> {
    let output = self.run_in(repo, args)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
  }

  /// Move `HEAD` to `sha`, keeping the index and the worktree.
  ///
  /// `--soft` by the sync spec: the operator keeps their index so they
  /// can inspect, amend, or commit a follow-up without another fetch.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the reset fails.
  pub fn soft_reset(&self, repo: &Path, sha: &str) -> Result<(), Error> {
    self.run_in(repo, &["reset", "--soft", sha])?;
    Ok(())
  }

  /// Whether `repo`'s stash has at least one entry.
  ///
  /// Tolerant: a failed read counts as "no stash", matching the one
  /// caller, which treats the stash as an extra dirtiness signal.
  #[must_use]
  pub fn has_stash(&self, repo: &Path) -> bool {
    self.run_in(repo, &["stash", "list"]).is_ok_and(|output| {
      !String::from_utf8_lossy(&output.stdout).trim().is_empty()
    })
  }

  /// The real `.git` location, following a worktree/submodule gitfile.
  #[must_use]
  pub fn absolute_git_dir(&self, repo: &Path) -> Option<PathBuf> {
    let output = self
      .run_in(repo, &["rev-parse", "--absolute-git-dir"])
      .ok()?;
    Some(PathBuf::from(
      String::from_utf8_lossy(&output.stdout).trim(),
    ))
  }

  /// Tracked and untracked paths that differ from `HEAD`, measured
  /// against the literal disk state. `None` when `repo` has no `HEAD`
  /// to diff against (an unborn branch) or the index build otherwise
  /// fails, so the caller can fall back to a plain status view.
  ///
  /// The question this answers is "would committing this disk content
  /// right now be a no-op against `HEAD`", which the real index cannot
  /// answer after a `reset --soft`: a fresh index is built from the
  /// working tree (`git add -A` against a throw-away `GIT_INDEX_FILE`,
  /// touching neither the real index nor the tree) and diffed against
  /// `HEAD`. The two rejected alternatives and why they fail are
  /// recorded on the call site this moved from
  /// (`xi-core`'s conflict module, bead xi-5ytq).
  ///
  /// The scratch index lives under `git_dir`, always the same
  /// filesystem as the index it stands in for, and never under the
  /// worktree where it could leak into the very comparison it makes.
  #[must_use]
  pub fn disk_delta_from_head(
    &self,
    repo: &Path,
    git_dir: &Path,
  ) -> Option<Vec<String>> {
    let scratch = ScratchIndex::new(git_dir);
    self.run_with_index(repo, &scratch.0, &["add", "-A"]).ok()?;
    let diff = self
      .run_with_index(repo, &scratch.0, &[
        "diff",
        "--cached",
        "--name-only",
        "HEAD",
      ])
      .ok()?;
    Some(
      String::from_utf8_lossy(&diff.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect(),
    )
  }

  /// The authoritative tracked-file set for a commit.
  ///
  /// `-z` records rather than newline separation: a path may
  /// legitimately contain a newline, and a file list that silently
  /// splits one entry into two would make a delete pass remove a file
  /// nobody asked it to.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `rev` is missing or the listing fails.
  pub fn tracked_tree(
    &self,
    repo: &Path,
    rev: &str,
  ) -> Result<Vec<TreeFile>, Error> {
    let output = self.run_in(repo, &["ls-tree", "-r", "-z", rev])?;
    Ok(parse_ls_tree(&String::from_utf8_lossy(&output.stdout)))
  }

  /// The branch `HEAD` names.
  ///
  /// Faithful to the site it replaces: a detached `HEAD` answers the
  /// literal string `HEAD`, which the agent envelope already reported,
  /// and changing that spelling is a schema change this port is not.
  #[must_use]
  pub fn current_branch(&self, repo: &Path) -> Option<String> {
    let output = self
      .run_in(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
      .ok()?;
    let branch = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!branch.is_empty()).then_some(branch)
  }

  /// The bytes of `path` as committed at `sha`.
  ///
  /// Strict: the one caller writes the blob to disk, and a read that
  /// silently yields nothing would turn a transient failure into a
  /// deleted file. Callers for whom absence is an answer `.ok()` it.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `sha` or `path` does not exist, or the read
  /// fails.
  pub fn read_at(
    &self,
    repo: &Path,
    sha: &str,
    path: &str,
  ) -> Result<Vec<u8>, Error> {
    let output = self.run_in(repo, &["show", &format!("{sha}:{path}")])?;
    Ok(output.stdout)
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

  /// Whether `repo`'s ignore rules match `path`.
  ///
  /// Exit-code only, and every can't-tell (not a repository, a failed
  /// spawn) is `false`: the caller flags "this path is git-ignored", and
  /// a condition that cannot be established is not flagged.
  #[must_use]
  pub fn ignores(&self, repo: &Path, path: &str) -> bool {
    self.run_in(repo, &["check-ignore", path]).is_ok()
  }

  /// Whether `path` is tracked in `repo`'s index.
  ///
  /// Exit-code only, same tolerance as [`Self::ignores`] and for the
  /// same reason.
  #[must_use]
  pub fn tracks(&self, repo: &Path, path: &str) -> bool {
    self
      .run_in(repo, &["ls-files", "--error-unmatch", path])
      .is_ok()
  }

  /// The same operations against an explicitly pinned repository.
  ///
  /// Pinning (`--git-dir`/`--work-tree` rather than `-C`) is for flows
  /// that must never let git's discovery walk out of `repo`: a
  /// half-built shadow whose `.git` does not exist yet sits under
  /// directories that may themselves be repositories, and discovery
  /// would silently operate on one of those.
  #[must_use]
  pub fn pinned<'g>(&'g self, repo: &Path) -> Pinned<'g> {
    Pinned {
      git:  self,
      repo: repo.to_path_buf(),
    }
  }

  /// Run git in `repo` and hand back its output on a zero exit.
  ///
  /// `GIT_TERMINAL_PROMPT=0` always: every ported site set it, because a
  /// daemon or a piped bootstrap has no terminal to answer a prompt on
  /// and a hang is the worst spelling of "authentication required".
  fn run_in(&self, repo: &Path, args: &[&str]) -> Result<Output, Error> {
    let output = Command::new(&self.binary)
      .env("GIT_TERMINAL_PROMPT", "0")
      // Scopes the trust override to this one invocation rather than a
      // global `git config --global --add safe.directory`. A
      // system-scope clone is intentionally root-owned (`0750
      // root:xi-status`) so an unprivileged caller cannot tamper with
      // what it fetches, and git then refuses to read it at all; these
      // reads are not the write access that ownership guards (bead
      // xi-8e2q).
      //
      // It lives HERE, at the seam, rather than at the one call site
      // that needed it: the fix arrived on `main` as a direct git
      // invocation in `sources::switch::git_head` while this branch
      // routed that same read through the seam, so merging the two had
      // to either drop the fix or breach the seam. Every seam call now
      // carries it, which is the answer the seam exists to give.
      .arg("-c")
      .arg(format!("safe.directory={}", repo.display()))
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

  /// Run git in `repo` against a scratch `GIT_INDEX_FILE`.
  fn run_with_index(
    &self,
    repo: &Path,
    index_file: &Path,
    args: &[&str],
  ) -> Result<Output, Error> {
    let output = Command::new(&self.binary)
      .env("GIT_TERMINAL_PROMPT", "0")
      .env("GIT_INDEX_FILE", index_file)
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

  /// Run git with no repository context at all, for the two operations
  /// (`init`, local seeding) whose target does not exist yet.
  fn run_bare(&self, about: &Path, args: &[&str]) -> Result<Output, Error> {
    let output = Command::new(&self.binary)
      .env("GIT_TERMINAL_PROMPT", "0")
      .args(args)
      .output()
      .map_err(|source| {
        Error {
          repo:   about.to_path_buf(),
          args:   args.join(" "),
          stderr: source.to_string(),
        }
      })?;
    if output.status.success() {
      Ok(output)
    } else {
      Err(Error {
        repo:   about.to_path_buf(),
        args:   args.join(" "),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
      })
    }
  }
}

/// A repository addressed by explicit `--git-dir` and `--work-tree`,
/// never by discovery (see [`Git::pinned`]).
#[derive(Debug)]
pub struct Pinned<'g> {
  git:  &'g Git,
  repo: PathBuf,
}

impl Pinned<'_> {
  /// Create an empty repository at the pinned path.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when `git init` refuses.
  pub fn init(&self) -> Result<(), Error> {
    let dest = self.repo.display().to_string();
    self
      .git
      .run_bare(&self.repo, &["init", "--quiet", "--", &dest])?;
    Ok(())
  }

  /// Seed the pinned path from a local clone, hardlinking objects.
  ///
  /// `--local` rather than `--shared`: after a promote deletes the old
  /// directory entry, hardlinked objects stay referenced, while an
  /// `objects/info/alternates` path would dangle. `--no-checkout`
  /// because the branch is forced afterwards anyway.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the clone refuses, e.g. a non-empty target.
  pub fn seed_from(&self, source: &Path) -> Result<(), Error> {
    let source = source.display().to_string();
    let dest = self.repo.display().to_string();
    self.git.run_bare(&self.repo, &[
      "clone",
      "--quiet",
      "--local",
      "--no-checkout",
      "--",
      &source,
      &dest,
    ])?;
    Ok(())
  }

  /// Point the existing `origin` at `url`.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when there is no `origin` to repoint.
  pub fn set_origin(&self, url: &str) -> Result<(), Error> {
    self.run(&["remote", "set-url", "origin", url])?;
    Ok(())
  }

  /// Add `url` as `origin`.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when an `origin` already exists.
  pub fn add_origin(&self, url: &str) -> Result<(), Error> {
    self.run(&["remote", "add", "origin", url])?;
    Ok(())
  }

  /// Fetch `branch` from `origin`, tags excluded.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the fetch fails; a missing remote branch
  /// carries git's stderr for the caller to rewrite into its own words.
  pub fn fetch_origin_branch(&self, branch: &str) -> Result<(), Error> {
    self.run(&["fetch", "--quiet", "--no-tags", "origin", branch])?;
    Ok(())
  }

  /// Point `branch` at `sha` and check it out, discarding local edits.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the checkout fails.
  pub fn force_branch_to(&self, branch: &str, sha: &str) -> Result<(), Error> {
    self.run(&["checkout", "--quiet", "--force", "-B", branch, sha])?;
    Ok(())
  }

  /// The sha `HEAD` resolves to.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the pinned path is not a repository or has
  /// no commit yet.
  pub fn tip(&self) -> Result<Sha, Error> {
    let output = self.run(&["rev-parse", "HEAD"])?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
  }

  /// Every path in the pinned repository's index.
  ///
  /// Pinned rather than discovered for the same reason the handle
  /// exists: a flake root that is not itself a repository must answer
  /// "no index", never an enclosing repository's index. `-z` records,
  /// because a tracked path may contain a newline.
  ///
  /// # Errors
  ///
  /// Returns [`Error`] when the pinned path has no readable index.
  pub fn tracked_paths(&self) -> Result<Vec<String>, Error> {
    let output = self.run(&["ls-files", "-z"])?;
    Ok(
      String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect(),
    )
  }

  fn run(&self, args: &[&str]) -> Result<Output, Error> {
    let output = Command::new(&self.git.binary)
      .env("GIT_TERMINAL_PROMPT", "0")
      // See `Git::run_in` for why the trust override is scoped per
      // invocation and why it belongs at the seam.
      .arg("-c")
      .arg(format!("safe.directory={}", self.repo.display()))
      .arg("--git-dir")
      .arg(self.repo.join(".git"))
      .arg("--work-tree")
      .arg(&self.repo)
      .args(args)
      .output()
      .map_err(|source| {
        Error {
          repo:   self.repo.clone(),
          args:   args.join(" "),
          stderr: source.to_string(),
        }
      })?;
    if output.status.success() {
      Ok(output)
    } else {
      Err(Error {
        repo:   self.repo.clone(),
        args:   args.join(" "),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
      })
    }
  }
}

/// A throw-away `GIT_INDEX_FILE`, removed when dropped.
///
/// Best-effort cleanup: a leaked scratch file next to a real index is
/// litter, not a correctness problem, so a failed removal is ignored.
struct ScratchIndex(PathBuf);

impl ScratchIndex {
  fn new(git_dir: &Path) -> Self {
    let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(0, |elapsed| elapsed.as_nanos());
    Self(git_dir.join(format!(
      "xi-dirty-check-index-{}-{nanos}",
      std::process::id()
    )))
  }
}

impl Drop for ScratchIndex {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.0);
  }
}

/// Parse `git ls-tree -r -z` records: `<mode> <type> <sha>\t<path>\0`.
fn parse_ls_tree(raw: &str) -> Vec<TreeFile> {
  raw
    .split('\0')
    .filter(|record| !record.is_empty())
    .filter_map(|record| {
      let (meta, path) = record.split_once('\t')?;
      let mode = meta.split_whitespace().next()?;
      Some(TreeFile {
        mode: mode.to_owned(),
        path: path.to_owned(),
      })
    })
    .collect()
}

/// The [`Change`] a `--porcelain=v2` status line describes, if any.
///
/// Format pins, from `git-status(1)`: ordinary changes (`1`) and
/// unmerged entries (`u`) carry the path as everything after the eighth
/// and tenth space-separated field respectively; renames (`2`) put the
/// NEW path first with the original after a tab; untracked (`?`) and
/// ignored (`!`) are prefix-plus-path. Headers (`#`) name no path. The
/// `XY` pair is the line's second field; `staged` is "the index side is
/// neither untouched nor untracked", exactly the classification the
/// agent's porcelain-v1 parse applied before this seam existed.
fn porcelain_v2_change(line: &str) -> Option<Change> {
  let (prefix, rest) = line.split_once(' ')?;
  let after = |fields: usize| {
    let mut remainder = rest;
    for _ in 0..fields {
      remainder = remainder.split_once(' ')?.1;
    }
    Some(remainder.to_owned())
  };
  let staged = || {
    let index_side = rest.as_bytes().first().copied();
    index_side.is_some_and(|x| x != b'.' && x != b' ' && x != b'?')
  };
  match prefix {
    "1" => {
      Some(Change {
        path:   after(7)?,
        kind:   if rest.split(' ').next()?.contains('D') {
          ChangeKind::Deleted
        } else {
          ChangeKind::Modified
        },
        staged: staged(),
      })
    },
    "2" => {
      let path = after(8)?;
      Some(Change {
        path:   path.split('\t').next().unwrap_or(&path).to_owned(),
        kind:   ChangeKind::Renamed,
        staged: staged(),
      })
    },
    "u" => {
      Some(Change {
        path:   after(9)?,
        kind:   ChangeKind::Conflicted,
        staged: false,
      })
    },
    "?" => {
      Some(Change {
        path:   rest.to_owned(),
        kind:   ChangeKind::Untracked,
        staged: false,
      })
    },
    "!" => {
      Some(Change {
        path:   rest.to_owned(),
        kind:   ChangeKind::Ignored,
        staged: false,
      })
    },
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
  fn porcelain_v2_lines_yield_their_classified_changes() {
    let cases = [
      (
        "1 .M N... 100644 100644 100644 aaa bbb src/lib.rs",
        ("src/lib.rs", ChangeKind::Modified, false),
      ),
      (
        "1 D. N... 100644 100644 000000 aaa bbb gone.rs",
        ("gone.rs", ChangeKind::Deleted, true),
      ),
      (
        "? target/new file.txt",
        ("target/new file.txt", ChangeKind::Untracked, false),
      ),
      ("! ignored.log", ("ignored.log", ChangeKind::Ignored, false)),
      (
        "2 R. N... 100644 100644 100644 aaa bbb R100 new.rs\told.rs",
        ("new.rs", ChangeKind::Renamed, true),
      ),
      (
        "u UU N... 100644 100644 100644 100644 aaa bbb ccc conflicted.rs",
        ("conflicted.rs", ChangeKind::Conflicted, false),
      ),
    ];
    for (line, (path, kind, staged)) in cases {
      let change = porcelain_v2_change(line).expect("a change");
      assert_eq!(change.path, path, "for {line:?}");
      assert_eq!(change.kind, kind, "for {line:?}");
      assert_eq!(change.staged, staged, "for {line:?}");
    }
    assert_eq!(porcelain_v2_change("# branch.oid deadbeef"), None);
  }

  #[test]
  fn ls_tree_records_carry_mode_and_path() {
    let raw = "100644 blob aaa\tflake.nix\0100755 blob \
               bbb\tscripts/run.sh\0120000 blob ccc\tlink\0";
    let files = parse_ls_tree(raw);
    assert_eq!(files.len(), 3);
    assert_eq!(files[0].path, "flake.nix");
    assert_eq!(files[0].mode, "100644");
    assert_eq!(files[1].mode, "100755");
    assert_eq!(files[2].mode, "120000");
  }

  #[test]
  fn a_path_with_a_newline_survives_the_nul_split() {
    let raw = "100644 blob aaa\tweird\nname.nix\0";
    assert_eq!(parse_ls_tree(raw)[0].path, "weird\nname.nix");
  }
}
