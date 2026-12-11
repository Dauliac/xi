//! BDD: contract for the `xi-signed-sources` capability
//! (openspec/changes/xi-signed-sources/specs/xi-signed-sources/spec.md).
//!
//! The matrix that matters (task 9.1) crosses three callers with three
//! tips: signed by a listed key, signed by an unlisted key, unsigned.
//! The daemon-tick column lives with the verification itself
//! (`crates/xi-git/tests/bdd_signing.rs`, moved there under GS-009);
//! this file covers the manual-activation and adopt columns through
//! [`SigningPolicy`], which is what those paths call.

#![expect(clippy::expect_used, clippy::panic, reason = "Fine in tests")]

use std::{fs, path::Path, process::Command};

use clap::Parser;
use tempfile::TempDir;
use xi_core::sources::{
  config::{Layers, SourcesConfig},
  signing_gate::{AdoptVerdict, SIGNED_SOURCES_ERROR_RELEASE, SigningPolicy},
  switch::SwitchSourcesArgs,
};

fn git(at: &Path, args: &[&str]) {
  let status = Command::new("git")
    .env("GIT_TERMINAL_PROMPT", "0")
    .arg("-C")
    .arg(at)
    .args(args)
    .status()
    .expect("git should run");
  assert!(status.success(), "git {args:?} failed");
}

/// A fresh ed25519 keypair plus an `allowed_signers` file naming its
/// public half.
struct SshIdentity {
  home:            TempDir,
  private_key:     std::path::PathBuf,
  allowed_signers: std::path::PathBuf,
}

impl SshIdentity {
  fn generate() -> Self {
    let home = TempDir::new().expect("tempdir");
    let private_key = home.path().join("key");
    let status = Command::new("ssh-keygen")
      .args(["-t", "ed25519", "-N", "", "-C", "tester", "-f"])
      .arg(&private_key)
      .status()
      .expect("ssh-keygen should run");
    assert!(status.success(), "ssh-keygen failed");

    let public_key =
      fs::read_to_string(home.path().join("key.pub")).expect("pub key");
    let allowed_signers = home.path().join("allowed_signers");
    fs::write(
      &allowed_signers,
      format!("tester@example namespaces=\"git\" {public_key}"),
    )
    .expect("write allowed_signers");

    Self {
      home,
      private_key,
      allowed_signers,
    }
  }

  fn public_key(&self) -> String {
    fs::read_to_string(self.home.path().join("key.pub"))
      .expect("pub key")
      .trim()
      .to_owned()
  }
}

/// A repo with one commit, optionally signed with `identity`.
fn repo_with_commit(identity: Option<&SshIdentity>) -> (TempDir, String) {
  let tmp = TempDir::new().expect("tempdir");
  git(tmp.path(), &["init", "-q", "-b", "main"]);
  git(tmp.path(), &["config", "user.email", "test@example.com"]);
  git(tmp.path(), &["config", "user.name", "Test"]);
  fs::write(tmp.path().join("file.txt"), "hi").expect("write");
  git(tmp.path(), &["add", "-A"]);
  if let Some(identity) = identity {
    git(tmp.path(), &["config", "gpg.format", "ssh"]);
    git(tmp.path(), &[
      "config",
      "user.signingkey",
      identity.private_key.to_str().expect("utf8 path"),
    ]);
    git(tmp.path(), &["commit", "-q", "-S", "-m", "signed"]);
  } else {
    git(tmp.path(), &[
      "-c",
      "commit.gpgsign=false",
      "commit",
      "-q",
      "-m",
      "unsigned",
    ]);
  }
  let output = Command::new("git")
    .arg("-C")
    .arg(tmp.path())
    .args(["rev-parse", "HEAD"])
    .output()
    .expect("rev-parse");
  let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
  (tmp, sha)
}

