//! The `StorePath` recipe, keyed without running Nix.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::path::Path;

use nix_facts::{StorePath, Validity};

/// A store path shaped like the ones in this tree.
const HELLO: &str = "/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-hello-1.0";

/// The hash the shaped literals here share where only one axis varies.
const HASH: &str = "7mr4hs0kwfzgrvzha2kl1fnccpfcg20d";

/// A second one, differing in both hash and name.
const GOODBYE: &str = "/nix/store/wlpcwrjlq0f1rmvqz9k3dzgx5n7hvbcs-goodbye-2.0";

/// A well-formed store path that the Nix store does not hold.
///
/// An all-zero hash, which is in Nix's alphabet and therefore parses,
/// against a name no derivation produces. The PRESENT case has no
/// portable literal - every path that really exists here is named by one
/// of this machine's own store hashes - so the filesystem is consulted
/// for the absent case only, which is the half that can serve a stale
/// answer.
const COLLECTED: &str =
  "/nix/store/00000000000000000000000000000000-xi-nix-facts-absent";

/// GIVEN two different store paths
/// WHEN each is keyed
/// THEN the keys differ
#[test]
fn two_store_paths_are_two_keys() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();
  let goodbye = StorePath::parse(GOODBYE).unwrap();

  // THEN
  assert_ne!(
    hello.key(),
    goodbye.key(),
    "two paths are two subjects, so they cannot share one key"
  );
}

/// GIVEN a well-formed store path that the Nix store does not hold
/// WHEN its validity is read against the real filesystem
/// THEN it does not validate
///
/// The predicate design.md section 2 gives this recipe in place of an
/// expiry. A store path's content cannot change, so there is nothing for
/// time to invalidate - but the path itself can be collected out from
/// under a stored answer, and an answer about a path that is gone has to
/// be a cold MISS rather than a fast serve.
#[test]
fn a_path_that_is_not_there_does_not_validate() {
  // GIVEN
  let collected = StorePath::parse(COLLECTED).unwrap();

  // WHEN
  let validity = collected.validity(Path::exists);

  // THEN
  assert_eq!(
    validity,
    Validity::GarbageCollected,
    "a path that is gone must be a miss and never a serve"
  );
}

/// GIVEN the symlink `nix build` leaves in a worktree, and its target
/// WHEN each is read as a store path
/// THEN the target is accepted and the symlink is refused
///
/// This is the failure this recipe has to be closed against, and it is
/// not hypothetical: `./result` is lying around in every xi worktree,
/// it is spelled as an absolute path by anything that resolves it, and
/// it POINTS at a store path. Accepted here it would key a fact that
/// never expires - this recipe's whole premise - about a name whose
/// target moves on every `nix build`. The existence predicate could not
/// save it either: the symlink still exists after it is repointed, so
/// every read would validate and serve the previous build's answer
/// forever.
///
/// WHAT THIS SCENARIO IS NOT, measured rather than assumed: it is not
/// the guard on the store-directory rule, and it cannot be made into
/// one. Mutation testing of this file could not get it to fail under
/// ANY single-rule removal in `parse_in`, nor under the removal of the
/// directory and subpath rules together. A path outside the store is
/// over-determined - with the directory rules gone, the leading
/// directory inflates the candidate hash past 32 characters and the
/// hash rule refuses it instead. The scenario that DOES isolate the
/// directory rule is `a_bare_basename_is_not_a_store_path`, which is
/// the only one that goes red when that rule alone is deleted.
///
/// It is kept because the hazard is real and specific to this tree and
/// a reader meeting `./result` should find it stated, and because the
/// second assertion keeps the pair from being satisfiable by a `parse`
/// that refuses everything. Its first assertion carries no guarding
/// power of its own, and claiming otherwise is what the earlier
/// revision did: it read "this is the failure this recipe has to be
/// closed against" over the literal `/home/someone/xi/result`, which
/// was refused for containing no `-` at all.
#[test]
fn a_build_result_symlink_is_not_a_store_path() {
  // GIVEN a worktree symlink whose own name is store-shaped, so that
  // nothing but its directory distinguishes it from its target.
  let link = format!("/home/someone/xi/{HASH}-hello-1.0");

  // THEN
  assert!(
    StorePath::parse(&link).is_err(),
    "a mutable name must not take a key that never expires"
  );
  assert!(
    StorePath::parse(HELLO).is_ok(),
    "the target IS content-addressed, so it is the one that may be keyed"
  );
}

