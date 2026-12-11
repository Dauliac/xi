//! BDD: signed-tip verification, moved with the implementation from the
//! gitops daemon (xi-git-one-seam GS-009, task 6.4).
//!
//! The scenarios are the daemon's originals; the one adjustment the move
//! forced is the assertion vocabulary: the daemon asserted its
//! `DegradedReason` tokens (`signature-missing`, `signature-invalid`),
//! and the seam's verdict is [`RootCheck`], which the daemon now maps at
//! its own boundary. Scenario names and fixtures are unchanged.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{fs, path::Path, process::Command};

use tempfile::TempDir;
use xi_git::{Git, RootCheck, TrustRoots};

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

/// The seam under test, from the test environment's own `PATH`.
fn seam() -> Git {
  Git::resolve().expect("the test environment has a git on PATH")
}

/// Verify through the seam with only the given roots.
fn verify(
  repo: &Path,
  sha: &str,
  allowed_signers: Option<&Path>,
  gpg_public_keys: Option<&Path>,
) -> RootCheck {
  seam().verify_tip(repo, sha, TrustRoots {
    allowed_signers,
    gpg_public_keys,
  })
}

/// A fresh ed25519 keypair plus an `allowed_signers` file naming its
/// public half, for the SSH-signing path.
struct SshIdentity {
  _home:           TempDir,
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
      _home: home,
      private_key,
      allowed_signers,
    }
  }
}

/// A git repo with one commit, optionally signed with `identity`.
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

/// SC-G-004 / "SSH-signed tip accepted".
#[test]
fn an_ssh_signed_tip_verifies_against_its_allowed_signers_file() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&identity));

  let result = verify(repo.path(), &sha, Some(&identity.allowed_signers), None);
  assert_eq!(result, RootCheck::Valid, "expected valid, got {result:?}");
}

/// SC-G-004's mirror / "Unsigned tip refused".
#[test]
fn an_unsigned_tip_is_refused_as_signature_missing() {
  let identity = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(None);

  let result = verify(repo.path(), &sha, Some(&identity.allowed_signers), None);
  assert_eq!(
    result,
    RootCheck::NoSignature,
    "an unsigned tip must not verify"
  );
}

/// A signature that does not match any entry in the `allowed_signers`
/// file is a different failure from no signature at all, and the spec
/// gives it a different token. `verify-commit`'s own exit code is what
/// catches this - `%G?` alone reports the signature as merely
/// "unknown validity" and would wrongly accept it.
#[test]
fn a_signature_from_an_untrusted_key_is_refused_as_signature_invalid() {
  let signer = SshIdentity::generate();
  let (repo, sha) = repo_with_commit(Some(&signer));

  // A *different* identity's allowed_signers file does not name the
  // key that actually signed the tip.
  let stranger = SshIdentity::generate();
  let result = verify(repo.path(), &sha, Some(&stranger.allowed_signers), None);
  assert!(
    matches!(result, RootCheck::Invalid { .. }),
    "a signature from an unlisted key must not verify, got {result:?}"
  );
}

#[test]
fn gpg_signed_tip_verifies_against_an_imported_public_key() {
  let home = TempDir::new().expect("tempdir");
  let status = Command::new("gpg")
    .env("GNUPGHOME", home.path())
    .args([
      "--batch",
      "--quiet",
      "--passphrase",
      "",
      "--quick-generate-key",
      "tester@example.com",
      "ed25519",
      "sign",
      "0",
    ])
    .status()
    .expect("gpg should run");
  assert!(status.success(), "gpg key generation failed");

  let export = Command::new("gpg")
    .env("GNUPGHOME", home.path())
    .args(["--batch", "--armor", "--export", "tester@example.com"])
    .output()
    .expect("gpg export should run");
  assert!(export.status.success(), "gpg export failed");
  let public_key_path = home.path().join("pub.asc");
  fs::write(&public_key_path, &export.stdout).expect("write pub key");

  let repo_dir = TempDir::new().expect("tempdir");
  git(repo_dir.path(), &["init", "-q", "-b", "main"]);
  git(repo_dir.path(), &[
    "config",
    "user.email",
    "tester@example.com",
  ]);
  git(repo_dir.path(), &["config", "user.name", "Test"]);
  git(repo_dir.path(), &[
    "config",
    "user.signingkey",
    "tester@example.com",
  ]);
  fs::write(repo_dir.path().join("file.txt"), "hi").expect("write");
  git(repo_dir.path(), &["add", "-A"]);

  let status = Command::new("git")
    .env("GNUPGHOME", home.path())
    .arg("-C")
    .arg(repo_dir.path())
    .args(["commit", "-q", "-S", "-m", "signed"])
    .status()
    .expect("git commit should run");
  assert!(status.success(), "signed commit failed");

  let output = Command::new("git")
    .arg("-C")
    .arg(repo_dir.path())
    .args(["rev-parse", "HEAD"])
    .output()
    .expect("rev-parse");
  let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();

  let result = verify(repo_dir.path(), &sha, None, Some(&public_key_path));
  assert_eq!(result, RootCheck::Valid, "expected valid, got {result:?}");
}

