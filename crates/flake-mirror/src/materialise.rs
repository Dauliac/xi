//! Writing the mirror somewhere a non-Nix-packaged xi can build it.
//!
//! PRIVATE on purpose, and task 5.3 argues the reason: a separate crate
//! would leave `flake-mirror` a string plus argv, which is shallow, and
//! would hand the caller the ordering obligation "materialise first,
//! then build argv". Here the obligation does not exist, because
//! [`Mirror::prepare`](crate::Mirror::prepare) is the only way to reach
//! this module and it returns something already placed.
//!
//! # When this runs at all
//!
//! Only off the Nix-packaged path: `cargo run` during development, and
//! `cargo install` from crates.io, since this crate is publishable.
//! A packaged xi never gets here - [`crate::packaged_root`] answers
//! first, from a read-only store path.
//!
//! # The key is the content hash, which is what makes staleness
//! unrepresentable
//!
//! A cache usually needs a currency question: is what is on disk still
//! what the program would generate? Here it cannot be asked, because the
//! answer is the path. Changed mirror text hashes differently, so it
//! lands in a different directory, so a present `flake.nix` at
//! `<cache_root>/<hash>/` IS the text that hashes to `<hash>`. Nothing
//! invalidates, nothing expires, and a reader never has to compare.
//!
//! That is deliberately the same shape the measurement in `design.md`
//! found on the packaged path, where Nix's own content addressing
//! supplies it: "adding identical mirror text twice yields the identical
//! store path". This module reproduces that property with a hash
//! instead of a store, so the two homes behave alike and the provenance
//! is the only thing that differs.
//!
//! # What it does NOT reuse, and why that is not a shortcut
//!
//! Task 5.3 says to "reuse `xi_core::dirs::xdg_cache_dir` and the
//! existing `write_atomic`". Neither is reachable: both live in
//! `xi-core`, and this crate may not name an `xi-*` crate - the
//! inversion is the whole reason the mirror was extracted, it is argued
//! in `Cargo.toml` and task 5.6 asserts it. The resolution is recorded
//! at [`crate::Mirror::prepare`] for the first and here for the second.
//!
//! The write below is therefore the same four-step dance
//! `crates/xi-core/src/sources/atomic.rs` performs, re-derived, with two
//! measured divergences rather than a copy:
//!
//! 1. The temp file goes in `cache_root`, NOT beside the target. `write_atomic`
//!    uses `temp_path_for(path)`, a sibling, which here means inside the
//!    content directory - and that directory is a flake nix copies to the store
//!    wholesale. Crash litter beside `flake.nix` would land in the copy and
//!    change its store path. In `cache_root` it cannot, because `cache_root` is
//!    never a flake. So the content directory holds exactly `flake.nix`,
//!    always, which is the state the Lix probe observed on the packaged path.
//! 2. The file is fsynced, the parent directory is NOT. `write_atomic` syncs
//!    both; `xi-develop`'s offline hook syncs neither and argues that a
//!    regenerable cache does not need durability. Both halves of that are right
//!    about different failures. A lost directory entry is harmless - the next
//!    run re-materialises. A TORN file is not, because it is the one lie a
//!    content key cannot catch: the path promises bytes the file does not hold.
//!    So the data is synced before the rename publishes it, and the rename's
//!    own durability is left to the filesystem.

use std::{
  fs,
  io,
  path::{Path, PathBuf},
};

use crate::PrepareError;

/// Infix marking a half-written file this module owns.
///
/// The pid is what keeps two concurrent materialisations from
/// scribbling over each other's temp file. Same reasoning as
/// `xi-core`'s `TEMP_INFIX`, and deliberately the same spelling, so an
/// operator who has seen one recognises the other.
const TEMP_INFIX: &str = ".tmp.";

/// The one file a flake directory needs, and here the only one it has.
const FLAKE_NIX: &str = "flake.nix";

/// Prefix on the content directory's name.
///
/// Cosmetic in the cache, where the directory already sits under a root
/// the caller named, and NOT cosmetic anywhere else: nix names the store
/// path of a copied `path:` flake after the directory's basename, so a
/// bare digest would print as `/nix/store/<hash>-<digest>` in every log
/// line and store path a developer running `cargo run -- ci` reads. That
/// is the only place a human sees this name, so it is the place it is
/// chosen for.
const HOME_PREFIX: &str = "mirror-";

/// Mode for the published `flake.nix`, on unix.
///
/// Read-only, because the path is a promise about the bytes. An
/// in-place edit would make the directory name a lie that nothing can
/// detect, so the edit fails instead. Rename-over still works - that is
/// permission on the directory, not the file - so re-publishing
/// identical text is unaffected.
#[cfg(unix)]
const PUBLISHED_MODE: u32 = 0o444;

