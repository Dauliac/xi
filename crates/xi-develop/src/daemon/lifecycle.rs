//! Daemon lifecycle — start, stop, ensure, stale detection.
//!
//! The socket is the ONLY source of truth for liveness (cimera pattern).
//! PID file is advisory.

use std::{
  fs,
  path::{Path, PathBuf},
  time::Duration,
};

use color_eyre::Result;
use tracing::debug;
use xi_core::sink::Sink;
use xi_view::Renderer;

use super::client;
use crate::{dirs, ui};

const PID_FILE: &str = "daemon.pid";
const STARTUP_WAIT_MS: u64 = 100;
const STARTUP_RETRIES: u32 = 30; // 30 × 100ms = 3s max wait

/// `PID` file content: `pid:version:binary_hash`
struct PidInfo {
  pid:     u32,
  version: String,
}

/// Ensure daemon is running. Start it if not.
///
/// # Errors
/// Returns an error if the daemon cannot be started.
pub fn ensure(flake_root: &Path) -> Result<PathBuf> {
  let fid = dirs::flake_id(&fs::canonicalize(flake_root)?);
  let socket_path = dirs::daemon_socket_path(&fid);

  // Already running and healthy?
  if client::is_alive(&socket_path) {
    // Check version
    if let Ok(status) = client::status(&socket_path) {
      if status.version == env!("CARGO_PKG_VERSION") {
        debug!("Daemon already running (pid check via socket)");
        return Ok(socket_path);
      }
      // Version mismatch — restart silently
      let _ = client::shutdown(&socket_path);
      std::thread::sleep(Duration::from_millis(200));
    }
  }

  // Cleanup stale socket/pid
  cleanup_stale(&fid);

  // Start daemon
  start(flake_root, &fid)?;

  // Wait for socket to appear
  for _ in 0..STARTUP_RETRIES {
    if client::is_alive(&socket_path) {
      debug!("Daemon started successfully");
      return Ok(socket_path);
    }
    std::thread::sleep(Duration::from_millis(STARTUP_WAIT_MS));
  }

  color_eyre::eyre::bail!(
    "Daemon failed to start within {}s",
    u64::from(STARTUP_RETRIES) * STARTUP_WAIT_MS / 1000
  )
}

/// Start the daemon as a background process.
///
/// # Errors
/// Returns an error if the process cannot be spawned.
fn start(flake_root: &Path, flake_id: &str) -> Result<()> {
  let xi_bin = resolve_xi_bin();
  let runtime_dir = dirs::daemon_runtime_dir(flake_id);

  // Validate before spawning and before writing the pid file: a child that
  // cannot bind would otherwise leave a pid file pointing at a dead process.
  dirs::check_socket_path_len(&dirs::daemon_socket_path(flake_id))?;

  fs::create_dir_all(&runtime_dir)?;

  // Read develop config from xi config.toml
  let (eval_interval, watch_extra, eval_cache) = read_develop_config();

  let mut args = vec![
    "develop".to_string(),
    "daemon".to_string(),
    "start".to_string(),
    "--flake".to_string(),
    flake_root.display().to_string(),
    "--eval-interval".to_string(),
    eval_interval.to_string(),
    "--eval-cache".to_string(),
    eval_cache,
  ];
  for pattern in &watch_extra {
    args.push("--watch-extra".to_string());
    args.push(pattern.clone());
  }

  let child = std::process::Command::new(&xi_bin)
    .args(&args)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()?;

  // Write PID file
  let pid_content = format!("{}:{}", child.id(), env!("CARGO_PKG_VERSION"));
  fs::write(runtime_dir.join(PID_FILE), pid_content)?;

  Ok(())
}

