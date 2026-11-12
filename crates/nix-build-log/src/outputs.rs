//! The store-query adapter: the two questions the event stream cannot
//! answer, asked of the real nix.
//!
//! A build-start event names a recipe. Turning that into "which paths
//! now exist because of it" needs the store, because a derivation can
//! declare several outputs and a failed build leaves none of them
//! valid.
//!
//! Both questions go through `nix-store`, the legacy interface, on
//! purpose. The modern `nix derivation show` would answer them in one
//! call, but its JSON shape is not stable across implementations:
//! Lix 2.95.2 returns `{"<store path>": {...}}` while `CppNix` 2.34
//! returns `{"derivations": {"<basename>": {...}}}`. `nix-store
//! --query --outputs` prints one path per line on both, and a line of
//! text is a contract we can keep.

use std::collections::HashSet;

use subprocess::{Exec, Redirection};

use crate::{DrvPath, Error, StorePath, StoreQuery};

/// Asks the real nix, through `nix-store`.
#[derive(Debug, Clone)]
pub struct NixStoreQuery {
  program: String,
}

impl Default for NixStoreQuery {
  fn default() -> Self {
    Self {
      program: "nix-store".to_owned(),
    }
  }
}

impl NixStoreQuery {
  /// Query through the `nix-store` found on `PATH`.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Query through an explicitly named program.
  ///
  /// Tests use this to point at a stub; an operator whose `nix-store`
  /// is wrapped can use it to reach the real one.
  #[must_use]
  pub fn with_program(program: impl Into<String>) -> Self {
    Self {
      program: program.into(),
    }
  }

  /// Run the program with `args`, returning its stdout.
  fn capture(&self, args: &[String]) -> Result<String, Error> {
    let captured = Exec::cmd(&self.program)
      .args(args)
      .stdout(Redirection::Pipe)
      .stderr(Redirection::Null)
      .capture()?;

    if captured.exit_status.success() {
      Ok(captured.stdout_str())
    } else {
      Err(Error::Query {
        program: self.program.clone(),
        status:  captured.exit_status,
      })
    }
  }

  /// Parse one store path per line, ignoring blanks.
  fn paths(stdout: &str) -> Vec<StorePath> {
    stdout
      .lines()
      .map(str::trim)
      .filter(|line| !line.is_empty())
      .map(StorePath::new)
      .collect()
  }
}

impl StoreQuery for NixStoreQuery {
  fn outputs_of(&self, drvs: &[DrvPath]) -> Result<Vec<StorePath>, Error> {
    if drvs.is_empty() {
      return Ok(Vec::new());
    }

    let mut args = vec!["--query".to_owned(), "--outputs".to_owned()];
    args.extend(drvs.iter().map(|drv| drv.as_str().to_owned()));

    Ok(Self::paths(&self.capture(&args)?))
  }

  fn valid(&self, paths: &[StorePath]) -> Result<Vec<StorePath>, Error> {
    if paths.is_empty() {
      return Ok(Vec::new());
    }

    let mut args =
      vec!["--check-validity".to_owned(), "--print-invalid".to_owned()];
    args.extend(paths.iter().map(|path| path.as_str().to_owned()));

    // `--print-invalid` turns the question inside out: it exits zero
    // and prints the paths that are *missing*, so the answer is the
    // complement.
    let stdout = self.capture(&args)?;
    let invalid: HashSet<&str> = stdout
      .lines()
      .map(str::trim)
      .filter(|line| !line.is_empty())
      .collect();

    Ok(
      paths
        .iter()
        .filter(|path| !invalid.contains(path.as_str()))
        .cloned()
        .collect(),
    )
  }
}

/// Answers nothing, on purpose.
///
/// A build driven over ssh realises its outputs in the *remote*
/// store, so asking the local one would be meaningless. This keeps the
/// record truthful: the derivations that built are still recorded, and
/// nothing claims to know where their outputs are.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoQuery;

impl StoreQuery for NoQuery {
  fn outputs_of(&self, _drvs: &[DrvPath]) -> Result<Vec<StorePath>, Error> {
    Ok(Vec::new())
  }

  fn valid(&self, _paths: &[StorePath]) -> Result<Vec<StorePath>, Error> {
    Ok(Vec::new())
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
  fn an_empty_request_asks_nix_nothing() {
    // A deliberately unrunnable program: an empty request must not
    // spawn anything at all.
    let query = NixStoreQuery::with_program("xi-nonexistent-nix-store");

    assert_eq!(query.outputs_of(&[]).expect("no spawn"), Vec::new());
    assert_eq!(query.valid(&[]).expect("no spawn"), Vec::new());
  }

  #[test]
  fn a_missing_program_is_a_spawn_error_not_a_panic() {
    let query = NixStoreQuery::with_program("xi-nonexistent-nix-store");
    let drv = DrvPath::new("/nix/store/aaa.drv").expect("ends in .drv");

    assert!(matches!(
      query.outputs_of(std::slice::from_ref(&drv)),
      Err(Error::Spawn(_))
    ));
  }

  #[test]
  fn one_path_per_line_is_parsed_and_blanks_are_dropped() {
    let stdout = "/nix/store/aaa-out\n\n  /nix/store/bbb-dev  \n";

    assert_eq!(NixStoreQuery::paths(stdout), vec![
      StorePath::new("/nix/store/aaa-out"),
      StorePath::new("/nix/store/bbb-dev"),
    ]);
  }

  #[test]
  fn the_no_op_query_answers_nothing() {
    let drv = DrvPath::new("/nix/store/aaa.drv").expect("ends in .drv");

    assert!(
      NoQuery
        .outputs_of(std::slice::from_ref(&drv))
        .expect("never fails")
        .is_empty()
    );
    assert!(NoQuery.valid(&[]).expect("never fails").is_empty());
  }
}
