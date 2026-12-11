use std::{
  ffi::OsString,
  io::{BufRead, Read},
  path::Path,
};

use color_eyre::{
  Result,
  eyre::{Context, eyre},
};
use nix_command::{CommandKind, NixCommand};
use subprocess::{Exec, Redirection};
use tracing::{debug, error, info};
use xi_core::{
  command::exec_with_streaming,
  sink::{Sink, Stream},
};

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
pub fn copy_closure_from(
  host: &RemoteHost,
  path: &str,
  sink: &Sink,
) -> Result<()> {
  info!("Copying result from build host '{host}'");

  let cmd = build_nix_copy_command(CopyDirection::FromRemote(host), path);
  debug!(?cmd, "nix copy --from");

  let (exit_status, _stdout, stderr) = exec_with_streaming(cmd, true, sink)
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

/// Which stream a line read off a subprocess pipe is relayed onto.
///
/// Both pipes land on stderr because that is where they landed before: the
/// `indicatif` spinner deleted by task 14.3 drew on stderr, and
/// `ProgressBar::println` wrote to its draw target. Keeping stdout free of
/// subprocess chatter is also what makes `nix copy`'s caller safe to pipe.
///
/// What stood here was a `type LineRelay = fn(&str)` plus a
/// `relay_to_stderr` that locked `std::io::stderr()` itself. The function
/// pointer bought the streaming machinery independence from a presentation
/// decision while the progress bar was being removed, and let the deadlock
/// scenario substitute a recorder. A [`Sink`] is that same independence as
/// a value rather than as a bare `fn`, so the indirection stopped paying
/// for itself, and the raw handle was this module's last direct stream
/// write. [`Sink::line`] keeps the one property the old write was spelled
/// out longhand for: a failed write is dropped, not raised. EPIPE from
/// `xi os switch --target-host h 2>&1 | head` arrives on a reader thread,
/// where a panic surfaces as "Stderr thread panicked" and a closure copy
/// that was succeeding is reported as a failed deploy.
const RELAY_STREAM: Stream = Stream::Err;

/// Drain `pipe` on its own thread, relaying each line onto `sink` and
/// returning the stream in full once it closes.
///
/// `sink` is taken by value because the reader thread outlives this call
/// and so needs a `'static` handle. A clone addresses the same target, so
/// the two threads [`exec_with_stream_relay`] starts cannot disagree about
/// where the bytes go, and one whole line goes out under one lock.
fn spawn_stream_relay_thread<R>(
  pipe: R,
  sink: Sink,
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
      sink.line(RELAY_STREAM, message.trim_end_matches(['\r', '\n']));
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
    format!("{message} ({exit_status})")
  } else {
    format!("{message} ({exit_status})\nstderr:\n{stderr}")
  }
}

