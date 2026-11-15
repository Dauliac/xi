use std::{
  ffi::OsString,
  io::{BufRead, Read, Write as _},
  path::Path,
};

use color_eyre::{
  Result,
  eyre::{Context, eyre},
};
use subprocess::{Exec, Redirection};
use tracing::{debug, error, info};
use xi_core::command::{CommandKind, NixCommand, exec_with_streaming};

use super::{RemoteHost, get_flake_flags, get_nix_sshopts_env};

#[derive(Debug, Clone, Copy)]
enum CopyDirection<'a> {
  FromRemote(&'a RemoteHost),
  ToRemote {
    host:            &'a RemoteHost,
    use_substitutes: bool,
  },
  BetweenRemotes {
    from_host:       &'a RemoteHost,
    to_host:         &'a RemoteHost,
    use_substitutes: bool,
  },
}

impl CopyDirection<'_> {
  fn args(self) -> Vec<String> {
    match self {
      Self::FromRemote(host) => {
        vec![
          "--no-check-sigs".to_string(),
          "--from".to_string(),
          store_uri(host),
        ]
      },
      Self::ToRemote {
        host,
        use_substitutes,
      } => {
        let mut args = vec![
          "--no-check-sigs".to_string(),
          "--to".to_string(),
          store_uri(host),
        ];
        push_substitute_on_destination(&mut args, use_substitutes);
        args
      },
      Self::BetweenRemotes {
        from_host,
        to_host,
        use_substitutes,
      } => {
        let mut args = vec![
          "--no-check-sigs".to_string(),
          "--from".to_string(),
          store_uri(from_host),
          "--to".to_string(),
          store_uri(to_host),
        ];
        push_substitute_on_destination(&mut args, use_substitutes);
        args
      },
    }
  }
}

fn push_substitute_on_destination(
  args: &mut Vec<String>,
  use_substitutes: bool,
) {
  if use_substitutes {
    args.push("--substitute-on-destination".to_string());
  }
}

fn store_uri(host: &RemoteHost) -> String {
  host.nix_store_uri()
}

fn build_nix_copy_command<P: Into<OsString>>(
  direction: CopyDirection<'_>,
  path: P,
) -> Exec {
  NixCommand::new(CommandKind::Copy)
    .global_args(get_flake_flags())
    .args(direction.args())
    .arg(path.into())
    .env("NIX_SSHOPTS", get_nix_sshopts_env())
    .to_exec()
}

/// Copy a Nix closure from a remote host to localhost.
pub fn copy_closure_from(host: &RemoteHost, path: &str) -> Result<()> {
  info!("Copying result from build host '{host}'");

  let cmd = build_nix_copy_command(CopyDirection::FromRemote(host), path);
  debug!(?cmd, "nix copy --from");

  let (exit_status, _stdout, stderr) = exec_with_streaming(cmd, true)
    .wrap_err("Failed to copy closure from remote host")?;

  if !exit_status.success() {
    color_eyre::eyre::bail!(format_copy_failure(
      &format!("nix copy --from '{host}' failed"),
      exit_status,
      &stderr,
    ));
  }

  Ok(())
}

/// Where a line read off a subprocess pipe is written while the copy runs.
///
/// Task 14.3 deleted the `indicatif` bar that used to own this write via
/// `ProgressBar::println`. The relay is a plain function pointer rather than
/// a method on a bar, which keeps the streaming machinery independent of any
/// presentation decision and lets the deadlock test substitute a recorder
/// without weakening the concurrency it exercises. Task 14.4 replaces
/// [`relay_to_stderr`] with the single output sink.
type LineRelay = fn(&str);

/// The production relay.
///
/// Both pipes land on stderr because that is where they landed before: a
/// spinner built by `ProgressBar::new_spinner()` draws on stderr, and
/// `ProgressBar::println` writes to the draw target. Keeping stdout free of
/// subprocess chatter is also what makes `nix copy`'s caller safe to pipe.
///
/// Not `eprintln!`, which panics when the write fails - and the write
/// fails on EPIPE, which is what `xi os switch --target-host h 2>&1 | head`
/// hands it. This runs on a reader thread, so that panic surfaces as
/// "Stderr thread panicked" and a closure copy that was succeeding is
/// reported as a failed deploy. What it replaced swallowed the error: the
/// last line of indicatif's `ProgressState::println` is `let _ =
/// drawable.draw();`. A dropped status line is not worth a failed deploy.
fn relay_to_stderr(line: &str) {
  let mut stderr = std::io::stderr().lock();
  let _ = writeln!(stderr, "{line}");
}

