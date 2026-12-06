//! Signed-commit verification, moved from the gitops daemon (GS-009).
//!
//! Only the tip commit is inspected, per spec and per comin's
//! `docs/howtos.md` guidance: verifying the whole history on every tick
//! would make a poll loop's cost grow with the repo's age for no benefit
//! - a tip that verifies came from someone holding a trusted key *now*, which
//!   is the property this gate exists to establish.
//!
//! Two trust roots, both optional, at least one required by
//! `xi-core`'s `ResolvedSources::check_consistency` before any caller
//! reaches this module:
//!
//! - **SSH** (`allowed_signers`): git's native `gpg.format = ssh`, checked
//!   against an `allowed_signers` file in the `ssh-keygen -Y verify` format.
//! - **GPG** (`gpg_public_keys`): git's default `gpg.format = openpgp`, checked
//!   against a public keyring built fresh in a scratch `GNUPGHOME` for each
//!   verification, so the trust root is exactly the configured file and never
//!   the operator's own keyring.
//!
//! A tip that verifies against *either* configured root is accepted: a
//! repo may be SSH-signed, GPG-signed, or dual-signed, and xi does not
//! get to choose which one the operator meant to be primary.
//!
//! Every check goes through `git verify-commit`, not through
//! `log --format=%G?` alone: `%G?` reports whether the cryptographic
//! signature is well-formed, but for SSH signatures it does **not**
//! reflect whether the signer is actually a principal in the configured
//! `allowed_signers` file - `verify-commit`'s exit code is the only
//! place that check is enforced. `%G?` is still used, but only *after*
//! `verify-commit` has already failed, to tell "no signature at all"
//! (`N`) apart from "a signature that does not verify".
//!
//! Moving here changed who calls it, not what it does: the delegation
//! to the real git binary is the point (SS-007 in xi-signed-sources),
//! and the daemon keeps its verdict vocabulary by mapping
//! [`RootCheck`] at its own boundary.

use std::{
  path::Path,
  process::{Command, Output},
};

use tempfile::TempDir;

use crate::Git;

/// `%G?` letter for "no signature at all".
const NO_SIGNATURE: char = 'N';

/// The configured trust roots a tip is verified against.
#[derive(Debug, Clone, Copy)]
pub struct TrustRoots<'a> {
  /// SSH `allowed_signers` file, when configured.
  pub allowed_signers: Option<&'a Path>,
  /// GPG public keyring, when configured.
  pub gpg_public_keys: Option<&'a Path>,
}

/// How the configured trust roots judged the tip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootCheck {
  /// `verify-commit` exited zero for at least one root: a valid
  /// signature from a principal that root trusts.
  Valid,
  /// The tip carries no signature in any format `verify-commit` could
  /// find under any configured root.
  NoSignature,
  /// The tip is signed, but no configured root accepted it (an unlisted
  /// key, or `verify-commit` otherwise rejected it).
  Invalid {
    /// What `verify-commit` or the signature-letter probe said.
    detail: String,
  },
}

impl Git {
  /// Verify the tip commit `sha` in `repo` against `roots`.
  ///
  /// `repo` must already have `sha` in its object database (this runs
  /// after the fetch that brought it in). An invalid signature outranks
  /// a missing one in the aggregate: if any root saw a signature and
  /// rejected it, the verdict says so rather than "unsigned".
  #[must_use]
  pub fn verify_tip(
    &self,
    repo: &Path,
    sha: &str,
    roots: TrustRoots<'_>,
  ) -> RootCheck {
    let mut saw_invalid: Option<String> = None;

    for check in [
      roots
        .allowed_signers
        .map(|file| self.check_ssh(repo, sha, file)),
      roots
        .gpg_public_keys
        .map(|file| self.check_gpg(repo, sha, file)),
    ]
    .into_iter()
    .flatten()
    {
      match check {
        RootCheck::Valid => return RootCheck::Valid,
        RootCheck::NoSignature => {},
        RootCheck::Invalid { detail } => saw_invalid = Some(detail),
      }
    }

    // No roots configured degrades to "unsigned" as it always did; the
    // config layer refuses that combination before any caller gets here.
    saw_invalid.map_or(RootCheck::NoSignature, |detail| {
      RootCheck::Invalid { detail }
    })
  }

  /// Check `sha` against `allowed_signers` with git's `gpg.format = ssh`.
  fn check_ssh(
    &self,
    repo: &Path,
    sha: &str,
    allowed_signers: &Path,
  ) -> RootCheck {
    let config = [
      "-c".to_owned(),
      "gpg.format=ssh".to_owned(),
      "-c".to_owned(),
      format!("gpg.ssh.allowedSignersFile={}", allowed_signers.display()),
    ];
    classify(
      self.verify_commit(repo, sha, &config, &[]),
      self.signature_letter(repo, sha, &config, &[]),
    )
  }

  /// Check `sha` against a scratch keyring seeded from `gpg_public_keys`,
  /// with git's default `gpg.format = openpgp`.
  ///
  /// A fresh `GNUPGHOME` per call keeps the trust root exactly the
  /// configured file: the operator's real keyring (which may trust all
  /// sorts of keys for all sorts of other reasons) is never consulted.
  fn check_gpg(
    &self,
    repo: &Path,
    sha: &str,
    gpg_public_keys: &Path,
  ) -> RootCheck {
    let Some(scratch) = TempDir::new().ok() else {
      return RootCheck::Invalid {
        detail: "could not create a scratch GNUPGHOME".to_owned(),
      };
    };
    let import = Command::new("gpg")
      .env("GNUPGHOME", scratch.path())
      .args(["--batch", "--quiet", "--import"])
      .arg(gpg_public_keys)
      .output();
    if !matches!(&import, Ok(out) if out.status.success()) {
      return RootCheck::Invalid {
        detail: "could not import the configured gpg public key".to_owned(),
      };
    }

    let env = [("GNUPGHOME", scratch.path().to_string_lossy().into_owned())];
    classify(
      self.verify_commit(repo, sha, &[], &env),
      self.signature_letter(repo, sha, &[], &env),
    )
  }