/// Stop the daemon.
///
/// # Errors
/// Returns an error if shutdown fails.
///
/// # Why these two lines stopped going through `Notification::render`
///
/// Both were built as a [`Notification`](super::protocol::Notification)
/// and rendered here, which put the `[xi]` label on them. That label is
/// for notifications arriving *asynchronously* in a shell prompt, where
/// the operator has to be told which program is talking; `xi develop
/// daemon stop` is an operator who typed the command and is waiting on it,
/// so the label answered a question nobody had asked. These are statements
/// about this run, which is `crate::ui`'s shape, and the bytes are the
/// composition root's renderer's.
///
/// The trailing `...` on the first one went with it. Three dots meaning
/// "in flight" is a mark chosen at a call site, and in-flight is exactly
/// what `Outcome` has no value for: see `crate::ui::loading`.
pub fn stop(
  flake_root: &Path,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let fid = dirs::flake_id(&fs::canonicalize(flake_root)?);
  let socket_path = dirs::daemon_socket_path(&fid);

  if client::is_alive(&socket_path) {
    ui::info(sink, renderer, "devshell daemon stopping");
    client::shutdown(&socket_path)?;
    // Wait for socket to disappear
    for _ in 0..20 {
      if !socket_path.exists() {
        return Ok(());
      }
      std::thread::sleep(Duration::from_millis(100));
    }
  }

  // Force cleanup
  cleanup_stale(&fid);
  ui::success(sink, renderer, "devshell daemon stopped");
  Ok(())
}

/// Clean up stale runtime files.
fn cleanup_stale(flake_id: &str) {
  let runtime_dir = dirs::daemon_runtime_dir(flake_id);

  // Try to kill stale PID
  if let Ok(content) = fs::read_to_string(runtime_dir.join(PID_FILE))
    && let Some(pid_str) = content.split(':').next()
    && let Ok(pid) = pid_str.parse::<u32>()
  {
    #[cfg(unix)]
    {
      unsafe {
        libc::kill(pid.cast_signed(), libc::SIGTERM);
      }
    }
    debug!("Sent SIGTERM to stale daemon pid {pid}");
  }

  // Remove runtime files
  let _ = fs::remove_file(runtime_dir.join(PID_FILE));
  let _ = fs::remove_file(dirs::daemon_socket_path(flake_id));
}

/// Read [develop] config from xi config.toml (best-effort).
pub(crate) fn read_develop_config() -> (u64, Vec<String>, String) {
  let config_path = std::env::var("XI_CONFIG").map_or_else(
    |_| {
      let config_home = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| {
        std::env::var("HOME")
          .map_or_else(|_| "/tmp".to_string(), |h| format!("{h}/.config"))
      });
      std::path::PathBuf::from(config_home).join("xi/config.toml")
    },
    std::path::PathBuf::from,
  );

  let Ok(content) = fs::read_to_string(&config_path) else {
    return (5, vec![], "lock".to_string());
  };

  // Minimal TOML parsing — just extract [develop] values
  let mut eval_interval = 5u64;
  let mut watch_extra = Vec::new();
  let mut eval_cache = "lock".to_string();
  let mut in_develop = false;

  for line in content.lines() {
    let trimmed = line.trim();
    if trimmed == "[develop]" {
      in_develop = true;
      continue;
    }
    if trimmed.starts_with('[') {
      in_develop = false;
      continue;
    }
    if !in_develop {
      continue;
    }
    if let Some(val) = trimmed.strip_prefix("eval_interval")
      && let Some(val) = val.trim().strip_prefix('=')
      && let Ok(n) = val.trim().parse::<u64>()
    {
      eval_interval = n.max(1);
    }
    if let Some(val) = trimmed.strip_prefix("watch_extra")
      && let Some(val) = val.trim().strip_prefix('=')
    {
      let val = val.trim();
      // Parse TOML array: ["*.yaml", "version.txt"]
      if val.starts_with('[') {
        let inner = val.trim_start_matches('[').trim_end_matches(']');
        for item in inner.split(',') {
          let item = item.trim().trim_matches('"').trim_matches('\'');
          if !item.is_empty() {
            watch_extra.push(item.to_string());
          }
        }
      }
    }
    if let Some(val) = trimmed.strip_prefix("eval_cache")
      && let Some(val) = val.trim().strip_prefix('=')
    {
      let val = val.trim().trim_matches('"').trim_matches('\'');
      if !val.is_empty() {
        eval_cache = val.to_string();
      }
    }
  }

  (eval_interval, watch_extra, eval_cache)
}

fn resolve_xi_bin() -> String {
  // Read from persisted xi-bin file
  let bin_path = dirs::state_base().join("xi-bin");
  fs::read_to_string(&bin_path).unwrap_or_else(|_| {
    // Fallback to current exe
    std::env::current_exe()
      .map_or_else(|_| "xi".to_string(), |p| p.display().to_string())
  })
}
