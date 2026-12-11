//! Transience classification for
//! [`SshTransport`](super::engine::SshTransport)'s raw process results.
//!
//! `run`, `copy_closure` and `sync_dir` are the only code that sees the raw
//! `ssh`/`rsync`/`nix copy` exit status, which is why the classifier lives
//! here rather than in `xi_core::retry`: deciding what a given exit code
//! *means* is a judgement specific to those spawns, while the retry loop
//! itself (`xi_core::retry::retry`) stays agnostic to what it is retrying.

use std::process::ExitStatus;

use color_eyre::Result;
use xi_core::retry::Transience;

/// Classify a completed `ssh`/`rsync`/`nix copy` spawn for
/// [`xi_core::retry::retry`].
///
/// A local spawn failure (`Err`) is always transient: the binary existing
/// one second and not the next is itself the transient condition. Of a
/// completed process, exit code `255` is `ssh`'s own "could not establish
/// or maintain the connection" code and is classified transient; any other
/// non-zero is the remote command's own failure and is never retried
/// automatically, because the remote side may have already made a
/// partial, non-idempotent change. A signal-killed `ssh` (`status.code()`
/// is `None`) is classified transient too: it is a local-side failure
/// (something killed the client process), not a remote one, so there is
/// no partial remote state to worry about preserving.
#[must_use]
pub fn classify_ssh_exit(result: &Result<ExitStatus>) -> Transience {
  result.as_ref().map_or(Transience::Transient, |status| {
    match status.code() {
      Some(255) | None => Transience::Transient,
      _ => Transience::Permanent,
    }
  })
}

/// Transience of one attempt of an idempotent copy: `nix copy`,
/// `nix-copy-closure`, or `rsync --archive --delete`.
///
/// Any failure is transient, and that is a property of the OPERATIONS,
/// not optimism. All three converge the destination toward the source
/// and are safe to repeat, so the non-idempotence argument that makes
/// [`classify_ssh_exit`] refuse to retry a remote command's own failure
/// does not apply - and these programs do not share ssh's `255`
/// convention anyway: rsync says 10, 12, 30 or 35 for its transient
/// network family and `nix copy` says 1 for everything (bead
/// xi-qubg.1), so the ssh classifier made exactly one attempt at three
/// of the four call sites no matter what `--retry` said. A code table
/// per program was the alternative, and it under-retries silently the
/// day a program adds a code; idempotence makes the broad verdict safe,
/// and `max_attempts` bounds the cost of retrying a genuinely permanent
/// failure.
///
/// Success is `Permanent` because [`xi_core::retry::retry`]'s classifier
/// sees every attempt's result, `Ok` included: permanent is "do not try
/// again", which is as true of done as of doomed.
#[must_use]
pub fn classify_idempotent_copy_exit(
  result: &Result<ExitStatus>,
) -> Transience {
  match result {
    Ok(status) if status.success() => Transience::Permanent,
    _ => Transience::Transient,
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use std::process::Command;

  use color_eyre::eyre::eyre;

  use super::*;

  /// An `ExitStatus` for the given code, produced by actually running a
  /// shell rather than hand-rolling the platform-specific raw encoding.
  fn exit_status(code: i32) -> ExitStatus {
    Command::new("sh")
      .arg("-c")
      .arg(format!("exit {code}"))
      .status()
      .unwrap()
  }

  /// rsync's transient-network family and `nix copy`'s catch-all `1`
  /// (the codes xi-qubg.1 measured being classified Permanent) all
  /// retry under the idempotent classifier.
  #[test]
  fn an_idempotent_copy_retries_any_failure() {
    for code in [1, 10, 12, 23, 30, 35, 255] {
      assert_eq!(
        classify_idempotent_copy_exit(&Ok(exit_status(code))),
        Transience::Transient,
        "exit {code} must be retried on an idempotent copy"
      );
    }
    let spawn_failure: Result<ExitStatus> = Err(eyre!("failed to spawn"));
    assert_eq!(
      classify_idempotent_copy_exit(&spawn_failure),
      Transience::Transient
    );
  }

  /// Success is "do not try again": the retry primitive's classifier
  /// sees `Ok` results too, so a `Transient` success would loop a
  /// finished copy until attempts ran out.
  #[test]
  fn an_idempotent_copy_stops_on_success() {
    assert_eq!(
      classify_idempotent_copy_exit(&Ok(exit_status(0))),
      Transience::Permanent
    );
  }

  #[test]
  fn a_local_spawn_failure_is_transient() {
    let result: Result<ExitStatus> = Err(eyre!("failed to spawn ssh"));
    assert_eq!(classify_ssh_exit(&result), Transience::Transient);
  }

  #[test]
  fn exit_255_is_transient() {
    let result: Result<ExitStatus> = Ok(exit_status(255));
    assert_eq!(classify_ssh_exit(&result), Transience::Transient);
  }

  #[cfg(unix)]
  #[test]
  fn a_signal_killed_ssh_is_transient() {
    use std::os::unix::process::ExitStatusExt;

    // Raw wait-status encoding for "terminated by signal 9 (SIGKILL)":
    // the low 7 bits carry the signal number, which is what makes
    // `ExitStatus::code()` return `None`.
    let status = ExitStatus::from_raw(9);
    assert_eq!(status.code(), None, "sanity: this encodes a signal death");
    let result: Result<ExitStatus> = Ok(status);
    assert_eq!(classify_ssh_exit(&result), Transience::Transient);
  }

  #[test]
  fn exit_1_is_permanent() {
    let result: Result<ExitStatus> = Ok(exit_status(1));
    assert_eq!(classify_ssh_exit(&result), Transience::Permanent);
  }

  #[test]
  fn exit_0_is_permanent() {
    let result: Result<ExitStatus> = Ok(exit_status(0));
    assert_eq!(classify_ssh_exit(&result), Transience::Permanent);
  }

  #[test]
  fn other_non_zero_exits_are_permanent() {
    for code in [2, 42, 127] {
      let result: Result<ExitStatus> = Ok(exit_status(code));
      assert_eq!(
        classify_ssh_exit(&result),
        Transience::Permanent,
        "exit {code} should not be retried"
      );
    }
  }
}
