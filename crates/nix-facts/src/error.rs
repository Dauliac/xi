//! What a caller can be told, chosen by what a caller can do.

use std::path::PathBuf;

use crate::Recipe;

/// Why a question did not come back as an answer.
///
/// # The variant that is not here
///
/// An earlier design carried an `Error::KeyUnavailable` whose
/// documented remedy was "fall back to `nix-command` directly". That
/// remedy is the one thing the gate class `nix-command-outside-facts`
/// forbids, in exactly the crates that would have to perform it
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 5), so
/// the variant was a self-contradiction: a caller reading it either
/// does nothing, or does the thing the build rejects. **A variant
/// whose only honest remedy is forbidden is a wrong variant**, so it
/// is absent and the test for the key failing is that the key is
/// recomputed rather than skipped.
///
/// # Not `non_exhaustive`
///
/// Adding a variant here is a breaking change on purpose. The variant
/// set is this module's statement about what a caller can DO, so a
/// caller should have to look at a new one and decide, rather than
/// fall silently into a wildcard arm it wrote for a different world.
#[derive(Debug, thiserror::Error)]
pub enum Error {
  /// Nothing has obtained what this question asks about.
  ///
  /// **TRANSITIONAL, and named so that a reader can delete it.** This
  /// crate performs no IO, so the bytes an answer is decoded from can
  /// only arrive from the fact store - `crates/xi-fact-store`, which
  /// exists as of bead `xi-c39m` and is where the `get` that returns
  /// this now lives. What it does NOT yet have is a tier to read and a
  /// decode to call (design.md section 4), so every well-formed
  /// question still lands here, which is what makes the seam's dispatch
  /// observable before any recipe is wired and is the only thing this
  /// variant is good for.
  ///
  /// It stays in THIS crate rather than moving with `get`, because an
  /// error variant is a type and a type with no IO belongs on this side
  /// of the seam; it is also what a consumer matches on, and a consumer
  /// names this crate. When the store grows failures of its own - a
  /// refused subprocess, an unreadable state dir - the honest split is
  /// a store error that carries a decode error of this type, not a
  /// second copy of this one.
  ///
  /// A caller can do nothing about it, and that is precisely why it
  /// must not survive: an error whose remedy is "wait for a later
  /// bead" is a bug report wearing a `Result`'s clothes. It should
  /// disappear in the commit that gives `get` a tier to read, and if
  /// it is still here afterwards, that is a finding.
  ///
  /// It carries the runtime because the first question anyone asks of
  /// an unexpected answer is which `nix` answered, and in this tree
  /// that question has a non-obvious answer: three runtimes are
  /// reachable from one devshell and `XI_NIX_BIN` picks between them.
  #[error(
    "nothing has obtained {family}/{discriminant} ({recipe}) from {}",
    nix.display()
  )]
  NoAnswerObtained {
    /// The family of the question that was asked.
    family:       &'static str,
    /// How that question's subject would have been identified.
    recipe:       Recipe,
    /// Which instance within the family was asked for.
    discriminant: String,
    /// The `nix` binary the answer would have been read against.
    nix:          PathBuf,
  },
}