/// GIVEN a path to something inside a store path
/// WHEN it is read as a store path
/// THEN it is refused
///
/// The realpath of a `nix` binary is exactly this shape, so a consumer
/// WILL hand one in - `Installation` holds one today. Refusing it rather
/// than truncating it to its store path is the choice, and truncating is
/// the bug: `bin/nix` and `bin/nix-store` under one store path would
/// collapse onto one key and answer each other's questions. A consumer
/// that wants a fact about the store path says so by naming the store
/// path.
#[test]
fn a_path_inside_a_store_path_is_not_a_store_path() {
  // GIVEN
  let binary = format!("{HELLO}/bin/hello");

  // THEN
  assert!(
    StorePath::parse(&binary).is_err(),
    "a subpath is not the unit the Nix store collects, so it is not the unit \
     this recipe keys"
  );
}

/// GIVEN a store path's basename on its own, with no directory
/// WHEN it is read as a store path
/// THEN it is refused
///
/// The only input the store-directory rule refuses BY ITSELF, which is
/// why it is here. Every other refused literal in this file is absolute
/// and so contains a `/`, meaning the subpath rule would catch it even
/// with the directory check gone - so without this scenario, deleting
/// that check leaves the suite green. Mutation testing of this file
/// found that: removing the prefix check killed only the message
/// scenario.
///
/// It matters because this is the spelling a caller gets from
/// `file_name()` or from `nix path-info` output read loosely, and a
/// relative name resolves against the process's working directory - so
/// accepted, it would key a never-expiring fact to a path whose meaning
/// depends on where xi happened to be invoked.
#[test]
fn a_bare_basename_is_not_a_store_path() {
  // GIVEN
  let basename = format!("{HASH}-hello-1.0");

  // THEN
  assert!(
    StorePath::parse(&basename).is_err(),
    "a name with no store directory is not a path in the store"
  );
}

/// GIVEN a store-shaped path whose hash is the wrong length
/// WHEN it is read as a store path
/// THEN it is refused
///
/// The truncated hash in `tests/bdd_installation.rs`'s `LIX` literal is
/// this case, which is why it is spelled out here: a hash that is not 32
/// characters was not produced by Nix's encoding, so the path it sits in
/// is not content-addressed and the "immutable for all time" premise
/// does not hold for it.
#[test]
fn a_hash_of_the_wrong_length_is_not_a_store_path() {
  // GIVEN
  let truncated = "/nix/store/wlpcwrjl-lix-2.95.2";

  // THEN
  assert!(
    StorePath::parse(truncated).is_err(),
    "32 characters is the length of a Nix hash, so a shorter one is not a Nix \
     hash"
  );
}

/// GIVEN a store-shaped path whose hash uses a letter Nix never emits
/// WHEN it is read as a store path
/// THEN it is refused
///
/// Nix's base-32 alphabet omits `e`, `o`, `u` and `t`. The literal below
/// is [`HELLO`]'s own hash with its last character changed to `e`, so it
/// has the right length and one wrong character - which is what makes
/// this scenario the alphabet rule's and not the length rule's.
#[test]
fn a_hash_outside_nix_base32_is_not_a_store_path() {
  // GIVEN
  let outside = "/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20e-hello-1.0";

  // THEN
  assert!(
    StorePath::parse(outside).is_err(),
    "e, o, u and t are not in Nix's alphabet, so this is not a Nix hash"
  );
}

