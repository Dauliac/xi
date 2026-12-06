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
