//! What the materialised arm actually puts on disk.
//!
//! `bdd_prepare_seam.rs` pins the SHAPE of the two homes; this file is
//! about the one that writes. It runs against a real temporary
//! directory, which is why `tempfile` is this crate's only
//! dev-dependency and why it only arrived with task 5.3.
//!
//! # The property every scenario here is circling
//!
//! The directory name is the content hash of the text inside it, so a
//! present `flake.nix` at that path IS the text the program would
//! generate. That removes currency as a question, which is the same
//! thing `design.md` MEASURED on the packaged path - "adding identical
//! mirror text twice yields the identical store path" - reproduced with
//! a hash where no store is available.
//!
//! Two consequences get asserted below because they are the ones that
//! would break first if the key stopped being a content hash: the
//! second run does not write, and a changed mirror cannot land on top
//! of an old one.
//!
//! # Still no Nix
//!
//! Nothing here evaluates the flake. The end-to-end probe that does -
//! against a real store, a real `nix build` and a fixture flake
//! declaring every category - is recorded in the module docs of
//! `bdd_consumer_flake_text.rs`, to be re-run when `mirror.nix` changes.
//! What this file can check without a store is that nix would be handed
//! a directory of exactly the right shape: one file, named `flake.nix`,
//! holding the generated text and nothing beside it.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::fs;

use flake_mirror::{Mirror, PrepareError};

/// Materialise into a fresh temporary cache root.
///
/// Returns the guard too: dropping it removes the tree, and a scenario
/// that let it drop early would be asserting against a deleted
/// directory.
fn materialised() -> (tempfile::TempDir, flake_mirror::MirrorRef) {
  let cache = tempfile::tempdir().expect("a temporary cache root");
  let prepared = Mirror::generated()
    .prepare_from(None, cache.path())
    .expect("materialising into a writable cache root");

  (cache, prepared)
}

#[test]
fn the_content_directory_holds_exactly_one_file_and_it_is_flake_nix() {
  let (_cache, prepared) = materialised();

  let entries: Vec<String> = fs::read_dir(prepared.root())
    .expect("the content directory exists")
    .map(|entry| {
      entry
        .expect("a readable entry")
        .file_name()
        .to_string_lossy()
        .into_owned()
    })
    .collect();

  assert_eq!(
    entries,
    vec!["flake.nix".to_owned()],
    "nix copies a `path:` flake to the store WHOLESALE, so anything else in \
     here changes the store path of the aggregate. That is why the temp file \
     is written in the cache root and renamed in, rather than beside its \
     target the way `xi-core`'s `write_atomic` would have put it - and it is \
     the same state the Lix probe observed on the packaged path, where the \
     mirror directory still held only `flake.nix` after a build"
  );
}

#[test]
fn the_file_on_disk_is_byte_identical_to_the_generated_text() {
  let (_cache, prepared) = materialised();

  assert_eq!(
    fs::read_to_string(prepared.root().join("flake.nix"))
      .expect("the published flake.nix"),
    Mirror::generated().flake_nix(),
    "the directory name is a hash of this text, so any difference between the \
     two makes the path a promise the file does not keep - the one lie a \
     content-addressed cache cannot detect for itself"
  );
}

#[test]
fn the_flake_ref_aims_nix_at_the_content_directory() {
  let (_cache, prepared) = materialised();

  assert_eq!(
    prepared.flake_ref(),
    format!("path:{}", prepared.root().display()),
    "`path:` and not a bare directory, same as the packaged arm, because a \
     bare path is a directory nix would try to read as a git work tree"
  );
}

