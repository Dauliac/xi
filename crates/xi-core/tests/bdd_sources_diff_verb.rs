//! The `xi <scope> sources diff` VERB, end to end.
//!
//! Bead xi-sk15. Every other scenario in this effort - eleven waves of
//! them, mine and five of an adversary's - drives
//! [`three_way_diff`](xi_core::sources::conflict::three_way_diff)
//! directly, which is where the redaction lives. That leaves the layer
//! ABOVE it unexercised: the verb resolves the scope's paths from the
//! XDG environment, resolves the declared secrets through the config
//! ladder, observes the refs, and only then calls the function
//! everything else tests. A leak introduced in THAT resolution - the
//! wrong anchor, an empty declared map, a second rendering of the
//! report - would be invisible to all of them.
//!
//! The adversary raised this as never-run after five waves and then
//! wrote the first version of it; this is that scenario, kept.
//!
//! `#[serial]` because the verb reads the process environment, which is
//! process-global.

#![expect(clippy::expect_used, clippy::unwrap_used, reason = "Fine in tests")]

use std::{fs, path::Path, process::Command};

use tempfile::TempDir;
use xi_core::{
  sink::{Sink, Stream},
  sources::{Scope, args::DiffArgs, write_state_file},
};

/// The bytes that must never reach either stream.
const PLAINTEXT: &str = "VERB-PLAINTEXT-NEVER-PRINT-7f3a";

fn git(at: &Path, args: &[&str]) {
  let status = Command::new("git")
    .arg("-C")
    .arg(at)
    .args([
      "-c",
      "user.email=t@e",
      "-c",
      "user.name=t",
      "-c",
      "commit.gpgsign=false",
    ])
    .args(args)
    .status()
    .expect("git runs");
  assert!(status.success(), "git {args:?} failed in {}", at.display());
}

