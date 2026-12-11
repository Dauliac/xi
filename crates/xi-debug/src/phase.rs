//! The phases a derivation is built in, and which of them may be re-run.
//!
//! > A debugger has a cursor and commands that move it. Here the cursor
//! > is `(derivation, phase)`, and the session MUST be able to move it
//! > along both coordinates independently.
//!
//! # Why a closed table and not a string
//!
//! The phase coordinate has to be steppable, which means it has to have
//! a successor, and a string has none. It also has to answer whether
//! re-running it is safe, and a string cannot be asked. So the phases
//! are an enum, in the order stdenv's `genericBuild` runs them.
//!
//! # What this table is, and what it is not
//!
//! It is the default sequence `genericBuild` runs when a derivation does
//! not override `phases`: `unpackPhase`, `patchPhase`, `configurePhase`,
//! `buildPhase`, `checkPhase`, `installPhase`, `fixupPhase`,
//! `installCheckPhase`, `distPhase`.
//!
//! It is **not** every shell function the setup script defines. The
//! `pre*` and `post*` hooks, the `$prePhases` and `$preConfigurePhases`
//! lists, and whatever a derivation writes into `phases` itself are all
//! outside it. A session standing on a derivation that overrode `phases`
//! is standing on a sequence this table does not describe, and saying so
//! here is cheaper than discovering it from a cursor that stepped into a
//! phase the build never runs.

/// One of stdenv's phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
  /// Unpack the sources.
  Unpack,
  /// Apply the patches.
  Patch,
  /// Run the configure script.
  Configure,
  /// Build.
  Build,
  /// Run the test suite, when `doCheck` is on.
  Check,
  /// Install into `$out`.
  Install,
  /// Strip, rewrite rpaths, and move things where nix expects them.
  Fixup,
  /// Run the installed test suite, when `doInstallCheck` is on.
  InstallCheck,
  /// Produce a distribution archive, when `doDist` is on.
  Dist,
}

impl Phase {
  /// Every phase, in the order `genericBuild` runs them.
  pub const ALL: [Self; 9] = [
    Self::Unpack,
    Self::Patch,
    Self::Configure,
    Self::Build,
    Self::Check,
    Self::Install,
    Self::Fixup,
    Self::InstallCheck,
    Self::Dist,
  ];

  /// The first phase, which is where a freshly sourced cursor stands.
  pub const FIRST: Self = Self::Unpack;

  /// The shell function stdenv's setup script defines for this phase.
  ///
  /// This is the whole of "each phase function is callable by name":
  /// sourcing the setup script defines these nine functions, and a
  /// session that has sourced it can call any of them. The name is the
  /// *only* thing a caller needs, which is what makes phase-level
  /// stepping possible at all; without the functions there would be
  /// nothing between "run the builder" and "run nothing".
  #[must_use]
  pub const fn function(self) -> &'static str {
    match self {
      Self::Unpack => "unpackPhase",
      Self::Patch => "patchPhase",
      Self::Configure => "configurePhase",
      Self::Build => "buildPhase",
      Self::Check => "checkPhase",
      Self::Install => "installPhase",
      Self::Fixup => "fixupPhase",
      Self::InstallCheck => "installCheckPhase",
      Self::Dist => "distPhase",
    }
  }

  /// The phase whose function is `name`, when there is one.
  ///
  /// The inverse of [`Self::function`], so the two cannot drift: a
  /// round trip over [`Self::ALL`] is a test, and a name that spells
  /// one phase on the way out and another on the way back fails it.
  #[must_use]
  pub fn of_function(name: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|phase| phase.function() == name)
  }

  /// Whether re-running this phase on a tree it has already run on
  /// leaves the tree as it would have been.
  ///
  /// The answer per phase, each with its reason, because "some phases
  /// are not safe to replay" is not something a caller can work out:
  ///
  /// | phase | replayable | because |
  /// | ----- | ---------- | ------- |
  /// | `unpackPhase` | no | a second unpack refuses because the source directory exists, or lands a second copy beside it and leaves `sourceRoot` naming the wrong one |
  /// | `patchPhase` | no | a patch applied twice fails, or applies twice with fuzz |
  /// | `configurePhase` | yes | running a configure script again overwrites what the first run wrote, which is what configure scripts are for |
  /// | `buildPhase` | yes | `make` is incremental by design |
  /// | `checkPhase` | yes | a test suite that cannot be run twice is a defect in the test suite |
  /// | `installPhase` | no | `$out` is already populated, so whatever the first run wrote survives the second and the result no longer matches a clean build |
  /// | `fixupPhase` | no | it strips and rewrites rpaths in place, and running `patchelf` over an already rewritten binary is how one gets corrupted |
  /// | `installCheckPhase` | yes | same argument as `checkPhase` |
  /// | `distPhase` | yes | it writes an archive, and writing it twice writes it twice |
  /// Derived from [`Self::replay_risk`] rather than matched again, so
  /// the verdict and the sentence behind it cannot disagree. A phase
  /// that acquired a risk without losing its `true` here is the kind of
  /// drift two parallel `match` arms produce.
  #[must_use]
  pub const fn is_replayable(self) -> bool {
    self.replay_risk().is_none()
  }

  /// What a replay of this phase would do to the tree, for the warning
  /// that precedes it.
  ///
  /// `None` when the phase is replayable, so the sentence and the
  /// verdict cannot disagree: there is one function, and it answers
  /// both.
  #[must_use]
  pub const fn replay_risk(self) -> Option<&'static str> {
    match self {
      Self::Unpack => {
        Some(
          "a second unpack lands beside the first, and `sourceRoot` then \
           names the wrong tree",
        )
      },
      Self::Patch => {
        Some("a patch applied twice either fails or, with fuzz, applies twice")
      },
      Self::Install => {
        Some(
          "`$out` is already populated, so what the first install wrote \
           survives the second and the result stops matching a clean build",
        )
      },
      Self::Fixup => {
        Some(
          "it strips and rewrites rpaths in place, and rewriting an already \
           rewritten binary is how one gets corrupted",
        )
      },
      Self::Configure
      | Self::Build
      | Self::Check
      | Self::InstallCheck
      | Self::Dist => None,
    }
  }

  /// The phase after this one, or `None` at the end of the sequence.
  ///
  /// It does not wrap. The last phase is the last phase, and a cursor
  /// that returned to the first would be the session inventing a step
  /// the build does not have.
  #[must_use]
  pub fn next(self) -> Option<Self> {
    let at = Self::ALL.iter().position(|phase| *phase == self)?;
    Self::ALL.get(at.saturating_add(1)).copied()
  }

  /// The phase before this one, or `None` at the start.
  #[must_use]
  pub fn previous(self) -> Option<Self> {
    let at = Self::ALL.iter().position(|phase| *phase == self)?;
    Self::ALL.get(at.checked_sub(1)?).copied()
  }
}

impl core::fmt::Display for Phase {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(self.function())
  }
}
