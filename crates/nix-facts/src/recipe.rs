//! The four key recipes, declared whole; two of them computed.

use std::fmt;

// One recipe per file once it has a computation. `Installation` was the
// first to have one and `StorePath` is the second, which is why this
// comment no longer says "the other three cannot be computed on this
// side of the seam at all": that was read as a property of the
// remaining variants when it is really a property of what their output
// is. `StorePath`'s output is the path the caller already holds, so
// there is nothing to obtain and no IO to perform. The two that are
// left need a subprocess before there is anything to digest.
mod installation;
mod store_path;

pub use crate::recipe::{
  installation::{ConfigFile, Installation, InstallationKey, Variant},
  store_path::{
    MalformedStorePath,
    STORE_DIR,
    StorePath,
    StorePathKey,
    Validity,
  },
};

/// How the subject of a question is identified, and therefore what has
/// to change before a stored answer stops being true.
///
/// All four variants are declared at once because [`crate::Question`]
/// names one as an associated constant: a partial enum would make the
/// trait unusable, since a question whose recipe was missing could not
/// be written at all.
///
/// TWO of them are computed. This paragraph read "ONE of them is
/// computed, and it is the only one that can be", and the second clause
/// was wrong rather than merely out of date: [`StorePath`] is computed
/// here too, and the reason it can be is not that it was overlooked.
/// A recipe is computable on this side of the seam when its output is
/// something the caller already holds. [`Installation`] is a digest over
/// values handed in, and [`StorePath`]'s output is the path string
/// itself, so neither needs IO.
///
/// [`Self::FlakeSource`] and [`Self::Derivation`] are the two that
/// remain, and they each need a subprocess before there is anything to
/// digest, so they cannot be computed here at all and are variants and
/// nothing more.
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
  ///
  /// Computed by [`StorePath`], which also REFUSES a path that is not
  /// one. The refusal is the load-bearing half: this key never
  /// expires, so a name whose target can move must not be allowed to
  /// take one, and the existence predicate cannot catch that - a
  /// repointed symlink still exists.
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
  ///
  /// WHICH FLAKE `<root>` IS, which is the half of this recipe that can
  /// serve one project another project's answer. It is the TARGET
  /// flake, never whatever flake was handed to the `nix` whose answer is
  /// being keyed. For a plain `xi build` those are one flake and the
  /// distinction costs nothing; they diverge on every `--all` and `ci`
  /// run, and there the divergence is total. That path submits ONE
  /// aggregate derivation out of xi's own vendored wrapper,
  /// `crates/flake-mirror/mirror.nix`, with the target arriving as
  /// `--override-input flake <target>`, so the flake nix is invoked on
  /// is the wrapper and the target is merely an input of it.
  ///
  /// The wrapper's `narHash` is a CONSTANT. It ships inside xi and does
  /// not move between targets, so a key built from it is the same key
  /// for every project on the machine. The failure is not a wrong hash,
  /// it is a collision, and a collision here presents as a stale answer
  /// and never as an error: the operator sees a build decided by a flake
  /// they are not in. That is why this is written at the recipe rather
  /// than left to the bead that obtains the value, which is the one
  /// place with no reason to suspect the two flakes differ at all.
  ///
  /// The same constancy reaches the DISCRIMINANT, which is the trap
  /// behind the obvious one. Under the aggregate the installable is
  /// `<packaged mirror>#default` for every target too, so a question
  /// that distinguishes itself by what was SUBMITTED collides exactly as
  /// hard as one keyed on the wrapper's hash. A `FlakeSource` question
  /// has to name the target in both slots or in neither.
  ///
  /// WHERE THE TARGET IS, which is not where it looks.
  /// `xi_build_plan::Plan`'s `Aggregate` variant has a `target` field,
  /// and reading it is the mistake this paragraph exists to prevent. The
  /// only production `Request` in the workspace is built inside
  /// `expected_outputs` in `crates/xi-flake/src/ci.rs`, which asks the
  /// planner for its expectation and never for its words, and therefore
  /// hands over an empty flake ref on purpose. So `target` is `""` for
  /// every project on the machine, and a key built from it collides
  /// exactly as hard as one built from the wrapper's own hash, for a
  /// different reason and with the same symptom.
  ///
  /// The submitted target is `build_all_for_flake_ref`'s `flake_ref`
  /// parameter in `crates/xi-flake/src/lib.rs`, which the `--all` and
  /// `ci` verbs call and which is the only value in that path that
  /// varies per project. `crates/xi-build-plan/tests/bdd_plan_from_tree.rs`
  /// pins that the aggregate's installable cannot tell two targets
  /// apart. It does NOT pin that anything populates `target`, because
  /// in production nothing does.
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