/// A policy whose configuration requires signing against `identity`.
fn configured_policy(identity: &SshIdentity) -> SigningPolicy {
  let toml = format!(
    "[sources]\nrequire-signed = true\nallowed-signers = \"{}\"\n",
    identity.allowed_signers.display()
  );
  let layers = Layers {
    toml: SourcesConfig::from_toml_str(
      &std::path::PathBuf::from("test.toml"),
      &toml,
    )
    .expect("layer parses"),
    ..Layers::default()
  };
  SigningPolicy::resolve(&layers.resolve(), false, None)
    .expect("a configured policy resolves")
}

/// The seam the gates verify through, from the test environment's PATH.
fn seam() -> xi_git::Git {
  xi_git::Git::resolve().expect("the test environment has a git on PATH")
}

/// A policy requiring signing via the flag, trusting `identity` inline.
fn flag_policy(identity: &SshIdentity) -> SigningPolicy {
  SigningPolicy::resolve(
    &Layers::default().resolve(),
    true,
    Some(&identity.public_key()),
  )
  .expect("an inline key resolves")
}

// ---------------------------------------------------------------------
// Requirement: [SS-001] Every activation from adopted sources consults
// verification / [SS-008] Turning this on warns before it refuses
// ---------------------------------------------------------------------

/// Manual-activation column of the matrix: listed, unlisted, unsigned.
#[test]
fn a_manual_activation_verifies_a_listed_signature_silently() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&identity));
  let verdict = configured_policy(&identity)
    .gate_activation(&seam(), repo.path(), &sha)
    .expect("a listed signature is not a refusal");
  assert_eq!(verdict, None, "a verified tip warns about nothing");
}

/// Scenario (SS-008): An unsigned repository keeps working, with a
/// warning that names the setting and the deadline.
#[test]
fn an_unsigned_tip_warns_and_proceeds_during_the_migration_window() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(None);
  let warning = configured_policy(&identity)
    .gate_activation(&seam(), repo.path(), &sha)
    .expect("the migration window does not refuse")
    .expect("but it must warn");
  assert!(
    warning.contains("require-signed"),
    "the warning names the setting: {warning}"
  );
  assert!(
    warning.contains(SIGNED_SOURCES_ERROR_RELEASE),
    "the warning names the deadline: {warning}"
  );
}

/// An unlisted signature is the same migration outcome as unsigned on
/// the configured path, with the invalid detail carried.
#[test]
fn an_unlisted_signature_warns_with_the_invalid_detail() {
  let signer = SshIdentity::generate();
  let stranger = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&signer));
  let warning = configured_policy(&stranger)
    .gate_activation(&seam(), repo.path(), &sha)
    .expect("the migration window does not refuse")
    .expect("but it must warn");
  assert!(
    warning.contains("does not verify"),
    "an invalid signature is not spelled as missing: {warning}"
  );
}

// ---------------------------------------------------------------------
// Requirement: [SS-005] A command-line flag may only strengthen
// ---------------------------------------------------------------------

/// Scenario: A flag turns verification on - and on failure it refuses
/// now, because an operator passing it has no legacy to protect.
#[test]
fn the_flag_refuses_an_unverifiable_tip_outright() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(None);
  let err = flag_policy(&identity)
    .gate_activation(&seam(), repo.path(), &sha)
    .expect_err("--require-signed refuses an unsigned tip");
  assert!(
    err.to_string().contains("--require-signed"),
    "the refusal names the flag: {err}"
  );
}

/// Scenario: No flag turns verification off. The test is the
/// requirement: no argument spelling that would disable a configured
/// requirement may even parse.
#[test]
fn no_argument_spelling_disables_a_configured_requirement() {
  #[derive(Parser)]
  struct Harness {
    #[command(flatten)]
    args: SwitchSourcesArgs,
  }

  for forbidden in [
    ["xi", "--no-require-signed"],
    ["xi", "--require-signed=false"],
    ["xi", "--unsigned-ok"],
  ] {
    assert!(
      Harness::try_parse_from(forbidden).is_err(),
      "{forbidden:?} must not parse: a switch that turns a security gate off \
       ends up in a script nobody reviews again"
    );
  }
  let parsed =
    Harness::try_parse_from(["xi", "--require-signed"]).expect("parses");
  assert!(parsed.args.require_signed);
}

