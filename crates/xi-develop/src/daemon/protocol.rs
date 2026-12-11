//! Daemon protocol types — JSON over Unix socket.
//!
//! Wire format: 4-byte little-endian length prefix + JSON payload.

use serde::{Deserialize, Serialize};
use xi_view::{Note, Outcome, Plain, Renderer as _, Report, View, ViewName};

/// Blocking eval request (for `xi develop` sync entry).
#[derive(Debug, Serialize, Deserialize)]
pub struct EvalRequest {
  pub target: String,
}

/// Eval response with package changes.
#[derive(Debug, Serialize, Deserialize)]
pub struct EvalResponse {
  pub env_file_path:    String,
  pub changes:          Vec<PackageChange>,
  pub eval_duration_ms: u64,
}

/// Status request/response.
#[derive(Debug, Serialize, Deserialize)]
pub struct StatusResponse {
  pub state:               DaemonState,
  pub uptime_secs:         u64,
  pub consumer_count:      u32,
  pub current_target:      String,
  pub package_count:       u32,
  pub version:             String,
  /// Store paths currently being pushed to cache.
  pub active_cache_pushes: Vec<String>,
}

/// Shutdown request (empty).
#[derive(Debug, Serialize, Deserialize)]
pub struct ShutdownRequest {}

/// Notification severity/type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifKind {
  /// Devshell is evaluating.
  Loading,
  /// Devshell ready / updated (with optional package diff).
  Success,
  /// Informational (hook stdout, status messages).
  Info,
  /// Non-fatal warning (offline, stale, degraded).
  Warn,
  /// Eval or hook failure.
  Error,
}

impl NotifKind {
  /// The severity this kind carries, in the facade's vocabulary.
  ///
  /// The mapping used to be a five-arm match on `xi_core::style::Icon`
  /// inside [`Notification::render`], which fused a severity together with
  /// a glyph. Here it is only the severity; the glyph belongs to whatever
  /// renders the note.
  ///
  /// `Loading` folds onto [`Outcome::Info`] rather than onto
  /// `RowState::Running`, for the reason `crate::ui`'s module
  /// documentation sets out: these lines go to an append-only stderr that
  /// scrolls, so a line saying `running` says it forever - nothing can go
  /// back and revise it when the work finishes. "Work has started" is true
  /// when it is written and stays true afterwards, and that is what `Info`
  /// means. In-flight as a *state* belongs to a region a renderer redraws,
  /// and a shell prompt has no such region.
  #[must_use]
  pub const fn outcome(self) -> Outcome {
    match self {
      Self::Loading | Self::Info => Outcome::Info,
      Self::Success => Outcome::Ok,
      Self::Warn => Outcome::Warn,
      Self::Error => Outcome::Fail,
    }
  }
}

/// A notification message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
  pub message: String,
  pub kind:    NotifKind,
}

impl Notification {
  /// Create a loading notification.
  pub fn loading(msg: impl Into<String>) -> Self {
    Self {
      message: msg.into(),
      kind:    NotifKind::Loading,
    }
  }

  /// Create a success notification.
  pub fn success(msg: impl Into<String>) -> Self {
    Self {
      message: msg.into(),
      kind:    NotifKind::Success,
    }
  }

  /// Create an info notification.
  pub fn info(msg: impl Into<String>) -> Self {
    Self {
      message: msg.into(),
      kind:    NotifKind::Info,
    }
  }

  /// Create a warning notification.
  pub fn warn(msg: impl Into<String>) -> Self {
    Self {
      message: msg.into(),
      kind:    NotifKind::Warn,
    }
  }

  /// Create an error notification.
  pub fn error(msg: impl Into<String>) -> Self {
    Self {
      message: msg.into(),
      kind:    NotifKind::Error,
    }
  }

  /// This notification as a view model: one note, carrying its severity.
  ///
  /// The model is what crosses into the UI. Nothing here picks a glyph, an
  /// ink, a width or a delimiter, so this type has no styling decision
  /// left on it for a call site to disagree with.
  ///
  /// It is safe to build here even though this is a wire type, because
  /// **no string crosses the socket**: `PromptResponse.notifications`
  /// carries `Notification` *values*, the daemon only ever pushes models
  /// (`server.rs` renders nothing), and every caller of the rendering half
  /// is on the client side after deserialisation. Porting the rendering
  /// therefore needed no protocol change, which is also why
  /// `daemon::lifecycle::stop` could simply stop calling it.
  #[must_use]
  pub fn view(&self) -> View {
    View::report(
      ViewName::StatusReport,
      Report::new()
        .noting(Note::new(self.kind.outcome(), self.message.clone())),
    )
  }

