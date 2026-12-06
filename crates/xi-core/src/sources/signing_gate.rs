//! The signed-sources gate: who verifies what, before anything builds.
//!
//! Capability `xi-signed-sources`. The daemon's tick has always
//! verified; this module is what makes every OTHER path that activates
//! from adopted sources consult the same verification (SS-001), with
//! three deliberate asymmetries:
//!
//! - **A flag may only strengthen** (SS-005). `--require-signed` turns
//!   verification on for one invocation and refuses on failure; no argument
//!   combination can disable a configured requirement, because a switch that
//!   turns a security gate off ends up in a script nobody reviews again.
//! - **Configuration warns before it refuses** (SS-008). Manual activations
//!   never verified before this capability, so a configured `require-signed =
//!   true` warns on these paths during the migration window and names
//!   [`SIGNED_SOURCES_ERROR_RELEASE`], the release that makes it a refusal. The
//!   flag is exempt: an operator passing it is asking for the refusal now, and
//!   has no legacy behaviour to protect.
//! - **An adopt verifies strictly whenever a trust root is supplied** (SS-003).
//!   The adopt is where exposure is maximal (a binary from the network cloning
//!   an arbitrary URL that will run as root), there is no legacy
//!   adopt-with-root behaviour to migrate, and the refusal happens on the
//!   shadow clone before the transaction promotes, so a refused adopt leaves no
//!   partial state.
//!
//! Verification itself is `xi-git`'s `verify_tip`, kept delegating to
//! `git verify-commit` (SS-007): for SSH signatures only its exit code
//! enforces that the signer is a listed principal, and a check that
//! validates the cryptography alone accepts a commit signed by any key.

use std::path::{Path, PathBuf};

use color_eyre::{Result, eyre::eyre};
use xi_git::{Git, RootCheck, TrustRoots};

use super::config::ResolvedSources;

/// The release that turns the SS-008 migration warning into a refusal.
///
/// Stated here, once, rather than left to a later argument (task 7.2 of
/// the change); the spec delta carries the same number.
pub const SIGNED_SOURCES_ERROR_RELEASE: &str = "5.0.0";

/// What one activation decided about signatures, resolved from the
/// configuration ladder, the strengthen-only flag, and an optional
/// inline trust root.
#[derive(Debug)]
pub struct SigningPolicy {
  required_by_config: bool,
  required_by_flag:   bool,
  allowed_signers:    Option<PathBuf>,
  gpg_public_keys:    Option<PathBuf>,
  /// Keeps the materialised inline key alive for the gate's lifetime.
  inline:             Option<tempfile::NamedTempFile>,
}

impl SigningPolicy {
  /// Resolve the policy for one invocation.
  ///
  /// `require_signed_flag` is SS-005's strengthen-only flag;
  /// `inline_signer_key` is SS-004's literal SSH public key, validated
  /// and materialised here, BEFORE any clone its caller is about to
  /// run.
  ///
  /// # Errors
  ///
  /// Returns the SS-004 validation error, naming what was wrong with
  /// the inline key, or the materialisation failure.
  pub fn resolve(
    resolved: &ResolvedSources,
    require_signed_flag: bool,
    inline_signer_key: Option<&str>,
  ) -> Result<Self> {
    let inline = inline_signer_key.map(materialize_key).transpose()?;
    Ok(Self {
      required_by_config: resolved.require_signed,
      required_by_flag: require_signed_flag,
      allowed_signers: resolved.allowed_signers.clone(),
      gpg_public_keys: resolved.gpg_public_keys.clone(),
      inline,
    })
  }

  /// Whether any layer requires signed sources.
  #[must_use]
  pub const fn required(&self) -> bool {
    self.required_by_config || self.required_by_flag
  }

  /// Whether a trust root exists to verify against.
  ///
  /// An inline key, a configured `allowed-signers`, or a configured
  /// `gpg-public-keys`: any one is a root (the daemon accepts a tip
  /// that verifies against any configured root, and so does this gate).
  #[must_use]
  pub const fn has_root(&self) -> bool {
    self.inline.is_some()
      || self.allowed_signers.is_some()
      || self.gpg_public_keys.is_some()
  }