fn spawn_stream_relay_thread<R>(
  pipe: R,
  relay: LineRelay,
  stream_name: &'static str,
) -> std::thread::JoinHandle<Result<String>>
where
  R: Read + Send + 'static,
{
  std::thread::spawn(move || {
    let mut reader = std::io::BufReader::new(pipe);
    let mut line = Vec::new();
    let mut output = String::new();

    loop {
      line.clear();
      let bytes_read = reader
        .read_until(b'\n', &mut line)
        .wrap_err_with(|| format!("Failed to read {stream_name}"))?;

      if bytes_read == 0 {
        break;
      }

      let message = String::from_utf8_lossy(&line);
      relay(message.trim_end_matches(['\r', '\n']));
      output.push_str(&message);
    }

    Ok(output)
  })
}

fn format_copy_failure(
  message: &str,
  exit_status: subprocess::ExitStatus,
  stderr: &str,
) -> String {
  let stderr = stderr.trim();

  if stderr.is_empty() {
    format!("{message} (exit status: {exit_status:?})")
  } else {
    format!("{message} (exit status: {exit_status:?})\nstderr:\n{stderr}")
  }
}

/// Run `cmd`, draining stdout and stderr concurrently and handing every
/// line to `relay`.
///
/// Both pipes are drained by their own thread and both threads are started
/// before [`subprocess::Popen::wait`]. That ordering is the whole point: a
/// child that fills one pipe's kernel buffer blocks until it is read, so
/// draining the pipes one after the other, or waiting on the child before
/// draining either, deadlocks as soon as the output outgrows the buffer.
fn exec_with_stream_relay(
  cmd: Exec,
  relay: LineRelay,
) -> Result<(subprocess::ExitStatus, String, String)> {
  let mut job = cmd
    .stdout(Redirection::Pipe)
    .stderr(Redirection::Pipe)
    .start()
    .wrap_err("Failed to start command")?;

  let stdout_pipe = job
    .stdout
    .take()
    .ok_or_else(|| eyre!("Failed to capture stdout"))?;
  let stderr_pipe = job
    .stderr
    .take()
    .ok_or_else(|| eyre!("Failed to capture stderr"))?;

  let stdout_thread = spawn_stream_relay_thread(stdout_pipe, relay, "stdout");
  let stderr_thread = spawn_stream_relay_thread(stderr_pipe, relay, "stderr");

  let exit_status = job
    .wait()
    .wrap_err("Failed to wait for command completion")?;

  let stdout = stdout_thread
    .join()
    .map_err(|_| eyre!("Stdout thread panicked"))??;
  let stderr = stderr_thread
    .join()
    .map_err(|_| eyre!("Stderr thread panicked"))??;

  Ok((exit_status, stdout, stderr))
}

