//! Signed-commit verification: `require_signed = true`.
//!
//! The verification itself lives in `xi-git` (xi-git-one-seam GS-009),
//! moved there so a caller other than this daemon's tick can reach it;
//! `xi-signed-sources` is the change that adds those callers. What this
//! module keeps is the daemon's boundary: mapping the seam's
//! [`RootCheck`](xi_git::RootCheck) verdict into the
//! [`DegradedReason`] vocabulary the health model and the status
//! surfaces already speak.
//!
//! The scenario suite moved with the implementation
//! (`crates/xi-git/tests/bdd_signing.rs`), including
//! `a_signature_from_an_untrusted_key_is_refused_as_signature_invalid`,
//! the test that pins why `verify-commit`'s exit code, and never
//! `log --format=%G?`, is the acceptance check. The daemon's own
//! verdicts stay covered end-to-end by `tests/bdd_sources_gitops.rs`,
//! which drives this mapping through a real tick.

use std::path::Path;

use xi_git::{RootCheck, TrustRoots};

use crate::health::DegradedReason;

/// Verify the tip commit `sha` in `repo` against whichever trust roots
/// are configured.
///
/// `repo` must already have `sha` in its object database (i.e. this runs
/// after the fetch that brought it in).
///
/// # Errors
///
/// Returns [`DegradedReason::SignatureMissing`] when every configured
/// root reports no signature, and [`DegradedReason::SignatureInvalid`]
/// when at least one root saw a signature but none of them accepted it,
/// or when no git could be resolved at all: a host that cannot verify
/// must degrade rather than advance unverified.
pub fn verify_tip(
  repo: &Path,
  sha: &str,
  allowed_signers: Option<&Path>,
  gpg_public_keys: Option<&Path>,
) -> Result<(), DegradedReason> {
  let Some(git) = xi_git::Git::resolve() else {
    return Err(DegradedReason::SignatureInvalid {
      sha:    sha.to_owned(),
      detail: "no git binary could be resolved (XI_GIT_BIN, XI_TOOL_PATH, \
               PATH)"
        .to_owned(),
    });
  };
  match git.verify_tip(repo, sha, TrustRoots {
    allowed_signers,
    gpg_public_keys,
  }) {
    RootCheck::Valid => Ok(()),
    RootCheck::NoSignature => {
      Err(DegradedReason::SignatureMissing {
        sha: sha.to_owned(),
      })
    },
    RootCheck::Invalid { detail } => {
      Err(DegradedReason::SignatureInvalid {
        sha: sha.to_owned(),
        detail,
      })
    },
  }
}