/// Run `cmd`, draining stdout and stderr concurrently and relaying every
/// line onto `sink`.
///
/// Both pipes are drained by their own thread and both threads are started
/// before [`subprocess::Popen::wait`]. That ordering is the whole point: a
/// child that fills one pipe's kernel buffer blocks until it is read, so
/// draining the pipes one after the other, or waiting on the child before
/// draining either, deadlocks as soon as the output outgrows the buffer.
fn exec_with_stream_relay(
  cmd: Exec,
  sink: &Sink,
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

  let stdout_thread =
    spawn_stream_relay_thread(stdout_pipe, sink.clone(), "stdout");
  let stderr_thread =
    spawn_stream_relay_thread(stderr_pipe, sink.clone(), "stderr");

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
/// * `sink` - Where `nix copy`'s own output is relayed, line by line, while the
///   copy is still running. Received from the composition root and never
///   constructed here: a library that picks its own output target cannot be
///   piped safely and cannot be read back by a caller under test.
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
  sink: &Sink,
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

  let copy_result = exec_with_stream_relay(cmd, sink);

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
  sink: &Sink,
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

  let (exit_status, _stdout, stderr) = exec_with_streaming(cmd, true, sink)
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
  use std::{io::Read, sync::mpsc, time::Duration};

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
  /// deadlocking, and every line still reaches the sink.
  ///
  /// This is the spinner-era `no_deadlock` guard, rewritten against the
  /// sink that replaced `ProgressBar::println` and strengthened in three
  /// ways: the output now exceeds the pipe buffer, the run is bounded by a
  /// timeout so a reintroduced deadlock is reported as a failure, and the
  /// closing assertion reads the relayed text back instead of counting
  /// calls, which also proves the two reader threads did not lose a line
  /// to each other.
  ///
  /// It fails if the deadlock comes back. Draining stdout to completion
  /// before starting the stderr reader, or calling `job.wait()` before
  /// spawning either reader, leaves the child blocked in `write(2)` on the
  /// full stderr pipe while this side blocks in `read(2)` on stdout that
  /// will never close. Neither side can progress, `recv_timeout` expires,
  /// and the assertion below reports it.
  #[test]
  fn test_exec_with_stream_relay_mixed_output_no_deadlock() {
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

    // One capturing sink, written to by both reader threads and read back
    // here: `relay_sink` is the clone the run owns, `sink` the handle this
    // scenario keeps. Both address the same buffers.
    let sink = Sink::capture();
    let relay_sink = sink.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
      let _ignored = tx.send(exec_with_stream_relay(cmd, &relay_sink));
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

    // The sink replaced the bar's `println`; it must not have dropped the
    // output on the way. A line count rather than a substring match,
    // because losing lines under load is the second failure mode this
    // scenario covers.
    assert_eq!(
      sink.captured(Stream::Err).lines().count(),
      DEADLOCK_LINES * 2,
      "every line read off both pipes must reach the sink"
    );
  }

  /// Scenario: a blank line in subprocess output is relayed, not fatal.
  ///
  /// `spawn_stream_relay_thread` hands the sink
  /// `message.trim_end_matches(['\r', '\n'])`, so a line that is only a
  /// newline reaches it as the empty string. `nix copy` emits blank lines.
  /// A sink that treated one as a contract violation would panic on a
  /// reader thread, and `exec_with_stream_relay` turns that into "Stdout
  /// thread panicked" - a copy reported as failed because the subprocess
  /// pressed return. [`Sink::line`] cannot: it formats whatever it is
  /// handed, and drops the write error rather than raising it.
  #[test]
  fn test_exec_with_stream_relay_passes_a_blank_line_through() {
    // GIVEN a subprocess whose output contains a blank line
    let sink = Sink::capture();
    let cmd = Exec::cmd("bash")
      .arg("-c")
      .arg("echo first; echo; echo last");

    // WHEN its output is relayed
    let (_status, stdout, _stderr) = exec_with_stream_relay(cmd, &sink)
      .expect("a subprocess that prints a blank line still succeeds");

    // THEN all three lines reached the sink, the middle one as the empty
    // string - which the relayed text shows directly, rather than a
    // counter standing in for it
    assert_eq!(
      sink.captured(Stream::Err),
      "first\n\nlast\n",
      "every line reaches the sink, the blank one as the empty string"
    );

    // AND the captured output still carries it verbatim
    assert_eq!(stdout, "first\n\nlast\n");
  }

  /// Scenario: the relay hands subprocess bytes over unchanged,
  /// escape sequences included.
  ///
  /// GIVEN a stream carrying an SGR-coloured line, a bare ESC, and a
  /// line of plain text
  /// WHEN it is relayed
  /// THEN every byte read reaches the sink in the order it arrived,
  /// AND the escapes are neither stripped nor re-encoded,
  /// AND the relay adds none of its own.
  ///
  /// # Why this is `xi-remote`'s share of bead `xi-nrwd.2.8`
  ///
  /// That bead lists two sites in this crate and asks for each to be
  /// converted to render through a `&dyn Renderer`. Neither can be,
  /// and this scenario is the reason stated as a property instead of
  /// as a sentence. This site and the one in `remote.rs` are **byte
  /// relays**: what goes to the sink is `nix`'s output, or the remote
  /// activation's, read off a pipe. There is no view here, so there
  /// is nothing for a renderer to render, and handing this function
  /// one could only make it worse - a renderer that touched these
  /// bytes would be re-rendering another program's already-rendered
  /// output.
  ///
  /// So the ESC count for this crate's "surface" is not zero because
  /// the port was skipped. It is however many escapes the subprocess
  /// chose, in every environment, because this crate contributes
  /// none and removes none. The sibling crates in the bead answer
  /// 0/16 and 0/72 across the same three environments; this one
  /// answers "whatever arrived", and that is the correct answer for
  /// a relay.
  ///
  /// Proven by revert: strip, escape or re-wrap the message on its
  /// way to `sink.line` and this fails on the exact bytes.
  ///
  /// A `Cursor` rather than a subprocess, because the claim is about
  /// what the relay does to bytes and a shell would put its own
  /// quoting between the scenario and the assertion.
  #[test]
  fn the_relay_hands_escape_bytes_over_unchanged() {
    // GIVEN
    let sink = Sink::capture();
    let source = "\u{1b}[31mcopying 3 paths\u{1b}[0m\n\u{1b}\nplain\n";

    // WHEN
    let handle = spawn_stream_relay_thread(
      std::io::Cursor::new(source.as_bytes().to_vec()),
      sink.clone(),
      "escape-stream",
    );
    let returned = handle
      .join()
      .expect("the relay thread must not panic on escape bytes")
      .expect("a cursor cannot fail to read");

    // THEN the captured stream is the source, byte for byte. The relay
    // trims the trailing newline off each line and `Sink::line` writes
    // one back, so a round trip is the identity here and any
    // difference is the relay's doing.
    assert_eq!(
      sink.captured(RELAY_STREAM),
      source,
      "the relay must hand subprocess bytes to the sink unchanged; an escape \
       sequence stripped here is colour `nix` chose and the operator asked \
       for, deleted by the program relaying it"
    );

    // AND the value handed back to the caller is the same stream, so
    // the two readers of this output cannot disagree about it.
    assert_eq!(
      returned, source,
      "the text returned to the caller and the text relayed to the sink are \
       one stream read once"
    );

    // AND nothing was invented: three ESC bytes in, three out.
    assert_eq!(
      sink.captured(RELAY_STREAM).matches('\u{1b}').count(),
      3,
      "the relay adds no escape of its own and drops none"
    );
  }

  #[test]
  fn test_spawn_stream_relay_thread_error_propagation() {
    let handle =
      spawn_stream_relay_thread(FaultyReader, Sink::capture(), "faulty-stream");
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
    let result = exec_with_stream_relay(cmd, &Sink::capture());
    assert!(
      result.is_err(),
      "exec_with_stream_relay must propagate command start errors"
    );
  }
}