  /// The roots verification consults.
  ///
  /// The inline key outranks the configured `allowed-signers` file: an
  /// operator who typed a key on this invocation means THAT key, and
  /// consulting a broader configured file beside it would widen trust
  /// behind their back.
  fn roots(&self) -> TrustRoots<'_> {
    TrustRoots {
      allowed_signers: self
        .inline
        .as_ref()
        .map(tempfile::NamedTempFile::path)
        .or(self.allowed_signers.as_deref()),
      gpg_public_keys: self.gpg_public_keys.as_deref(),
    }
  }

  /// SS-001/SS-008: gate an activation of `sha` from `repo`.
  ///
  /// Runs before anything is built (a build from an untrusted tree is
  /// already code execution through a derivation's builder). The
  /// outcome is three-way: verified or not required (`Ok(None)`), the
  /// migration warning to print and proceed (`Ok(Some(text))`), or the
  /// refusal (`Err`), which the flag and only the flag makes immediate.
  ///
  /// # Errors
  ///
  /// Returns the refusal when `--require-signed` was passed and the tip
  /// does not verify, or when verification is required but cannot run.
  pub fn gate_activation(
    &self,
    repo: &Path,
    sha: &str,
  ) -> Result<Option<String>> {
    if !self.required() {
      return Ok(None);
    }
    let detail = match self.try_verify(repo, sha)? {
      RootCheck::Valid => return Ok(None),
      RootCheck::NoSignature => format!("{sha} carries no signature"),
      RootCheck::Invalid { detail } => {
        format!("{sha} does not verify: {detail}")
      },
    };
    if self.required_by_flag {
      return Err(eyre!(
        "--require-signed: {detail}; refusing to build from it"
      ));
    }
    Ok(Some(format!(
      "require-signed = true: {detail}. Proceeding during the migration \
       window; xi {SIGNED_SOURCES_ERROR_RELEASE} makes this a refusal. Sign \
       the tip with a key your allowed-signers lists, or remove the setting."
    )))
  }

  /// SS-003: gate an adopt of `sha`, fetched into `repo` (the shadow
  /// clone, so a refusal leaves nothing promoted).
  ///
  /// Strict whenever a root is supplied, migration window or not: there
  /// is no legacy adopt-with-root behaviour to protect, and the adopt
  /// is where the exposure is maximal. With no root this is trust on
  /// first use: proceed, and hand back the signer identity for the
  /// record (SS-006).
  ///
  /// # Errors
  ///
  /// Returns the refusal when a root is supplied and the tip does not
  /// verify, or when it is supplied and verification cannot run.
  pub fn gate_adopt(&self, repo: &Path, sha: &str) -> Result<AdoptVerdict> {
    if !self.has_root() {
      if self.required() {
        // Reachable only via the flag: a configured requirement with no
        // root is refused by `check_consistency` before anything runs.
        return Err(eyre!(
          "--require-signed needs a trust root for the adopt: pass \
           --allowed-signer with a literal SSH public key, or configure \
           `allowed-signers` or `gpg-public-keys`"
        ));
      }
      let identity = Git::resolve()
        .and_then(|git| git.signature_identity(repo, sha))
        .unwrap_or_else(|| "unknown".to_owned());
      return Ok(AdoptVerdict::TrustedOnFirstUse { identity });
    }
    match self.try_verify(repo, sha)? {
      RootCheck::Valid => Ok(AdoptVerdict::Verified),
      RootCheck::NoSignature => {
        Err(eyre!(
          "refusing to adopt: {sha} carries no signature, and a trust root \
           was supplied"
        ))
      },
      RootCheck::Invalid { detail } => {
        Err(eyre!(
          "refusing to adopt: {sha} does not verify against the supplied \
           trust root: {detail}"
        ))
      },
    }
  }

  /// One verification, or the error a host that cannot verify gets.
  ///
  /// A required check that cannot run must never pass silently: no
  /// resolvable git is an error here, not a skip.
  fn try_verify(&self, repo: &Path, sha: &str) -> Result<RootCheck> {
    let git = Git::resolve().ok_or_else(|| {
      eyre!(
        "signed sources are required but no git binary could be resolved \
         (XI_GIT_BIN, XI_TOOL_PATH, PATH)"
      )
    })?;
    if !self.has_root() {
      // Reachable only via the flag: `check_consistency` refuses a
      // configured requirement with no root before anything runs.
      return Err(eyre!(
        "--require-signed needs a trust root: point `allowed-signers` at an \
         SSH allowed_signers file, `gpg-public-keys` at a GPG keyring, or \
         pass --allowed-signer with a literal SSH public key"
      ));
    }
    Ok(git.verify_tip(repo, sha, self.roots()))
  }
}