/// GIVEN a store-shaped path carrying a hash and no name
/// WHEN it is read as a store path
/// THEN it is refused
///
/// Both spellings, because they fail in different places: with no `-`
/// there is nothing to split on, and with a trailing `-` there is a
/// split whose second half is empty. A store path always carries a
/// derivation name, and a key built without one would be a key for the
/// hash rather than for the path.
#[test]
fn a_store_path_with_no_name_is_not_a_store_path() {
  // GIVEN
  let bare = "/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d";
  let dangling = "/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-";

  // THEN
  assert!(
    StorePath::parse(bare).is_err(),
    "a hash on its own is not a store path"
  );
  assert!(
    StorePath::parse(dangling).is_err(),
    "an empty name is not a name"
  );
}

/// GIVEN a path that is not under the Nix store at all
/// WHEN it is read as a store path
/// THEN it is refused, and the message says which path and why
///
/// The message is asserted because it is the only thing a consumer that
/// mis-keyed a fact will have to go on, and because this error is the
/// one a reader meets while wiring a new question up. It names the path
/// rather than only the rule, since "not a store path" without the path
/// is a sentence an operator cannot act on.
#[test]
fn the_refusal_names_the_path_and_the_reason() {
  // GIVEN
  let elsewhere = "/usr/bin/hello";

  // WHEN
  let refused = StorePath::parse(elsewhere).unwrap_err().to_string();

  // THEN
  assert!(
    refused.contains(elsewhere),
    "the message must name the path it refused, got: {refused}"
  );
  assert!(
    refused.contains("/nix/store/"),
    "the message must say what it wanted instead, got: {refused}"
  );
}

/// GIVEN one store path, read twice
/// WHEN each reading is keyed
/// THEN the keys are equal
///
/// The other half of the key property, and the half that makes the
/// recipe worth having rather than merely safe: a key that moved when
/// nothing moved would leave every tier cold forever and the fact store
/// would be pure cost.
#[test]
fn one_store_path_is_one_key() {
  // GIVEN
  let once = StorePath::parse(HELLO).unwrap();
  let again = StorePath::parse(HELLO).unwrap();

  // THEN
  assert_eq!(
    once.key(),
    again.key(),
    "identical paths must key identically, or no tier can ever hit"
  );
}

/// GIVEN a store path
/// WHEN it is keyed
/// THEN the key is the path, character for character
///
/// Asserted against the literal, not against a second computation, and
/// it pins the word design.md section 2 uses for this recipe's cost:
/// FREE. A digest would also be correct and would also be a cost -
/// every other recipe pays one because its subject's identity is not
/// already content-addressed, and this one's is.
#[test]
fn the_key_is_the_path_verbatim() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();

  // THEN
  assert_eq!(
    hello.key().as_str(),
    HELLO,
    "the store path IS the recipe output, so nothing may transform it"
  );
}

/// GIVEN two store paths that share a hash and differ in name
/// WHEN each is keyed
/// THEN the keys differ
///
/// The guard against keying on the hash alone, which is the tidying
/// anyone who notices that the hash is the content address will reach
/// for. Two names under one hash would then answer each other's
/// questions, and the existence predicate would not notice, because both
/// names would be present or absent together.
#[test]
fn the_name_reaches_the_key_and_not_only_the_hash() {
  // GIVEN
  let hash = "7mr4hs0kwfzgrvzha2kl1fnccpfcg20d";
  let hello = StorePath::parse(format!("/nix/store/{hash}-hello-1.0")).unwrap();
  let goodbye =
    StorePath::parse(format!("/nix/store/{hash}-goodbye-1.0")).unwrap();

  // THEN
  assert_ne!(
    hello.key(),
    goodbye.key(),
    "the key is the whole path, so the name has to reach it"
  );
}

/// GIVEN a store path whose subject is present
/// WHEN its validity is read
/// THEN it validates
///
/// The other half of the predicate. A reading that answered
/// [`Validity::GarbageCollected`] for everything would be safe and
/// useless, so this is the scenario that stops the predicate from being
/// closed by refusing to serve.
///
/// The observation is handed in rather than taken from the filesystem,
/// for the reason [`COLLECTED`] records: no literal that really exists
/// is portable off this machine.
#[test]
fn a_path_that_is_there_validates() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();

  // WHEN
  let validity = hello.validity(|_| true);

  // THEN
  assert_eq!(
    validity,
    Validity::Valid,
    "a path that is present must be servable, or the tier is pure cost"
  );
}

