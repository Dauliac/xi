use std::{
  fs,
  io::Write as _,
  os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
  path::{Path, PathBuf},
  process::Stdio,
  sync::mpsc,
  time::{Duration, Instant, UNIX_EPOCH},
};

use color_eyre::{Result, eyre::Context};
use nix_command::find_real_nix_binary;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};
use xi_view::{
  Block,
  Note,
  Outcome,
  Plain,
  Remedy,
  Renderer as _,
  Report,
  RowState,
  StatusList,
  StatusRow,
  View,
  ViewName,
};

use crate::{
  args::{CacheArgs, CacheCredentials, CacheTarget},
  sources::credentials::{REDACTED, Secret},
};

/// The one spelling of the advice for a queued cache push.
///
/// A tuple rather than two consts because the two halves are one
/// decision: `Remedies::push` deduplicates on the COMMAND alone, so a
/// second `what` for the same command is dropped WITHOUT A WORD. Two
/// sentences for one command is a silent coin-toss over which advice an
/// operator reads, decided by push order rather than by anybody.
///
/// There were four spellings before bead `xi-irwf`:
///
/// * here, and `xi_develop::status`, byte-identical already
/// * `crates/xi/src/cache/mod.rs`, which wrote `Run xi cache retry to flush the
///   queue` as a RAW SINK LINE - not a `Remedy` at all, so the deduplication
///   could not even see it to drop it, and no test could notice it drifting
///   from the other three
/// * `crates/xi-view/tests/bdd_corpus_fixtures.rs`, a third wording
///
/// The fixture is deliberately NOT brought in line and is not a defect:
/// `xi-view` is the facade, so it cannot depend on this crate, and a
/// fixture is an INPUT to a renderer test rather than a surface an
/// operator reads. What that test asserts is that the remedy renders
/// once, which is true of any wording.
pub const RETRY_REMEDY: (&str, &str) =
  ("xi cache retry", "flush the queued cache pushes");

/// Default bound on concurrent `nix copy` child processes a single push
/// cycle (current build + queue drain) may run at once.
///
/// `[cache] max_parallel_jobs`, `--max-parallel-jobs`, and
/// `XI_CACHE_MAX_PARALLEL_JOBS` all override this; CLI > env > toml >
/// this default, same ladder as the rest of xi.
#[must_use]
pub fn default_max_parallel_jobs() -> usize {
  std::thread::available_parallelism()
    .map_or(8, std::num::NonZero::get)
    .min(8)
}

/// Resolve `max_parallel_jobs` from CLI > env > toml > default.
#[must_use]
pub fn resolve_max_parallel_jobs(
  cli: Option<usize>,
  toml: Option<usize>,
) -> usize {
  cli
    .or_else(|| {
      std::env::var("XI_CACHE_MAX_PARALLEL_JOBS")
        .ok()
        .and_then(|v| v.parse().ok())
    })
    .or(toml)
    .unwrap_or_else(default_max_parallel_jobs)
    .max(1)
}

/// Notification written by background cache push processes.
#[derive(Debug, Serialize, Deserialize)]
pub struct CacheNotification {
  pub success:      bool,
  pub label:        String,
  #[serde(default)]
  pub stderr:       String,
  #[serde(default)]
  pub store_path:   String,
  #[serde(default)]
  pub push_url:     Option<String>,
  #[serde(default)]
  pub signing_key:  Option<String>,
  #[serde(default)]
  pub push_command: Vec<String>,
}

/// Outcome of pushing to one target, as part of a [`PushResult`].
#[derive(Debug)]
pub struct TargetOutcome {
  pub name:     String,
  pub required: bool,
  pub error:    Option<color_eyre::eyre::Report>,
}

/// Aggregate outcome of a [`push_to_cache`] call, across every resolved
/// target.
#[must_use]
#[derive(Debug, Default)]
pub struct PushResult {
  pub outcomes: Vec<TargetOutcome>,
}

impl PushResult {
  /// Whether any `required = true` target failed  -  the signal
  /// `xi ... switch` uses to decide its own exit code.
  #[must_use]
  pub fn required_failed(&self) -> bool {
    self
      .outcomes
      .iter()
      .any(|o| o.required && o.error.is_some())
  }

  /// Names of every `required = true` target that failed, for the error
  /// message [`enforce_required`] raises.
  fn failed_required_names(&self) -> Vec<&str> {
    self
      .outcomes
      .iter()
      .filter(|o| o.required && o.error.is_some())
      .map(|o| o.name.as_str())
      .collect()
  }
}

/// Turn a [`push_to_cache`] result into an error when a `required = true`
/// target failed, so the calling `xi ... switch` exits non-zero
/// (SC-BC-011). A non-required target's failure never reaches here  -
/// it only queues for retry.
///
/// # Errors
/// Returns an error naming every failed required target.
pub fn enforce_required(result: &PushResult) -> Result<()> {
  let failed = result.failed_required_names();
  if failed.is_empty() {
    Ok(())
  } else {
    color_eyre::eyre::bail!(
      "required cache target(s) failed to push: {}",
      failed.join(", ")
    )
  }
}

/// Push a built store path to all configured binary caches.
///
/// Drains the persistent retry queue first (previously-failed pushes),
/// then pushes the current build's output, both over one bounded
/// thread pool (`max_parallel_jobs`). Push is best-effort: failures emit
/// a warning but do not block the calling operation unless the failing
/// target is `required = true` -- see [`PushResult::required_failed`].
pub fn push_to_cache(cache: &CacheArgs, out_path: &Path) -> PushResult {
  let targets = cache.resolve_targets();
  if targets.is_empty() {
    return PushResult::default();
  }

  if cache.async_push {
    // A `push_url_file` target's decrypted URL must stay inside a
    // single scoped child-process env var (see that field's own doc
    // comment) - the daemon-socket and detached-shell dispatch paths
    // `push_to_cache_async` uses below would otherwise have to carry
    // it as a socket message or a spawned command line instead.
    // Route exactly those targets through the ordinary synchronous
    // path regardless of `async_push`; everything else still goes
    // async.
    let (sync_only, async_eligible): (Vec<_>, Vec<_>) = targets
      .into_iter()
      .partition(|t| t.push_url.is_none() && t.push_url_file.is_some());

    if !async_eligible.is_empty() {
      push_to_cache_async(&async_eligible, out_path);
    }
    return if sync_only.is_empty() {
      PushResult::default()
    } else {
      push_to_cache_sync(&sync_only, cache, out_path)
    };
  }

  push_to_cache_sync(&targets, cache, out_path)
}

/// The synchronous half of [`push_to_cache`]: drain the retry queue,
/// then push `targets` over one bounded thread pool.
fn push_to_cache_sync(
  targets: &[CacheTarget],
  cache: &CacheArgs,
  out_path: &Path,
) -> PushResult {
  let max_parallel_jobs =
    resolve_max_parallel_jobs(cache.max_parallel_jobs, None);
  let queue_config = crate::cache_queue::QueueConfig::default();

  let drained = crate::cache_queue::drain_bounded(
    &push_single_target,
    &queue_config,
    max_parallel_jobs,
  );
  if drained.succeeded > 0 {
    info!(
      "[cache] drained {} previously-queued push(es)",
      drained.succeeded
    );
  }

  let out_path_str = out_path.to_str().unwrap_or_default();
  let outcomes = run_bounded(targets, max_parallel_jobs, |target| {
    let result = push_single_target(target, out_path);
    if let Err(ref e) = result {
      warn!("[cache] push to '{}' failed (non-fatal): {e}", target.name);
      crate::cache_queue::enqueue(
        out_path_str,
        target,
        &format!("{e}"),
        &queue_config,
      );
      // A `tracing` line, not operator output: it goes wherever the
      // subscriber sends it, and the `Remedy` on the drain report is what
      // an operator actually reads. The advice is dropped from here rather
      // than restated, because a third spelling of one remedy is how the
      // other two came to disagree. See `drain_notification`.
      warn!("[cache] queued for retry");
    }
    TargetOutcome {
      name:     target.name.clone(),
      required: target.required,
      error:    result.err(),
    }
  });

  PushResult { outcomes }
}

/// Run `f` over every item in `items` using a bounded thread pool of at
/// most `max_parallel_jobs` concurrent workers, returning results in
/// the input order.
///
/// Each push is an independent `nix copy` subprocess; one target
/// blocking/timing out must not delay the others (SC-BC-007).
pub(crate) fn run_bounded<T, F, R>(
  items: &[T],
  max_parallel_jobs: usize,
  f: F,
) -> Vec<R>
where
  T: Sync,
  R: Send,
  F: Fn(&T) -> R + Sync,
{
  if items.is_empty() {
    return Vec::new();
  }
  let workers = max_parallel_jobs.min(items.len()).max(1);
  if workers <= 1 {
    return items.iter().map(f).collect();
  }

  let (tx, rx) = mpsc::channel();
  let next = std::sync::atomic::AtomicUsize::new(0);
  std::thread::scope(|scope| {
    for _ in 0..workers {
      let tx = tx.clone();
      let next = &next;
      let f = &f;
      scope.spawn(move || {
        loop {
          let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
          if i >= items.len() {
            break;
          }
          let result = f(&items[i]);
          if tx.send((i, result)).is_err() {
            break;
          }
        }
      });
    }
    drop(tx);

    let mut indexed: Vec<(usize, R)> = rx.into_iter().collect();
    indexed.sort_by_key(|(i, _)| *i);
    indexed.into_iter().map(|(_, r)| r).collect()
  })
}

/// Push a store path to a single cache target.
///
/// This is the shared push logic used by both sync push and queue drain.
///
/// # Errors
/// Returns an error if the push fails.
pub fn push_single_target(target: &CacheTarget, out_path: &Path) -> Result<()> {
  if !target.push_command.is_empty() {
    push_via_command(&target.name, &target.push_command, out_path)
  } else if let Some(url) = target.effective_push_url() {
    push_via_nix_copy(target, &url, out_path)
  } else if let Some(path) = &target.push_url_file {
    let url = Secret::from_file(Path::new(path))?;
    url.with_secret(|url| push_via_nix_copy(target, url, out_path))
  } else {
    Ok(())
  }
}

/// Check whether cache push is configured (via args or env).
#[must_use]
pub fn is_push_configured(cache: &CacheArgs) -> bool {
  !cache.resolve_targets().is_empty()
}

/// Push to all caches asynchronously via the xi daemon (if running) or a
/// detached background process as fallback.
fn push_to_cache_async(targets: &[CacheTarget], out_path: &Path) {
  let Some(out_path_str) = out_path.to_str() else {
    warn!("[cache] push skipped: path contains invalid UTF-8");
    return;
  };

  // Try daemon first (fire-and-forget via Unix socket)
  let socket_path = daemon_socket_path();
  if socket_path.exists() {
    for target in targets {
      match send_daemon_cache_push(&socket_path, out_path_str, &target.name) {
        Ok(true) => {
          info!("[cache] push '{}' delegated to daemon", target.name);
          continue;
        },
        Ok(false) => {
          warn!(
            "[cache] daemon rejected push for '{}', falling back",
            target.name
          );
        },
        Err(e) => {
          debug!(
            "[cache] daemon not available ({e}), falling back to detached \
             process"
          );
        },
      }
      // Fallback for this target
      match spawn_detached_push(target, out_path) {
        Ok(pid) => {
          info!(
            "[cache] push '{}' running in background (pid {pid})",
            target.name
          );
        },
        Err(e) => warn!("[cache] push '{}' failed to spawn: {e}", target.name),
      }
    }
    return;
  }

  // Fallback: detached process for each target
  for target in targets {
    match spawn_detached_push(target, out_path) {
      Ok(pid) => {
        info!(
          "[cache] push '{}' running in background (pid {pid})",
          target.name
        );
      },
      Err(e) => warn!("[cache] push '{}' failed to spawn: {e}", target.name),
    }
  }
}

/// Resolve the daemon socket path (best-effort).
fn daemon_socket_path() -> std::path::PathBuf {
  let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
    .ok()
    .unwrap_or_else(|| format!("/run/user/{}", nix::unistd::getuid()));
  std::path::PathBuf::from(runtime_dir)
    .join("xi-develop")
    .join("daemon.sock")
}

