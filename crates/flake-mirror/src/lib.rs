//! xi's consumer flake: the text, the rewrite, the argv, and the home.
//!
//! `xi ci` and `xi build --all` submit every buildable output of a flake
//! as ONE aggregate derivation, because an aggregate is the only
//! submission shape whose evaluation cost does not grow with the number
//! of outputs. The aggregate is a second flake that wraps the first: an
//! input named `flake`, aimed with `--override-input`, and a
//! `packages.<system>.default` depending on everything the wrapped flake
//! declares. devour-flake is the thing that does this today, from a
//! GitHub reference pinned to a revision in a Rust constant.
//!
//! # Why a crate
//!
//! `openspec/changes/xi-single-build-backend/design.md` records the
//! deletion test that answered this, having first concluded the opposite.
//! Delete the mirror and FIVE things reappear, scattered:
//!
//! 1. the expression's home, today a GitHub URL plus `DEVOUR_FLAKE_REV`
//! 2. the `flake/` rewrite, today `transform_override_inputs`
//! 3. the argv contract: the attribute is `#default`, the input is named
//!    `flake`
//! 4. the taxonomy-to-Nix generation of the category list
//! 5. the policy for where the expression lives on disk
//!
//! One per module here, plus the fifth across [`Mirror::prepare`] and
//! the private `materialise` module behind it.
//!
//! # What it may not name
//!
//! Any `xi-*` crate. The inversion is the point of extracting it:
//! consumers name the mirror and never the reverse. That is a property of
//! `Cargo.toml`, so `Cargo.toml` is where it is argued and task 5.6 is
//! where it is asserted.
//!
//! # What it does not do
//!
//! Run Nix, or know what a build outcome looks like. Every function
//! here is pure except [`Mirror::prepare`], which reads one environment
//! variable, decides between two homes, and writes the mirror into the
//! second one if that is the home that answered.
//!
//! Nor does it decide WHERE that second home is. `prepare` takes a
//! `cache_root`; it does not compute one. Task 5.3 says to compute it
//! with `xi_core::dirs::xdg_cache_dir`, which this crate may not name -
//! see [`Mirror::prepare`] for the resolution, which is the same one
//! `design.md`'s own signature already implies.

use std::{
  error::Error,
  fmt,
  io,
  path::{Path, PathBuf},
};

pub mod generate;
pub mod invocation;
mod materialise;
pub mod overrides;

pub use crate::{
  generate::{Category, Depth},
  invocation::Invocation,
  overrides::Override,
};

/// Where the Nix packaging tells xi it put the mirror.
///
/// Read at RUNTIME first and at compile time second, in that order.
/// `nix/crane.nix` already sets build-time environment for two other
/// facts a Nix-built xi knows and a `cargo build` does not (`XI_REV`,
/// `NIX_CLI_SCHEMA_PATH`), so the compile-time arm is the one the
/// packaged binary uses. The runtime arm exists so a test, or an operator
/// bisecting a mirror change, can aim xi at a different store path
/// without rebuilding it.
pub const PACKAGED_ROOT_ENV: &str = "XI_FLAKE_MIRROR";

/// The directory holding the mirror's `flake.nix`, if something put one
/// there.
///
/// Empty is treated as absent: an unset build-time environment variable
/// and one set to the empty string mean the same thing to everything that
/// sets them, and a `path:` flake reference to the empty path is not a
/// failure anyone can read.
#[must_use]
pub fn packaged_root() -> Option<PathBuf> {
  if let Some(from_env) = std::env::var_os(PACKAGED_ROOT_ENV)
    && !from_env.is_empty()
  {
    return Some(PathBuf::from(from_env));
  }

  option_env!("XI_FLAKE_MIRROR")
    .filter(|baked| !baked.is_empty())
    .map(PathBuf::from)
}

