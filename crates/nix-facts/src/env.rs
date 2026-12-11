//! What a question is read against, passed rather than sampled.

use std::path::{Path, PathBuf};

/// The world a set of facts is true of.
///
/// # Passed, never sampled
///
/// There is deliberately no `Env::detect`, no `Env::from_process` and
/// no [`Default`]. `open` taking an `Env` is one of the three
/// load-bearing properties of the seam
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 3): if
/// this type sampled the process it was constructed in, a consumer's
/// BDD test would have to either pollute `$XDG_STATE_HOME` or go
/// unwritten, and the second is what actually happens. Whoever
/// composes xi does the sampling, once, and hands the result in.
/// `XI_NIX_BIN` is the existing precedent for the shape.
///
/// The sampling itself is not hard to get wrong, which is the other
/// reason it is somebody else's job:
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`
/// found three real `nix` binaries reachable from one devshell here,
/// two `CppNix` and one Lix, with `XI_NIX_BIN` winning over `PATH` and
/// xi's own `#!` shim standing in front of all of them. A measurement
/// round walked `PATH` alone and named Lix as the runtime while xi was
/// invoking the `CppNix` that `XI_NIX_BIN` points at. (This paragraph
/// read "a design round measured the shim and reported it as the
/// runtime", which the cited document calls wrong in a way that
/// matters: the shim execs a real runtime and passes its real version
/// through, so what was misnamed was WHICH runtime answered, not
/// whether one did.) A type that sampled would make that mistake once
/// per process, invisibly.
///
/// # One field, and the two a reader will look for
///
/// Only the binary today, because only the binary is needed to say
/// which runtime a fact belongs to. Two obvious candidates are absent
/// on purpose rather than forgotten:
///
/// * the state directory belongs to the fact store. It is the only module that
///   writes anything, and this crate performs no IO, so a path here would be a
///   field nothing could use.
/// * `NIX_USER_CONF_FILES` and its relatives are part of the QUESTION rather
///   than of the environment. `crates/xi-core/src/nix_trust.rs:114` sets
///   `NIX_USER_CONF_FILES` to the empty string deliberately, to ask for the
///   host's answer instead of the invoking user's self-report. Flattening that
///   into an `Env` shared by every question would key trust detection wrongly,
///   which design.md section 2 calls out by name as the subtlety a migration
///   must not lose.
///
/// The rest of the installation identity that `Recipe::Installation`
/// digests - version, variant, features, `nix.conf` digests,
/// `NIX_CONFIG` - joins this type in the bead that computes that
/// recipe, since that is the first code that can state what shape it
/// needs them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env {
  nix: PathBuf,
}

impl Env {
  /// Read facts against the `nix` binary at `nix`.
  ///
  /// The path is taken as given and is not resolved, probed or checked
  /// for existence, because resolving it is IO and IO is not this
  /// crate's. A caller that wants the real binary rather than a shim
  /// resolves it on its own side of the seam, the way
  /// `nix_command::find_real_nix_binary` does.
  pub fn new(nix: impl Into<PathBuf>) -> Self {
    Self { nix: nix.into() }
  }

  /// The `nix` binary these facts are read against.
  #[must_use]
  pub fn nix(&self) -> &Path {
    &self.nix
  }
}