/// Send a cache push request to the xi daemon over Unix socket.
fn send_daemon_cache_push(
  socket_path: &Path,
  store_path: &str,
  target: &str,
) -> Result<bool> {
  use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
  };

  let mut stream = UnixStream::connect(socket_path)?;
  stream.set_read_timeout(Some(Duration::from_secs(5)))?;
  stream.set_write_timeout(Some(Duration::from_secs(5)))?;

  let request = serde_json::json!({
    "type": "CachePush",
    "store_path": store_path,
    "target": target,
  });

  let payload = serde_json::to_vec(&request)?;
  #[allow(clippy::cast_possible_truncation)]
  let len = (payload.len() as u32).to_le_bytes();
  stream.write_all(&len)?;
  stream.write_all(&payload)?;
  stream.flush()?;

  let mut len_buf = [0u8; 4];
  stream.read_exact(&mut len_buf)?;
  let resp_len = u32::from_le_bytes(len_buf) as usize;

  let mut resp_buf = vec![0u8; resp_len];
  stream.read_exact(&mut resp_buf)?;

  let resp: serde_json::Value = serde_json::from_slice(&resp_buf)?;
  Ok(
    resp
      .get("accepted")
      .and_then(serde_json::Value::as_bool)
      .unwrap_or(false),
  )
}

/// Resolve the cache push notification directory.
fn notification_dir() -> std::path::PathBuf {
  let state_home = std::env::var("XDG_STATE_HOME").unwrap_or_else(|_| {
    std::env::var("HOME")
      .map_or_else(|_| "/tmp".to_string(), |h| format!("{h}/.local/state"))
  });
  std::path::PathBuf::from(state_home).join("xi/cache")
}

/// What one notification file said, once it was read and removed.
///
/// An enum and not a `{ label, success, legacy_text }` record, because
/// the two cases share no field: legacy text carries neither a target
/// nor an outcome, and a record of three optional fields can spell "a
/// successful push with no label", which no file on disk ever is.
///
/// `stderr`, `store_path`, `push_url`, `signing_key` and `push_command`
/// are deliberately absent. They are what the retry queue needs, not
/// what an operator reads, so they stay inside [`drain_outcomes`] and
/// [`drain_view`] can be exercised from a literal vector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DrainOutcome {
  /// A push that reported an outcome for a named target.
  Settled {
    /// The target, as the background process recorded it.
    label:   String,
    /// Whether that push settled ok.
    success: bool,
  },
  /// Raw text from a background process old enough to predate the JSON
  /// notification.
  Legacy(String),
}

/// Read and consume the notification files an earlier session left
/// behind, enqueueing every failed push for retry.
///
/// The impure half: `read_dir`, `read_to_string`, `remove_file`, and the
/// side effect on the process-wide queue. Everything it learns is in the
/// return value, so the half that draws has nothing left to look up.
///
/// An empty vector covers all three of "no notification directory",
/// "no notification files" and "every file was empty or unreadable".
/// They differ in nothing a reader would be shown.
fn drain_outcomes() -> Vec<DrainOutcome> {
  let Ok(dir) = std::fs::read_dir(notification_dir()) else {
    return Vec::new();
  };

  // One notification file per target.
  let entries: Vec<_> = dir
    .filter_map(std::result::Result::ok)
    .filter(|e| {
      e.file_name()
        .to_str()
        .is_some_and(|n| n.starts_with("notification"))
    })
    .collect();

  let queue_config = crate::cache_queue::QueueConfig::default();
  let mut outcomes = Vec::new();
  for entry in &entries {
    let content = match std::fs::read_to_string(entry.path()) {
      Ok(c) if !c.is_empty() => c,
      _ => continue,
    };
    let _ = std::fs::remove_file(entry.path());

    let Ok(notif) = serde_json::from_str::<CacheNotification>(&content) else {
      // Legacy: raw text from a background process old enough to predate
      // the JSON notification. It carries neither a target nor an
      // outcome, so it cannot be a row.
      //
      // Redacted here rather than where it is drawn, so that no
      // `DrainOutcome` carries a secret at all: `drain_view` renders this
      // text as a `Note` at default verbosity, the same exposure as the
      // sibling branch's `stderr` below.
      outcomes.push(DrainOutcome::Legacy(redact_store_urls(
        content.trim(),
        None,
      )));
      continue;
    };

    if !notif.success {
      if !notif.stderr.is_empty() {
        debug!(
          "[cache] push stderr for {}: {}",
          notif.label,
          redact_store_urls(&notif.stderr, None)
        );
      }
      // Enqueue for retry so async failures aren't silently lost.
      if !notif.store_path.is_empty() {
        let target = CacheTarget {
          name: notif.label.clone(),
          push_url: notif.push_url.clone(),
          signing_key: notif.signing_key.clone(),
          push_command: notif.push_command.clone(),
          ..Default::default()
        };
        crate::cache_queue::enqueue(
          &notif.store_path,
          &target,
          &notif.stderr,
          &queue_config,
        );
      }
    }

    outcomes.push(DrainOutcome::Settled {
      label:   notif.label,
      success: notif.success,
    });
  }

  outcomes
}

/// Draw what was drained.
///
/// Pure: same slice in, same view out, with no directory on disk, no
/// queue touched and no terminal attached. `None` when nothing was
/// drained, because a report with no finding in it is a surface that
/// says "we looked" to an operator who did not ask.
///
/// # What this is a view model of
///
/// One line per target, each saying whether that target's push settled
/// ok or failed. That is a [`StatusRow`]: a named row of work carrying
/// its state. The two sites this replaces wrote
/// `style::labeled_status(Icon::Success|Icon::Error, "cache", msg)`,
/// which renders `"{glyph} [cache] {msg}"` - a glyph chosen as ink at
/// the call site, plus the bracketed label section 8.1 removed from
/// `xi show`. `"cache"` was a constant at both sites, so it was neither
/// a [`Subject`](xi_view::Subject) nor arbitrary text: it names the row,
/// and [`StatusRow`] has a field for exactly that. Nothing here needed a
/// delimited-label row invented for it, which is the one shape the
/// facade still has no answer to.
///
/// The advice moves out of the sentence and into a [`Remedy`], once for
/// the whole drain rather than once per failing target. Before this,
/// eight failing targets printed "run xi cache retry to flush" eight
/// times, each copy welded to its own finding by a hand-typed
/// `glyph::ASIDE` that no renderer could tell from the message.
///
/// It appears exactly once because it is pushed exactly once, under a
/// single `any_failed` guard. [`Remedies`](xi_view::Remedies) does also
/// deduplicate by command, but that path never fires from here, and
/// saying it did would be claiming a guarantee the construction already
/// provides. Where the deduplication matters is across report-building
/// sites: it is why this remedy's sentence must match
/// `xi_develop::status`'s to the byte, since the first command pushed
/// wins and the loser's wording is dropped without a word.
///
/// # What was deleted
///
/// A `glyph::RULE.repeat(2)` banner reading `"previous session"`, drawn
/// by hand around the lines. No gate counts it, and it is the same
/// defect as the glyphs above: a rule and a heading decided at a call
/// site. [`Block`] has no heading variant, and a [`Report`] carries one
/// subject while a drain can hold several targets, so that framing has
/// no slot in the facade, and inventing one here is what the rule
/// forbids. The sentence survives as a trailing [`Note`], which is where
/// prose about a report belongs.
fn drain_view(outcomes: &[DrainOutcome]) -> Option<View> {
  if outcomes.is_empty() {
    return None;
  }

  let rows: Vec<StatusRow> = outcomes
    .iter()
    .filter_map(|outcome| {
      match *outcome {
        DrainOutcome::Settled { ref label, success } => {
          let (state, what) = if success {
            (RowState::Settled(Outcome::Ok), "push complete")
          } else {
            (RowState::Settled(Outcome::Fail), "push failed")
          };
          Some(
            StatusRow::new("cache", state)
              .with_note(format!("{what} ({label})")),
          )
        },
        DrainOutcome::Legacy(_) => None,
      }
    })
    .collect();

  // The block is guarded rather than unconditional: an empty
  // `StatusList` still renders its own header, which reads as "rows were
  // looked for and none settled". Here it would mean only that every
  // file on disk was legacy text.
  let mut report = Report::new();
  if !rows.is_empty() {
    report = report.with(Block::StatusList(StatusList::all(rows)));
  }

  for outcome in outcomes {
    // Legacy text used to be pushed into the same line list as the two
    // statuses, which put it in a column that implied it had a severity
    // nobody had measured. It is prose about the drain, which is what a
    // `Note` is.
    if let DrainOutcome::Legacy(text) = outcome {
      report = report.noting(Note::new(Outcome::Info, text.clone()));
    }
  }

  report = report.noting(Note::new(
    Outcome::Info,
    "these pushes were started by an earlier session",
  ));

  let any_failed = outcomes.iter().any(|outcome| {
    matches!(*outcome, DrainOutcome::Settled { success: false, .. })
  });
  if any_failed {
    // Once for the whole drain, under the guard, rather than once per
    // failing target. A loop over the failures renders identically -
    // `Remedies::push` would collapse the copies - but it would be the
    // defect this port removed, kept alive and merely hidden by a
    // property of the container.
    //
    // The wording matches `xi_develop::status`'s to the byte, and that
    // is load-bearing rather than tidy: that deduplication keys on the
    // COMMAND alone, so if a report ever carries both this remedy and
    // that one, the first pushed wins and the other sentence is dropped
    // without a word. Two sentences for one command is a silent
    // coin-toss over which advice an operator reads.
    report = report.remedying(Remedy::always(RETRY_REMEDY.0, RETRY_REMEDY.1));
  }

  // `StatusReport` and not `CachePushTty`: the view name states a
  // surface, and this function cannot see one. It is reached before the
  // command has a renderer, which is the same reason `Plain::bare()` is
  // in the caller, and it is what `sources::status_view` and `xi cache`'s
  // own `say` already name for a record of state.
  Some(View::report(ViewName::StatusReport, report))
}

/// Read and consume the cache push notifications an earlier session left
/// behind (if any), rendered for the operator.
///
/// Failed async pushes are automatically enqueued for retry.
///
/// # Why it is three functions
///
/// This surface changed with no test on it, and none could be written:
/// the rows, the notes and the single remedy were only reachable through
/// a directory of files and a side effect on the process-wide queue
/// (bd:xi-woqp). The split is the shape `xi-develop`'s
/// `status::observe`/`status::view` and `xi cache doctor`'s `observe`
/// already use: `drain_outcomes` does the filesystem and the
/// enqueueing, `drain_view` draws and is exercised from a literal
/// vector, and this function is the seam that joins them.
///
/// # Why `Plain::bare()`, and why still a `String`
///
/// Because no `&dyn Renderer` reaches this function yet. Its one caller,
/// `crates/xi/src/lib.rs`, writes the returned string with `sink.line`
/// before a renderer has been chosen for the command, and that file is in
/// another crate. This is the documented intermediate of bead xi-dqc4,
/// the same one `xi-flake`'s `locate::say` and `xi-develop`'s
/// `status::report` stand on, and it costs no ink today: the signature
/// becomes `-> Option<View>` and the rendering moves to the composition
/// root the moment that renderer is threaded down. `drain_view` is
/// already that function, so the move is deleting this one's body.
///
/// The old doc promised "a rendered, colored string". That had been false
/// since task 14.2 turned every styling function into an identity, so it
/// is gone too.
#[must_use]
pub fn drain_notification() -> Option<String> {
  let view = drain_view(&drain_outcomes())?;

  // `trim_end` because a renderer writes whole lines while `sink.line`
  // adds its own terminator, so the caller's single write would
  // otherwise end in a blank line. It goes away with the `String`: a
  // `View` return hands the root the model and nobody trims anything.
  Some(Plain::bare().render_to_string(&view).trim_end().to_owned())
}

