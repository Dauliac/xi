//! The one line sink that exists today: drop the stream.
//!
//! [`Discard`] is what remains. The `NomPipe` sink that used to
//! live beside it is gone: `decision-nom.md` resolved open question 4
//! against xi piping into nix-output-monitor at all (nom owns the
//! stream exclusively, so xi rendering beside it prints the build
//! twice), and `crates/xi/tests/bdd_nom_cutover.rs` fails the build on
//! any crate that defines such a runner. This crate arrived from
//! another branch carrying a fourth copy of the pipeline the cutover
//! had already removed from three crates, with no caller anywhere in
//! the workspace. Removed rather than exempted, because the decision
//! is written down and nom stays what that decision made it: an
//! operator-invoked tool on PATH.

use std::io;

use crate::LineSink;

/// A sink that drops every line.
///
/// What `run_quiet` uses: the record is the point, the rendering is
/// not.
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