/// What [`SigningPolicy::gate_adopt`] decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptVerdict {
  /// A supplied trust root accepted the tip.
  Verified,
  /// No root was supplied; the adopt proceeds and records who signed
  /// (SS-006), so a later change of signer is detectable and `xi
  /// doctor` can say the machine runs from an unverified adopt.
  TrustedOnFirstUse {
    /// The signer's identity as git reports it, or `unsigned`, or
    /// `unknown` when git could not answer.
    identity: String,
  },
}

/// SS-004: refuse a malformed inline key before anything is cloned.
///
/// The check is shape, not cryptography: an SSH public key is
/// `<type> <base64> [comment]`, and naming which half is wrong is what
/// turns a silent bad trust root into a fixable invocation.
///
/// # Errors
///
/// Returns what was wrong with the value, in those terms.
pub fn validate_inline_key(key: &str) -> Result<()> {
  let mut parts = key.split_whitespace();
  let key_type = parts.next().unwrap_or("");
  let body = parts.next().unwrap_or("");

  let known_type = key_type.starts_with("ssh-")
    || key_type.starts_with("ecdsa-")
    || key_type.starts_with("sk-");
  if !known_type {
    return Err(eyre!(
      "--allowed-signer does not look like an SSH public key: it must start \
       with a key type such as `ssh-ed25519`, got `{key_type}`"
    ));
  }
  let base64ish = !body.is_empty()
    && body.bytes().all(|b| {
      b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='
    });
  if !base64ish {
    return Err(eyre!(
      "--allowed-signer does not look like an SSH public key: the part after \
       `{key_type}` must be the base64 key body"
    ));
  }
  Ok(())
}

/// Materialise an inline key into an `allowed_signers` file verification
/// can read (SS-004 task 4.3).
///
/// The same scratch-root discipline the GPG path uses: a throw-away
/// file holding exactly the supplied key, never the operator's keyring,
/// removed when the policy drops. The `*` principal is deliberate: the
/// key IS the trust statement here, and any committer identity signing
/// with it is accepted, which is what "trust this key" means.
fn materialize_key(key: &str) -> Result<tempfile::NamedTempFile> {
  validate_inline_key(key)?;
  let file = tempfile::NamedTempFile::new()
    .map_err(|e| eyre!("could not materialise the inline trust root: {e}"))?;
  std::fs::write(file.path(), format!("* namespaces=\"git\" {key}\n"))
    .map_err(|e| eyre!("could not write the inline trust root: {e}"))?;
  Ok(file)
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn a_malformed_inline_key_names_what_is_wrong() {
    let err = validate_inline_key("not-a-key").expect_err("refused");
    assert!(err.to_string().contains("key type"), "got: {err}");

    let err =
      validate_inline_key("ssh-ed25519 not~base64").expect_err("refused");
    assert!(err.to_string().contains("base64"), "got: {err}");

    validate_inline_key("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK7 me@host")
      .expect("a plausible key passes");
  }

  #[test]
  fn the_error_release_is_stated() {
    assert_eq!(SIGNED_SOURCES_ERROR_RELEASE, "5.0.0");
  }
}