/// Spawn a detached push command that writes a notification on completion.
fn spawn_detached_push(target: &CacheTarget, out_path: &Path) -> Result<u32> {
  use std::process::Command;

  let out_path_str = out_path
    .to_str()
    .ok_or_else(|| color_eyre::eyre::eyre!("Path contains invalid UTF-8"))?;

  let notif_dir = notification_dir();
  // Use a target-specific notification file to avoid clobbering
  let safe_name: String = target
    .name
    .chars()
    .map(|c| {
      if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
        c
      } else {
        '_'
      }
    })
    .collect();
  let notif_path = notif_dir.join(format!("notification-{safe_name}"));

  let push_cmd_str = if !target.push_command.is_empty() {
    let escaped: Vec<String> = target
      .push_command
      .iter()
      .chain(std::iter::once(&out_path_str.to_string()))
      .map(|a| shell_escape(a))
      .collect();
    escaped.join(" ")
  } else if let Some(ref url) = target.push_url {
    let optimized_url = optimize_store_uri(url);

    let sign_part =
      target.signing_key.as_ref().map_or_else(String::new, |key| {
        format!(
          "nix store sign --recursive --key-file {} {} 2>/dev/null; ",
          shell_escape(key),
          shell_escape(out_path_str),
        )
      });

    format!(
      "{sign_part}AWS_REQUEST_CHECKSUM_CALCULATION=WHEN_REQUIRED nix copy \
       --to {} --quiet --quiet {}",
      shell_escape(&optimized_url),
      shell_escape(out_path_str),
    )
  } else {
    return Err(color_eyre::eyre::eyre!("No push target configured"));
  };

  // Pre-build the full JSON from Rust so the shell only needs to splice in
  // stderr. Include target info so drain_notification() can enqueue failures.
  let success_notif = CacheNotification {
    success:      true,
    label:        target.name.clone(),
    stderr:       String::new(),
    store_path:   out_path_str.to_string(),
    push_url:     None,
    signing_key:  None,
    push_command: vec![],
  };
  let success_json =
    serde_json::to_string(&success_notif).unwrap_or_else(|_| {
      r#"{"success":true,"label":"cache","stderr":"","store_path":""}"#
        .to_string()
    });
  let failure_prefix = serde_json::json!({
    "success": false,
    "label": target.name,
    "store_path": out_path_str,
    "push_url": target.push_url,
    "signing_key": target.signing_key,
    "push_command": target.push_command,
  });
  // Remove trailing `}` so we can append `,"stderr":"..."}` from the shell.
  let failure_prefix_str = {
    let s = serde_json::to_string(&failure_prefix)
      .unwrap_or_else(|_| r#"{"success":false,"label":"cache"}"#.to_string());
    // Strip trailing `}`
    s.strip_suffix('}').unwrap_or(&s).to_string()
  };

  let script = format!(
    r#"mkdir -p {notif_dir}
_xi_push_err=$({push_cmd} 2>&1)
_xi_push_rc=$?
if [ "$_xi_push_rc" -eq 0 ]; then
  cat > {notif_path} <<'__XI_EOF__'
{success_json}
__XI_EOF__
else
  _xi_stderr=$(printf '%s' "$_xi_push_err" | head -c 1024 | sed 's/\\/\\\\/g;s/"/\\"/g' | tr '\n' ' ')
  printf '%s,"stderr":"%s"}}' {failure_prefix} "$_xi_stderr" > {notif_path}
fi"#,
    notif_dir = shell_escape(notif_dir.to_str().unwrap_or("/tmp")),
    push_cmd = push_cmd_str,
    success_json = success_json,
    failure_prefix = shell_escape(&failure_prefix_str),
    notif_path = shell_escape(notif_path.to_str().unwrap_or("/dev/null")),
  );

  let child = Command::new("sh")
    .args(["-c", &script])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .context("Failed to spawn background push process")?;

  Ok(child.id())
}

/// Escape a string for safe use in shell commands.
fn shell_escape(s: &str) -> String {
  if s.chars().all(|c| {
    c.is_ascii_alphanumeric()
      || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '+' | ',')
  }) {
    s.to_string()
  } else {
    format!("'{}'", s.replace('\'', "'\\''"))
  }
}

/// Build the `nix copy --to <url>` [`std::process::Command`], injecting
/// native file-backed credentials as env vars scoped to this child
/// process only  -  never exported to xi's own process environment.
///
/// # Errors
/// Returns [`crate::sources::credentials::SecretError`] (via
/// `color_eyre`) when a configured credential file cannot be read.
/// `NotMounted`'s message distinguishes "not mounted yet" from other
/// I/O errors, per SC-BC-003.
fn build_copy_command(
  url: &str,
  credentials: Option<&CacheCredentials>,
  out_path: &Path,
) -> Result<std::process::Command> {
  let optimized_url = optimize_store_uri(url);
  let mut cmd = std::process::Command::new(find_real_nix_binary());
  cmd
    .args(["copy", "--to", &optimized_url])
    .arg("--quiet")
    .arg("--quiet")
    .arg(out_path)
    .env("AWS_REQUEST_CHECKSUM_CALCULATION", "WHEN_REQUIRED");

  if let Some(creds) = credentials {
    if let Some(path) = &creds.access_key_id_file {
      let secret = Secret::from_file(Path::new(path))?;
      secret.with_secret(|v| cmd.env("AWS_ACCESS_KEY_ID", v));
    }
    if let Some(path) = &creds.secret_access_key_file {
      let secret = Secret::from_file(Path::new(path))?;
      secret.with_secret(|v| cmd.env("AWS_SECRET_ACCESS_KEY", v));
    }
  }

  Ok(cmd)
}

/// Coerce a plain `http(s)://<endpoint>/<bucket>` URL - the shape an
/// S3-compatible provider's own dashboard hands an operator, endpoint
/// host plus bucket path, no Nix-specific syntax - into the writable
/// `s3://<bucket>?endpoint=<scheme>://<endpoint>&region=...` store URI
/// `nix copy --to` actually needs. Lets a secret hold that plain
/// provider URL verbatim instead of requiring it to already be
/// hand-written in Nix's own query-string dialect.
///
/// Returns `None` - nothing to coerce, the caller's existing
/// scheme-specific handling applies unchanged - when `url` is not
/// `http(s)://`, fails to parse, or has no path segment to read a
/// bucket name from. That last case is deliberate, not a missed
/// shortcut: a bare domain with the bucket baked into DNS routing
/// instead of the path (a read-only CDN/custom-domain host, exactly
/// the mistake [`ensure_writable_store_uri`] below exists to catch)
/// is indistinguishable from a genuine endpoint typo at this layer,
/// so it is left to fail loudly there rather than silently guessed at.
fn coerce_https_s3_endpoint(url: &str) -> Option<String> {
  let parsed = url::Url::parse(url).ok()?;
  if !matches!(parsed.scheme(), "http" | "https") {
    return None;
  }

  let bucket = parsed
    .path_segments()?
    .find(|segment| !segment.is_empty())?
    .to_owned();

  let endpoint = &parsed[..url::Position::AfterPort];

  let mut query = vec![format!("endpoint={endpoint}")];
  let has_region = parsed.query_pairs().any(|(k, _)| k == "region");
  if !has_region {
    query.push("region=auto".to_owned());
  }
  query.extend(parsed.query_pairs().map(|(k, v)| format!("{k}={v}")));

  Some(format!("s3://{bucket}?{}", query.join("&")))
}

/// Nix's own "does not appear to be a binary cache" error (raised by
/// `nix copy --to` itself, not this function) is cryptic about *why*:
/// an `http(s)://` binary cache is a valid *pull* source but Nix never
/// implements the writable side of that protocol. [`coerce_https_s3_endpoint`]
/// already rescues the common case (a plain endpoint+bucket URL); this
/// is what still catches the mistake that isn't rescuable - a public
/// cache *read* endpoint (an R2/S3 bucket's custom domain, a CDN
/// front, etc. - no bucket-shaped path to coerce from) pasted into a
/// *push* target. "http(s) is never writable" is unconditionally true
/// regardless of which the operator meant, so this fails fast with an
/// actionable message instead of forwarding Nix's own.
fn ensure_writable_store_uri(url: &str) -> Result<()> {
  if url.starts_with("http://") || url.starts_with("https://") {
    color_eyre::eyre::bail!(
      "push target '{url}' is an http(s) URL, which Nix can only read \
       from, never push to - `nix copy --to` needs a writable store URI \
       instead. For an S3-compatible bucket (R2, MinIO, etc.), either \
       include the bucket as the URL's path (e.g. \
       `https://<account>.r2.cloudflarestorage.com/<bucket>`, coerced \
       automatically) or spell it out as `s3://<bucket>?endpoint=\
       <https-endpoint>&region=auto` yourself - not the bucket's public \
       read domain. Check what this cache target's `push-url`/\
       `push-url-file` actually resolves to."
    );
  }
  Ok(())
}

