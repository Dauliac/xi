//! The nom cutover: no pipe anywhere, and a flag that breaks nothing.
//!
//! Tasks 10.1 and 10.4. `decision-nom.md` resolved open question 4
//! against keeping nom behind a flag: nom owns the stream exclusively
//! and cannot be asked to render less, so xi rendering beside it prints
//! the build twice. The clean break is that xi stops piping; the
//! retention is that nom stays on PATH as an operator-invoked tool.
//!
//! These assertions are over the workspace's own sources, because the
//! thing being asserted is the absence of a construct. A behavioural
//! test can only show that one path does not pipe; this shows that no
//! path does.

use std::{
  fs,
  path::{Path, PathBuf},
};

/// The crates directory of this workspace.
fn crates_dir() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .expect("crates/xi has a parent")
    .to_path_buf()
}

/// Every `.rs` file under `crates/`, excluding this one.
fn rust_sources() -> Vec<PathBuf> {
  fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
      return;
    };
    for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
        if path.file_name().is_some_and(|n| n == "target") {
          continue;
        }
        walk(&path, out);
      } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path);
      }
    }
  }
  let mut out = Vec::new();
  walk(&crates_dir(), &mut out);
  let this = Path::new(file!())
    .file_name()
    .expect("this file has a name")
    .to_owned();
  out.retain(|p| p.file_name() != Some(this.as_os_str()));
  out
}

/// Scenario: the sources travel with the crate.
///
/// The guard behind every assertion below. Without it the suite could
/// go green by scanning nothing at all.
#[test]
fn the_scan_covers_the_workspace() {
  let sources = rust_sources();
  assert!(
    sources.len() > 100,
    "expected to scan the whole workspace, found {}",
    sources.len()
  );
  assert!(
    sources
      .iter()
      .any(|p| p.ends_with("xi-core/src/command.rs")),
    "the scan reaches the crate that used to own the pipe"
  );
}

// ---------------------------------------------------------------------
// Task 10.1: no source pipes into nom
// ---------------------------------------------------------------------

/// The five pipe sites `decision-nom.md` enumerated are gone, and no
/// sixth has appeared.
///
/// Asserted on the construct rather than on a list of files: the point
/// is that xi does not pipe into nom anywhere, not that five particular
/// lines were edited.
#[test]
fn no_source_pipes_into_nom() {
  let mut offenders = Vec::new();

  for path in rust_sources() {
    let Ok(text) = fs::read_to_string(&path) else {
      continue;
    };
    for (n, line) in text.lines().enumerate() {
      // The pipe, however it is spelled. `Exec::cmd("nom")` is how all
      // five sites built it.
      if line.contains(r#"Exec::cmd("nom")"#) {
        offenders.push(format!("{}:{}", path.display(), n + 1));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "xi must not pipe into nom; found: {offenders:#?}"
  );
}

/// The function that did the piping is gone from every crate that had
/// one. Three crates carried a `run_with_nom`, each its own copy.
#[test]
fn no_crate_still_defines_a_nom_runner() {
  let mut offenders = Vec::new();

  for path in rust_sources() {
    let Ok(text) = fs::read_to_string(&path) else {
      continue;
    };
    for (n, line) in text.lines().enumerate() {
      let trimmed = line.trim_start();
      // A definition, not a doc comment mentioning the old name.
      if trimmed.starts_with("fn run_with_nom")
        || trimmed.starts_with("pub fn run_with_nom")
        || trimmed.starts_with("pub(crate) fn run_with_nom")
      {
        offenders.push(format!("{}:{}", path.display(), n + 1));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "the nom runner is gone from every crate; found: {offenders:#?}"
  );
}

/// The builder knob is gone too. `NixCommand`'s `Build` builder carried
/// a `nom` field and a `.nom(bool)` setter whose only reader was the
/// pipe; with the pipe gone they were dead weight that would have let a
/// future caller think the knob still did something.
#[test]
fn the_build_builder_has_no_nom_knob() {
  let command = crates_dir().join("xi-core/src/command.rs");
  let text = fs::read_to_string(&command).expect("xi-core's command.rs");

  assert!(
    !text.contains("pub const fn nom("),
    "the .nom() setter is gone"
  );

  let mut callers = Vec::new();
  for path in rust_sources() {
    let Ok(text) = fs::read_to_string(&path) else {
      continue;
    };
    if text.contains(".nom(") {
      callers.push(path.display().to_string());
    }
  }
  assert!(callers.is_empty(), "no caller sets it: {callers:#?}");
}

// ---------------------------------------------------------------------
// Task 10.4: the flag is accepted and ignored, not removed
// ---------------------------------------------------------------------

/// `--no-nom` still parses everywhere it used to.
///
/// "accepted and ignored, so no script and no `.xi.toml` breaks". A
/// flag that became an error would break every script that passes it,
/// which is the opposite of what the cutover is for.
#[test]
fn the_no_nom_flag_is_still_accepted() {
  let mut carriers = Vec::new();

  for path in rust_sources() {
    let Ok(text) = fs::read_to_string(&path) else {
      continue;
    };
    if text.contains("pub no_nom: bool") {
      carriers.push(path.display().to_string());
    }
  }

  assert!(
    carriers.len() >= 3,
    "the flag survives on every args struct that had it, found: {carriers:#?}"
  );
}

/// The one backend where the flag is NOT a no-op.
///
/// nix-fast-build links nom itself. Forwarding xi's now-ignored
/// `--no-nom` would leave nom drawing on a default run, which is the
/// second live view this whole change removes, on `xi ci` and
/// `xi test`. So xi passes `--no-nom` unconditionally there.
///
/// `decision-nom.md`: "A no-op flag that silently re-enables nom on one
/// backend is the flag this decision rejected, arrived at by accident."
#[test]
fn nix_fast_build_is_told_no_nom_unconditionally() {
  let flake = crates_dir().join("xi-flake/src/lib.rs");
  let text = fs::read_to_string(&flake).expect("xi-flake's lib.rs");

  let at = text
    .find("nix-fast-build")
    .expect("the nix-fast-build backend");
  let region = &text[at.saturating_sub(4000)..];

  assert!(
    region.contains(r#"cmd.arg("--no-nom");"#),
    "xi passes --no-nom to nix-fast-build"
  );
  assert!(
    !region.contains("if no_nom {\n    cmd.arg(\"--no-nom\");"),
    "and it is not conditional on the flag, which would let nom draw on a \
     default run"
  );
}