/// Where a prepared mirror came from.
///
/// The two adapters at this crate's one internal seam. The seam is
/// internal rather than published because the caller has nothing to
/// decide: it asks for a mirror and gets one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provenance {
  /// A read-only store path, put there by the Nix packaging.
  ///
  /// MEASURED on Lix 2.95.2 and recorded in `design.md`: this path needs
  /// no lock file, no writable directory and no staleness tracking.
  /// Identical mirror text yields an identical store path, so "is it
  /// current" is answered by Nix's own content addressing and is not a
  /// question this crate can even ask.
  Packaged,
  /// A cache directory this crate wrote, keyed by the content hash of
  /// the text.
  ///
  /// Only reachable off the Nix-packaged path: `cargo run` during
  /// development, and `cargo install` from crates.io, since the crate is
  /// publishable.
  ///
  /// The key is the content hash of the text, so this home has the same
  /// property the measured one does: identical text is the identical
  /// directory, and staleness is not a question that can be asked. See
  /// the private `materialise` module.
  Materialised,
}

/// The consumer flake as text, before it has a home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
  flake_nix: String,
}

impl Default for Mirror {
  fn default() -> Self {
    Self::generated()
  }
}

impl Mirror {
  /// The mirror generated from the taxonomy.
  ///
  /// `design.md` and task 5.2 both spell this entry point
  /// `Mirror::prepare(cache_root)`, as one associated function. It is two
  /// here, and the reason is that the text has to be addressable on its
  /// own: the content hash that keys materialisation is a hash OF it, and
  /// the tests that assert what got generated have nothing to assert
  /// against if generating and placing are one call. So
  /// `Mirror::generated().prepare(root)`, and the extra call is the seam
  /// being visible rather than ceremony.
  #[must_use]
  pub fn generated() -> Self {
    Self {
      flake_nix: generate::consumer_flake(),
    }
  }

  /// The `flake.nix` text, whole.
  #[must_use]
  pub fn flake_nix(&self) -> &str {
    &self.flake_nix
  }

  /// Find or place this mirror, and return a reference a build can be
  /// aimed through.
  ///
  /// `cache_root` is where materialisation writes. It is a PARAMETER
  /// rather than a thing this crate computes, and that is the
  /// resolution of a contradiction in task 5.3.
  ///
  /// 5.3 says to "reuse `xi_core::dirs::xdg_cache_dir` and the existing
  /// `write_atomic`". `xi-core` is an `xi-*` crate and this crate may
  /// not name one: the inversion is the reason the mirror was
  /// extracted, `Cargo.toml` argues it and task 5.6 asserts it. The two
  /// requirements cannot both hold, so they are split by which kind of
  /// thing they are:
  ///
  /// - `xdg_cache_dir` is a POLICY about where xi keeps things. It is not
  ///   reimplemented here, it is inverted: the composition root calls
  ///   `xi_core::dirs::xdg_cache_dir()` and hands the result down. `design.md`
  ///   already spells this signature `Mirror::prepare(cache_root)`, so the
  ///   parameter the inversion needs was in the design before the contradiction
  ///   was noticed. `xi-build-plan` states the same rule from the other side:
  ///   "the composition root hands it to `flake-mirror`".
  /// - `write_atomic` is a MECHANISM, with no policy in it and nothing to
  ///   invert. It is re-derived in the private `materialise` module, with two
  ///   divergences that module measures and argues.
  ///
  /// Reimplementing `xdg_cache_dir` here was the other option and is
  /// worse: two copies of a path policy drift, and the copy that
  /// drifted would be the one no `xi sources` command reads.
  ///
  /// # Errors
  ///
  /// [`PrepareError`] when no packaged mirror is available AND
  /// materialising one failed. A missing packaged mirror on its own is
  /// not an error - it is the development path, and it is expected.
  pub fn prepare(&self, cache_root: &Path) -> Result<MirrorRef, PrepareError> {
    self.prepare_from(packaged_root().as_deref(), cache_root)
  }

