//! BDD: `xi doctor` renders through the renderer the composition root
//! handed it, and the remedy survives the trip exactly once.
//!
//! # Why this test spawns a process
//!
//! The thing under test is *which renderer* `DoctorArgs::run` used, and
//! that is not observable from inside the function: a call that rendered
//! through `Plain::bare()` and a call that rendered through the
//! `&dyn Renderer` it was passed return the same `Ok(())` and write the
//! same `Sink`. Only the bytes that leave the process tell them apart.
//! `crates/xi-flake/tests/bdd_doctor_view.rs` renders the view with
//! `Plain::bare()` *inside* the test, so it passes either way - that is
//! the gap bead xi-nrwd.11 measured on the parse-error surface, and this
//! file is the same guard for `doctor.report`.
//!
//! # Why three cases and not one
//!
//! The styled case alone would also pass if the composition root were
//! hardcoded to colour unconditionally, which is the regression in the
//! other direction. `NO_COLOR=1` and `TERM=dumb` are the two
//! suppressions the capability cascade promises, so all three are
//! asserted together.
//!
//! # Why the fixture is a synthetic `flake.lock`
//!
//! `xi doctor` needs a `flake.lock` and nothing else: with no
//! `flake.nix` beside it, every check group that shells out to `nix`
//! contributes nothing and the whole run is under a second. Measured in
//! this tree: the run below produces identical bytes with `nix` and
//! `git` both absent from `PATH`, so this guard needs no toolchain
//! beyond the `xi` binary itself.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  path::{Path, PathBuf},
  process::Command,
  sync::OnceLock,
  time::{SystemTime, UNIX_EPOCH},
};

/// The number of stale inputs the capture carried, and the number in the
/// requirement: "Seven stale inputs produce one remedy" (SC-ODS-017).
const STALE_INPUTS: usize = 7;

/// A day, in seconds, for ageing the fixture's inputs past the default
/// 30-day `input-freshness` threshold.
const SECONDS_PER_DAY: u64 = 86_400;

// ---------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------

/// Write a `flake.lock` with `count` root inputs that are all stale, and
/// that trip no other per-input check.
///
/// Each input carries `locked.lastModified` 100 days in the past (so
/// `input-freshness` fires), an explicit `original.rev` and no
/// `original.ref` (so `check_floating_input_refs` stays quiet), and an
/// owner and repo that are not nixpkgs (so the branch and owner checks
/// stay quiet). What is left is `count` findings under one code, which
/// is exactly the shape the remedy has to deduplicate.
fn write_stale_lock(dir: &Path, count: usize) {
  let now = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .expect("a clock after the epoch")
    .as_secs();
  let stale_at = now.saturating_sub(100 * SECONDS_PER_DAY);

  let mut nodes = serde_json::Map::new();
  let mut root_inputs = serde_json::Map::new();
  for index in 0..count {
    let name = format!("dep-{index}");
    let owner = format!("example-{index}");
    root_inputs.insert(name.clone(), serde_json::Value::String(name.clone()));
    nodes.insert(
      name.clone(),
      serde_json::json!({
        "locked": {
          "lastModified": stale_at,
          "owner": owner,
          "repo": name,
          "rev": "0".repeat(40),
          "type": "github",
        },
        "original": {
          "owner": owner,
          "repo": name,
          "rev": "0".repeat(40),
          "type": "github",
        },
      }),
    );
  }
  nodes.insert(
    "root".to_owned(),
    serde_json::json!({ "inputs": root_inputs }),
  );

  let lock = serde_json::json!({
    "nodes": nodes,
    "root": "root",
    "version": 7,
  });
  std::fs::write(dir.join("flake.lock"), lock.to_string())
    .expect("write the fixture flake.lock");
}

// ---------------------------------------------------------------------
// The binary under test
// ---------------------------------------------------------------------

