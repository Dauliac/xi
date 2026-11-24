//! The `StorePath` recipe, keyed without running Nix.
//!
//! # What the scenario count here means, and what it does not
//!
//! 22 scenarios. MEASURED over a named 26-mutant sweep on bead
//! `xi-b86z`: **13 red ALONE** under at least one of those mutants,
//! **7 red only in company** with a sibling they do not subsume, and
//! **2 were not killed by any mutant in the sweep** and carry a
//! SUBSUMED note naming the stronger sibling
//! ([`two_store_paths_are_two_keys`] and [`one_store_path_is_one_key`]).
//!
//! "Red alone" is a property of the pair (suite, mutant set) and NOT of
//! the suite, which is why the number is given with the sweep rather
//! than on its own. Three rounds have now reported three different
//! tallies for this file - 18 / 11 / 5 / 2 from the porting agent,
//! 13 / 3 / 2 from an adversarial sweep over the same 18 scenarios, and
//! 13 / 7 / 2 here over 22 - and the numbers do not contradict each
//! other, because no two of the three ran the same mutants. Anyone
//! quoting one of them should say which sweep it came from.
//!
//! The 26 mutants: the two accessor mutants; `strip_prefix('/')`
//! relaxed to `trim_start_matches('/')`; the same relaxation on the
//! subpath check; `!= HASH_LEN` relaxed to `< HASH_LEN`; the
//! absoluteness check moved after the trim; `split_once('-')` replaced
//! by `unwrap_or((rest, ""))`; `canonicalize` added to the store
//! directory and the path; the `NOT_UTF8` refusal replaced by lossy
//! acceptance; `INSIDE_A_STORE_PATH`, `NO_NAME` and `HASH` each blanked
//! to the empty string; each of the absoluteness, store-directory,
//! subpath, empty-name, alphabet, length and trim rules deleted in
//! turn; the store directory hardcoded to `STORE_DIR` in place of the
//! parameter; each of the three `validity` arms rewritten to another
//! verdict; the observer handed `STORE_DIR` instead of the recipe's
//! path; and the key computed from the hash alone, and upper-cased.
//! TWO SURVIVED, both deliberately - the subpath relaxation and the
//! `split_once` replacement - and `StorePath::parse_in` carries the
//! measurement and the reason beside each.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  env,
  ffi::OsStr,
  fs,
  io,
  os::unix::{ffi::OsStrExt, fs::symlink},
  path::Path,
};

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
///
/// SUBSUMED, and kept deliberately - bead `xi-3nfe` counted it among
/// four scenarios that cannot fail alone, and this is the note that
/// stops the count being read off `cargo nextest`. Any implementation
/// that satisfies [`the_key_is_the_path_verbatim`] satisfies this, so
/// no mutant reds here without redding that one first. It stays as the
/// BDD statement of the headline property, in the voice of the sentence
/// design.md section 2 uses, which is what a reader opening this file
/// is looking for.
///
/// The one of the four that was NOT merely redundant has been removed:
/// `a_build_result_symlink_is_not_a_store_path`, whose doc claimed to
/// guard the store-directory rule and did not. A redundant scenario
/// overstates a count; a misdescribed one sends the next reader to the
/// wrong place.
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
///
/// The observer is [`Path::try_exists`] and no longer `Path::exists`,
/// which is bead `xi-w8yv`'s change: the two DISAGREE where it matters.
/// On this machine a file inside a directory `chmod`'d `000` answers
/// `exists() == false` while `try_exists()` answers
/// `Err(PermissionDenied)`, so under the old observer this scenario's
/// verdict was reachable by a path that was still there.
/// `try_exists` answers `Ok(false)` here, because nothing denies a look
/// at `/nix/store`.
#[test]
fn a_path_that_is_not_there_does_not_validate() {
  // GIVEN
  let collected = StorePath::parse(COLLECTED).unwrap();

  // WHEN
  let validity = collected.validity(Path::try_exists);

  // THEN
  assert_eq!(
    validity,
    Validity::GarbageCollected,
    "a path that is gone must be a miss and never a serve"
  );
}

