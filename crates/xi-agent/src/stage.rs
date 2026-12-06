use std::{
  path::{Path, PathBuf},
  time::Instant,
};

use color_eyre::eyre::Result;
use xi_core::sink::Sink;
use xi_git::{Change, ChangeKind, Git};

use crate::{
  args::StageArgs,
  schema::{
    Diagnostic,
    Envelope,
    FlakeReference,
    GitStatus,
    StageEntry,
    StagePayload,
    elapsed_ms,
    emit,
  },
};

pub const CMD: &str = "stage";

/// Emit the stage envelope onto the sink's out stream.
///
/// # Errors
///
/// Returns an error only when the envelope cannot be serialised.
pub fn run(_args: &StageArgs, sink: &Sink) -> Result<()> {
  let start = Instant::now();
  let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
  match collect_at(&cwd) {
    Ok(payload) => emit(sink, &Envelope::ok(CMD, payload, elapsed_ms(start)))?,
    Err(diag) => {
      let payload = StagePayload {
        entries: Vec::new(),
        clean:   true,
      };
      emit(
        sink,
        &Envelope::partial(CMD, payload, elapsed_ms(start), vec![diag]),
      )?;
    },
  }
  Ok(())
}

/// Snapshot the working tree from the current directory.
///
/// # Errors
///
/// Returns a `Diagnostic` when `git status` cannot be spawned or exits
/// non-zero.
pub fn collect() -> Result<StagePayload, Diagnostic> {
  let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
  collect_at(&cwd)
}

/// Same as `collect` but with an explicit workspace root. Kept public
/// so contract tests can drive it against a fixture git repo.
///
/// # Errors
///
/// Returns a `Diagnostic` when `git status` cannot be spawned or exits
/// non-zero for `cwd`.
pub fn collect_at(cwd: &Path) -> Result<StagePayload, Diagnostic> {
  let git = Git::resolve().ok_or_else(|| {
    Diagnostic::new(
      "git.spawn-failed",
      "no git binary could be resolved (XI_GIT_BIN, XI_TOOL_PATH, PATH)",
    )
    .with_source("git")
  })?;
  let changes = git.changes(cwd).map_err(|e| {
    Diagnostic::new("git.status-failed", e.stderr).with_source("git")
  })?;

  let mut entries: Vec<StageEntry> = changes
    .into_iter()
    .map(|change| {
      let (git_status, staged) = classify(&change);
      let path = PathBuf::from(&change.path);
      let referenced_by = flake_references_for(cwd, &path);
      StageEntry {
        path,
        git_status,
        staged,
        referenced_by,
      }
    })
    .collect();

  entries.sort_by(|a, b| a.path.cmp(&b.path));
  let clean = entries.is_empty();
  Ok(StagePayload { entries, clean })
}

/// The agent-schema spelling of one seam change.
///
/// A conflicted entry keeps the porcelain-v1 era classification
/// (modified, staged) so the envelope's shape does not shift under
/// consumers that learned it from the replaced parse.
const fn classify(change: &Change) -> (GitStatus, bool) {
  match change.kind {
    ChangeKind::Untracked => (GitStatus::Untracked, false),
    ChangeKind::Ignored => (GitStatus::Ignored, false),
    ChangeKind::Deleted => (GitStatus::Deleted, change.staged),
    ChangeKind::Renamed => (GitStatus::Renamed, change.staged),
    ChangeKind::Modified => (GitStatus::Modified, change.staged),
    ChangeKind::Conflicted => (GitStatus::Modified, true),
  }
}

/// Best-effort scan: report `flake.nix` as a referrer when it mentions
/// this path literally. Cheap and deterministic; not a full evaluator.
fn flake_references_for(cwd: &Path, path: &Path) -> Vec<FlakeReference> {
  let flake = cwd.join("flake.nix");
  let Ok(contents) = std::fs::read_to_string(&flake) else {
    return Vec::new();
  };
  let target = path.to_string_lossy();
  if contents.contains(target.as_ref()) {
    vec![FlakeReference {
      from: PathBuf::from("flake.nix"),
      attr: None,
    }]
  } else {
    Vec::new()
  }
}