/// The `xi` binary, built from the sources this test run is measuring.
///
/// # Why this is not `CARGO_BIN_EXE_xi`
///
/// Because cargo does not set it here, and that was measured rather
/// than assumed: `option_env!("CARGO_BIN_EXE_xi")` compiled inside this
/// crate's `tests/` directory evaluates to `None`. Cargo defines
/// `CARGO_BIN_EXE_<name>` only for integration tests of the package
/// that *declares* the binary target, and `xi-flake` declares none - it
/// is a `[lib]`-only crate that does not even depend on `xi`. So the
/// variable is not an option from here, and this helper has to find the
/// binary itself.
///
/// # Why it builds unconditionally
///
/// This used to return `<profile>/xi` as soon as that path existed and
/// only build when it was absent, which made the guard report a false
/// green. Bead xi-nrwd.2.1.5: with the renderer substitution in
/// `doctor.rs` reverted, `cargo nextest run -p xi-flake` does not
/// rebuild the `xi` package, so every scenario below asserted against
/// whatever binary a previous run had left in the profile directory and
/// reported 2 passed. The stale-binary hazard was the early return, so
/// the early return is gone: every call runs `cargo build -p xi` into
/// the same target directory this test binary was built into, and a
/// build that does not succeed is a test failure rather than a silent
/// fall-back to the old bytes.
///
/// Measured in this tree: the up-to-date case costs about 0.3s, and
/// nesting a cargo invocation inside a test does not deadlock on the
/// build directory's lock under either `cargo test` or `cargo nextest
/// run` - cargo releases that lock before it executes test binaries. A
/// concurrent build elsewhere in the workspace blocks on the lock and
/// then proceeds, which is a wait and not a failure.
///
/// `OnceLock` so the five `xi doctor` spawns in this file pay for the
/// build once per test process rather than once per spawn.
fn xi_binary() -> PathBuf {
  static BINARY: OnceLock<PathBuf> = OnceLock::new();
  BINARY.get_or_init(build_xi_binary).clone()
}

/// Build `xi` into this test run's target directory and return it.
fn build_xi_binary() -> PathBuf {
  let mut profile_dir = std::env::current_exe().expect("the test exe path");
  profile_dir.pop(); // deps/
  profile_dir.pop(); // <profile>/
  let binary = profile_dir.join("xi");

  let target_dir = profile_dir.parent().expect("the target directory");
  let profile = profile_dir
    .file_name()
    .and_then(|name| name.to_str())
    .expect("the profile directory's name");

  let mut cargo =
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
  cargo
    .current_dir(workspace_root())
    .args(["build", "--offline", "--quiet", "-p", "xi"])
    .arg("--target-dir")
    .arg(target_dir);
  if profile != "debug" {
    cargo.args(["--profile", profile]);
  }
  let built = cargo
    .status()
    .expect("spawn cargo to build the `xi` binary");

  // Both assertions, and the first one is the one that matters: if the
  // build fails while a binary from an earlier run is still sitting in
  // the profile directory, `binary.exists()` alone would wave the stale
  // bytes through and this guard would be back where it started.
  assert!(
    built.success(),
    "this guard reads the bytes a real `xi doctor` writes, so it builds the \
     `xi` binary from the sources under test; `cargo build -p xi` reported \
     {built} and the bytes already at {} cannot stand in for it.",
    binary.display()
  );
  assert!(
    binary.exists(),
    "`cargo build -p xi` succeeded but {} does not exist; the profile \
     directory this test was built into is not where the `xi` bin target \
     lands.",
    binary.display()
  );
  binary
}

/// The workspace root, from this crate's manifest directory.
fn workspace_root() -> PathBuf {
  let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  root.pop(); // xi-flake
  root.pop(); // crates
  root
}

// ---------------------------------------------------------------------
// The measurement
// ---------------------------------------------------------------------

/// What one `xi doctor` run wrote.
struct Run {
  /// The report.
  stdout:  String,
  /// Diagnostics, kept only to make a failure legible.
  stderr:  String,
  /// `0x1b` bytes on stdout: the whole question this file asks.
  escapes: usize,
}

/// Run `xi doctor` in `dir` under a fully controlled environment.
///
/// Every variable the capability cascade reads is removed first and then
/// set from `vars`, because a CI job that exports `NO_COLOR` would
/// otherwise make the styled case measure zero and this guard would be
/// reporting the environment rather than the renderer.
///
/// stderr is a pipe here, and that is the interesting part: colour is
/// deliberately *not* keyed on `isatty` in this design ("a pipe that is
/// not a tty is still read by something that renders SGR"), so the
/// styled case below is the CI case, not a terminal case.
fn doctor(dir: &Path, vars: &[(&str, &str)]) -> Run {
  let mut command = Command::new(xi_binary());
  command
    .arg("doctor")
    .current_dir(dir)
    // The preflight nix-environment checks have nothing to do with the
    // renderer and would make this guard depend on a toolchain.
    .env("XI_NO_CHECKS", "1")
    .env_remove("TERM")
    .env_remove("NO_COLOR")
    .env_remove("CLICOLOR_FORCE");
  for (name, value) in vars {
    command.env(name, value);
  }

  let output = command.output().expect("spawn `xi doctor`");
  let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
  let escapes = stdout.bytes().filter(|byte| *byte == 0x1B).count();
  Run {
    stdout,
    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    escapes,
  }
}