/// Takes the whole `target` rather than its `signing_key` and
/// `credentials` separately, because the unsigned branch below has to
/// name the target in what it says and the four-argument shape had no
/// way to.
fn push_via_nix_copy(
  target: &CacheTarget,
  url: &str,
  out_path: &Path,
) -> Result<()> {
  let coerced = coerce_https_s3_endpoint(url);
  let url = coerced.as_deref().unwrap_or(url);
  if coerced.is_some() {
    debug!("[cache] coerced push target to {url}");
  }

  ensure_writable_store_uri(url)?;

  let optimized = optimize_store_uri(url);
  // `url` can be the DECRYPTED `push_url_file` value, so the line an
  // operator reads on every successful build carries no host, bucket
  // or query at all (bead xi-n2ew: the decrypted push URL leaked four
  // ways on the happy path). The target NAME is the identity instead,
  // and that is a `config.toml` key rather than a secret.
  //
  // MERGE DECISION, stated because it is a judgement and not a
  // mechanical resolution: `main` reached this line through
  // `display_store_uri`, which KEEPS the base URL and appends the
  // endpoint host - it formats rather than redacts, which is the leak
  // this branch exists to close, so redaction wins here. The detailed
  // form survives one level down at `debug!`, which is opt-in rather
  // than default verbosity, so `main`'s argument ("the full URI is
  // what an operator needs when a push misbehaves") is kept where it
  // costs nothing. Whether a decrypted URL belongs in a debug log at
  // all is the remainder of xi-n2ew, which stays open.
  debug!(
    "[cache] {}: push target {}",
    target.name,
    display_store_uri(&optimized)
  );
  info!(
    "[cache] {}: pushing {} to {}",
    target.name,
    describe_closure(out_path),
    redact_store_url(&optimized)
  );
  let started = Instant::now();

  match signing_posture(target) {
    SigningPosture::Signed(ref key) => {
      debug!("[cache] signing store paths with key: {}", key.display());
      let status = std::process::Command::new(find_real_nix_binary())
        .args(["store", "sign", "--recursive", "--key-file"])
        .arg(key)
        .arg(out_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .wrap_err("Failed to run nix store sign")?;

      if !status.success() {
        warn!(
          "[cache] nix store sign exited with status {status}, continuing \
           without signing"
        );
      }
    },
    // The silence this fills. A keyless target used to push with no
    // mention of it, and the paths were then refused on the way back
    // under `require-sigs = true` with nothing in the push's own output
    // to explain why.
    SigningPosture::Unsigned => {
      warn!("{}", unsigned_push_warning(&target.name));
    },
  }

  let output = build_copy_command(url, target.credentials.as_ref(), out_path)?
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .output()
    .wrap_err("Failed to run nix copy")?;

  if output.status.success() {
    info!(
      "[cache] {}: push complete in {}",
      target.name,
      format_elapsed(started.elapsed())
    );
    Ok(())
  } else {
    let stderr = String::from_utf8_lossy(&output.stderr);
    // `nix copy` echoes its own `--to` argument back on failure, so the
    // replay is a second copy of the same secret - redacted here, at the
    // one place the message is built, so the warning below, the error
    // every caller formats, and `queue.json`'s `last_error` all carry the
    // redacted form.
    //
    // `known` only when `url` was decrypted from a file: that is exactly
    // `push_single_target`'s other branch, the one this predicate being
    // `None` selects. The component pass behind `known` costs every
    // diagnosis that happens to contain a word of the destination, and it
    // buys nothing for a `push_url` the operator already wrote verbatim
    // into `config.toml` - which `xi` renders world-readable in the Nix
    // store. The shape pass still runs either way.
    let from_secret_file = target.effective_push_url().is_none();
    let stderr =
      redact_store_urls(stderr.trim(), from_secret_file.then_some(url));
    let msg = if stderr.is_empty() {
      format!("nix copy exited with status {}", output.status)
    } else {
      format!("nix copy exited with status {}:\n{stderr}", output.status)
    };
    warn!("[cache] {}: {msg}", target.name);
    color_eyre::eyre::bail!("{msg}")
  }
}

fn push_via_command(
  label: &str,
  push_command: &[String],
  out_path: &Path,
) -> Result<()> {
  let Some((cmd, args)) = push_command.split_first() else {
    return Err(color_eyre::eyre::eyre!("push_command is empty"));
  };

  info!(
    "[cache] {label}: pushing {} via {cmd}",
    describe_closure(out_path)
  );
  let started = Instant::now();

  let out_path_str = out_path.to_str().ok_or_else(|| {
    color_eyre::eyre::eyre!("Output path contains invalid UTF-8")
  })?;

  let output = std::process::Command::new(cmd)
    .args(args)
    .arg(out_path_str)
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .output()
    .wrap_err_with(|| format!("Failed to run push command: {cmd}"))?;

  if output.status.success() {
    info!(
      "[cache] {label}: push complete in {}",
      format_elapsed(started.elapsed())
    );
    Ok(())
  } else {
    let stderr = String::from_utf8_lossy(&output.stderr);
    // An external pusher (cachix, attic) echoes URLs of its own, and this
    // one is replayed at default verbosity too. No `known` value: the
    // command's arguments came from `config.toml`, not from a secret file.
    let stderr = redact_store_urls(stderr.trim(), None);
    let msg = if stderr.is_empty() {
      format!("{cmd} exited with status {}", output.status)
    } else {
      format!("{cmd} exited with status {}:\n{stderr}", output.status)
    };
    warn!("[cache] {label}: {msg}");
    color_eyre::eyre::bail!("{msg}")
  }
}

/// How much work a push is about to be, for the operator-facing log
/// line: `"1847 paths (4.2 GiB)"`.
///
/// `nix copy` uploads the whole closure of `out_path`, not just the
/// path itself, which is why a one-line "pushing to <url>" reads as
/// instant and then takes minutes. The count is the closure, not the
/// upload: nix asks the destination which paths it already has and
/// skips those, so a repeat push of the same closure moves almost
/// nothing.
///
/// Falls back to `"closure"` when the store cannot be queried, because
/// a missing metric is never a reason to fail a push.
fn describe_closure(out_path: &Path) -> String {
  let Some(path) = out_path.to_str() else {
    return "closure".to_owned();
  };

  crate::sources::deployment::closure_stats(path)
    .map_or_else(|| "closure".to_owned(), format_closure)
}

/// The rendering half of [`describe_closure`], split out so it is
/// testable without a store to query.
fn format_closure(stats: crate::sources::deployment::ClosureStats) -> String {
  let plural = if stats.path_count == 1 { "" } else { "s" };

  format!("{} path{plural} ({})", stats.path_count, stats.human_size())
}

/// Short, readable form of a push target: the store URI without the
/// query string [`optimize_store_uri`] bolts on, plus the endpoint
/// host when there is one, since that is what tells two S3-compatible
/// buckets apart.
fn display_store_uri(url: &str) -> String {
  let (base, query) = url.split_once('?').unwrap_or((url, ""));

  let endpoint = query
    .split('&')
    .find_map(|pair| pair.strip_prefix("endpoint="))
    .map(|endpoint| {
      endpoint
        .split_once("://")
        .map_or(endpoint, |(_scheme, host)| host)
        .trim_end_matches('/')
    });

  endpoint.map_or_else(|| base.to_owned(), |host| format!("{base} ({host})"))
}

/// Wall-clock time in the units an operator cares about: milliseconds
/// for a no-op push, whole seconds upwards for a real one.
fn format_elapsed(elapsed: Duration) -> String {
  if elapsed < Duration::from_secs(1) {
    format!("{}ms", elapsed.as_millis())
  } else {
    humantime::format_duration(Duration::from_secs(elapsed.as_secs()))
      .to_string()
  }
}

// ---------------------------------------------------------------------------
// The signing key lifecycle
// ---------------------------------------------------------------------------

/// Directory, under the xi config directory, holding the signing
/// secrets xi mints itself.
///
/// Its own subdirectory rather than beside `config.toml`, because the
/// config directory is the one an operator copies between machines,
/// pastes into an issue and lets an editor back up. A secret under
/// `keys/` is still copied by someone who means to copy it, and is not
/// caught by a glob that meant to catch configuration.
pub const SIGNING_KEY_DIR: &str = "keys";

/// Suffix of a generated signing secret's filename.
const SIGNING_KEY_SUFFIX: &str = ".secret";

/// Mode a signing secret carries. A cache signing key is a credential:
/// anyone who can read it can sign paths the machine will then trust.
const SECRET_MODE: u32 = 0o600;

/// Mode of the directory holding signing secrets, matching
/// `create_config_dir`'s own `0o700` in `crates/xi/src/config.rs`.
const SECRET_DIR_MODE: u32 = 0o700;

/// Nix's own name for a target's key, as `nix key generate-secret
/// --key-name` wants it and as the `<name>:<base64>` public key then
/// advertises it.
///
/// The `-1` suffix is the convention every published cache follows
/// (`cache.nixos.org-1`): it is a key *generation* counter, so rotating
/// a compromised key means minting `-2` while `-1` stays trusted for
/// the paths already signed under it. Without the suffix the first
/// rotation has nowhere to go but a rename, which invalidates every
/// signature already in the bucket.
#[must_use]
pub fn signing_key_name(target_name: &str) -> String {
  format!("{target_name}-1")
}

/// Whether `target_name` may be joined onto a directory to derive a
/// path.
///
/// `[cache.<name>]` keys come out of TOML, and a quoted TOML key admits
/// any string at all, a `..`-walking one included. Joining one onto the
/// config directory unchecked would mint a secret outside it. The
/// derivation refuses rather than sanitising: a silently rewritten name
/// produces a file whose name and whose `--key-name` disagree, and the
/// public key an operator then publishes names a target that does not
/// exist.
fn usable_as_filename(target_name: &str) -> bool {
  !target_name.is_empty()
    && target_name != "."
    && target_name != ".."
    && target_name
      .chars()
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Where xi puts the signing secret it mints for `target_name`.
///
/// Derived from the target name under `config_dir`, which is what lets
/// `xi cache key` take no argument in the common case. `config_dir` is
/// passed in rather than resolved here because the caller knows which
/// `config.toml` is in play - `XI_CONFIG` can move it anywhere - and a
/// key under one config directory recorded by a file in another is a
/// pair that cannot be moved together.
///
/// # Errors
///
/// Returns an error, naming `signing_key` as the way to say it by hand,
/// when the target name is not usable as a single filename.
pub fn derived_signing_key_path(
  config_dir: &Path,
  target_name: &str,
) -> Result<PathBuf> {
  if !usable_as_filename(target_name) {
    color_eyre::eyre::bail!(
      "cache target name '{target_name}' cannot be turned into a key filename \
       (letters, digits, '-', '_' and '.' only); set `signing_key` on that \
       target to name the file yourself"
    );
  }
  Ok(
    config_dir
      .join(SIGNING_KEY_DIR)
      .join(format!("{target_name}{SIGNING_KEY_SUFFIX}")),
  )
}

/// Where a target's signing secret lives, and who decided.
///
/// The distinction is the whole of "honour an explicit `signing_key`
/// verbatim". A `Configured` path is produced by something that is not
/// xi - a sops-nix or agenix mount, a hardware token's export, a
/// deployment secret - so xi neither mints into it nor relocates it nor
/// records it, because all three would fight whatever does own it. A
/// `Derived` path is xi's own, and is therefore the only one worth
/// writing back to `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyLocation {
  /// `signing_key` was set, so this path is taken verbatim.
  Configured(PathBuf),
  /// Nothing was set, so the path is derived from the target name.
  Derived(PathBuf),
}

impl KeyLocation {
  /// The path, whichever way it was decided.
  #[must_use]
  pub fn path(&self) -> &Path {
    match self {
      Self::Configured(path) | Self::Derived(path) => path,
    }
  }

  /// Whether xi chose this path, and so may both mint into it and
  /// record it.
  #[must_use]
  pub const fn is_derived(&self) -> bool {
    matches!(self, Self::Derived(_))
  }
}

/// Resolve where `target`'s signing secret belongs, without touching
/// the filesystem.
///
/// # Errors
///
/// Propagates [`derived_signing_key_path`]'s refusal of an unusable
/// target name. An explicit `signing_key` is never refused: it is the
/// operator's own spelling and xi has no opinion about it.
pub fn resolve_signing_key_location(
  target: &CacheTarget,
  config_dir: &Path,
) -> Result<KeyLocation> {
  if let Some(configured) = &target.signing_key {
    return Ok(KeyLocation::Configured(PathBuf::from(configured)));
  }
  derived_signing_key_path(config_dir, &target.name).map(KeyLocation::Derived)
}

/// Mints one Ed25519 signing secret.
///
/// A trait for the reason [`crate::sources::cache_prestage::AttrReader`]
/// is one: the unit tests for "creates with `0600`" and "does not
/// regenerate" must not need a `nix` on `PATH`, and must not produce
/// real key material on a developer's machine to prove that a mode is
/// right.
pub trait SecretMinter {
  /// The secret, in Nix's own `<name>:<base64>` wire form, byte-for-byte
  /// as it is to be stored.
  ///
  /// # Errors
  ///
  /// Returns a message naming why no secret was produced. A `String`
  /// rather than a report, matching this seam's siblings in
  /// `cache_prestage`, so an implementation owes nothing but words.
  fn mint(&self, key_name: &str) -> Result<Secret, String>;
}

/// The real minter: `nix key generate-secret --key-name <key_name>`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NixSecretMinter;

impl SecretMinter for NixSecretMinter {
  fn mint(&self, key_name: &str) -> Result<Secret, String> {
    let output = std::process::Command::new(find_real_nix_binary())
      .args(["key", "generate-secret", "--key-name", key_name])
      .stdin(Stdio::null())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .output()
      .map_err(|e| format!("failed to run nix key generate-secret: {e}"))?;

    if !output.status.success() {
      return Err(format!(
        "nix key generate-secret exited with status {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
      ));
    }

    // Stored byte-for-byte rather than trimmed. `nix store sign
    // --key-file` reads back exactly what `nix key generate-secret`
    // wrote - that pairing is the documented one - so re-deciding the
    // trailing newline here would be xi inventing a third opinion about
    // a format neither end asked it about.
    let raw = String::from_utf8(output.stdout).map_err(|e| {
      format!("nix key generate-secret produced non-UTF-8 output: {e}")
    })?;
    if raw.trim().is_empty() {
      return Err(
        "nix key generate-secret exited zero but produced no key".to_owned(),
      );
    }
    Ok(Secret::new(raw))
  }
}

/// What [`ensure_signing_key`] found, or did.
///
/// An outcome rather than a `bool`, following
/// [`crate::cache_posthook::AmendOutcome`]: the verb has to report
/// "created" and "was already there" differently, and a caller reading
/// `true` has to go and look up which way round it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyOutcome {
  /// The secret did not exist and was minted.
  Created,
  /// The secret was already there and was left alone.
  AlreadyPresent,
}

impl KeyOutcome {
  /// The wire spelling.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Created => "created",
      Self::AlreadyPresent => "already_present",
    }
  }
}

/// Create `path`'s signing secret if it is not already there, at mode
/// `0600`.
///
/// Modelled on `xi_vm::ssh_key::ensure_keypair`, this codebase's one
/// precedent for the shape, which returns early on an existing key and
/// carries the test asserting a second call must not regenerate.
/// Idempotent for the same reason: `xi cache key` may be run again after
/// a target is renamed, after a second target is added, or after a
/// half-finished first run, and none of those may invalidate the
/// signatures already sitting in the bucket.
///
/// What this replaces is a paragraph of documentation nobody wrote. The
/// operator was expected to know to run `nix key generate-secret`, to
/// redirect it to a path xi would later agree with, and to `chmod 600`
/// it afterwards - with a world-readable cache signing key as the
/// failure mode of forgetting the third step.
///
/// # Errors
///
/// Returns an error when the containing directory cannot be created,
/// when the minter fails, or when the secret cannot be written. Nothing
/// is written on a mint failure, which matters more than it looks: this
/// function returns early on an *existing* file, so an empty file left
/// behind by a failed mint would be mistaken for a key forever.
pub fn ensure_signing_key(
  path: &Path,
  target_name: &str,
) -> Result<KeyOutcome> {
  ensure_signing_key_with(path, target_name, &NixSecretMinter)
}

/// [`ensure_signing_key`] against an arbitrary minter.
///
/// The injection point every test uses.
///
/// # Errors
///
/// As [`ensure_signing_key`].
pub fn ensure_signing_key_with(
  path: &Path,
  target_name: &str,
  minter: &dyn SecretMinter,
) -> Result<KeyOutcome> {
  if path.exists() {
    tighten_secret_mode(path);
    return Ok(KeyOutcome::AlreadyPresent);
  }

  let dir = path.parent().ok_or_else(|| {
    color_eyre::eyre::eyre!(
      "signing key path {} has no parent directory",
      path.display()
    )
  })?;
  fs::DirBuilder::new()
    .recursive(true)
    .mode(SECRET_DIR_MODE)
    .create(dir)
    .wrap_err_with(|| format!("failed to create {}", dir.display()))?;

  // Minted before the file is opened, so a failed mint leaves nothing
  // behind for the early return above to mistake for a key.
  let key_name = signing_key_name(target_name);
  let secret = minter.mint(&key_name).map_err(|e| {
    color_eyre::eyre::eyre!(
      "failed to generate a signing key for '{target_name}': {e}; install \
       nix, or set `signing_key` on that target to a key you provide yourself"
    )
  })?;

  // `mode` on the open and *then* `set_permissions`, which is
  // `write_private`'s own belt and braces in `crates/xi/src/config.rs`.
  // The mode on the open is what keeps the secret from ever existing
  // group- or world-readable; the explicit set is what makes the final
  // mode true regardless of umask. `create_new` rather than `create`
  // because reaching here means the file did not exist a moment ago, so
  // a file now in the way is a race worth refusing rather than
  // truncating.
  let mut file = fs::OpenOptions::new()
    .create_new(true)
    .write(true)
    .mode(SECRET_MODE)
    .open(path)
    .wrap_err_with(|| format!("failed to create {}", path.display()))?;
  secret
    .with_secret(|key| file.write_all(key.as_bytes()))
    .wrap_err_with(|| format!("failed to write {}", path.display()))?;
  drop(file);
  fs::set_permissions(path, fs::Permissions::from_mode(SECRET_MODE))
    .wrap_err_with(|| {
      format!("failed to set private permissions on {}", path.display())
    })?;

  info!(
    "[cache] generated signing key '{key_name}' at {}",
    path.display()
  );
  Ok(KeyOutcome::Created)
}