/// Restores every variable it set, so a failing assertion cannot leak
/// a temp path into the next test in this process.
struct XdgEnv {
  previous: Vec<(&'static str, Option<String>)>,
}

impl XdgEnv {
  fn rooted_at(root: &Path) -> Self {
    let vars = [
      ("XDG_DATA_HOME", root.join("data")),
      ("XDG_STATE_HOME", root.join("state")),
      ("XDG_CONFIG_HOME", root.join("config")),
    ];
    let previous = vars
      .iter()
      .map(|(key, value)| {
        let before = std::env::var(key).ok();
        // SAFETY: serialised against every other mutator of this
        // process's environment by `#[serial]` on every test that
        // constructs this, and restored in `Drop`.
        unsafe {
          std::env::set_var(key, value);
        }
        (*key, before)
      })
      .collect();
    Self { previous }
  }
}

impl Drop for XdgEnv {
  fn drop(&mut self) {
    for (key, before) in &self.previous {
      // SAFETY: see `XdgEnv::rooted_at`.
      unsafe {
        match before {
          Some(value) => std::env::set_var(key, value),
          None => std::env::remove_var(key),
        }
      }
    }
  }
}

/// A user scope whose sources dir holds a declared secret that was
/// rotated in the commit under review, with the refs recorded as the
/// daemon would have left them.
fn scope_with_a_rotated_secret(root: &Path) -> (std::path::PathBuf, String) {
  let sources_dir = root.join("data/xi/sources");
  let state_dir = root.join("state/xi");
  let config_dir = root.join("config/xi");
  for dir in [&sources_dir, &state_dir, &config_dir] {
    fs::create_dir_all(dir).expect("mkdir");
  }

  // The module-rendered config the verb resolves its secrets from.
  fs::write(
    config_dir.join("sources.toml"),
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
  )
  .expect("write sources.toml");

  fs::write(sources_dir.join("flake.nix"), "{ outputs = _: { }; }\n")
    .expect("write flake");
  fs::write(sources_dir.join("cred"), format!("{PLAINTEXT}\n"))
    .expect("write the secret");
  git(&sources_dir, &["init", "-q", "-b", "main"]);
  git(&sources_dir, &["add", "-A"]);
  git(&sources_dir, &["commit", "-q", "-m", "the secret"]);
  let from = {
    let out = Command::new("git")
      .arg("-C")
      .arg(&sources_dir)
      .args(["rev-parse", "HEAD"])
      .output()
      .expect("rev-parse");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
  };

  fs::write(sources_dir.join("cred"), "VERB-ROTATED-NEVER-PRINT-9c1e\n")
    .expect("rotate the secret");
  git(&sources_dir, &["add", "-A"]);
  git(&sources_dir, &["commit", "-q", "-m", "rotate it"]);

  write_state_file(&state_dir, "remote-head", &from).expect("remote-head");
  (sources_dir, from)
}

/// GIVEN a user scope whose declared secret changed in the leg
/// WHEN `xi sources diff` runs
/// THEN neither stream carries the secret, and the verb still speaks
///
/// The last assertion is what stops this passing vacuously: a verb that
/// printed nothing at all would satisfy the first two.
#[test]
#[serial_test::serial]
fn the_diff_verb_never_prints_a_declared_secret() {
  let root = TempDir::new().expect("tempdir");
  let _env = XdgEnv::rooted_at(root.path());
  let (_sources_dir, _from) = scope_with_a_rotated_secret(root.path());

  let sink = Sink::capture();
  DiffArgs { json: false }
    .run(Scope::User, &sink)
    .expect("the verb runs");

  let out = sink.captured(Stream::Out);
  let err = sink.captured(Stream::Err);
  assert!(
    !out.contains(PLAINTEXT) && !out.contains("VERB-ROTATED-NEVER-PRINT"),
    "the verb printed the secret on stdout:\n{out}"
  );
  assert!(
    !err.contains(PLAINTEXT) && !err.contains("VERB-ROTATED-NEVER-PRINT"),
    "the verb printed the secret on stderr:\n{err}"
  );
  assert!(
    out.contains("cred"),
    "the verb has to say which path it withheld, or it is silent rather than \
     safe:\n{out}"
  );
}

/// The same verb with `--json`, because a redacted terminal next to a
/// leaking envelope only looks safe.
#[test]
#[serial_test::serial]
fn the_json_envelope_from_the_verb_never_carries_a_declared_secret() {
  let root = TempDir::new().expect("tempdir");
  let _env = XdgEnv::rooted_at(root.path());
  let (_sources_dir, _from) = scope_with_a_rotated_secret(root.path());

  let sink = Sink::capture();
  DiffArgs { json: true }
    .run(Scope::User, &sink)
    .expect("the verb runs");

  let out = sink.captured(Stream::Out);
  assert!(
    !out.contains(PLAINTEXT) && !out.contains("VERB-ROTATED-NEVER-PRINT"),
    "the envelope carried the secret:\n{out}"
  );
  let parsed: serde_json::Value =
    serde_json::from_str(&out).expect("the envelope is JSON");
  assert!(
    parsed.get("sections").is_some(),
    "the envelope has its usual shape, so this is the real verb output:\n{out}"
  );
}

/// GIVEN a working dir is configured, so the verb computes all THREE
///   legs rather than the two-way case
/// WHEN the verb runs
/// THEN no leg carries the secret
///
/// Named by wave 12's adversary as the half of this surface its own
/// pass did not reach: its run, and the first version of the scenario
/// above, exercised `remote -> sources` only. The other two legs are
/// computed in a different clone (the working dir, which is the one
/// the operator commits in), so "the sources dir's leg is redacted"
/// says nothing about them.
#[test]
#[serial_test::serial]
fn no_leg_of_the_three_way_verb_prints_a_declared_secret() {
  let root = TempDir::new().expect("tempdir");
  let _env = XdgEnv::rooted_at(root.path());
  let (sources_dir, _from) = scope_with_a_rotated_secret(root.path());

  // The operator's own clone, behind the sources dir, which is the
  // ordinary state of a pending sync.
  let working_dir = root.path().join("work");
  let ok = Command::new("git")
    .args(["clone", "-q"])
    .arg(&sources_dir)
    .arg(&working_dir)
    .status()
    .expect("git clone runs")
    .success();
  assert!(ok, "clone the working dir");
  write_state_file(
    &root.path().join("state/xi"),
    "working-dir",
    &working_dir.display().to_string(),
  )
  .expect("working-dir");

  // One more rotation in the sources dir, so every leg has content.
  fs::write(sources_dir.join("cred"), "VERB-THIRD-NEVER-PRINT-2a7d\n")
    .expect("rotate again");
  git(&sources_dir, &["add", "-A"]);
  git(&sources_dir, &["commit", "-q", "-m", "rotate again"]);

  let sink = Sink::capture();
  DiffArgs { json: false }
    .run(Scope::User, &sink)
    .expect("the verb runs");

  let out = sink.captured(Stream::Out);
  for marker in [
    PLAINTEXT,
    "VERB-ROTATED-NEVER-PRINT",
    "VERB-THIRD-NEVER-PRINT",
  ] {
    assert!(!out.contains(marker), "a leg printed {marker}:\n{out}");
  }
  assert!(
    out.matches("sources").count() >= 2,
    "all three legs must be rendered, or this scenario is the two-way case \
     again:\n{out}"
  );
}

/// GIVEN a recorded ref whose object the clone does not have
/// WHEN the verb runs
/// THEN the leg reports itself unreachable and carries no file content
///
/// The degraded branch, which wave 12's adversary read but never made
/// fire. It matters because `degraded_reason` is built from the leg
/// LABELS and an error string, and a reader has to be able to trust
/// that neither can carry a body.
#[test]
#[serial_test::serial]
fn a_degraded_leg_reports_a_ref_not_a_body() {
  let root = TempDir::new().expect("tempdir");
  let _env = XdgEnv::rooted_at(root.path());
  let (_sources_dir, _from) = scope_with_a_rotated_secret(root.path());

  // A sha of the right shape that this clone has never seen.
  write_state_file(
    &root.path().join("state/xi"),
    "remote-head",
    "0123456789abcdef0123456789abcdef01234567",
  )
  .expect("remote-head");

  let sink = Sink::capture();
  DiffArgs { json: true }
    .run(Scope::User, &sink)
    .expect("a degraded leg is not a failure");

  let out = sink.captured(Stream::Out);
  assert!(
    !out.contains(PLAINTEXT) && !out.contains("VERB-ROTATED-NEVER-PRINT"),
    "a degraded leg leaked a body:\n{out}"
  );
  assert!(
    out.contains("does not have both objects"),
    "the leg has to say WHY it is empty, rather than reading as a clean \
     diff:\n{out}"
  );
}