/// GIVEN a store path whose existence cannot be observed
/// WHEN its validity is read
/// THEN the fact is not judged, so it is neither served nor dropped
///
/// Bead `xi-w8yv`, and the reason the observer returns a `Result`. The
/// defect this closes was not a wrong answer: `GarbageCollected` on an
/// unreadable path is a cold MISS, which is safe. It was a wrong
/// ACTION, because `GarbageCollected` instructs the store to DROP the
/// fact and the disk tier of bead `xi-watm.3.1` prunes on write - so
/// one transient `EACCES` or `ESTALE` on an unmounting volume, a daemon
/// store, or a container whose Nix store was bind-mounted away would
/// discard an IMMORTAL fact and then try to re-obtain it by running Nix
/// against the store that had just refused a `stat`.
///
/// The error is a LITERAL and the test does no `chmod`, deliberately.
/// `docs/adr/0001-three-crates-for-nix-state.md` buys exactly this: an
/// invalidation rule is asserted by CONSTRUCTING the state that ought
/// to be stale, with no store to set up. A `chmod 000` test would also
/// be weaker, not stronger - mode `000` does not stop root, so under a
/// root CI runner it would pass by observing `Ok(true)` and asserting
/// nothing. The errno in the literal is the one MEASURED by this bead's
/// probe: `PermissionDenied`, errno 13, from `try_exists` on a file
/// inside a directory at mode `000`, with `exists()` reading `false` on
/// the same file and returning to `true` when the mode was restored.
///
/// WHERE ITS CONTROL IS. An implementation answering `Indeterminate`
/// for everything would satisfy this scenario and destroy the tier, and
/// the control against that is not asserted here on purpose: it is
/// already two scenarios, [`a_path_that_is_there_validates`] for
/// `Ok(true)` and [`a_path_that_is_not_there_does_not_validate`] for an
/// absent path against the real filesystem. Repeating them here would
/// make both of them subsumed, and a scenario that cannot fail alone is
/// the thing this file is now careful not to grow. VERIFIED by
/// mutation: `Err(_) => Validity::Indeterminate` replaced by either
/// other verdict reds this scenario only, and `validity` returning
/// `Indeterminate` unconditionally reds those two only.
#[test]
fn a_path_that_cannot_be_looked_at_is_not_judged() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();

  // WHEN the observer reports that it could not look, rather than
  // reporting what it saw.
  let validity =
    hello.validity(|_| Err(io::Error::from(io::ErrorKind::PermissionDenied)));

  // THEN
  assert_eq!(
    validity,
    Validity::Indeterminate,
    "a fact must not be retired on a verdict the observer never gave"
  );
}

// REMOVED: `a_build_result_symlink_is_not_a_store_path`, by bead
// `xi-3nfe`, and the hazard it narrated is NOT removed with it - it is
// now stated on `StorePath`'s own type doc, which already carried half
// of it.
//
// It was deleted because it was not a guard. Mutation testing could not
// get its first assertion to fail under ANY single-rule removal in
// `parse_in`, nor under the removal of the directory and subpath rules
// together: a path outside the store is over-determined, because with
// the directory rules gone the leading directories inflate the
// candidate hash past 32 characters and the hash rule refuses it
// instead. Its second assertion, `StorePath::parse(HELLO).is_ok()`,
// dies alongside nine other scenarios. So `cargo nextest` counted a
// guard that did not exist, which is the one failure this suite is not
// allowed to report - this effort has shipped it five times.
//
// The rule it was reaching for is isolated by
// `a_bare_basename_is_not_a_store_path`, the only scenario here that
// reds when the store-directory rule alone is deleted.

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
///
/// The REASON is asserted as well as the refusal, which bead `xi-3nfe`
/// added: a 32-mutant sweep blanked this refusal's wording to the empty
/// string and the whole suite stayed green, so the only thing a
/// mis-keying consumer had to go on was asserted by nothing. The
/// expected wording is spelled here as a literal rather than imported
/// from the implementation's constant, which would assert the code
/// against itself - and the constant is private, so the compiler
/// enforces that.
#[test]
fn a_path_inside_a_store_path_is_not_a_store_path() {
  // GIVEN
  let binary = format!("{HELLO}/bin/hello");

  // WHEN
  let refused = StorePath::parse(&binary).unwrap_err().to_string();

  // THEN
  assert!(
    refused.contains(
      "it names something inside a store path rather than the store path"
    ),
    "a subpath is not the unit the Nix store collects, so the refusal must \
     say so, got: {refused}"
  );
}