/// GIVEN a store path
/// WHEN its validity is read
/// THEN the recipe, not the caller, decides which path is looked for
///
/// The content of the predicate, and the reason it takes a closure
/// rather than a `bool`. A caller handed the choice of what to look for
/// gets it wrong in a way nothing downstream can see - and
/// `Recipe::Derivation` is where that becomes concrete, since its
/// predicate is the existence of the OUTPUT path while the thing the
/// caller holds is the `.drv`. Here the two coincide, which is exactly
/// why the rule has to be asserted here: this is the recipe where
/// getting it wrong is invisible.
#[test]
fn the_recipe_chooses_the_path_that_is_looked_for() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();
  let mut looked_for = None;

  // WHEN
  let validity = hello.validity(|path| {
    looked_for = Some(path.to_path_buf());
    true
  });

  // THEN
  assert_eq!(
    looked_for.as_deref(),
    Some(Path::new(HELLO)),
    "the observer must be handed the recipe's own path"
  );
  assert_eq!(validity, Validity::Valid);
}

/// GIVEN a store that `NIX_STORE_DIR` has moved
/// WHEN a complete path in that store is read
/// THEN it parses, and the same path is refused against the default
///
/// The store directory is TAKEN and not hardcoded, and this scenario
/// holds that open. `crates/xi-debug/src/resolve.rs:45-51` already
/// decided it for the same reason and pins it with
/// `a_relocated_store_still_resolves_a_complete_path`: `NIX_STORE_DIR`
/// moves the store, and a constant prefix refuses every real path on a
/// host that has moved it - so this recipe, and the disk tier bead
/// `xi-watm.3.1` builds on it, would be DEAD on such a host rather than
/// merely slow. That is the one failure a latency-only tier order is not
/// allowed to have.
///
/// It is a parameter rather than a variable this crate reads, because
/// reading one is IO. That is [`nix_facts::Env`]'s argument and not a
/// new one.
#[test]
fn a_relocated_store_keys_its_own_paths() {
  // GIVEN
  let moved = "/data/nix/store";
  let relocated = format!("{moved}/{HASH}-hello-1.0");

  // WHEN
  let parsed = StorePath::parse_in(moved, &relocated).unwrap();

  // THEN
  assert_eq!(
    parsed.key().as_str(),
    relocated,
    "a relocated store's path is still the whole recipe output"
  );

  // AND the control, so this cannot pass by accepting everything: the
  // same path is not a store path in a session whose store is the
  // default one.
  assert!(
    StorePath::parse(&relocated).is_err(),
    "a path from another store must not key as one from this store"
  );
}

/// GIVEN a store directory written with a trailing separator
/// WHEN a path in that store is read
/// THEN it parses, and keys identically to the same path without it
///
/// The hazard the new parameter introduces, closed where it is
/// introduced. `/data/nix/store/` and `/data/nix/store` name one
/// directory, so they must not disagree about whether a path is in it -
/// and the failure of the unforgiving reading is not a wrong key but a
/// TOTAL refusal, every path in the store rejected because the join
/// produced `store//path`. A caller that assembled the directory from
/// config rather than typing it is the one who hits that.
///
/// Keying identically is the half worth asserting: the key is the path
/// as the caller spelled it, so the store directory must reach the
/// comparison and never the output.
#[test]
fn a_store_directory_with_a_trailing_separator_names_the_same_store() {
  // GIVEN
  let path = format!("/data/nix/store/{HASH}-hello-1.0");

  // WHEN
  let slashed = StorePath::parse_in("/data/nix/store/", &path).unwrap();
  let bare = StorePath::parse_in("/data/nix/store", &path).unwrap();

  // THEN
  assert_eq!(
    slashed.key(),
    bare.key(),
    "one directory spelled two ways is still one store"
  );
  assert_eq!(
    slashed.key().as_str(),
    path,
    "the store directory decides membership, not the key"
  );
}