/// The directory name `flake_nix` is cached under.
///
/// BLAKE3, hex, whole. Truncating would buy a shorter path and owe a
/// collision argument; the full digest owes nothing. `blake3` is
/// already a workspace dependency (`xi-develop` uses it), so this adds
/// an edge to the manifest and nothing to the build.
///
/// Hex has no path separator and no `..`, which is why the result is
/// joined onto `cache_root` unsanitised. [`HOME_PREFIX`] is a literal,
/// so it cannot reintroduce one.
fn content_key(flake_nix: &str) -> String {
  format!(
    "{HOME_PREFIX}{}",
    blake3::hash(flake_nix.as_bytes()).to_hex()
  )
}

/// Find or write `flake_nix` under `cache_root`, and return the
/// directory holding it.
///
/// Idempotent, and cheap on the second call: a present `flake.nix` at
/// the content path is by construction the text that hashed to it, so
/// the fast path is one `stat` and no write.
///
/// # Concurrency
///
/// Two xi processes materialising the same text is safe and needs no
/// lock. They agree on the directory, `create_dir_all` tolerates the
/// race, their temp files differ by pid, and the rename that publishes
/// is atomic - so the loser overwrites the winner with identical bytes.
/// Two processes materialising DIFFERENT text never meet, because
/// different text is a different directory.
///
/// # Errors
///
/// [`PrepareError::CacheDirectory`] when `cache_root` cannot be made
/// into a directory, [`PrepareError::Write`] for any failure of the
/// write itself.
pub fn place(
  flake_nix: &str,
  cache_root: &Path,
) -> Result<PathBuf, PrepareError> {
  let home = cache_root.join(content_key(flake_nix));
  let target = home.join(FLAKE_NIX);

  // `is_file` and not `exists`: a directory at this path is not a
  // mirror, and treating it as one would hand nix a flake reference it
  // cannot read.
  if target.is_file() {
    return Ok(home);
  }

  fs::create_dir_all(&home).map_err(|source| {
    PrepareError::CacheDirectory {
      path: home.clone(),
      source,
    }
  })?;

  let temp =
    cache_root.join(format!("{FLAKE_NIX}{TEMP_INFIX}{}", std::process::id()));
  // One helper so every early exit sweeps the temp file. Without it an
  // error between create and rename leaves exactly the litter the
  // divergence above exists to keep out of the content directory.
  let written = write_then_publish(&temp, &target, flake_nix);
  if written.is_err() {
    drop(fs::remove_file(&temp));
  }
  written.map_err(|source| {
    PrepareError::Write {
      path: target,
      source,
    }
  })?;

  Ok(home)
}

/// Write `contents` to `temp`, then rename it onto `target`.
fn write_then_publish(
  temp: &Path,
  target: &Path,
  contents: &str,
) -> io::Result<()> {
  use std::io::Write as _;

  // Unlink first, and the reason is pid reuse. The temp name is keyed
  // by pid, the temp file is made read-only below, and a crash between
  // those two points leaves a 0444 file behind. Linux pids wrap, so
  // some later run eventually draws the same number, and `File::create`
  // on a 0444 file is `EACCES` - which would make materialisation fail
  // permanently, with an error naming a path that looks fine. One
  // syscall removes the whole class. A missing file is the normal case,
  // so the result is dropped rather than propagated.
  drop(fs::remove_file(temp));

  let mut file = fs::File::create(temp)?;
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt as _;
    file.set_permissions(fs::Permissions::from_mode(PUBLISHED_MODE))?;
  }

  file.write_all(contents.as_bytes())?;
  // The one sync, and the module docs say which failure it is for: a
  // torn file is the single lie a content-addressed path cannot catch.
  file.sync_all()?;
  drop(file);

  fs::rename(temp, target)
}

#[cfg(test)]
mod tests {
  //! The two facts only reachable from inside a private module.
  //!
  //! Everything else about materialisation is observable through
  //! [`crate::Mirror::prepare`] and is asserted in
  //! `tests/bdd_materialisation.rs`, against a real temporary
  //! directory. These two are about the KEY, which has no public
  //! spelling on purpose: the cache layout is this module's business
  //! and a consumer that depended on it would make it an interface.

  use super::*;

  #[test]
  fn the_same_text_always_names_the_same_directory() {
    assert_eq!(
      content_key("{ }"),
      content_key("{ }"),
      "which is what makes the hash a key rather than a nonce: a second run \
       has to find the first run's directory or the cache never hits"
    );
  }

  #[test]
  fn different_text_names_a_different_directory() {
    assert_ne!(
      content_key("{ }"),
      content_key("{ } # changed"),
      "this is the whole staleness argument - a changed mirror cannot land on \
       top of an old one, so there is no moment at which the directory holds \
       text the program would not generate"
    );
  }

  #[test]
  fn the_key_is_a_single_path_component() {
    let key = content_key("{ }");

    assert!(
      !key.contains('/') && !key.contains('\\') && !key.contains(".."),
      "joined onto a caller-supplied cache root unsanitised, so the absence \
       of a separator is the sanitisation: {key}"
    );
    assert!(
      key
        .strip_prefix(HOME_PREFIX)
        .is_some_and(|digest| digest.chars().all(|c| c.is_ascii_hexdigit())),
      "a literal prefix and then hex, which is the reason the line above \
       holds for every input rather than for the ones tested: {key}"
    );
  }
}
