//! The two line sinks that exist today: hand the stream to
//! `nix-output-monitor`, or drop it.

use std::{
  fs::File,
  io::{self, Write as _},
};

use subprocess::{Exec, Job, Redirection};

use crate::{Error, LineSink};

/// The renderer xi has always used: `nom --json` reading the raw
/// internal-json stream on stdin, drawing to the inherited terminal.
///
/// This is a child process rather than a library call because that is
/// what xi already shipped; the [`LineSink`] seam is what makes it
/// replaceable later without touching any call site.
#[derive(Debug)]
pub struct NomPipe {
  child: Job,
  /// Taken on [`LineSink::finish`] so dropping it closes nom's stdin,
  /// which is the only way nom learns the build is over.
  stdin: Option<File>,
}

impl NomPipe {
  /// Spawn `nom --json`.
  ///
  /// # Errors
  ///
  /// Returns [`Error::Spawn`] if `nom` is not on `PATH`. The old
  /// shell pipeline failed the same way, so callers that relied on
  /// that behaviour keep it.
  pub fn start() -> Result<Self, Error> {
    let mut child = Exec::cmd("nom")
      .arg("--json")
      .stdin(Redirection::Pipe)
      .start()?;
    let stdin = child.stdin.take();

    Ok(Self { child, stdin })
  }

  /// Close nom's stdin and reap it. Idempotent, so [`Drop`] can call
  /// it after an explicit [`LineSink::finish`] already did.
  fn shutdown(&mut self) {
    drop(self.stdin.take());
    let _ = self.child.wait();
  }
}

impl LineSink for NomPipe {
  fn write_line(&mut self, line: &[u8]) -> io::Result<()> {
    match self.stdin.as_mut() {
      Some(stdin) => {
        stdin.write_all(line)?;
        stdin.write_all(b"\n")
      },
      // Writing after finish() is a caller mistake, not a failure
      // worth surfacing: nom is already gone.
      None => Ok(()),
    }
  }

  fn finish(&mut self) -> io::Result<()> {
    self.shutdown();
    Ok(())
  }
}

impl Drop for NomPipe {
  fn drop(&mut self) {
    self.shutdown();
  }
}

/// Reads the stream for the record and renders nothing.
///
/// This is what a caller uses when it wants the facts without the
/// progress display: a daemon, a test, a `--quiet` path.
#[derive(Debug, Clone, Copy, Default)]
pub struct Discard;

impl LineSink for Discard {
  fn write_line(&mut self, _line: &[u8]) -> io::Result<()> {
    Ok(())
  }

  fn finish(&mut self) -> io::Result<()> {
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use super::*;

  #[test]
  fn discard_accepts_everything_and_finishes_clean() {
    let mut sink = Discard;

    assert!(sink.write_line(b"@nix {}").is_ok());
    assert!(sink.finish().is_ok());
    // finish is called again by run() on some paths; it must not care.
    assert!(sink.finish().is_ok());
  }
}