/// Copy a Nix closure from localhost to a remote host.
///
/// Uses `nix copy --to <host-store-uri>` to transfer a store path and its
/// dependencies from the local Nix store to a remote machine via SSH.
///
/// When `use_substitutes` is enabled, the remote host will attempt to fetch
/// missing paths from configured binary caches instead of transferring them
/// over SSH, which can significantly improve performance and reduce bandwidth
/// usage.
///
/// # Arguments
///
/// * `host` - The remote host to copy the closure to. SSH connection
///   multiplexing and options from `NIX_SSHOPTS` are automatically applied.
/// * `path` - The store path to copy (e.g., `/nix/store/xxx-nixos-system`). All
///   dependencies (the complete closure) are copied automatically.
/// * `use_substitutes` - When `true`, adds `--substitute-on-destination` to
///   allow the remote host to fetch missing paths from binary caches instead of
///   transferring them over SSH.
///
/// # Returns
///
/// Returns `Ok(())` on success, or an error if the copy operation fails.
///
/// # Errors
///
/// Returns an error if:
///
/// - The SSH connection to the remote host fails
/// - The `nix copy` command fails (e.g., insufficient disk space on remote,
///   network issues, authentication failures)
/// - The path does not exist in the local store
pub fn copy_to_remote(
  host: &RemoteHost,
  path: &Path,
  use_substitutes: bool,
) -> Result<()> {
  let cmd = build_nix_copy_command(
    CopyDirection::ToRemote {
      host,
      use_substitutes,
    },
    path,
  );
  debug!(?cmd, "nix copy --to");

  // Task 14.3 deleted the `indicatif` spinner that used to cover this copy.
  // `nix copy` reports no total, so the bar had no measured denominator; the
  // subprocess output it relayed is the real signal and is kept.
  info!("Copying closure to remote host '{host}'");

  let copy_result = exec_with_stream_relay(cmd, relay_to_stderr);

  let (exit_status, _stdout, stderr) =
    copy_result.wrap_err("Failed to copy closure to remote host")?;

  if !exit_status.success() {
    error!("Failed to copy closure to remote host '{host}'");
    color_eyre::eyre::bail!(format_copy_failure(
      &format!("nix copy --to '{host}' failed"),
      exit_status,
      &stderr,
    ));
  }
  info!("Copied closure to remote host '{host}'");

  Ok(())
}

