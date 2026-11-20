//! The four key recipes, declared whole; one of them computed.

use std::fmt;

// One recipe per file once it has a computation, which `Installation`
// is the first to have. The other three cannot be computed on this side
// of the seam at all, so they stay as the variants below and nothing
// more.
mod installation;

pub use crate::recipe::installation::{
  ConfigFile,
  Installation,
  InstallationKey,
  Variant,
};

/// How the subject of a question is identified, and therefore what has
/// to change before a stored answer stops being true.
///
/// All four variants are declared at once because [`crate::Question`]
/// names one as an associated constant: a partial enum would make the
/// trait unusable, since a question whose recipe was missing could not
/// be written at all.
///
/// ONE of them is computed, and it is the only one that can be. This
/// paragraph read "None of them is COMPUTED here, which is not an
/// omission to be filled in later by this file", and the first clause of
/// that is now wrong: [`Installation`] is a digest over values handed
/// in, so it needs no IO and lives in `recipe/installation.rs`. The rest
/// holds. The other three each need a subprocess or a path read before
/// there is anything to digest, so they cannot be computed on this side
/// of the seam at all and remain variants and nothing more.
///
/// The recipe is chosen by the question's author and never by the
/// caller. That is the property that stops a caller keying a fact
/// wrongly, and it is why this is an associated constant rather than an
/// argument to `get`
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Recipe {
  /// The runtime itself: the realpath of the resolved binary, its
  /// `--version`, its variant, its sorted experimental features, a
  /// digest of each `nix.conf` in play, and `NIX_CONFIG`.
  ///
  /// Mixed into every other recipe, so a Nix upgrade invalidates
  /// everything. That converts an unbounded correctness risk - Nix
  /// changing what an answer MEANS - into a bounded cold-start cost.
  ///
  /// It is not optional, for a measured reason:
  /// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`
  /// found THREE real runtimes reachable from one devshell here, two
  /// `CppNix` and one Lix, with `XI_NIX_BIN` deciding which one answers.
  /// Two of them disagree about whether `fingerprint` exists at all.
  Installation,
  /// A path in the Nix store, which is immutable for all time.
  ///
  /// The recipe output is the path string itself, so the key is free.
  /// A read adds an existence predicate rather than an expiry: the
  /// content behind a store path cannot change, but the path can be
  /// garbage-collected out from under a stored answer.
  StorePath,
  /// A flake's own source, as `locked.narHash` from
  /// `nix flake metadata --json <root> --no-write-lock-file`.
  ///
  /// `--no-write-lock-file` is part of the recipe and not a nicety:
  /// without it, computing a key writes the operator's `flake.lock`,
  /// which turns a read into a mutation.
  ///
  /// DECLARED BLIND SPOT, in the manner the architecture gate declares
  /// its own. Under the git fetcher `narHash` cannot see an untracked
  /// file. That is correct rather than dangerous, because Nix's git
  /// fetcher copies the TRACKED tree into the store and evaluates
  /// that, so the key's blind spot and the evaluator's are the same
  /// blind spot - and that equivalence is the only thing that makes a
  /// cheap key safe. Where the equivalence breaks, a fact MUST NOT be
  /// stored at all: `--impure` evaluation, a `builtins.readFile` or
  /// `getEnv` reaching outside the tracked tree, and `path:` flakes,
  /// whose key is measured to be unreproducible between runs because
  /// the fetcher copies `.git` as well.
  ///
  /// It is also blind to `lastModified` moving on its own, which on
  /// the git fetcher needs a commit.
  FlakeSource,
  /// A derivation, as the `.drv` path from
  /// `nix eval --raw <attr>.drvPath`, with the existence of the output
  /// path as the read predicate.
  Derivation,
}

impl Recipe {
  /// The name this recipe is spelled with in a key and in a message.
  ///
  /// Stable across releases by intent: it is mixed into a key, so
  /// renaming one of these invalidates every fact in its family. That
  /// is a correct outcome and a cheap one, but it should be a decision
  /// rather than a side effect of tidying a word.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Installation => "installation",
      Self::StorePath => "store-path",
      Self::FlakeSource => "flake-source",
      Self::Derivation => "derivation",
    }
  }
}

impl fmt::Display for Recipe {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}