/// Narrow an existing secret's mode when somebody else can read it.
///
/// Only ever narrows, and only when the group or other bits carry
/// anything at all, so an operator who went further than `0600` keeps
/// their choice while a key left behind by the hand-rolled
/// `nix key generate-secret > file` the proposal describes stops being
/// world-readable. A failure is logged rather than raised: the key is
/// usable either way, and refusing the verb over a mode xi did not set
/// would be worse than saying so.
fn tighten_secret_mode(path: &Path) {
  let Ok(metadata) = fs::metadata(path) else {
    return;
  };
  // Spelled as "any of the group or other bits are set" rather than as
  // "none of them are", because an octal mask is how a file mode is
  // read and the inverted form is the one `verbose_bit_mask` rewrites
  // into a bit count.
  let readable_by_others = metadata.permissions().mode() & 0o077 != 0;
  if !readable_by_others {
    return;
  }
  if let Err(e) =
    fs::set_permissions(path, fs::Permissions::from_mode(SECRET_MODE))
  {
    warn!(
      "[cache] {} is readable by others and could not be tightened: {e}",
      path.display()
    );
  }
}

/// Whether a push signs, and with what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningPosture {
  /// `signing_key` names a secret, so `nix store sign` runs first.
  Signed(PathBuf),
  /// No `signing_key`. The paths go up unsigned, and a puller running
  /// the default `require-sigs = true` will refuse them.
  Unsigned,
}

impl SigningPosture {
  /// Whether the push will sign.
  #[must_use]
  pub const fn is_signed(&self) -> bool {
    matches!(self, Self::Signed(_))
  }
}

/// Whether a push to `target` will sign the paths it uploads.
///
/// Pulled out of the `if let Some(key)` that used to sit inline in
/// [`push_via_nix_copy`] for two reasons.
///
/// The unsigned case had no voice. A target with no `signing_key` pushed
/// in complete silence, and the paths were then refused on the way back
/// under `require-sigs = true` with nothing in the push's own output to
/// explain it - the second of the three stacked silences this change
/// exists to remove.
///
/// And the answer has to be assertable without running a push, because
/// the one thing a push must never do is mint a key. Generating key
/// material as a side effect of a build would write a credential nobody
/// asked for, at a path nobody chose, under whatever privilege the build
/// happened to hold. `xi cache key` is the only verb that mints.
#[must_use]
pub fn signing_posture(target: &CacheTarget) -> SigningPosture {
  target
    .signing_key
    .as_ref()
    .map_or(SigningPosture::Unsigned, |key| {
      SigningPosture::Signed(PathBuf::from(key))
    })
}

/// The one sentence said when a push uploads unsigned paths.
///
/// One function so the push log, `xi cache doctor` and anything else
/// that notices cannot drift apart - the same reason
/// `HomeActivationMode`'s overlap wording lives in one place rather than
/// at each of its two surfaces.
#[must_use]
pub fn unsigned_push_warning(target_name: &str) -> String {
  format!(
    "[cache] '{target_name}' has no signing_key, so these paths go up \
     unsigned and a puller running the default require-sigs = true will \
     refuse them; run `xi cache key` to generate one"
  )
}

/// Resolve the effective trusted public key for a target's pull
/// configuration.
///
/// An explicit `pull_public_key` always wins; otherwise, when
/// `signing_key` is set, the public half is derived via `nix key
/// convert-secret-to-public` and cached next to the key file.
#[must_use]
pub fn resolve_pull_public_key(target: &CacheTarget) -> Option<String> {
  if let Some(key) = &target.pull_public_key {
    return Some(key.clone());
  }
  let signing_key = target.signing_key.as_ref()?;
  match derive_public_key(signing_key) {
    Ok(key) => Some(key),
    Err(e) => {
      warn!(
        "[cache] failed to derive public key for '{}' from signing key: {e}",
        target.name
      );
      None
    },
  }
}

/// Short timeout for the `xi cache doctor` endpoint-reachability probe,
/// same posture as `cache_prestage.rs`'s `KEY_FETCH_TIMEOUT`  -  this is
/// a diagnostic, not a build; it must fail fast.
const DOCTOR_ENDPOINT_TIMEOUT: std::time::Duration =
  std::time::Duration::from_secs(10);

/// Check that an `http(s)://` substituter URL actually answers, for
/// `xi cache doctor`. Not meaningful for an `s3://`/`ssh://` push URL,
/// which the caller is expected to skip.
///
/// # Errors
/// Returns an error naming why the endpoint is considered unreachable
/// (connection failure or a non-2xx/3xx status).
pub fn check_endpoint_reachable(url: &str) -> Result<()> {
  let client = reqwest::blocking::Client::builder()
    .timeout(DOCTOR_ENDPOINT_TIMEOUT)
    .build()
    .map_err(|e| {
      color_eyre::eyre::eyre!("could not build an HTTP client: {e}")
    })?;

  let trimmed = url.trim_end_matches('/');
  let resp = client
    .get(trimmed)
    .send()
    .map_err(|e| color_eyre::eyre::eyre!("unreachable: {e}"))?;
  if resp.status().is_success() || resp.status().is_redirection() {
    Ok(())
  } else {
    color_eyre::eyre::bail!("answered HTTP {}", resp.status().as_u16())
  }
}

/// Check that `target`'s signing key (if any) is readable and actually
/// produces a public key via `nix key convert-secret-to-public`.
///
/// Used by `xi cache doctor`, which wants this as an independent check
/// (not folded into [`resolve_pull_public_key`]'s silent fallback) so a
/// broken signing key is reported by name rather than quietly resolving
/// to "no pull key".
///
/// Returns `None` when no signing key is configured at all.
#[must_use]
pub fn check_signing_key(target: &CacheTarget) -> Option<Result<String>> {
  target.signing_key.as_deref().map(derive_public_key)
}

/// Derive the public half of `signing_key_path` via `nix key
/// convert-secret-to-public`, caching the result next to the key file
/// (`<signing_key>.pub.cache`), invalidated on the key file's mtime.
fn derive_public_key(signing_key_path: &str) -> Result<String> {
  let key_path = Path::new(signing_key_path);
  let mtime_secs = mtime_secs(key_path)?;
  let cache_path = PathBuf::from(format!("{}.pub.cache", key_path.display()));

  if let Some(cached) = read_cached_pub_key(&cache_path, mtime_secs) {
    return Ok(cached);
  }

  let key_contents = std::fs::read(key_path).wrap_err_with(|| {
    format!("failed to read signing key {signing_key_path}")
  })?;

  let mut child = std::process::Command::new(find_real_nix_binary())
    .args(["key", "convert-secret-to-public"])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .wrap_err("failed to spawn nix key convert-secret-to-public")?;

  child
    .stdin
    .take()
    .ok_or_else(|| color_eyre::eyre::eyre!("failed to open child stdin"))?
    .write_all(&key_contents)
    .wrap_err(
      "failed to write signing key to nix key convert-secret-to-public",
    )?;

  let output = child
    .wait_with_output()
    .wrap_err("failed to wait for nix key convert-secret-to-public")?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    color_eyre::eyre::bail!(
      "nix key convert-secret-to-public exited with status {}: {}",
      output.status,
      stderr.trim()
    );
  }

  let public_key = String::from_utf8_lossy(&output.stdout).trim().to_owned();
  write_cached_pub_key(&cache_path, mtime_secs, &public_key);
  Ok(public_key)
}

fn mtime_secs(path: &Path) -> Result<u64> {
  let modified = std::fs::metadata(path)
    .wrap_err_with(|| format!("failed to stat {}", path.display()))?
    .modified()
    .wrap_err_with(|| format!("failed to read mtime of {}", path.display()))?;
  Ok(
    modified
      .duration_since(UNIX_EPOCH)
      .map_or(0, |d| d.as_secs()),
  )
}

/// Format: first line is the source key's mtime (seconds), second line
/// is the derived public key.
fn read_cached_pub_key(cache_path: &Path, mtime_secs: u64) -> Option<String> {
  let content = std::fs::read_to_string(cache_path).ok()?;
  let (cached_mtime, pub_key) = content.split_once('\n')?;
  if cached_mtime.trim().parse::<u64>().ok()? == mtime_secs {
    Some(pub_key.trim().to_owned())
  } else {
    None
  }
}

fn write_cached_pub_key(cache_path: &Path, mtime_secs: u64, pub_key: &str) {
  if let Err(e) =
    std::fs::write(cache_path, format!("{mtime_secs}\n{pub_key}\n"))
  {
    debug!(
      "[cache] failed to cache derived public key at {}: {e}",
      cache_path.display()
    );
  }
}

/// What may be said about a store URL: its scheme, and nothing else.
///
/// Deliberately not a blocklist of parameter names, and deliberately not
/// the host either. A push URL can carry a credential in a query
/// parameter (`?secret-key=…`, which is where `nix copy`'s S3 store
/// actually takes one), in userinfo (`user:pass@host`), or in a path
/// segment  -  and `CacheTarget::push_url_file`'s own doc comment
/// (`args.rs`) says the whole value is worth encrypting because it "can
/// embed an account id, a bucket naming scheme". The host of an
/// `s3://bucket?…` URL *is* that bucket name, so keeping it keeps
/// exactly the secret the operator put in a file to hide. Nothing from
/// inside a secret value is kept on the grounds that it looks harmless.
///
/// The scheme survives because it is not operator data: it is one word
/// of `nix`'s own store-URL grammar, and it is what separates "tried s3"
/// from "tried ssh" when reading a failure. What identifies *which* push
/// this was is the target's own `name`: a `config.toml` line, carried by
/// the push announcement in `push_via_nix_copy` and by the failure
/// warning in `push_to_cache_sync`.
///
/// Fails closed: a value with no parseable `scheme://` is redacted whole
/// rather than passed through, since a `push_url_file` that did not
/// decrypt is exactly the value that will not parse.
fn redact_store_url(url: &str) -> String {
  let Some((scheme, rest)) = url.split_once("://") else {
    return REDACTED.to_owned();
  };
  let scheme_known = !scheme.is_empty()
    && scheme
      .chars()
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
  if !scheme_known || rest.is_empty() {
    return REDACTED.to_owned();
  }
  format!("{scheme}://{REDACTED}")
}

/// Delimiters of the store-URL grammar: where one component of a URL
/// ends and the next begins.
///
/// `=` and `:` are absent on purpose. Splitting there would make a
/// fragment of a parameter's *name* as well as its value, and a name is
/// grammar: `region`, `endpoint` and `secret-key` are words of `nix`'s
/// own store-URL syntax, which a child writes in its prose for reasons
/// of its own. [`secret_fragments`] reaches the value without them by
/// taking only what follows the `=` inside a run bounded by these.
const URL_DELIMS: [char; 5] = ['/', '?', '#', '&', '@'];

/// The shortest derived fragment worth replacing globally in text xi did
/// not author.
///
/// Every component shorter than this is also a word of the vocabulary
/// `nix` and the AWS SDK write their own diagnostics in - `var`, `lib`,
/// `nix`, `tmp`, `auto`, `cache`, `store`, `region`, `bucket`, `https`
/// are all six characters or fewer - so replacing one of those does not
/// hide a destination, it shreds the message that explains the failure.
/// Measured on `file:///var/lib/nix/cache`, which is a push URL with no
/// secret in it at all: `error: creating directory '/nix/store/abc-foo'`
/// came out as `error: creating directory '<redacted>store/abc-foo'`.
///
/// WHAT THE FLOOR GIVES UP, plainly: a genuinely short secret component.
/// A three-letter bucket name, or a token under eight characters alone in
/// a query parameter, is not replaced when a child echoes it on its own,
/// scheme-less and outside its `name=value` pair. The value as a whole,
/// and every URL-shaped spelling of it, still goes regardless of length:
/// this bounds only the fragments *derived* from it. A secret that short
/// is not an account id or a bucket naming scheme, which is what
/// `CacheTarget::push_url_file`'s doc comment says the field is for.
const MIN_FRAGMENT_LEN: usize = 8;