/// Copy a Nix closure from one remote host to another.
/// Uses `nix copy --from <source-store-uri> --to <dest-store-uri>`.
pub fn copy_closure_between_remotes(
  from_host: &RemoteHost,
  to_host: &RemoteHost,
  path: &str,
  use_substitutes: bool,
) -> Result<()> {
  info!("Copying closure from '{}' to '{}'", from_host, to_host);

  let cmd = build_nix_copy_command(
    CopyDirection::BetweenRemotes {
      from_host,
      to_host,
      use_substitutes,
    },
    path,
  );
  debug!(?cmd, "nix copy between remotes");

  let (exit_status, _stdout, stderr) = exec_with_streaming(cmd, true)
    .wrap_err("Failed to copy closure between remote hosts")?;

  if !exit_status.success() {
    color_eyre::eyre::bail!(format_copy_failure(
      &format!("nix copy from '{from_host}' to '{to_host}' failed"),
      exit_status,
      &stderr,
    ));
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "Fine in tests"
  )]
  use std::{
    io::Read,
    sync::{
      atomic::{AtomicUsize, Ordering},
      mpsc,
    },
    time::Duration,
  };

  use super::*;

  #[test]
  fn test_copy_direction_to_remote_args() {
    let host = RemoteHost::parse("build.example").unwrap();

    assert_eq!(
      CopyDirection::ToRemote {
        host:            &host,
        use_substitutes: true,
      }
      .args(),
      vec![
        "--no-check-sigs",
        "--to",
        "ssh-ng://build.example",
        "--substitute-on-destination",
      ]
    );
  }

  #[test]
  fn test_copy_direction_preserves_ssh_store_scheme() {
    let host = RemoteHost::parse("ssh://build.example").unwrap();

    assert_eq!(
      CopyDirection::ToRemote {
        host:            &host,
        use_substitutes: true,
      }
      .args(),
      vec![
        "--no-check-sigs",
        "--to",
        "ssh://build.example",
        "--substitute-on-destination",
      ]
    );
  }

  #[test]
  fn test_copy_direction_from_remote_cannot_take_substitute_policy() {
    let host = RemoteHost::parse("build.example").unwrap();

    assert_eq!(CopyDirection::FromRemote(&host).args(), vec![
      "--no-check-sigs",
      "--from",
      "ssh-ng://build.example"
    ]);
  }

  #[test]
  fn test_copy_direction_between_remotes_args() {
    let from_host = RemoteHost::parse("build.example").unwrap();
    let to_host = RemoteHost::parse("target.example").unwrap();

    assert_eq!(
      CopyDirection::BetweenRemotes {
        from_host:       &from_host,
        to_host:         &to_host,
        use_substitutes: true,
      }
      .args(),
      vec![
        "--no-check-sigs",
        "--from",
        "ssh-ng://build.example",
        "--to",
        "ssh-ng://target.example",
        "--substitute-on-destination",
      ]
    );
  }

  #[test]
  fn test_copy_direction_preserves_ipv6_store_uri_brackets() {
    let host = RemoteHost::parse("user@[2001:db8::1]").unwrap();

    assert_eq!(
      CopyDirection::ToRemote {
        host:            &host,
        use_substitutes: false,
      }
      .args(),
      vec!["--no-check-sigs", "--to", "ssh-ng://user@[2001:db8::1]"]
    );
  }

  /// Lines handed to the relay by any test in this module.
  ///
  /// A `LineRelay` is a bare `fn` pointer, so the recorder has to be
  /// process-global. Only the deadlock scenario reads it, and it resets the
  /// counter before it runs.
  static RELAYED_LINES: AtomicUsize = AtomicUsize::new(0);

  /// A relay that records rather than prints, so the deadlock scenario can
  /// assert that every line still reached a sink without flooding the test
  /// harness with 4000 lines.
  // Counts every line, including the empty one a blank subprocess line
  // becomes: `spawn_stream_relay_thread` hands the relay
  // `message.trim_end_matches(['\r', '\n'])`, so a line that is only a
  // newline arrives as "". `nix copy` emits blank lines, and a recorder
  // that asserted otherwise would turn one into "Stdout thread panicked".
  fn recording_relay(_line: &str) {
    RELAYED_LINES.fetch_add(1, Ordering::SeqCst);
  }

  /// A reader that always returns an I/O error, used to test error
  /// propagation through `spawn_stream_relay_thread`.
  struct FaultyReader;

  impl Read for FaultyReader {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
      Err(std::io::Error::new(
        std::io::ErrorKind::BrokenPipe,
        "simulated pipe failure",
      ))
    }
  }

  /// Lines per stream. Each line is padded past 100 bytes, so each pipe
  /// carries well over 200 KiB - comfortably more than the 64 KiB kernel
  /// pipe buffer on Linux. That is what makes this a deadlock test rather
  /// than a smoke test: with only a handful of short lines the child never
  /// blocks on a full pipe, so a sequential implementation would pass.
  const DEADLOCK_LINES: usize = 2000;

  /// How long the scenario gives the run before calling it deadlocked.
  /// Without this the regression would hang the suite instead of failing it.
  /// The healthy path finishes in well under a second, so this is roughly a
  /// 600x margin and still bounds the failure.
  const DEADLOCK_TIMEOUT: Duration = Duration::from_secs(30);

  /// Scenario: a subprocess that floods both pipes is drained without
  /// deadlocking, and every line still reaches the relay.
  ///
  /// This is the spinner-era `no_deadlock` guard, rewritten against the
  /// relay that replaced `ProgressBar::println` and strengthened in two
  /// ways: the output now exceeds the pipe buffer, and the run is bounded
  /// by a timeout so a reintroduced deadlock is reported as a failure.
  ///
  /// It fails if the deadlock comes back. Draining stdout to completion
  /// before starting the stderr reader, or calling `job.wait()` before
  /// spawning either reader, leaves the child blocked in `write(2)` on the
  /// full stderr pipe while this side blocks in `read(2)` on stdout that
  /// will never close. Neither side can progress, `recv_timeout` expires,
  /// and the assertion below reports it.
  #[test]
  fn test_exec_with_stream_relay_mixed_output_no_deadlock() {
    RELAYED_LINES.store(0, Ordering::SeqCst);

    // Interleaved stdout and stderr, both past the pipe buffer.
    let script = format!(
      r#"
pad=$(printf 'x%.0s' $(seq 1 100))
for i in $(seq 1 {DEADLOCK_LINES}); do
  echo "stdout $i $pad"
  echo "stderr $i $pad" >&2
done
"#
    );
    let cmd = Exec::cmd("bash").arg("-c").arg(script);

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
      let _ignored = tx.send(exec_with_stream_relay(cmd, recording_relay));
    });

    let result = rx.recv_timeout(DEADLOCK_TIMEOUT).unwrap_or_else(|_| {
      panic!(
        "exec_with_stream_relay deadlocked on mixed stdout/stderr: no result \
         after {DEADLOCK_TIMEOUT:?}"
      )
    });

    assert!(
      result.is_ok(),
      "exec_with_stream_relay must not fail on mixed stdout/stderr"
    );
    let (_status, stdout, stderr) = result.unwrap();
    assert!(stdout.contains(&format!("stdout {DEADLOCK_LINES} ")));
    assert!(stderr.contains(&format!("stderr {DEADLOCK_LINES} ")));

    // The relay replaced the bar's `println`; it must not have dropped the
    // output on the way.
    assert_eq!(
      RELAYED_LINES.load(Ordering::SeqCst),
      DEADLOCK_LINES * 2,
      "every line read off both pipes must reach the relay"
    );
  }

  /// Lines, and blank lines, seen by [`blank_counting_relay`].
  ///
  /// Its own counters rather than [`RELAYED_LINES`], so this scenario and
  /// the deadlock scenario cannot see each other's lines when the whole
  /// module runs in one process.
  static BLANK_RELAY_LINES: AtomicUsize = AtomicUsize::new(0);
  static BLANK_RELAY_EMPTIES: AtomicUsize = AtomicUsize::new(0);

  /// A relay that counts lines and, separately, blank ones.
  fn blank_counting_relay(line: &str) {
    BLANK_RELAY_LINES.fetch_add(1, Ordering::SeqCst);
    if line.is_empty() {
      BLANK_RELAY_EMPTIES.fetch_add(1, Ordering::SeqCst);
    }
  }

  /// Scenario: a blank line in subprocess output is relayed, not fatal.
  ///
  /// `spawn_stream_relay_thread` hands the relay
  /// `message.trim_end_matches(['\r', '\n'])`, so a line that is only a
  /// newline reaches it as the empty string. `nix copy` emits blank lines.
  /// A relay that treats one as a contract violation panics on a reader
  /// thread, and `exec_with_stream_relay` turns that into "Stdout thread
  /// panicked" - a copy reported as failed because the subprocess pressed
  /// return.
  #[test]
  fn test_exec_with_stream_relay_passes_a_blank_line_through() {
    // GIVEN a subprocess whose output contains a blank line
    BLANK_RELAY_LINES.store(0, Ordering::SeqCst);
    BLANK_RELAY_EMPTIES.store(0, Ordering::SeqCst);
    let cmd = Exec::cmd("bash")
      .arg("-c")
      .arg("echo first; echo; echo last");

    // WHEN its output is relayed
    let (_status, stdout, _stderr) =
      exec_with_stream_relay(cmd, blank_counting_relay)
        .expect("a subprocess that prints a blank line still succeeds");

    // THEN all three lines reached the relay, one of them empty
    assert_eq!(
      BLANK_RELAY_LINES.load(Ordering::SeqCst),
      3,
      "every line reaches the relay, blank ones included"
    );
    assert_eq!(
      BLANK_RELAY_EMPTIES.load(Ordering::SeqCst),
      1,
      "the blank line reaches the relay as the empty string"
    );

    // AND the captured output still carries it verbatim
    assert_eq!(stdout, "first\n\nlast\n");
  }

  #[test]
  fn test_spawn_stream_relay_thread_error_propagation() {
    let handle =
      spawn_stream_relay_thread(FaultyReader, recording_relay, "faulty-stream");
    let result = handle
      .join()
      .expect("spawn_stream_relay_thread should not panic");
    assert!(
      result.is_err(),
      "spawn_stream_relay_thread must propagate read errors"
    );
  }

  #[test]
  fn test_exec_with_stream_relay_command_start_error_propagation() {
    // A nonexistent command triggers `cmd.start()` failure.
    // This should verify that errors propagate out of
    // `exec_with_stream_relay` rather than panicking.
    let cmd = Exec::cmd("nonexistent_command_xyz_123");
    let result = exec_with_stream_relay(cmd, recording_relay);
    assert!(
      result.is_err(),
      "exec_with_stream_relay must propagate command start errors"
    );
  }

  /// Scenario: the production relay performs a real write.
  ///
  /// That `copy_to_remote` still passes `relay_to_stderr` is enforced by
  /// the compiler rather than here: the function is private, so dropping
  /// its only call site makes it dead code, and the crate denies warnings.
  /// What this covers is the write itself, which libtest captures.
  #[test]
  fn test_production_relay_writes_the_line() {
    relay_to_stderr("relay smoke line");
  }
}