// ---------------------------------------------------------------------
// Requirement: the settled surface renders through the composition
// root's renderer
// ---------------------------------------------------------------------

/// The guard for the substitution at `doctor.rs`'s `renderer
/// .render_to_string(&view)`: revert it to `Plain::bare()` and the
/// styled case below measures zero escape bytes.
#[test]
fn the_doctor_report_leaves_the_process_styled_and_suppressible() {
  let dir = tempfile::tempdir().expect("a tempdir");
  write_stale_lock(dir.path(), STALE_INPUTS);

  // Case 1: stderr piped, nothing overriding colour. Styled.
  let styled = doctor(dir.path(), &[("TERM", "xterm-256color")]);
  assert!(
    styled.escapes > 0,
    "`xi doctor` rendered {} escape bytes, so the report did not go through \
     the renderer the composition root handed it:\n{}\n{}",
    styled.escapes,
    styled.stdout,
    styled.stderr
  );

  // Case 2: NO_COLOR. The operator asked, so not one escape byte.
  let no_color =
    doctor(dir.path(), &[("TERM", "xterm-256color"), ("NO_COLOR", "1")]);
  assert_eq!(
    no_color.escapes, 0,
    "NO_COLOR=1 must suppress every escape byte:\n{}\n{}",
    no_color.stdout, no_color.stderr
  );

  // Case 3: TERM=dumb. Tier 0 is "no escape sequence of any kind", and
  // the tier wins over colour.
  let dumb = doctor(dir.path(), &[("TERM", "dumb")]);
  assert_eq!(
    dumb.escapes, 0,
    "TERM=dumb must suppress every escape byte:\n{}\n{}",
    dumb.stdout, dumb.stderr
  );

  // The suppressed cases are the same report, not a shorter one: the
  // escape bytes are the only difference, so a renderer that dropped
  // content under NO_COLOR would be caught here too.
  assert_eq!(
    no_color.stdout, dumb.stdout,
    "the two suppressed renderings must agree"
  );
  assert!(
    styled.stdout.len() > no_color.stdout.len(),
    "the styled rendering is the plain one plus escape bytes"
  );
}

// ---------------------------------------------------------------------
// Requirement: A remedy belongs to the finding, not to the row
// ---------------------------------------------------------------------

/// SC-ODS-017, measured on the process rather than on the view.
///
/// `bdd_doctor_view.rs` asserts this over a hand-written
/// `CheckResult`, which cannot catch the remedy moving back into the
/// message that `doctor.rs` itself formats. This one runs the real
/// checks over a real `flake.lock` and reads the real bytes.
#[test]
fn seven_stale_inputs_print_one_remedy_in_the_real_process() {
  let dir = tempfile::tempdir().expect("a tempdir");
  write_stale_lock(dir.path(), STALE_INPUTS);

  // Both renderings, because the remedy is a property of the view and
  // not of the styling: a fold that only held under colour would be a
  // fold that broke in CI.
  let styled = [("TERM", "xterm-256color")];
  let suppressed = [("TERM", "xterm-256color"), ("NO_COLOR", "1")];

  for vars in [styled.as_slice(), suppressed.as_slice()] {
    let run = doctor(dir.path(), vars);
    assert_eq!(
      run.stdout.matches("xi update").count(),
      1,
      "{STALE_INPUTS} stale inputs under one check code print one remedy, not \
       {STALE_INPUTS} of them (env {vars:?}):\n{}\n{}",
      run.stdout,
      run.stderr
    );

    // The instances are still all there to be counted: the remedy is
    // deduplicated, the findings are folded, and nothing is dropped
    // silently.
    let instances = run.stdout.matches("days old").count();
    assert!(
      instances > 0 && instances < STALE_INPUTS,
      "the fixture must exceed the fold limit:\n{}",
      run.stdout
    );
    assert!(
      run.stdout.contains("elided"),
      "the folded instances must be counted, not dropped:\n{}",
      run.stdout
    );
  }
}