/// Every piece of `known` that a child could echo on its own: the value
/// whole, plus every run of what follows `scheme://` that is bounded by
/// [`URL_DELIMS`] and reaches [`MIN_FRAGMENT_LEN`], plus what follows the
/// `=` in such a run. Longest first, so a full echo is replaced once
/// instead of being reassembled out of its parts.
///
/// Fragments come from after the scheme, never from the scheme itself,
/// for the reason [`redact_store_url`] keeps it: `s3` is grammar, and
/// scrubbing it would corrupt every other URL in the same message. A
/// parameter's *name* is grammar on the same ground - `secret-key` and
/// `region` are words of `nix`'s store-URL syntax, not operator data - so
/// only the right-hand side of a `=` is taken, which is what lets a bare
/// value be matched without `=` becoming a delimiter in [`URL_DELIMS`].
fn secret_fragments(known: &str) -> Vec<&str> {
  let body = known.split_once("://").map_or(known, |(_, rest)| rest);

  let mut cuts = vec![0];
  for (at, c) in body.char_indices() {
    if URL_DELIMS.contains(&c) {
      cuts.push(at);
      cuts.push(at + c.len_utf8());
    }
  }
  cuts.push(body.len());
  cuts.sort_unstable();
  cuts.dedup();

  let mut fragments = vec![known];
  for (i, &start) in cuts.iter().enumerate() {
    for &end in &cuts[i + 1..] {
      let fragment = &body[start..end];
      // A run of pure punctuation is grammar, not a component.
      if fragment.len() >= MIN_FRAGMENT_LEN
        && !fragment
          .trim_matches(|c| URL_DELIMS.contains(&c))
          .is_empty()
      {
        fragments.push(fragment);
      }
    }
  }

  // A parameter's value on its own, from the runs that hold exactly one
  // `name=value` pair. A child echoing it outside the pair reaches the
  // warning, the error every caller formats, and `queue.json`'s
  // `last_error` - disk, not just a log line.
  let values: Vec<&str> = fragments
    .iter()
    .filter(|f| !f.chars().any(|c| URL_DELIMS.contains(&c)))
    .filter_map(|f| f.split_once('=').map(|(_, value)| value))
    .filter(|value| value.len() >= MIN_FRAGMENT_LEN)
    .collect();
  fragments.extend(values);

  fragments.sort_unstable_by_key(|f| core::cmp::Reverse(f.len()));
  fragments.dedup();
  fragments
}

/// [`redact_store_url`] applied to text xi did not author: a child's
/// stderr, or an error on its way to a log line and to `queue.json`.
///
/// Two passes, because a destination reaches a child's output in two
/// shapes. By shape first: every URL-shaped token goes, not a known set,
/// since `nix` echoes the destination store in its own normalised
/// spelling and a substitution keyed on what xi passed would miss it.
/// Then by component, when the caller holds the decrypted value: `nix`
/// and the AWS SDK under it name a destination they could not reach as a
/// bare bucket, with no scheme in front of it, which the shape pass
/// cannot see and a whole-value substitution does not match either.
pub(crate) fn redact_store_urls(text: &str, known: Option<&str>) -> String {
  let mut out = String::with_capacity(text.len());
  let mut rest = text;
  while let Some(sep) = rest.find("://") {
    // The scheme is the run of scheme-legal characters right before it.
    let start = rest[..sep]
      .char_indices()
      .rev()
      .take_while(|&(_, c)| {
        c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
      })
      .last()
      .map_or(sep, |(at, _)| at);
    let tail = &rest[sep + 3..];
    let end = sep
      + 3
      + tail
        .find(|c: char| {
          c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '|')
        })
        .unwrap_or(tail.len());
    // Sentence punctuation after a URL is not part of the URL.
    let token = rest[start..end].trim_end_matches(|c| {
      matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}')
    });
    out.push_str(&rest[..start]);
    out.push_str(&redact_store_url(token));
    rest = &rest[start + token.len()..];
  }
  out.push_str(rest);

  match known {
    Some(url) if !url.is_empty() => {
      for fragment in secret_fragments(url) {
        out = out.replace(fragment, REDACTED);
      }
      out
    },
    _ => out,
  }
}