#[test]
fn a_second_run_finds_the_first_run_s_directory_and_does_not_write() {
  let cache = tempfile::tempdir().expect("a temporary cache root");
  let mirror = Mirror::generated();

  let once = mirror
    .prepare_from(None, cache.path())
    .expect("the first materialisation");
  let published = once.root().join("flake.nix");

  // Make the path a lie on purpose. If the second run rewrites, the
  // sentinel is gone; if it trusts the hash, the sentinel survives.
  // Nothing in production does this - that is the point: the only way
  // to observe "did it write" is to put something there that a write
  // would destroy. Unlink and replace rather than edit in place,
  // because the published file is read-only and making it writable
  // again would leave it world-writable on unix.
  fs::remove_file(&published).expect("unlink the published text");
  fs::write(&published, "# sentinel").expect("a sentinel in its place");

  let twice = mirror
    .prepare_from(None, cache.path())
    .expect("the second materialisation");

  assert_eq!(
    twice.root(),
    once.root(),
    "the same text is the same directory, which is what makes the cache hit \
     at all"
  );
  assert_eq!(
    fs::read_to_string(&published).expect("the published flake.nix"),
    "# sentinel",
    "and the second run did not write: a present `flake.nix` at a \
     content-addressed path IS the text that hashes to it, so the fast path \
     is one `stat` and no bytes. The read-only mode on the published file is \
     what keeps this trust from being misplaced - defeating it took an \
     unlink, which is as deliberate as this scenario had to be"
  );
}

#[test]
fn the_published_file_refuses_an_in_place_edit() {
  let (_cache, prepared) = materialised();

  assert!(
    fs::metadata(prepared.root().join("flake.nix"))
      .expect("the published flake.nix")
      .permissions()
      .readonly(),
    "the path is a promise about the bytes, so the bytes are not editable: an \
     edit would make the directory name a lie that nothing can detect. \
     Re-publishing identical text still works - `rename` needs permission on \
     the directory, not on the file it replaces"
  );
}

#[test]
fn a_read_only_temp_file_left_by_a_crash_does_not_wedge_materialisation() {
  let cache = tempfile::tempdir().expect("a temporary cache root");

  // Exactly the file a crashed run of THIS process would have left: the
  // temp name is keyed by pid, and the temp file is made read-only
  // before the bytes go in. Linux pids wrap, so "a later run draws the
  // same number" is not hypothetical - and `File::create` on a 0444
  // file is `EACCES`, which would wedge materialisation permanently
  // while naming a path that looks perfectly fine.
  let litter = cache
    .path()
    .join(format!("flake.nix.tmp.{}", std::process::id()));
  fs::write(&litter, "# half a mirror").expect("plant the litter");
  let mut perms = fs::metadata(&litter)
    .expect("the planted litter")
    .permissions();
  perms.set_readonly(true);
  fs::set_permissions(&litter, perms).expect("make it read-only like a crash");

  let prepared = Mirror::generated()
    .prepare_from(None, cache.path())
    .expect("a leftover temp file is litter, not a wedge");

  assert!(
    !litter.exists(),
    "and this is also what keeps the scenario honest. The temp name is a \
     private detail, guessed here; if it ever drifts, the write below takes a \
     different path, succeeds, and leaves this file sitting where it was - so \
     the assertion fires instead of the test going quietly green against \
     nothing: {}",
    litter.display()
  );
  assert_eq!(
    fs::read_to_string(prepared.root().join("flake.nix"))
      .expect("the published flake.nix"),
    Mirror::generated().flake_nix(),
    "the mirror published is the mirror generated, and not the half of one \
     the crash left behind"
  );
}

#[test]
fn an_unusable_cache_root_is_reported_rather_than_panicked() {
  let cache = tempfile::tempdir().expect("a temporary cache root");
  let not_a_directory = cache.path().join("not-a-directory");
  fs::write(&not_a_directory, "").expect("a file where a directory is wanted");

  let refused = Mirror::generated()
    .prepare_from(None, &not_a_directory)
    .expect_err("a file cannot hold a content directory");

  match refused {
    PrepareError::CacheDirectory { ref path, .. } => {
      assert!(
        path.starts_with(&not_a_directory),
        "the error names the directory it could not create, because that is \
         derived from the caller's cache root and the caller cannot recover \
         it: {}",
        path.display()
      );
    },
    PrepareError::Write { ref path, .. } => {
      panic!(
        "the directory never got made, so nothing was written: {}",
        path.display()
      );
    },
  }

  assert!(
    std::error::Error::source(&refused).is_some(),
    "and it carries the filesystem's own answer. `ENOTDIR` versus `EACCES` \
     versus `ENOSPC` is the whole of what an operator needs and none of what \
     this crate can work out: {refused}"
  );
  assert!(
    refused.to_string().contains("XI_FLAKE_MIRROR"),
    "the message names the packaged alternative, because an operator who hits \
     this on a packaged xi has a mirror and a broken hand-off, not a broken \
     cache: {refused}"
  );
}