/// GIVEN a store path written with a doubled separator
/// WHEN it is read as a store path
/// THEN it is refused, so one store path keeps one spelling
///
/// Bead `xi-b86z`'s first survivor, and the ANSWER half of it. MEASURED
/// on the shipped code: `/nix/store//<hash>-hello-1.0` is refused.
/// MEASURED under the mutant that relaxes
/// `.and_then(|rest| rest.strip_prefix('/'))` to
/// `.map(|rest| rest.trim_start_matches('/'))`: it is ACCEPTED, and
/// keyed as `/nix/store//<hash>-hello-1.0`, which is a SECOND key for a
/// path that already has one. That mutant survived all eighteen
/// scenarios that existed before this one.
///
/// A second key is not a wrong answer - both keys name the same
/// content-addressed path, so either would answer correctly - and it is
/// still the hazard this family is least able to afford. The key never
/// expires, so neither copy is ever retired, and the disk tier of bead
/// `xi-watm.3.1` turns two keys into two files, two prunes and a growth
/// bound computed over a set that can double. It is the same hazard
/// class as bead `xi-m38q`'s symlinked store directory, with the
/// difference that this one is pure string work and can therefore be
/// refused inside a crate that performs no IO.
///
/// WHY THE REASON IS NOT ASSERTED HERE, measured rather than argued.
/// The sibling mutant - `if rest.contains('/')` relaxed to
/// `if rest.trim_start_matches('/').contains('/')` - also survived
/// those eighteen, and it CANNOT change an answer: with the leading
/// separator left on, `rest` reaches `split_once('-')` and yields a
/// candidate hash of 33 characters beginning with `/`, which the hash
/// rule refuses on both its length and its alphabet. MEASURED: this
/// input is still refused, with "its hash is not 32 characters of Nix's
/// base-32 alphabet" instead. So the only assertion that would kill it
/// pins which of two refusals speaks, and `StorePath::parse_in` now
/// carries that measurement beside the check.
#[test]
fn a_doubled_separator_is_not_a_second_spelling_of_a_store_path() {
  // GIVEN
  let doubled = format!("/nix/store//{HASH}-hello-1.0");

  // THEN
  assert!(
    StorePath::parse(&doubled).is_err(),
    "a doubled separator is a second spelling of one path, and this family's \
     key never expires, so a second spelling would be a second immortal key"
  );
}