  /// The notification, rendered for a terminal.
  ///
  /// # What this was, and what was wrong with it
  ///
  /// `format!("{} {}", icon.render_with_label("xi"), self.message)` over a
  /// five-arm `NotifKind` to `xi_core::style::Icon` match: a glyph and a
  /// bracketed label chosen inside a `serde` protocol type, which is the
  /// defect `PackageDiff::to_notification_raw` was deleted for. Both
  /// decisions now belong to a renderer, reached through [`Self::view`].
  ///
  /// # Why the `[xi]` label is gone rather than redrawn
  ///
  /// `xi_core::style` argued the opposite, and recorded the argument
  /// twice: that the label was load bearing, because these notifications
  /// arrive asynchronously in a shell prompt interleaved with whatever
  /// else writes there, so `[xi]` was the one thing saying who was
  /// speaking; and that the facade had no row for a delimited label over
  /// arbitrary text, so the site had to wait for one. Measured, neither
  /// half holds:
  ///
  /// * The label was the constant `"xi"` at the single call site. It named the
  ///   program, not the subject - which is exactly why `xi-flake`'s
  ///   `locate::say` dropped its own constant `"locate"` instead of redrawing
  ///   it.
  /// * Every message the daemon actually pushes already opens with the word an
  ///   operator recognises: `devshell ready`, `devshell updated`, `devshell
  ///   failed`, `devshell daemon could not start`. The sentence says who is
  ///   speaking, in better words than `[xi]` did.
  /// * The two facade rows that could carry a name mean something else.
  ///   `Report::about` takes a `Subject`, which is a heading over a record:
  ///   both `Line` and `Plain` draw it on its own line, and `Line` puts a
  ///   section break under it, so one prompt line would become three.
  ///   `StatusRow` is a row of *named work* with a state, which a notification
  ///   is not. Borrowing either to mean "who is speaking" is inventing a row's
  ///   meaning at a call site, the same rule that stopped the bracket.
  ///
  /// So the attribution is dropped, deliberately, which is the second of
  /// the two outcomes `xi_core::style` said this site was waiting for. If
  /// it turns out to be wanted, it belongs to a renderer rather than here:
  /// a renderer knows whether it is writing into an interleaved prompt or
  /// into a pipe, and a protocol type never can.
  ///
  /// # Why a `String` and a `Plain`, still
  ///
  /// `DevelopAction::Prompt` is one of the arms `DevelopArgs::run` hands
  /// no `&dyn Renderer`, because it writes shell source its caller feeds
  /// to `eval`; so no renderer reaches `prompt::render_notifications`,
  /// this method's only remaining caller. That is the documented
  /// intermediate `xi-flake`'s `locate::say` records: this body becomes
  /// `renderer.render_to_string(&self.view())` at the call site the moment
  /// one is threaded down, and [`Self::view`] is already the whole of the
  /// model, so that change touches nothing in this file.
  ///
  /// The trailing newline is trimmed because `Sink::line` writes one of
  /// its own. It is the same adjustment `locate::say` makes by iterating
  /// `lines()`, and the only byte-level decision left here.
  #[must_use]
  pub fn render(&self) -> String {
    Plain::bare()
      .render_to_string(&self.view())
      .trim_end()
      .to_owned()
  }
}

/// Package change entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageChange {
  pub kind:        ChangeKind,
  pub name:        String,
  pub old_version: String,
  pub new_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
  Added,
  Removed,
  Updated,
}

/// Request to push a store path to one of the daemon's own
/// configured binary caches.
///
/// This request *names* a capability; it does not carry one. It used
/// to carry `cache_url`, `push_command` and `sign_key`, which meant
/// the client chose the destination, the executable and the signing
/// key, and the daemon obeyed. That is survivable only while the
/// daemon runs as the same user as its clients. The moment one runs
/// privileged, the same handler is a root shell for anyone who can
/// reach the socket, a cache-poisoning oracle for anyone who wants a
/// store path signed, and an exfiltration channel to a destination of
/// the caller's choosing.
///
/// The destination, the executable and the key now come from the
/// daemon's own configuration, selected by `target`. A name the
/// daemon does not have is refused.
#[derive(Debug, Serialize, Deserialize)]
pub struct CachePushRequest {
  /// Nix store path to push.
  pub store_path: String,
  /// Name of a `[cache.<name>]` target in the daemon's own config.
  pub target:     String,
}

/// Response to a cache push request.
#[derive(Debug, Serialize, Deserialize)]
pub struct CachePushResponse {
  /// Whether the push was accepted (queued).
  pub accepted: bool,
}