/// Scenario (SS-007 / task 9.2): the trust root is exactly what was
/// configured. The operator's own keyring - injected here as the
/// process `GNUPGHOME`, which every child git and gpg would inherit -
/// trusts the signing key; the CONFIGURED root is a different key's
/// export. If verification consulted the operator keyring, this tip
/// would verify; the scratch `GNUPGHOME` built per check is what makes
/// it refuse instead.
#[test]
#[serial_test::serial]
fn the_operator_keyring_is_never_the_trust_root() {
  fn gpg(home: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("gpg")
      .env("GNUPGHOME", home)
      .args(args)
      .output()
      .expect("gpg should run");
    assert!(out.status.success(), "gpg {args:?} failed: {out:?}");
    out.stdout
  }
  fn generate(home: &Path, who: &str) {
    gpg(home, &[
      "--batch",
      "--quiet",
      "--passphrase",
      "",
      "--quick-generate-key",
      who,
      "ed25519",
      "sign",
      "0",
    ]);
  }

  // The signer's key lives in what will play the operator keyring.
  let operator_home = TempDir::new().expect("tempdir");
  generate(operator_home.path(), "signer@example.com");

  // The configured trust root is a DIFFERENT key's export.
  let other_home = TempDir::new().expect("tempdir");
  generate(other_home.path(), "other@example.com");
  let configured_root = other_home.path().join("other.asc");
  fs::write(
    &configured_root,
    gpg(other_home.path(), &[
      "--batch",
      "--armor",
      "--export",
      "other@example.com",
    ]),
  )
  .expect("write configured root");

  // A commit signed by the operator-keyring key.
  let repo = TempDir::new().expect("tempdir");
  git(repo.path(), &["init", "-q", "-b", "main"]);
  git(repo.path(), &["config", "user.email", "signer@example.com"]);
  git(repo.path(), &["config", "user.name", "Signer"]);
  git(repo.path(), &[
    "config",
    "user.signingkey",
    "signer@example.com",
  ]);
  fs::write(repo.path().join("file.txt"), "hi").expect("write");
  git(repo.path(), &["add", "-A"]);
  let commit = Command::new("git")
    .env("GNUPGHOME", operator_home.path())
    .arg("-C")
    .arg(repo.path())
    .args(["commit", "-q", "-S", "-m", "signed"])
    .status()
    .expect("git commit should run");
  assert!(commit.success(), "signed commit failed");
  let sha = {
    let out = Command::new("git")
      .arg("-C")
      .arg(repo.path())
      .args(["rev-parse", "HEAD"])
      .output()
      .expect("rev-parse");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
  };

  // The operator keyring is what every child process would inherit.
  // SAFETY: serialised by `#[serial]`, and restored before return.
  let previous = std::env::var("GNUPGHOME").ok();
  unsafe {
    std::env::set_var("GNUPGHOME", operator_home.path());
  }

  let result = verify(repo.path(), &sha, None, Some(&configured_root));

  // SAFETY: see above.
  unsafe {
    match previous {
      Some(value) => std::env::set_var("GNUPGHOME", value),
      None => std::env::remove_var("GNUPGHOME"),
    }
  }

  assert!(
    !matches!(result, RootCheck::Valid),
    "a key only the operator keyring trusts must not verify: {result:?}"
  );
}