  /// [`Mirror::prepare`] with the packaged root supplied rather than
  /// discovered.
  ///
  /// The whole of the resolution, with the one environment read lifted
  /// out, so a test can drive both arms without mutating process
  /// environment and without `serial_test`. Same reason `design.md` gives
  /// for the scheduler accepting its Nix invoker: the last thing in this
  /// area that constructed its own dependency had an unreachable branch
  /// and no test could call it.
  ///
  /// # Errors
  ///
  /// [`PrepareError`] when `packaged` is `None` and the mirror could
  /// not be written under `cache_root`.
  pub fn prepare_from(
    &self,
    packaged: Option<&Path>,
    cache_root: &Path,
  ) -> Result<MirrorRef, PrepareError> {
    if let Some(root) = packaged {
      return Ok(MirrorRef {
        root:       root.to_path_buf(),
        provenance: Provenance::Packaged,
      });
    }

    Ok(MirrorRef {
      root:       materialise::place(&self.flake_nix, cache_root)?,
      provenance: Provenance::Materialised,
    })
  }
}

/// A mirror with a home, ready to aim a build through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorRef {
  root:       PathBuf,
  provenance: Provenance,
}

impl MirrorRef {
  /// The directory holding the mirror's `flake.nix`.
  #[must_use]
  pub fn root(&self) -> &Path {
    &self.root
  }

  /// Which of the two homes this one is.
  #[must_use]
  pub const fn provenance(&self) -> Provenance {
    self.provenance
  }

  /// The flake reference nix resolves this mirror through.
  ///
  /// `path:` rather than a bare path, because a bare store path is a
  /// directory nix would try to read as a git work tree. The warning nix
  /// prints on every invocation from a read-only root names it this way
  /// too - `not writing modified lock file of flake 'path:/nix/store/…'`
  /// - which is the line task 5.5 filters.
  ///
  /// Lossy for a root whose bytes are not UTF-8. Both real roots are a
  /// store path or an XDG cache directory, so this has no measured case.
  #[must_use]
  pub fn flake_ref(&self) -> String {
    format!("path:{}", self.root.display())
  }

  /// The argv aiming one `nix build` at `target` through this mirror.
  ///
  /// `overrides` name inputs of `target`; they are namespaced under the
  /// mirror's own input on the way out. See [`crate::invocation`] for
  /// what this deliberately does not emit.
  #[must_use]
  pub fn invocation(&self, target: &str, overrides: &[Override]) -> Invocation {
    Invocation::new(&self.flake_ref(), target, overrides)
  }
}

/// Why a mirror could not be placed.
///
/// Only reachable off the Nix-packaged path. A packaged xi resolves to
/// a read-only store path and cannot fail here, which is the measured
/// claim in `design.md`: on that path there is no lock to write, no
/// writable directory and no staleness, so there is nothing to fail.
///
/// Two variants, because the two are differently actionable. A cache
/// root that cannot be made into a directory is a configuration fact an
/// operator can fix: `$XDG_CACHE_HOME` naming a file, a read-only home,
/// a cache root inherited from another user. A write that fails once
/// the directory exists is the disk - full, quota'd, or gone.
///
/// Not `Clone` and not `PartialEq`, unlike the placeholder it replaces,
/// because it carries [`io::Error`], which is neither. Keeping those
/// derives would have meant storing a rendered message instead of the
/// cause, and `Error::source` is worth more to whoever reports this
/// than equality is to whoever tests it.
#[derive(Debug)]
pub enum PrepareError {
  /// `cache_root`, or the content directory under it, is not a
  /// directory and could not be made one.
  CacheDirectory {
    /// The content directory that could not be created.
    path:   PathBuf,
    /// What the filesystem said.
    source: io::Error,
  },
  /// The content directory exists; writing `flake.nix` into it failed.
  Write {
    /// The `flake.nix` that was being published.
    path:   PathBuf,
    /// What the filesystem said.
    source: io::Error,
  },
}

impl fmt::Display for PrepareError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::CacheDirectory { ref path, .. } => {
        write!(
          f,
          "no packaged mirror in ${PACKAGED_ROOT_ENV}, and the cache \
           directory {} it would have been materialised into cannot be created",
          path.display()
        )
      },
      Self::Write { ref path, .. } => {
        write!(
          f,
          "cannot write the materialised mirror to {}",
          path.display()
        )
      },
    }
  }
}

impl Error for PrepareError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match *self {
      Self::CacheDirectory { ref source, .. }
      | Self::Write { ref source, .. } => Some(source),
    }
  }
}