/// GIVEN a store directory spelled as the filesystem root
/// WHEN a path directly under it is read
/// THEN it parses, and keys as the caller spelled it
///
/// Bead `xi-b86z`'s third survivor: a reason written down in
/// `StorePath::parse_in` with nothing holding it. The reason is that the
/// store-absoluteness check runs BEFORE the trailing separator is
/// trimmed, "so a store spelled `/` reads as absolute rather than as
/// the empty string it trims to". MEASURED with the two statements
/// swapped: `parse_in("/", "/<hash>-hello-1.0")` returns
/// `the store directory "" is not absolute`, and the whole suite stayed
/// green.
///
/// What the order buys is that the two spellings stay TOLD APART. `""`
/// is the vacuous prefix that `strip_prefix` succeeds on for every
/// input, so it must key nothing - that is
/// [`a_store_directory_that_is_not_absolute_keys_nothing`]'s third
/// input. `/` is a real directory that happens to trim to `""`, so it
/// must key the entries directly under it. Check first and the two are
/// different inputs; trim first and they are one.
///
/// The control is not repeated here on purpose. "It cannot pass by
/// accepting everything" is already held by
/// [`a_store_directory_that_is_not_absolute_keys_nothing`] and by
/// [`a_relocated_store_keys_its_own_paths`]'s own control, and
/// repeating either would cost that scenario its ability to fail alone.
#[test]
fn a_store_spelled_as_the_root_keys_what_is_directly_under_it() {
  // GIVEN
  let under_root = format!("/{HASH}-hello-1.0");

  // WHEN
  let parsed = StorePath::parse_in("/", &under_root).unwrap();

  // THEN
  assert_eq!(
    parsed.key().as_str(),
    under_root,
    "a store at the filesystem root still has entries, and the key is the \
     path as the caller spelled it"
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
///
/// DO NOT make this input absolute, and do not let any rule be added in
/// front of it. MEASURED, with a control, while bead `xi-ax51` was
/// being written: a `path.is_absolute()` check added ahead of the
/// store-directory rule intercepts this very input, and deleting the
/// store-directory rule then reds only
/// [`the_refusal_names_the_path_and_the_reason`]. With that check
/// removed, the same deletion reds this scenario too. The check was
/// dropped for that reason - see `StorePath::parse_in`.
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

/// GIVEN a store directory that is not absolute
/// WHEN a path is read against it
/// THEN it is refused, whatever the path looks like
///
/// Bead `xi-ax51`, which the auditor found by probe because 32 mutants
/// did not surface it. Three inputs, each one a measured `Ok` before
/// the rule landed, and each refused by this rule ALONE:
///
/// 1. `parse_in("nix/store", "nix/store/<hash>-hello-1.0")` keyed that exact
///    relative string. The key of this family never expires, so it would have
///    meant a different path forever, depending on where xi happened to be
///    invoked.
/// 2. The `../../nix/store` spelling did the same.
/// 3. An EMPTY store directory is the one that is not merely relative but
///    vacuous: `strip_prefix("")` succeeds on every input, so
///    `/<hash>-hello-1.0` took a key while being under no store directory at
///    all.
///
/// [`StorePath::parse`] was never exposed to any of it, because it
/// passes the absolute `STORE_DIR`. `parse_in` is the entry point that
/// was, and it exists precisely for the caller that - in
/// [`a_store_directory_with_a_trailing_separator_names_the_same_store`]'s
/// words - "assembled the directory from config rather than typing it".
/// The two scenarios written for those two concerns never met.
#[test]
fn a_store_directory_that_is_not_absolute_keys_nothing() {
  // GIVEN the three measured spellings
  let relative = format!("nix/store/{HASH}-hello-1.0");
  let upwards = format!("../../nix/store/{HASH}-hello-1.0");
  let rooted = format!("/{HASH}-hello-1.0");

  // THEN
  assert!(
    StorePath::parse_in("nix/store", &relative).is_err(),
    "a relative store directory keys a path whose meaning depends on the \
     working directory, and this family's key never expires"
  );
  assert!(
    StorePath::parse_in("../../nix/store", &upwards).is_err(),
    "walking up from the working directory is the same hazard spelled \
     differently"
  );
  assert!(
    StorePath::parse_in("", &rooted).is_err(),
    "an empty store directory is a prefix of everything, so it is not a store \
     directory"
  );

  // AND the control, so this cannot pass by refusing everything: the
  // same shape with an absolute store directory still keys.
  let absolute = format!("/data/nix/store/{HASH}-hello-1.0");
  assert!(
    StorePath::parse_in("/data/nix/store", &absolute).is_ok(),
    "an absolute store directory must still key its own paths, or the recipe \
     is closed by refusing to work"
  );
}

/// GIVEN a store-shaped path whose bytes are not UTF-8
/// WHEN it is read as a store path
/// THEN it is refused, and the message says the bytes are the reason
///
/// Bead `xi-3nfe`'s first survivor: this branch is LIVE code with ZERO
/// coverage, and a mutant replacing the refusal with lossy acceptance
/// survived the whole 16-scenario suite. Lossy acceptance is the wrong
/// repair rather than a lenient one - `to_string_lossy` substitutes
/// U+FFFD for each bad byte, so two different store paths differing
/// only in their invalid bytes would collapse onto ONE key and answer
/// each other's questions, forever, since this family's key never
/// expires.
///
/// A path that is not UTF-8 is reachable rather than theoretical: a
/// unix path is bytes, and `OsStr` is where xi receives one from
/// `read_dir`, from `argv` or from a daemon. Nix would not have made
/// such a name, which is the point - a consumer handing one in has
/// mis-keyed, and the message is what tells it so.
///
/// The bytes are built through [`std::os::unix::ffi::OsStrExt`] because
/// no Rust string literal can hold them. The message is asserted
/// against its own literal rather than the implementation's constant,
/// which is private.
#[test]
fn a_path_whose_bytes_are_not_utf8_is_not_a_store_path() {
  // GIVEN a path that is store-shaped up to one invalid byte in its
  // derivation name.
  let mut bytes = format!("/nix/store/{HASH}-hell").into_bytes();
  bytes.push(0xFF);
  bytes.push(b'o');
  let path = OsStr::from_bytes(&bytes);

  // WHEN
  let refused = StorePath::parse(path).unwrap_err().to_string();

  // THEN
  assert!(
    refused.contains("its bytes are not UTF-8"),
    "a key is a string, so bytes that are not one cannot become a key, and \
     the refusal must say that is why, got: {refused}"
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
///
/// This is the scenario that pins the hash refusal's WORDING, added by
/// bead `xi-3nfe` after a sweep blanked it to the empty string with the
/// suite still green. The alphabet half, below, asserts the refusal
/// only, because one wording serves both halves and asserting it twice
/// would make the second assertion unkillable on its own.
///
/// BOTH SIDES OF THE BOUND, which is bead `xi-b86z`'s second survivor.
/// Until it, this scenario used only the TRUNCATED spelling, so
/// `hash.len() != HASH_LEN` relaxed to `< HASH_LEN` survived all
/// eighteen scenarios. MEASURED under that mutant:
/// `/nix/store/<32 chars>a-hello-1.0` is ACCEPTED and keyed. That is
/// the direction worth having, because it is the one a real input
/// reaches - a hash with a stray character appended, or two store paths
/// concatenated by a loose split - and because an over-long hash was
/// not produced by Nix's encoding, so the "immutable for all time"
/// premise that licenses a never-expiring key does not hold for it.
///
/// The over-long spelling asserts the refusal only, for the same reason
/// the alphabet scenario does: one wording serves the whole rule, and
/// the truncated spelling above already pins it.
#[test]
fn a_hash_of_the_wrong_length_is_not_a_store_path() {
  // GIVEN
  let truncated = "/nix/store/wlpcwrjl-lix-2.95.2";
  // One character longer than a Nix hash, and every character of it is
  // in Nix's alphabet, so the length rule is the only thing that can
  // refuse it.
  let overlong = format!("/nix/store/{HASH}a-hello-1.0");

  // WHEN
  let refused = StorePath::parse(truncated).unwrap_err().to_string();

  // THEN
  assert!(
    refused.contains("its hash is not 32 characters of Nix's base-32 alphabet"),
    "32 characters is the length of a Nix hash, so the refusal must name the \
     length it wanted, got: {refused}"
  );
  assert!(
    StorePath::parse(&overlong).is_err(),
    "32 is a length and not a minimum, so a longer hash is no more a Nix hash \
     than a shorter one"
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
///
/// The REASON is asserted on the `dangling` spelling, by bead
/// `xi-3nfe`, after a sweep blanked this wording to the empty string
/// with the suite still green.
///
/// It is asserted on `dangling` and not on `bare` for a reason worth
/// knowing before anyone "improves" it: the two spellings reach the
/// refusal through two rules, and the FIRST of them is a known
/// EQUIVALENT mutant. Replacing `split_once('-')`'s refusal with
/// `unwrap_or((rest, ""))` lets `bare` fall through to the empty-name
/// rule, which refuses it with the identical message - so a mutant
/// there survives correctly and no scenario should be written to kill
/// it. `dangling` only ever reaches the empty-name rule, so an
/// assertion there pins a wording that one rule alone produces.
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
  let refused = StorePath::parse(dangling).unwrap_err().to_string();
  assert!(
    refused.contains("it carries no derivation name after its hash"),
    "an empty name is not a name, and the refusal must say which part is \
     missing, got: {refused}"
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
///
/// SUBSUMED, and kept for [`two_store_paths_are_two_keys`]'s reason -
/// see its note. A key equal to the path verbatim is determinate, so
/// [`the_key_is_the_path_verbatim`] already kills every mutant this
/// would.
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

/// GIVEN a store path
/// WHEN the path itself is asked for, without asking for the key
/// THEN it is the path verbatim, as a string and as a `Path`
///
/// Bead `xi-3gwk`. Before it, the only way out of a [`StorePath`] was
/// `key().as_str()`, so a consumer that parsed a path in order to HAND
/// it to Nix had to reach through the KEY accessor to get the VALUE.
/// The two roles are not one role: a key is what a fact is FILED under,
/// and the key of this family is a TUPLE whose other components are
/// mixed in at composition time, while a path is an argument. A
/// consumer spelling the second as the first keeps working right up
/// until the key stops being spelled like the path.
///
/// Two spellings, because the two consumer shapes differ and neither
/// should have to re-derive the other. `as_str` is what an invocation
/// wants - `nix_command`'s `arg` takes `AsRef<OsStr>` and
/// `xi_view::PathRef::store` takes `Into<String>` - and `as_path` is
/// what filesystem work wants, which is this type already needing that
/// spelling internally in [`StorePath::validity`].
///
/// ASSERTED AGAINST THE LITERAL, not against `key().as_str()`. Writing
/// `assert_eq!(hello.as_str(), hello.key().as_str())` would state the
/// very conflation this scenario exists to end, and it would pass for
/// an `as_str` that merely returned the key - so it would guard nothing
/// on the day the key stops being spelled like the path.
#[test]
fn the_path_is_reachable_without_the_key() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();

  // THEN
  assert_eq!(
    hello.as_str(),
    HELLO,
    "a consumer handing this path to Nix must get the path it parsed, not a \
     key"
  );
  assert_eq!(
    hello.as_path(),
    Path::new(HELLO),
    "the filesystem spelling must name the same path, or two consumers of one \
     fact would look in two places"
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
///
/// IT IS NO LONGER SUBSUMED, which bead `xi-3nfe` had it as.
/// [`the_recipe_chooses_the_path_that_is_looked_for`] used to repeat
/// this scenario's assertion as a sanity check on its own closure, so
/// this one could not fail alone. That assertion was removed from it
/// rather than this scenario being deleted, because the property -
/// `Ok(true)` means SERVE - is the one that keeps the tier from being
/// pure cost, and it deserves a scenario of its own rather than a line
/// inside one about something else.
#[test]
fn a_path_that_is_there_validates() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();

  // WHEN
  let validity = hello.validity(|_| Ok(true));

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
/// rather than a verdict. A caller handed the choice of what to look
/// for gets it wrong in a way nothing downstream can see - and
/// `Recipe::Derivation` is where that becomes concrete, since its
/// predicate is the existence of the OUTPUT path while the thing the
/// caller holds is the `.drv`. Here the two coincide, which is exactly
/// why the rule has to be asserted here: this is the recipe where
/// getting it wrong is invisible.
///
/// The path handed in is ABSOLUTE, and that is a property of
/// `parse_in` rather than of this literal: a relative store is refused,
/// so an accepted path always begins with an absolute store directory
/// and a separator. Bead `xi-ax51` is why that sentence exists - before
/// it, an observer could be handed a name that resolved against
/// whatever directory xi happened to be invoked in.
///
/// WHAT WAS REMOVED HERE, so that the next reader does not add it back:
/// a closing `assert_eq!(validity, Validity::Valid)`. It restated
/// [`a_path_that_is_there_validates`] and made that scenario unable to
/// fail alone, which is the subsumption bead `xi-3nfe` counted. This
/// scenario is about WHICH path is looked at, so the verdict is not its
/// business.
#[test]
fn the_recipe_chooses_the_path_that_is_looked_for() {
  // GIVEN
  let hello = StorePath::parse(HELLO).unwrap();
  let mut looked_for = None;

  // WHEN
  let _ = hello.validity(|path| {
    looked_for = Some(path.to_path_buf());
    Ok(true)
  });

  // THEN
  assert_eq!(
    looked_for.as_deref(),
    Some(Path::new(HELLO)),
    "the observer must be handed the recipe's own path"
  );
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

/// GIVEN one store directory reachable by two spellings, one a symlink
/// WHEN a path under each spelling is keyed and judged
/// THEN the keys DIFFER and both validate
///
/// Bead `xi-m38q`, which was PROBED rather than argued, and this is the
/// scenario that holds the probe. It pins what `parse_in` guarantees,
/// which is less than a reader hopes: the store directory reaches the
/// comparison as the caller SPELLED it, and nothing here resolves it.
/// So one store path has two identities, chosen by how the caller
/// spelled the directory above it.
///
/// IT IS NOT A WRONG ANSWER, which is why the bead is P2 and why this
/// scenario asserts the duplication rather than refusing it. Both keys
/// name the same content-addressed path, so a fact filed under either
/// is true. What it costs is duplicate storage and a cold miss, and the
/// disk tier of bead `xi-watm.3.1` is where that stops being free: two
/// keys are two files, two prunes, and a growth bound computed over a
/// set that can double.
///
/// THE FIX IS NOT HERE AND MUST NOT COME HERE. Resolving a symlink is a
/// filesystem read, and this crate performs none, so canonicalizing
/// inside `parse_in` would buy one hazard with a worse one. The
/// decision - canonicalize the store directory once where
/// `nix_facts::Env` is built - is written out on
/// `StorePath::parse_in`, together with what it leaves behind. This
/// scenario is the guard on the wrong repair: add canonicalization to
/// the crate and the two keys become one, and this reds.
///
/// Note which spelling differences `parse_in` DOES normalize, because
/// the line is exactly the no-IO rule:
/// [`a_store_directory_with_a_trailing_separator_names_the_same_store`]
/// is the same hazard in its PURE form, and a trailing separator is
/// trimmed because trimming is string work. A symlink is not.
///
/// THE TEST performs IO although the crate does not, and the two facts
/// are the same fact: the duplication is a property of the filesystem,
/// so a scenario that constructed it as literals would be asserting
/// that two unequal strings are unequal and proving nothing. The
/// symlink is real and so is the entry behind it.
///
/// WHAT THIS SCENARIO DELIBERATELY DOES NOT ASSERT, measured during
/// bead `xi-m38q`: that either reading answers [`Validity::Valid`]. The
/// bead's probe reported both as `Valid`, and a first draft here
/// asserted it twice - which MEASURED as costing
/// [`a_path_that_is_there_validates`] its ability to fail alone.
/// Under `Ok(true) => GarbageCollected` both scenarios went red, and
/// bead `xi-3nfe` had just bought that independence back by removing
/// the same kind of repetition from
/// [`the_recipe_chooses_the_path_that_is_looked_for`]. The `Ok(true)`
/// implies SERVE mapping belongs to that scenario; what belongs here is
/// that the symlinked spelling reaches the same entry, which is
/// asserted below against the filesystem directly. The duplication
/// claim is the conjunction of the two, and no assertion carries it
/// twice.
#[test]
fn a_symlinked_store_directory_is_two_keys_for_one_path() {
  // GIVEN a real store directory, a symlink to it, and one entry.
  let base =
    env::temp_dir().join(format!("xi-nix-facts-m38q-{}", std::process::id()));
  let real = base.join("real");
  let link = base.join("link");
  // A leftover from an interrupted run is removed rather than worked
  // around, because `symlink` refuses an existing name.
  let _ = fs::remove_dir_all(&base);
  fs::create_dir_all(&real).expect("a temporary store directory is creatable");
  symlink(&real, &link).expect("a symlink to a directory is creatable");
  let entry = format!("{HASH}-hello-1.0");
  fs::write(real.join(&entry), b"").expect("an entry in it is writable");

  // WHEN each spelling keys its own path.
  let through_real = StorePath::parse_in(
    real.to_str().expect("the temporary directory is UTF-8"),
    real.join(&entry),
  )
  .unwrap();
  let through_link = StorePath::parse_in(
    link.to_str().expect("the temporary directory is UTF-8"),
    link.join(&entry),
  )
  .unwrap();

  // THEN
  assert_ne!(
    through_real.key(),
    through_link.key(),
    "the key is the path as spelled, and resolving the spelling would be IO, \
     so two spellings of one directory are two keys - the fix belongs at the \
     composition root"
  );
  // AND the fixture really is ONE entry reachable two ways, or the two
  // keys above would be two keys for two paths and there would be
  // nothing to measure.
  assert!(
    link
      .join(&entry)
      .try_exists()
      .expect("a look at a temporary directory is permitted"),
    "the symlinked spelling must reach the same entry, or this scenario is \
     about two unrelated directories"
  );

  let _ = fs::remove_dir_all(&base);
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