/// Daemon state — covers all lifecycle phases and degraded modes.
///
/// Adding a variant here requires extending [`crate::daemon::state_meta`] as
/// well. That module contains a compile-time exhaustive `match` that fails
/// the build if a variant is added without a catalog entry (SC-016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaemonState {
  Starting,
  Evaluating,
  Ready,
  BuildFailed {
    error:       String,
    retry_count: u32,
  },
  WatcherDegraded,
  ConfigError {
    error: String,
  },
  ShuttingDown,
  /// v3: A read-only query has an in-flight job producing the value.
  ///
  /// Emitted by `Query::*` reads when the value is not yet materialised
  /// but a job is running. Carries the running job id.
  Pending {
    job_id: String,
  },
  /// v3: The requested value has no producer and no job is running.
  ///
  /// Emitted by `Query::*` reads for values that never existed and are
  /// not being computed (e.g. a query for a non-existent target).
  Missing,
  /// v3: The daemon is serving from a degraded source (offline cache,
  /// stale watcher, partial results).
  Degraded {
    reason: String,
  },
  /// v3: A job has made no progress for longer than the stuck threshold.
  Stuck {
    job_id:   String,
    stuck_ms: u64,
  },
  /// v3: The daemon is aborting a stuck job and restarting itself.
  SelfHealing,
}

/// Request sent by `xi develop prompt` to the daemon.
#[derive(Debug, Serialize, Deserialize)]
pub struct PromptRequest {
  pub consumer_pid: u32,
  pub target:       String,
  pub cwd:          String,
  pub is_subshell:  bool,
  pub parent_pid:   Option<u32>,
}

/// Structured response from daemon to prompt command.
/// The Rust binary generates shell code from this.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptResponse {
  pub should_source_env:     bool,
  pub env_file_path:         Option<String>,
  pub should_source_hook:    bool,
  pub hook_file_path:        Option<String>,
  pub should_exit:           bool,
  pub should_spawn_subshell: bool,
  pub spawn_flake_root:      Option<String>,
  pub notifications:         Vec<Notification>,
  pub daemon_state:          DaemonState,
  pub is_trusted:            bool,
}

/// Request sent on subshell EXIT to deregister a consumer.
#[derive(Debug, Serialize, Deserialize)]
pub struct DeregisterRequest {
  pub consumer_pid: u32,
}

/// Response to a deregister request.
#[derive(Debug, Serialize, Deserialize)]
pub struct DeregisterResponse {
  pub was_registered:      bool,
  pub remaining_consumers: u32,
}

/// Envelope for all daemon messages (tagged union for multiplexing).
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DaemonRequest {
  Eval(EvalRequest),
  CachePush(CachePushRequest),
  Prompt(PromptRequest),
  Deregister(DeregisterRequest),
  Status,
  Shutdown,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DaemonResponse {
  Eval(EvalResponse),
  CachePush(CachePushResponse),
  Prompt(PromptResponse),
  Deregister(DeregisterResponse),
  Status(StatusResponse),
  Shutdown,
  Error { message: String },
}

/// Write a length-prefixed JSON message to a writer.
///
/// # Errors
/// Returns an error if serialization or I/O fails.
pub fn write_message<W: std::io::Write, T: Serialize>(
  writer: &mut W,
  msg: &T,
) -> std::io::Result<()> {
  let json = serde_json::to_vec(msg)
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
  #[allow(clippy::cast_possible_truncation)] // messages won't exceed 4GB
  let len = (json.len() as u32).to_le_bytes();
  writer.write_all(&len)?;
  writer.write_all(&json)?;
  writer.flush()
}

/// Maximum accepted message length (JSON body).
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Read one length-prefixed frame without decoding the JSON body.
///
/// Used by the server dispatcher to peek the protocol version before
/// committing to a specific deserialiser.
///
/// # Errors
///
/// Returns an error on short reads or when the announced length exceeds
/// [`MAX_FRAME_BYTES`].
pub fn read_frame<R: std::io::Read>(
  reader: &mut R,
) -> std::io::Result<Vec<u8>> {
  let mut len_buf = [0u8; 4];
  reader.read_exact(&mut len_buf)?;
  let len = u32::from_le_bytes(len_buf) as usize;

  if len > MAX_FRAME_BYTES {
    return Err(std::io::Error::new(
      std::io::ErrorKind::InvalidData,
      format!("Message too large: {len} bytes"),
    ));
  }

  let mut buf = vec![0u8; len];
  reader.read_exact(&mut buf)?;
  Ok(buf)
}

/// Read a length-prefixed JSON message from a reader.
///
/// # Errors
/// Returns an error if deserialization or I/O fails.
pub fn read_message<R: std::io::Read, T: for<'de> Deserialize<'de>>(
  reader: &mut R,
) -> std::io::Result<T> {
  let buf = read_frame(reader)?;
  serde_json::from_slice(&buf)
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn write_read_message_roundtrip() {
    let req = DaemonRequest::Status;
    let mut buf = Vec::new();
    write_message(&mut buf, &req).expect("write");
    let mut cursor = std::io::Cursor::new(buf);
    let decoded: DaemonRequest = read_message(&mut cursor).expect("read");
    assert!(matches!(decoded, DaemonRequest::Status));
  }

  #[test]
  fn daemon_state_serde() {
    let state = DaemonState::Evaluating;
    let json = serde_json::to_string(&state).expect("serialize");
    let decoded: DaemonState =
      serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, DaemonState::Evaluating);
  }
}
