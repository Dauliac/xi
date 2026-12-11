//! Where the expression lives, which is the fifth thing on the deletion
//! test's list and now the only one with both halves.
//!
//! Two homes, one interface. The Nix packaging puts the mirror in a
//! read-only store path and tells xi where; off that path - `cargo run`
//! in development, `cargo install` from crates.io - no store path
//! exists and the text is written under a cache root, keyed by its
//! content hash.
//!
//! `design.md` argues at length that this is an INTERNAL seam rather
//! than a second crate: splitting it out would leave `flake-mirror` a
//! string plus argv, which is shallow, and would hand the caller the
//! ordering obligation "materialise first, then build argv". So the
//! interface is [`Mirror::prepare`] and the implementation hides which
//! home answered.
//!
//! # What this file is for, now that both arms are filled
//!
//! The SHAPE of the seam, not the writing. These scenarios pin that
//! both arms produce the same kind of answer, that nothing above
//! `prepare` can tell them apart except by asking
//! [`MirrorRef::provenance`], and that the packaged arm consults no
//! cache at all. What the materialised arm actually puts on disk is
//! `bdd_materialisation.rs`.
//!
//! An earlier revision of this file asserted that the materialised arm
//! returned an error naming task 5.3. It did; 5.3 is this change, and
//! the scenario that outlived the placeholder is the one below that
//! drives the arm for real.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

use flake_mirror::{Mirror, Provenance};

/// A root shaped like what the Nix packaging supplies.
const PACKAGED: &str = "/nix/store/00000000000000000000000000000000-mirror";

/// A cache root shaped like what `xi_core::dirs::xdg_cache_dir` yields.
///
/// Deliberately a path that does not exist and could not be written. It
/// is only ever passed alongside a packaged root, so a scenario that
/// starts failing here is a scenario where the packaged arm started
/// touching the cache - which is the thing the first assertion below
/// exists to catch.
const UNWRITABLE_CACHE: &str = "/home/someone/.cache/xi/flake-mirror";

#[test]
fn a_packaged_root_prepares_without_the_cache_being_consulted() {
  let prepared = Mirror::generated()
    .prepare_from(Some(Path::new(PACKAGED)), Path::new(UNWRITABLE_CACHE))
    .expect("the packaged arm must not need a usable cache root");

  assert_eq!(prepared.root(), Path::new(PACKAGED));
  assert_eq!(prepared.provenance(), Provenance::Packaged);
  assert!(
    !prepared.flake_ref().contains(UNWRITABLE_CACHE),
    "MEASURED in `design.md`: on the packaged path there is nothing to manage \
     - no lock to write, no writable directory, and staleness not even \
     representable, because identical text yields an identical store path"
  );
}

#[test]
fn without_a_packaged_root_the_mirror_is_materialised_under_the_cache_root() {
  let cache = tempfile::tempdir().expect("a temporary cache root");
  let prepared = Mirror::generated()
    .prepare_from(None, cache.path())
    .expect("materialising into a writable cache root");

  assert_eq!(prepared.provenance(), Provenance::Materialised);
  assert!(
    prepared.root().starts_with(cache.path()),
    "the root the caller supplied is the root it lands under, because the \
     caller is the only thing that knows where xi keeps its cache: {}",
    prepared.root().display()
  );
  assert_ne!(
    prepared.root(),
    cache.path(),
    "and not the cache root ITSELF - a flake directory holds only its own \
     `flake.nix`, and the cache root is shared with every other mirror text \
     xi has ever generated"
  );
}

#[test]
fn nothing_above_prepare_can_tell_the_two_homes_apart_except_by_asking() {
  let cache = tempfile::tempdir().expect("a temporary cache root");
  let mirror = Mirror::generated();

  let packaged = mirror
    .prepare_from(Some(Path::new(PACKAGED)), cache.path())
    .expect("the packaged arm");
  let materialised = mirror
    .prepare_from(None, cache.path())
    .expect("the materialised arm");

  assert!(
    packaged.flake_ref().starts_with("path:")
      && materialised.flake_ref().starts_with("path:"),
    "one interface: both arms hand back something nix resolves the same way, \
     which is what lets the caller skip the ordering obligation a separate \
     crate would have imposed"
  );
  assert_ne!(
    packaged.provenance(),
    materialised.provenance(),
    "[`MirrorRef::provenance`] is the ONLY thing that distinguishes them, and \
     it exists for diagnostics - `xi doctor` saying which mirror is in play - \
     not for the caller to branch on"
  );
}

#[test]
fn preparing_twice_from_the_same_packaged_root_gives_the_same_reference() {
  let mirror = Mirror::generated();
  let once = mirror
    .prepare_from(Some(Path::new(PACKAGED)), Path::new(UNWRITABLE_CACHE))
    .expect("the packaged arm");
  let twice = mirror
    .prepare_from(Some(Path::new(PACKAGED)), Path::new(UNWRITABLE_CACHE))
    .expect("the packaged arm, again");

  assert_eq!(
    once, twice,
    "preparation is a resolution, not an effect; the moment it stops being \
     idempotent something started writing"
  );
}

#[test]
fn the_text_is_addressable_before_it_has_a_home() {
  let mirror = Mirror::generated();

  assert!(
    mirror.flake_nix().starts_with('{'),
    "a flake, and readable as one before anything has been placed. Task 5.2 \
     spells the entry point `Mirror::prepare(cache_root)`, one associated \
     function; it is two here precisely so that this is true - the content \
     hash that keys materialisation is a hash OF this text, and a test of \
     what got generated has nothing to read if generating and placing are one \
     call"
  );
  assert_eq!(
    mirror,
    Mirror::default(),
    "and generating it twice generates the same thing, which is what makes \
     the content hash a key rather than a nonce"
  );
}