/// Auto-tune a Nix store URI for better push performance.
fn optimize_store_uri(url: &str) -> String {
  let mut uri = url.to_string();

  if !uri.contains("compression=") {
    let sep = if uri.contains('?') { "&" } else { "?" };
    uri = format!("{uri}{sep}compression=zstd");
  }

  if uri.starts_with("s3://") && !uri.contains("multipart-upload=") {
    uri = format!("{uri}&multipart-upload=true");
  }

  uri
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod push_url_file_tests {
  use super::push_single_target;
  use crate::args::CacheTarget;

  #[test]
  fn missing_push_url_file_is_pending_not_a_generic_error() {
    let target = CacheTarget {
      push_url_file: Some("/does/not/exist/cache-url".to_string()),
      ..CacheTarget::default()
    };

    let err =
      push_single_target(&target, std::path::Path::new("/nix/store/abc-pkg"))
        .unwrap_err();

    assert!(
      err.to_string().contains("not mounted yet"),
      "expected a Pending-style message, got: {err}"
    );
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod credentials_tests {
  use std::ffi::OsStr;

  use super::build_copy_command;
  use crate::args::CacheCredentials;

  #[test]
  fn credentials_are_scoped_to_the_child_command_only() {
    let dir = tempfile::tempdir().unwrap();
    let akid_path = dir.path().join("akid");
    let secret_path = dir.path().join("secret");
    std::fs::write(&akid_path, "AKIAFAKE123\n").unwrap();
    std::fs::write(&secret_path, "shh-its-a-secret\n").unwrap();

    let credentials = CacheCredentials {
      access_key_id_file:     Some(akid_path.display().to_string()),
      secret_access_key_file: Some(secret_path.display().to_string()),
    };

    let cmd = build_copy_command(
      "s3://my-cache",
      Some(&credentials),
      std::path::Path::new("/nix/store/abc-pkg"),
    )
    .unwrap();

    let envs: Vec<_> = cmd.get_envs().collect();
    assert!(envs.iter().any(|(k, v)| {
      *k == OsStr::new("AWS_ACCESS_KEY_ID")
        && *v == Some(OsStr::new("AKIAFAKE123"))
    }));
    assert!(envs.iter().any(|(k, v)| {
      *k == OsStr::new("AWS_SECRET_ACCESS_KEY")
        && *v == Some(OsStr::new("shh-its-a-secret"))
    }));

    // SC-BC-002: never exported to xi's own process environment.
    assert!(std::env::var("AWS_ACCESS_KEY_ID").is_err());
    assert!(std::env::var("AWS_SECRET_ACCESS_KEY").is_err());
  }

  #[test]
  fn missing_credential_file_is_pending_not_a_generic_error() {
    let credentials = CacheCredentials {
      access_key_id_file:     Some("/does/not/exist/akid".to_string()),
      secret_access_key_file: None,
    };

    let err = build_copy_command(
      "s3://my-cache",
      Some(&credentials),
      std::path::Path::new("/nix/store/abc-pkg"),
    )
    .unwrap_err();

    assert!(
      err.to_string().contains("not mounted yet"),
      "expected a Pending-style message, got: {err}"
    );
  }

  #[test]
  fn no_credentials_configured_sets_no_aws_env_vars() {
    let cmd = build_copy_command(
      "s3://my-cache",
      None,
      std::path::Path::new("/nix/store/abc-pkg"),
    )
    .unwrap();
    let envs: Vec<_> = cmd.get_envs().collect();
    assert!(
      !envs
        .iter()
        .any(|(k, _)| *k == OsStr::new("AWS_ACCESS_KEY_ID"))
    );
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, clippy::expect_used, reason = "Fine in tests")]
mod doctor_tests {
  use super::{check_endpoint_reachable, check_signing_key};
  use crate::args::CacheTarget;

  #[test]
  fn unreachable_endpoint_is_an_error() {
    // Nothing listens on port 0 after the OS reclaims it; this just
    // needs a connection that is refused quickly, no real network.
    let err = check_endpoint_reachable("http://127.0.0.1:1").unwrap_err();
    assert!(err.to_string().contains("unreachable"));
  }

  #[test]
  fn no_signing_key_is_none() {
    assert!(check_signing_key(&CacheTarget::default()).is_none());
  }

  #[test]
  fn unreadable_signing_key_names_the_problem() {
    let target = CacheTarget {
      signing_key: Some("/does/not/exist/key".to_string()),
      ..Default::default()
    };
    let result = check_signing_key(&target).expect("signing_key was set");
    assert!(result.is_err());
  }
}

#[cfg(test)]
mod pull_key_tests {
  use super::resolve_pull_public_key;
  use crate::args::CacheTarget;

  #[test]
  fn explicit_pull_public_key_wins_without_shelling_out() {
    let target = CacheTarget {
      pull_public_key: Some("cache.example.com:abc123=".to_string()),
      signing_key: Some("/does/not/exist/signing-key".to_string()),
      ..Default::default()
    };
    // If this fell through to derivation it would try to read the
    // nonexistent signing key and fail; it must not.
    assert_eq!(
      resolve_pull_public_key(&target),
      Some("cache.example.com:abc123=".to_string())
    );
  }

  #[test]
  fn no_signing_key_and_no_explicit_key_resolves_to_none() {
    assert_eq!(resolve_pull_public_key(&CacheTarget::default()), None);
  }
}

#[cfg(test)]
mod required_target_tests {
  use super::{PushResult, TargetOutcome, enforce_required};

  fn outcome(name: &str, required: bool, failed: bool) -> TargetOutcome {
    TargetOutcome {
      name: name.to_string(),
      required,
      error: failed.then(|| color_eyre::eyre::eyre!("push failed")),
    }
  }

  #[test]
  fn required_target_failure_is_an_error() {
    let result = PushResult {
      outcomes: vec![outcome("ci", true, true)],
    };
    assert!(result.required_failed());
    assert!(enforce_required(&result).is_err());
  }

  #[test]
  fn non_required_target_failure_is_not_an_error() {
    let result = PushResult {
      outcomes: vec![outcome("mirror", false, true)],
    };
    assert!(!result.required_failed());
    assert!(enforce_required(&result).is_ok());
  }

  #[test]
  fn required_target_success_is_not_an_error() {
    let result = PushResult {
      outcomes: vec![outcome("ci", true, false)],
    };
    assert!(enforce_required(&result).is_ok());
  }
}

#[cfg(test)]
mod parallel_push_tests {
  use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
  };

  use super::run_bounded;

  #[test]
  fn one_slow_item_does_not_block_the_others() {
    let items = vec![0, 1, 2, 3, 4];
    let started = Instant::now();
    let results = run_bounded(&items, 4, |i| {
      if *i == 0 {
        std::thread::sleep(Duration::from_millis(200));
      }
      *i
    });
    // The 4 fast items plus the one slow item all complete, but the
    // wall-clock is close to the slow item's own delay, not 5x it.
    assert_eq!(results.len(), 5);
    assert!(started.elapsed() < Duration::from_millis(400));
  }

  #[test]
  fn concurrency_respects_the_configured_bound() {
    let items = vec![0; 5];
    let concurrent = AtomicUsize::new(0);
    let max_seen = AtomicUsize::new(0);

    run_bounded(&items, 2, |_| {
      let now = concurrent.fetch_add(1, Ordering::SeqCst) + 1;
      max_seen.fetch_max(now, Ordering::SeqCst);
      std::thread::sleep(Duration::from_millis(30));
      concurrent.fetch_sub(1, Ordering::SeqCst);
    });

    assert!(max_seen.load(Ordering::SeqCst) <= 2);
  }

  #[test]
  fn results_preserve_input_order() {
    let items = vec![4, 3, 2, 1, 0];
    let results = run_bounded(&items, 3, |i| *i);
    assert_eq!(results, items);
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use std::time::Duration;

  use super::{
    coerce_https_s3_endpoint,
    display_store_uri,
    ensure_writable_store_uri,
    format_closure,
    format_elapsed,
    optimize_store_uri,
    shell_escape,
  };
  use crate::sources::deployment::ClosureStats;

  /// The count is the whole closure `nix copy` walks, which is the
  /// number that explains why a "pushing to ..." line then takes
  /// minutes.
  #[test]
  fn a_closure_reports_its_path_count_and_size() {
    assert_eq!(
      format_closure(ClosureStats {
        total_size_bytes: 50_122_752,
        path_count:       8,
      }),
      "8 paths (47.8 MiB)"
    );
  }

  #[test]
  fn a_single_path_closure_is_not_pluralised() {
    assert_eq!(
      format_closure(ClosureStats {
        total_size_bytes: 120,
        path_count:       1,
      }),
      "1 path (120.0 B)"
    );
  }

  /// The line an operator actually reads on every build names the
  /// bucket and the endpoint host, not the four query parameters
  /// `optimize_store_uri` appends.
  #[test]
  fn a_push_target_displays_as_bucket_and_endpoint_host() {
    let uri = optimize_store_uri(
      "s3://nix-binary-cache?endpoint=https://c8e9c90f954ef2a7a00e5a16c86\
       cccd2.r2.cloudflarestorage.com&region=auto",
    );

    assert_eq!(
      display_store_uri(&uri),
      "s3://nix-binary-cache \
       (c8e9c90f954ef2a7a00e5a16c86cccd2.r2.cloudflarestorage.com)"
    );
  }

  #[test]
  fn a_target_without_an_endpoint_displays_as_just_the_store_uri() {
    assert_eq!(display_store_uri("s3://plain-bucket"), "s3://plain-bucket");
    assert_eq!(
      display_store_uri("s3://plain-bucket?compression=zstd"),
      "s3://plain-bucket"
    );
    assert_eq!(
      display_store_uri("ssh://builder.example.com"),
      "ssh://builder.example.com"
    );
  }

  /// A push that uploaded nothing should not read as "0s".
  #[test]
  fn a_sub_second_push_reports_milliseconds() {
    assert_eq!(format_elapsed(Duration::from_millis(340)), "340ms");
    assert_eq!(format_elapsed(Duration::from_secs(1)), "1s");
    assert_eq!(format_elapsed(Duration::from_secs(72)), "1m 12s");
  }

  #[test]
  fn coerces_an_r2_style_endpoint_and_bucket_path_to_a_writable_s3_uri() {
    let result = coerce_https_s3_endpoint(
      "https://c8e9c90f954ef2a7a00e5a16c86cccd2.r2.cloudflarestorage.com/\
       nix-binary-cache",
    )
    .expect("endpoint with a bucket path must coerce");
    assert!(
      result.starts_with("s3://nix-binary-cache?"),
      "got: {result}"
    );
    assert!(
      result.contains(
        "endpoint=https://c8e9c90f954ef2a7a00e5a16c86cccd2.r2.\
         cloudflarestorage.com"
      ),
      "got: {result}"
    );
    assert!(result.contains("region=auto"), "got: {result}");
  }

  #[test]
  fn coercion_preserves_an_explicit_region_instead_of_defaulting() {
    let result = coerce_https_s3_endpoint(
      "https://s3.eu-west-3.amazonaws.com/my-bucket?region=eu-west-3",
    )
    .expect("endpoint with a bucket path must coerce");
    assert!(result.contains("region=eu-west-3"), "got: {result}");
    assert!(!result.contains("region=auto"), "got: {result}");
  }

  #[test]
  fn coercion_declines_a_bare_domain_with_no_bucket_path() {
    assert!(
      coerce_https_s3_endpoint("https://nix-binary-cache.raylovers.club")
        .is_none(),
      "a bare domain has no bucket-shaped path to coerce from - it must still \
       fail via ensure_writable_store_uri, not be guessed at"
    );
  }

  #[test]
  fn coercion_declines_non_http_schemes() {
    assert!(coerce_https_s3_endpoint("s3://already-fine").is_none());
    assert!(coerce_https_s3_endpoint("ssh://server/path").is_none());
  }

  #[test]
  fn a_bucket_path_url_passes_ensure_writable_store_uri_once_coerced() {
    let url = "https://account.r2.cloudflarestorage.com/my-bucket";
    let coerced = coerce_https_s3_endpoint(url).expect("coerces");
    ensure_writable_store_uri(&coerced).expect("s3:// is always writable");
  }

  #[test]
  fn rejects_http_push_targets_with_an_actionable_message() {
    let err = ensure_writable_store_uri("https://cache.example.com")
      .expect_err("http(s) must never be accepted as a push target");
    let message = format!("{err}");
    assert!(message.contains("never push to"), "got: {message}");
    assert!(message.contains("s3://"), "got: {message}");
  }

  #[test]
  fn accepts_s3_ssh_and_file_push_targets() {
    for url in ["s3://bucket", "ssh://server", "file:///tmp/cache"] {
      ensure_writable_store_uri(url).expect("writable store uri accepted");
    }
  }

  #[test]
  fn adds_zstd_compression_to_bare_s3_url() {
    let result = optimize_store_uri("s3://my-cache");
    assert!(result.contains("compression=zstd"));
    assert!(result.contains("multipart-upload=true"));
  }

  #[test]
  fn preserves_existing_compression() {
    let result = optimize_store_uri("s3://my-cache?compression=xz");
    assert!(result.contains("compression=xz"));
    assert!(!result.contains("compression=zstd"));
  }

  #[test]
  fn handles_ssh_url() {
    let result = optimize_store_uri("ssh://server");
    assert!(result.contains("compression=zstd"));
    assert!(!result.contains("multipart-upload"));
  }

  #[test]
  fn handles_file_url() {
    let result = optimize_store_uri("file:///tmp/cache");
    assert!(result.contains("compression=zstd"));
  }

  #[test]
  fn shell_escape_quotes_urls_with_ampersand() {
    let url = "s3://bucket?region=eu-west-3&compression=zstd";
    let escaped = shell_escape(url);
    assert!(
      escaped.starts_with('\''),
      "URL with & must be single-quoted: {escaped}"
    );
    assert!(escaped.ends_with('\''));
  }

  #[test]
  fn shell_escape_quotes_urls_with_question_mark() {
    let url = "s3://bucket?region=eu-west-3";
    let escaped = shell_escape(url);
    assert!(
      escaped.starts_with('\''),
      "URL with ? must be single-quoted: {escaped}"
    );
  }

  #[test]
  fn shell_escape_leaves_simple_paths_unquoted() {
    assert_eq!(shell_escape("/nix/store/abc-123"), "/nix/store/abc-123");
  }

  #[test]
  fn notification_json_parses_success() {
    let json = r#"{"success":true,"label":"my-s3","stderr":""}"#;
    let v: super::CacheNotification = serde_json::from_str(json).unwrap();
    assert!(v.success);
    assert_eq!(v.label, "my-s3");
  }

  #[test]
  fn notification_json_parses_failure() {
    let json =
      r#"{"success":false,"label":"cachix","stderr":"connection refused"}"#;
    let v: super::CacheNotification = serde_json::from_str(json).unwrap();
    assert!(!v.success);
    assert_eq!(v.stderr, "connection refused");
  }
}

/// The drain surface, drawn from literal outcomes.
///
/// Every scenario here was unreachable before `drain_notification` was
/// split: reaching the rows meant a notification directory on disk and a
/// write to the process-wide retry queue, so the one thing worth
/// asserting - what an operator is shown - had no test at all
/// (bd:xi-woqp). These assert the model rather than the bytes, because
/// which renderer draws it is the caller's decision and not this
/// function's.
#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod drain_view_tests {
  use xi_view::{Block, Body, Note, Outcome, Report, RowState, StatusRow};

  use super::{DrainOutcome, drain_view};

  fn settled(label: &str, success: bool) -> DrainOutcome {
    DrainOutcome::Settled {
      label: label.to_owned(),
      success,
    }
  }

  /// The report the view carries, or `None` if nothing was drawn.
  ///
  /// The two other bodies are matched rather than wildcarded so that a
  /// drain that started returning a board or a failure fails here
  /// instead of being read as "nothing to draw".
  fn report_of(outcomes: &[DrainOutcome]) -> Option<Report> {
    match drain_view(outcomes)?.body {
      Body::Report(report) => Some(report),
      Body::Board(_) | Body::Failure(_) => None,
    }
  }

  /// The rows of the one `StatusList` block, or none if there is no
  /// such block.
  fn rows(report: &Report) -> Option<&[StatusRow]> {
    report.blocks.iter().find_map(|block| {
      match *block {
        Block::StatusList(ref list) => Some(list.rows()),
        _ => None,
      }
    })
  }

  #[test]
  fn nothing_drained_draws_nothing() {
    assert!(drain_view(&[]).is_none());
  }

  #[test]
  fn a_successful_push_is_one_settled_ok_row_carrying_its_target() {
    let report = report_of(&[settled("my-s3", true)]).unwrap();
    let rows = rows(&report).unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "cache");
    assert_eq!(rows[0].state, RowState::Settled(Outcome::Ok));
    assert_eq!(rows[0].note.as_deref(), Some("push complete (my-s3)"));
  }

  #[test]
  fn a_failed_push_settles_fail_and_carries_its_target() {
    let report = report_of(&[settled("cachix", false)]).unwrap();
    let rows = rows(&report).unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, RowState::Settled(Outcome::Fail));
    assert_eq!(rows[0].note.as_deref(), Some("push failed (cachix)"));
  }

  /// The defect the port removed: the old code printed the advice once
  /// per failing target, so eight targets meant eight copies of one
  /// sentence.
  ///
  /// This pins the surface and not the construction, and the difference
  /// is worth stating. `Remedies::push` collapses repeats of a command,
  /// so a `drain_view` that pushed once per failure would satisfy this
  /// assertion too. Nothing a caller can observe tells the two apart;
  /// the `any_failed` guard is what makes the once-ness the code's and
  /// not the container's, and only a reader can check that.
  #[test]
  fn eight_failing_targets_state_the_remedy_exactly_once() {
    let outcomes: Vec<_> = (0..8)
      .map(|i| settled(&format!("target-{i}"), false))
      .collect();
    let report = report_of(&outcomes).unwrap();

    assert_eq!(rows(&report).unwrap().len(), 8);
    assert_eq!(report.remedies.entries().len(), 1);
  }

  /// `Remedies::push` deduplicates on the command alone, so a second
  /// sentence for `xi cache retry` would be dropped without a word, and
  /// a report carrying both this remedy and `xi_develop::status`'s would
  /// show whichever was pushed first. The two spellings are kept
  /// byte-identical here and at `xi-develop/src/status.rs`.
  #[test]
  fn the_remedy_is_spelled_the_way_xi_develop_status_spells_it() {
    let report = report_of(&[settled("my-s3", false)]).unwrap();
    let remedy = &report.remedies.entries()[0];

    assert_eq!(remedy.command, "xi cache retry");
    assert_eq!(remedy.what, "flush the queued cache pushes");
  }

  #[test]
  fn a_drain_with_nothing_failing_states_no_remedy() {
    let report = report_of(&[settled("my-s3", true)]).unwrap();

    assert!(report.remedies.is_empty());
  }

  /// Legacy text carries no target and no outcome, so it is prose about
  /// the drain rather than a row with a severity nobody measured.
  #[test]
  fn legacy_text_becomes_an_info_note_and_not_a_row() {
    let outcomes = vec![
      settled("my-s3", true),
      DrainOutcome::Legacy("pushed".to_owned()),
    ];
    let report = report_of(&outcomes).unwrap();

    assert_eq!(rows(&report).unwrap().len(), 1);
    assert!(
      report.notes.contains(&Note::new(Outcome::Info, "pushed")),
      "{:?}",
      report.notes
    );
  }

  /// An empty `StatusList` renders its own header, which would read as
  /// "rows were looked for and none settled" when it means only that
  /// every file on disk predated the JSON notification.
  #[test]
  fn a_drain_of_only_legacy_text_draws_no_status_list() {
    let report =
      report_of(&[DrainOutcome::Legacy("pushed".to_owned())]).unwrap();

    assert!(rows(&report).is_none(), "{:?}", report.blocks);
    assert!(!report.notes.is_empty());
  }

  /// The banner this replaced was a hand-drawn rule and heading; the
  /// sentence it carried has to survive, or the rows read as this
  /// session's work.
  #[test]
  fn every_drain_says_the_pushes_belong_to_an_earlier_session() {
    let report = report_of(&[settled("my-s3", true)]).unwrap();

    assert!(
      report.notes.contains(&Note::new(
        Outcome::Info,
        "these pushes were started by an earlier session",
      )),
      "{:?}",
      report.notes
    );
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod signing_key_tests {
  use std::{os::unix::fs::PermissionsExt, path::Path};

  use super::{
    KeyLocation,
    KeyOutcome,
    SECRET_MODE,
    SIGNING_KEY_DIR,
    Secret,
    SecretMinter,
    SigningPosture,
    derived_signing_key_path,
    ensure_signing_key_with,
    push_single_target,
    resolve_signing_key_location,
    signing_key_name,
    signing_posture,
    unsigned_push_warning,
  };
  use crate::args::CacheTarget;

  /// A minter that answers without a `nix`, and counts how often it was
  /// asked.
  ///
  /// The count is the whole point of the fixture: "must not regenerate"
  /// is a claim about how many times the secret was produced, and a test
  /// that only compared file contents would pass against an
  /// implementation that re-minted the same bytes.
  struct CountingMinter {
    minted: std::cell::Cell<usize>,
  }

  impl CountingMinter {
    const fn new() -> Self {
      Self {
        minted: std::cell::Cell::new(0),
      }
    }
  }

  impl SecretMinter for CountingMinter {
    fn mint(&self, key_name: &str) -> Result<Secret, String> {
      self.minted.set(self.minted.get() + 1);
      // Shaped like Nix's own output: `<name>:<base64>` and a trailing
      // newline, so the "stored byte-for-byte" claim is exercised.
      Ok(Secret::new(format!("{key_name}:c2VjcmV0\n")))
    }
  }

  /// A minter that always fails, for the "nothing left behind" claim.
  struct FailingMinter;

  impl SecretMinter for FailingMinter {
    fn mint(&self, _key_name: &str) -> Result<Secret, String> {
      Err("no nix on this machine".to_owned())
    }
  }

  fn target(name: &str) -> CacheTarget {
    CacheTarget {
      name: name.to_owned(),
      ..CacheTarget::default()
    }
  }

  // 1.5, first half.
  #[test]
  fn an_absent_key_is_created_private_to_its_owner() {
    let dir = tempfile::tempdir().unwrap();
    let path = derived_signing_key_path(dir.path(), "r2").unwrap();
    let minter = CountingMinter::new();

    let outcome = ensure_signing_key_with(&path, "r2", &minter).unwrap();

    assert_eq!(outcome, KeyOutcome::Created);
    assert_eq!(minter.minted.get(), 1);
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(
      mode & 0o777,
      SECRET_MODE,
      "a signing key must be readable by its owner only, got {mode:o}"
    );
    // The directory is no good at `0600` either: a key nobody can list
    // is a key nobody can rotate.
    let dir_mode = std::fs::metadata(path.parent().unwrap())
      .unwrap()
      .permissions()
      .mode();
    assert_eq!(dir_mode & 0o077, 0, "got {dir_mode:o}");
    // Nix's own bytes, newline included.
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "r2-1:c2VjcmV0\n");
  }

  // 1.5, second half. The claim `ensure_keypair`'s own test makes.
  #[test]
  fn a_present_key_is_byte_and_mtime_identical_on_a_second_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = derived_signing_key_path(dir.path(), "r2").unwrap();
    let minter = CountingMinter::new();
    ensure_signing_key_with(&path, "r2", &minter).unwrap();

    let before = std::fs::read(&path).unwrap();
    let mtime_before = std::fs::metadata(&path).unwrap().modified().unwrap();

    let outcome = ensure_signing_key_with(&path, "r2", &minter).unwrap();

    assert_eq!(outcome, KeyOutcome::AlreadyPresent);
    assert_eq!(minter.minted.get(), 1, "must not regenerate");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(
      std::fs::metadata(&path).unwrap().modified().unwrap(),
      mtime_before
    );
  }

  #[test]
  fn a_failed_mint_leaves_no_file_for_the_next_run_to_trust() {
    let dir = tempfile::tempdir().unwrap();
    let path = derived_signing_key_path(dir.path(), "r2").unwrap();

    let err = ensure_signing_key_with(&path, "r2", &FailingMinter).unwrap_err();

    assert!(!path.exists(), "an empty file would read as a key forever");
    let message = err.to_string();
    assert!(message.contains("no nix on this machine"), "{message}");
    assert!(
      message.contains("signing_key"),
      "the remedy must name the field that opts out: {message}"
    );
  }

  #[test]
  fn an_existing_world_readable_key_is_tightened_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = derived_signing_key_path(dir.path(), "r2").unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "r2-1:c2VjcmV0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
      .unwrap();
    let before = std::fs::read(&path).unwrap();

    let outcome =
      ensure_signing_key_with(&path, "r2", &CountingMinter::new()).unwrap();

    assert_eq!(outcome, KeyOutcome::AlreadyPresent);
    assert_eq!(
      std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
      SECRET_MODE
    );
    assert_eq!(std::fs::read(&path).unwrap(), before, "contents untouched");
  }

  // 1.2, both halves, and 1.6's "not relocated".
  #[test]
  fn the_default_location_comes_from_the_target_name() {
    let location =
      resolve_signing_key_location(&target("r2"), Path::new("/cfg/xi"))
        .unwrap();

    assert_eq!(
      location,
      KeyLocation::Derived(Path::new("/cfg/xi/keys/r2.secret").to_path_buf())
    );
    assert!(location.is_derived());
    assert_eq!(signing_key_name("r2"), "r2-1");
  }

  #[test]
  fn an_explicit_signing_key_is_taken_verbatim() {
    let configured = CacheTarget {
      signing_key: Some("/run/secrets/r2-cache".to_owned()),
      ..target("r2")
    };

    let location =
      resolve_signing_key_location(&configured, Path::new("/cfg/xi")).unwrap();

    assert_eq!(
      location,
      KeyLocation::Configured(Path::new("/run/secrets/r2-cache").to_path_buf())
    );
    assert!(
      !location.is_derived(),
      "a configured path is never xi's to record or move"
    );
    // The config directory contributes nothing, which is what "never
    // relocate" means: a sops-nix or agenix mount keeps working.
    assert!(!location.path().starts_with("/cfg/xi"));
  }

  // 1.6. The explicit path is neither written nor relocated, and the
  // derived path it would otherwise have used stays empty.
  #[test]
  fn an_explicit_signing_key_is_neither_written_nor_relocated() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let configured_path = elsewhere.path().join("r2-cache");
    std::fs::write(&configured_path, "r2-1:bW91bnRlZA==\n").unwrap();
    let before = std::fs::read(&configured_path).unwrap();
    let configured = CacheTarget {
      signing_key: Some(configured_path.display().to_string()),
      ..target("r2")
    };

    let location =
      resolve_signing_key_location(&configured, dir.path()).unwrap();

    assert_eq!(location.path(), configured_path.as_path());
    assert_eq!(std::fs::read(&configured_path).unwrap(), before);
    assert!(
      !dir.path().join(SIGNING_KEY_DIR).exists(),
      "nothing may be derived beside a key the operator already named"
    );
  }

  #[test]
  fn a_target_name_that_is_not_a_filename_is_refused_by_name() {
    let err = derived_signing_key_path(Path::new("/cfg/xi"), "../../etc/nix")
      .unwrap_err();
    let message = err.to_string();
    assert!(message.contains("../../etc/nix"), "{message}");
    assert!(message.contains("signing_key"), "{message}");

    for rejected in ["", ".", "..", "a/b", "name with spaces"] {
      assert!(
        derived_signing_key_path(Path::new("/cfg/xi"), rejected).is_err(),
        "'{rejected}' must not become a filename"
      );
    }
    for accepted in ["r2", "dauliac-r2", "my_cache", "cache.example.com"] {
      assert!(
        derived_signing_key_path(Path::new("/cfg/xi"), accepted).is_ok(),
        "'{accepted}' is an ordinary target name"
      );
    }
  }

  // 1.7. Key generation must never be a side effect of a push.
  #[test]
  fn a_push_against_a_keyless_target_mints_no_key_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let keyless = CacheTarget {
      // `true` rather than a real store URI: the claim is about what the
      // push does *not* do, and a push that cannot reach a bucket makes
      // the claim just as well as one that can.
      push_command: vec!["true".to_owned()],
      ..target("r2")
    };
    let derived = derived_signing_key_path(dir.path(), "r2").unwrap();

    // The result is deliberately ignored: whether `true` is on PATH
    // changes whether the push succeeds and changes nothing about the
    // key.
    let _ignored =
      push_single_target(&keyless, Path::new("/nix/store/not-a-real-path"));

    assert!(!derived.exists(), "a push must not mint a key");
    assert!(!dir.path().join(SIGNING_KEY_DIR).exists());
    assert_eq!(signing_posture(&keyless), SigningPosture::Unsigned);
    assert!(!signing_posture(&keyless).is_signed());

    let warning = unsigned_push_warning(&keyless.name);
    assert!(warning.contains("r2"), "{warning}");
    assert!(warning.contains("unsigned"), "{warning}");
    assert!(warning.contains("require-sigs"), "{warning}");
    assert!(
      warning.contains("xi cache key"),
      "the remedy must name the verb that mints: {warning}"
    );
  }

  #[test]
  fn a_keyed_target_signs_with_the_path_it_was_given() {
    let keyed = CacheTarget {
      signing_key: Some("/run/secrets/r2-cache".to_owned()),
      ..target("r2")
    };
    assert_eq!(
      signing_posture(&keyed),
      SigningPosture::Signed(Path::new("/run/secrets/r2-cache").to_path_buf())
    );
    assert!(signing_posture(&keyed).is_signed());
  }

  #[test]
  fn outcome_wire_spelling_is_stable() {
    assert_eq!(KeyOutcome::Created.as_str(), "created");
    assert_eq!(KeyOutcome::AlreadyPresent.as_str(), "already_present");
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod redaction_tests {
  //! The store-URL redaction, from bead xi-n2ew (the decrypted push
  //! URL leaked four ways on the happy path).
  //!
  //! A module of its own rather than folded into `tests` above: these
  //! arrived on `fix/xi-n2ew-cache-url-leak` while `main` grew its own
  //! `tests` module around `display_store_uri`, and the two conflicted
  //! wholesale. Keeping them separate preserves both sets intact
  //! instead of picking a winner between a formatter's tests and a
  //! redactor's.

  use super::{redact_store_url, redact_store_urls};

  /// Where a store URL can hide a credential, as the cases that must all
  /// come out the same way. Not a parameter blocklist: the query form is
  /// only one of four, and the fourth is the host.
  #[test]
  fn redaction_keeps_the_scheme_and_drops_the_rest() {
    assert_eq!(
      redact_store_url("s3://my-cache?secret-key=SUPERSECRET123"),
      "s3://<redacted>"
    );
    assert_eq!(
      redact_store_url("https://user:SUPERSECRET123@cache.example"),
      "https://<redacted>"
    );
    assert_eq!(
      redact_store_url("ssh://host/srv/SUPERSECRET123/cache"),
      "ssh://<redacted>"
    );
    // The host alone, which `push_url_file`'s doc comment calls secret:
    // "an account id, a bucket naming scheme".
    assert_eq!(
      redact_store_url("s3://acme-7741-SUPERSECRET123-nix"),
      "s3://<redacted>"
    );
  }

  #[test]
  fn redaction_fails_closed_on_what_it_cannot_parse() {
    for value in [
      "not-a-url-SUPERSECRET123",
      "://SUPERSECRET123",
      "s3://",
      "a b://SUPERSECRET123",
    ] {
      let redacted = redact_store_url(value);
      assert!(
        !redacted.contains("SUPERSECRET"),
        "{value} passed through as {redacted}"
      );
    }
  }

  #[test]
  fn text_redaction_finds_the_url_nix_echoed_back() {
    let said = "error: unable to upload to \
                's3://my-cache?secret-key=SUPERSECRET123', retrying";
    assert_eq!(
      redact_store_urls(said, None),
      "error: unable to upload to 's3://<redacted>', retrying"
    );
  }

  /// The half shape cannot reach: a value that is not a URL at all, which
  /// is what an undecrypted `push_url_file` looks like.
  #[test]
  fn text_redaction_scrubs_the_known_value_verbatim() {
    let said = "unknown store 'not-a-url-SUPERSECRET123'";
    assert_eq!(
      redact_store_urls(said, Some("not-a-url-SUPERSECRET123")),
      "unknown store '<redacted>'"
    );
  }

  /// How `nix` and the AWS SDK under it actually name a destination they
  /// could not reach: the bucket, with no scheme in front of it. Neither a
  /// pass over URL-shaped tokens nor a substitution of the whole URL can
  /// see this, so each of these is a component of `known` on its own.
  #[test]
  fn text_redaction_scrubs_a_scheme_less_echo_of_the_destination() {
    let known = "s3://acme-7741-SUPERSECRET123-nix?secret-key=TOPSECRET";
    for said in [
      "error: bucket 'acme-7741-SUPERSECRET123-nix?secret-key=TOPSECRET' is \
       not accessible",
      "error: bucket 'acme-7741-SUPERSECRET123-nix' is not accessible",
      "error: rejected secret-key=TOPSECRET",
      // A parameter's value outside its `name=value` pair. This one is
      // not log-only: the message it sits in becomes `queue.json`'s
      // `last_error`, so it outlives the run on disk.
      "error: AccessDenied: the key TOPSECRET was rejected",
    ] {
      let redacted = redact_store_urls(said, Some(known));
      assert!(
        !redacted.contains("SUPERSECRET123") && !redacted.contains("TOPSECRET"),
        "{said}\n came out as\n{redacted}"
      );
      assert!(
        redacted.contains("error: "),
        "the message itself must survive: {redacted}"
      );
    }
  }

  /// The price of the pass above, bounded. A component short enough to be
  /// a word of `nix`'s own vocabulary is not a replacement target: a URL
  /// with `/var/lib/nix` in it would otherwise scrub every `/nix/store`
  /// path out of the diagnosis that explains the failure.
  #[test]
  fn text_redaction_leaves_a_short_component_alone() {
    let known = "file:///var/lib/nix/cache";
    let said =
      "error: creating directory '/nix/store/abc-foo': Permission denied";
    assert_eq!(redact_store_urls(said, Some(known)), said);
  }
}