  /// Run `git verify-commit <sha>` with `config` and `env` applied.
  ///
  /// `Ok(())` on a zero exit; `Err(detail)` (git's stderr, or a generic
  /// message when stderr was empty - `verify-commit` says nothing on an
  /// unsigned commit) otherwise.
  fn verify_commit(
    &self,
    repo: &Path,
    sha: &str,
    config: &[String],
    env: &[(&str, String)],
  ) -> Result<(), String> {
    let Ok(output) =
      self.verify_invocation(repo, config, env, &["verify-commit", sha])
    else {
      return Err("could not run `git verify-commit`".to_owned());
    };
    if output.status.success() {
      Ok(())
    } else {
      let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
      Err(if stderr.is_empty() {
        "verify-commit rejected the tip".to_owned()
      } else {
        stderr
      })
    }
  }

  /// The `%G?` letter for `sha`, under the same `config`/`env`.
  ///
  /// Called only to classify a `verify-commit` failure as "no signature"
  /// (`N`) versus everything else; see the module doc for why
  /// `verify-commit`'s own exit code, not this letter, is the acceptance
  /// check.
  fn signature_letter(
    &self,
    repo: &Path,
    sha: &str,
    config: &[String],
    env: &[(&str, String)],
  ) -> Option<char> {
    let output = self
      .verify_invocation(repo, config, env, &["log", "-1", "--format=%G?", sha])
      .ok()?;
    String::from_utf8_lossy(&output.stdout)
      .trim()
      .chars()
      .next()
  }

  /// One verification subprocess, with per-call config and environment.
  fn verify_invocation(
    &self,
    repo: &Path,
    config: &[String],
    env: &[(&str, String)],
    args: &[&str],
  ) -> std::io::Result<Output> {
    let mut command = Command::new(self.binary());
    command.env("GIT_TERMINAL_PROMPT", "0");
    for (key, value) in env {
      command.env(key, value);
    }
    command.arg("-C").arg(repo);
    command.args(config);
    command.args(args);
    command.output()
  }
}

impl Git {
  /// The tip's signature identity, for trust-on-first-use records.
  ///
  /// Names who signed, never whether that signer is trusted, which only
  /// [`Git::verify_tip`] may say (SS-006 and SS-007 in
  /// xi-signed-sources). Presence is read off the raw commit object's
  /// `gpgsig` header, because `%G?` reports `N` for an SSH signature
  /// whenever no allowed-signers file is configured - exactly the
  /// trust-on-first-use situation this exists for. The key is then
  /// scraped from a probe verification against an EMPTY trust root:
  /// that verification fails by construction, but git names the signing
  /// key on the way down ("... key SHA256:..." for SSH, "using ... key
  /// <id>" for GPG), which is the identity without any trust claim.
  ///
  /// `None` when git could not answer; `Some("unsigned")` for a tip
  /// with no signature at all.
  #[must_use]
  pub fn signature_identity(&self, repo: &Path, sha: &str) -> Option<String> {
    let commit = self.run_in(repo, &["cat-file", "commit", sha]).ok()?;
    let text = String::from_utf8_lossy(&commit.stdout).into_owned();
    if !text.contains("\ngpgsig ") {
      return Some("unsigned".to_owned());
    }

    let scratch = TempDir::new().ok()?;
    let config = if text.contains("BEGIN SSH SIGNATURE") {
      let empty_signers = scratch.path().join("allowed_signers");
      std::fs::write(&empty_signers, b"").ok()?;
      vec![
        "-c".to_owned(),
        "gpg.format=ssh".to_owned(),
        "-c".to_owned(),
        format!("gpg.ssh.allowedSignersFile={}", empty_signers.display()),
      ]
    } else {
      Vec::new()
    };
    let env = [("GNUPGHOME", scratch.path().to_string_lossy().into_owned())];
    let probe = self
      .verify_invocation(repo, &config, &env, &["verify-commit", sha])
      .ok()?;
    let narration = format!(
      "{}{}",
      String::from_utf8_lossy(&probe.stdout),
      String::from_utf8_lossy(&probe.stderr)
    );
    Some(
      key_named_in(&narration)
        .map_or_else(|| "signed-by-unknown-key".to_owned(), str::to_owned),
    )
  }
}

/// The token following the last `key ` in a verification narration.
fn key_named_in(narration: &str) -> Option<&str> {
  let start = narration.rfind("key ")? + "key ".len();
  let token = narration[start..]
    .split_whitespace()
    .next()?
    .trim_end_matches(['.', ',']);
  (!token.is_empty()).then_some(token)
}

/// Turn a `verify-commit` result, plus (only computed when it failed) a
/// `%G?` letter, into one [`RootCheck`].
fn classify(
  verified: Result<(), String>,
  letter_if_needed: Option<char>,
) -> RootCheck {
  match verified {
    Ok(()) => RootCheck::Valid,
    Err(detail) => {
      match letter_if_needed {
        Some(NO_SIGNATURE) => RootCheck::NoSignature,
        _ => RootCheck::Invalid { detail },
      }
    },
  }
}