// ---------------------------------------------------------------------
// Requirement: [SS-003] The adopt that creates trust is itself verified
// ---------------------------------------------------------------------

/// Adopt column of the matrix, with a root: listed, unlisted, unsigned.
#[test]
fn an_adopt_with_a_root_accepts_a_listed_signature() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&identity));
  let verdict = configured_policy(&identity)
    .gate_adopt(&seam(), repo.path(), &sha)
    .expect("a listed signature adopts");
  assert_eq!(verdict, AdoptVerdict::Verified);
}

#[test]
fn an_adopt_with_a_root_refuses_an_unsigned_tip() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(None);
  let err = configured_policy(&identity)
    .gate_adopt(&seam(), repo.path(), &sha)
    .expect_err("an unsigned tip must not adopt against a root");
  assert!(err.to_string().contains("refusing to adopt"), "got: {err}");
}

#[test]
fn an_adopt_with_a_root_refuses_an_unlisted_signature() {
  let signer = SshIdentity::generate();
  let stranger = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&signer));
  let err = configured_policy(&stranger)
    .gate_adopt(&seam(), repo.path(), &sha)
    .expect_err("an unlisted key must not adopt against a root");
  assert!(
    err.to_string().contains("does not verify"),
    "refused as invalid, not accepted as well-formed: {err}"
  );
}

// ---------------------------------------------------------------------
// Requirement: [SS-004] A trust root can be given by value
// ---------------------------------------------------------------------

/// Scenario: Bootstrap supplies a key inline - the literal key is the
/// trust root, and no file needs to pre-exist.
#[test]
fn an_inline_key_is_the_trust_root_for_the_adopt() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&identity));
  let verdict = flag_policy(&identity)
    .gate_adopt(&seam(), repo.path(), &sha)
    .expect("the inline key verifies its own signature");
  assert_eq!(verdict, AdoptVerdict::Verified);

  let stranger = SshIdentity::generate();
  let err = flag_policy(&stranger)
    .gate_adopt(&seam(), repo.path(), &sha)
    .expect_err("a different inline key refuses");
  assert!(err.to_string().contains("refusing to adopt"), "got: {err}");
}

/// Scenario: A malformed key is refused before the clone - resolution
/// fails, so nothing downstream can have fetched anything.
#[test]
fn a_malformed_inline_key_is_refused_before_anything_runs() {
  let err = SigningPolicy::resolve(
    &Layers::default().resolve(),
    true,
    Some("certainly not a key"),
  )
  .expect_err("a malformed key must refuse at resolution");
  assert!(
    err.to_string().contains("key type"),
    "the message names what was wrong: {err}"
  );
}

// ---------------------------------------------------------------------
// Requirement: [SS-006] An unverified adopt is recorded as unverified
// ---------------------------------------------------------------------

/// Scenario: The receipt records what signed the adopted tip.
#[test]
fn a_rootless_adopt_proceeds_and_names_its_signer() {
  let identity = SshIdentity::generate();
  let open = SigningPolicy::resolve(&Layers::default().resolve(), false, None)
    .expect("an open policy resolves");

  let (signed, signed_sha) = repo_with_commit(Some(&identity));
  let AdoptVerdict::TrustedOnFirstUse { identity: who } = open
    .gate_adopt(&seam(), signed.path(), &signed_sha)
    .expect("trust on first use proceeds")
  else {
    panic!("no root means trust on first use");
  };
  assert_ne!(who, "unsigned", "a signed tip records its key identity");

  let (unsigned, unsigned_sha) = repo_with_commit(None);
  let AdoptVerdict::TrustedOnFirstUse { identity: who } = open
    .gate_adopt(&seam(), unsigned.path(), &unsigned_sha)
    .expect("trust on first use proceeds")
  else {
    panic!("no root means trust on first use");
  };
  assert_eq!(who, "unsigned", "an absent signature is recorded as such");
}
