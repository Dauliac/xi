//! The `Installation` recipe, keyed without running Nix.
//!
//! `openspec/changes/xi-nix-fact-repository/design.md` section 2 makes
//! this recipe the one that is mixed into every OTHER key, so that a Nix
//! upgrade invalidates everything. That is the whole bargain: an
//! unbounded correctness risk - Nix changing what an answer MEANS -
//! traded for a bounded cold-start cost. A key that failed to move on an
//! upgrade would serve answers one runtime gave as if another had given
//! them.
//!
//! Everything here runs with NO Nix store, no subprocess and no
//! environment sampling, because the recipe TAKES its inputs. That is
//! the property `docs/adr/0001-three-crates-for-nix-state.md` split
//! three crates to buy: whoever composes xi resolves the binary and
//! reads the files, and this side only does arithmetic over the bytes.
//!
//! # These guards have been seen to fire
//!
//! The spec asks for it - "the proof is recorded, so the guard is known
//! to fire rather than assumed to" - and this effort has shipped three
//! guards that did not guard, all three found exactly this way. Fifteen
//! deliberate breakages of `src/recipe/installation.rs`, each reverted
//! after its run, each naming a scenario below that went red:
//!
//! | broken | went red |
//! | --- | --- |
//! | binary dropped from the digest | `two_builds_of_one_version_at_two_store_paths_key_differently` |
//! | version dropped | `the_key_moves_when_one_path_starts_answering_a_new_version` |
//! | feature set dropped | `the_key_moves_when_the_feature_set_moves` |
//! | features no longer sorted | `the_experimental_features_are_a_set_and_not_a_list` |
//! | `nix.conf` path dropped | `which_nix_conf_said_it_reaches_the_key_and_so_does_the_order` |
//! | `nix.conf` contents dropped | `the_key_moves_when_a_nix_conf_changes_content` |
//! | `NIX_CONFIG` dropped | `the_key_moves_when_nix_config_moves` |
//! | `NIX_USER_CONF_FILES` dropped | `clearing_nix_user_conf_files_is_a_different_installation` |
//! | unset collapsed into empty | `an_unset_variable_is_not_the_same_as_an_empty_one` |
//! | framing replaced by concatenation | `the_digest_cannot_be_fooled_by_moving_bytes_between_fields` |
//! | lengths dropped, tags kept | `the_digest_cannot_be_fooled_by_moving_bytes_between_fields` |
//! | tags dropped, lengths kept | `the_installation_digest_is_a_pinned_literal` |
//! | the two variables' tags swapped | `the_installation_digest_is_a_pinned_literal` |
//! | `Nix` matched before `Lix` | `the_variant_is_read_out_of_the_version_the_runtime_printed` |
//! | an unknown vendor guessed as `CppNix` | `an_unmeasured_runtime_reads_as_unknown_rather_than_as_a_guess` |
//!
//! Rows thirteen and fifteen are the reason the table grew. Both of
//! those breakages were 80/80 GREEN against the twelve rows above them,
//! which is bead `xi-jaia`: the suite's only whole-key assertions built
//! their expected value by calling `Installation::key`, so a digest
//! that was wrong and STABLE satisfied every scenario in two crates.
//! `the_installation_digest_is_a_pinned_literal` is the repair and
//! `FULLY_STATED_DIGEST` records how its expected value was derived.
//!
//! # One guard here is a COMPILE ERROR, so it is measured and not listed
//!
//! The table above is scenarios, and the hazard bead `xi-0qif` closed has
//! no scenario because its failure is a build that succeeds. Two
//! `Option<String>` environment variables sit next to each other in this
//! builder, and while both statements took `impl Into<String>` the chain
//! with the two values EXCHANGED compiled at exit 0 with zero warnings,
//! reported `Installation::unsampled` empty, and produced a 64-character
//! key that was WRONG AND STABLE - the worst failure this recipe has,
//! because every process computes the same wrong answer and nothing
//! downstream disagrees.
//!
//! `Installation::nix_config_value` and
//! `Installation::user_conf_files_value` hand out two different types, so
//! the exchanged chain now answers `error[E0308]`. MEASURED before and
//! after, by planting each shape in this file and reading the exit code
//! on its own line:
//!
//! | planted here | before | after |
//! | --- | --- | --- |
//! | the two values exchanged between the statements | exit 0, 0 warnings | `error[E0308]` |
//! | the same chain paired correctly (CONTROL) | exit 0 | exit 0, 0 warnings |
//! | `Installation::new(LIX, 7u8)` (CONTROL, reds either way) | `error[E0277]` | `error[E0277]` |
//! | a planted comment (DECOY, must not red) | exit 0 | exit 0 |
//!
//! A trybuild case would turn that table into a checked guard. It needs a
//! dev-dependency, so it needs TWO files this partition did not have:
//! `crates/nix-facts/Cargo.toml` and `tests/bdd_manifest_discipline.rs`,
//! whose `ALLOWED` list pairs every edge with the table that argued for
//! it and fails the build on a name that is not there. That is the
//! manifest guard working as designed and not an obstacle; it is recorded
//! so the next attempt budgets for it. design.md section 3 carries it,
//! along with the one shape the types do NOT refuse - two RAW
//! readings exchanged and each re-wrapped beside the method that takes
//! it, which compiles, because the wrapper and the method then agree by
//! construction.
//!
//! The first row is why the table exists at all. Dropping the binary
//! path from the digest ENTIRELY left every scenario green on the first
//! pass, because the three runtimes being compared also differ in their
//! version strings and the version alone separated them. The suite read
//! as though it covered the path and did not.
//! `two_builds_of_one_version_at_two_store_paths_key_differently` closes
//! that, out of a case `measurement-invalidation-key.md` had already
//! recorded: two store paths both answering `nix (Nix) 2.34.7`.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use nix_facts::{ConfigFile, Installation, Variant};

/// The Lix binary the measurement found first on `PATH` in this tree.
///
/// A literal, with the store hash truncated, because nothing here opens
/// it: this is the value a composition root would have passed in after
/// resolving it the way `nix_command::find_real_nix_binary` does.
const LIX: &str = "/nix/store/wlpcwrjl-lix-2.95.2/bin/nix";

/// What that binary answers `--version` with.
///
/// Verbatim from
/// `openspec/changes/xi-nix-fact-repository/measurement-invalidation-key.md`,
/// which probed all three runtimes reachable in this devshell.
const LIX_VERSION: &str = "nix (Lix, like Nix) 2.95.2";

/// The host's `nix.conf`, which is the one the nix-daemon itself reads.
const ETC_NIX_CONF: &str = "/etc/nix/nix.conf";

/// The invoking user's `nix.conf`, which is the one
/// `crates/xi-core/src/nix_trust.rs:114` excludes on purpose.
const USER_NIX_CONF: &str = "/home/someone/.config/nix/nix.conf";

// The three `nix.conf` bodies below are consts, and short ones, for a
// reason that has cost this repo real time: `format_strings = true` and
// rustfmt does not treat an escape sequence as atomic, so a wrapped
// literal can be split INSIDE a `\n` or a `\t` and still compile while
// the bytes change. A literal that is never long enough to wrap cannot
// be wrapped wrongly.

/// One `nix.conf` body, before an edit.
const CONF_ONE_FEATURE: &[u8] = b"experimental-features = flakes\n";

/// The same file after the edit, enabling one more feature.
const CONF_TWO_FEATURES: &[u8] =
  b"experimental-features = nix-command flakes\n";

/// A body used where only the file's PATH or its order is meant to vary.
const CONF_SUBSTITUTER: &[u8] = b"substituters = https://cache.example\n";

/// The `CppNix` 2.34.7 that `measurement-invalidation-key.md` found on
/// `PATH` in this devshell.
///
/// A const rather than a literal per scenario because
/// `the_installation_digest_is_a_pinned_literal` derives a digest over
/// these exact bytes by hand. A path edited in one scenario and not in
/// the other would make that literal unexplainable.
const CPPNIX: &str = "/nix/store/yr2bi0ih-nix-2.34.7/bin/nix";

/// What that binary answers `--version` with.
const CPPNIX_VERSION: &str = "nix (Nix) 2.34.7";

/// The key of the installation `fully_stated` builds, DERIVED from the
/// framing rather than read off a run.
///
/// Every other scenario in this file asserts that two keys differ or
/// that two agree, and a digest that is WRONG but a stable function of
/// its inputs satisfies all of them. Bead `xi-jaia` measured what that
/// costs: feeding `NIX_CONFIG`'s value under the `NIX_USER_CONF_FILES`
/// tag and the other way round left all 76 key scenarios green. A
/// stable wrong key is the worst failure this recipe has, because every
/// process computes the same wrong answer and nothing downstream
/// disagrees with it.
///
/// HOW IT WAS OBTAINED, because printing what the code produces and
/// pasting it back is the tautology wearing a constant. The byte stream
/// was rebuilt in a second language from the PROSE of `tagged`,
/// `tagged_option` and `Installation::key`: one record per input, each
/// `be_u64(tag.len())`, the tag, `be_u64(value.len())`, the value; an
/// absent option framed as the single byte `0` and a set one as `1`
/// followed by its bytes. The stream's length was then checked by hand
/// record by record - 60 + 39 + 42 + 47 + 49 + 101 + 27 + 36 = 401 -
/// and its first forty bytes read out as `be_u64(6)`, `binary`,
/// `be_u64(38)` and the opening of the store path. The implementation
/// was run afterwards, to AGREE with the derivation rather than to
/// supply it.
const FULLY_STATED_DIGEST: &str =
  "64a3296df0ac9215a4036a58f4086c04de908ea9df3f0ff70beeda5e55004b54";

/// A `NIX_USER_CONF_FILES` value opening with the TAG of its own field.
///
/// Contrived in its content and not in its shape. The leading
/// `NIX_USER_CONF_FILES` stands in for the tag the digest writes before
/// this value and the `1` for `tagged_option`'s "the variable is set"
/// marker, so with the length prefixes gone the record boundary can
/// move across the tag and the stream reads identically either way
/// round. It is the only attack that distinguishes the two halves of
/// the framing from each other.
const ABSORBED_TAG: &str = "NIX_USER_CONF_FILES1y";

/// The same bytes with the boundary one field earlier.
const ABSORBING_TAG: &str = "xNIX_USER_CONF_FILES1";

/// The installation `FULLY_STATED_DIGEST` was derived over: all six
/// inputs stated, as a composition root that sampled every one of them
/// would have handed it in.
///
/// FULLY stated is a constraint here and not a tidiness.
/// `Installation::key` digests a never-sampled input exactly as it
/// digests one that was sampled and found empty - deliberately, and
/// pinned by `never_sampled_and_sampled_as_absent_digest_identically`
/// in `crates/xi-fact-store/tests/bdd_seam.rs`. A literal taken from a
/// partial value would pin THAT equivalence as a side effect, and a
/// later reader could not tell which of the two properties the constant
/// was there for.
///
/// The features go in UNSORTED, so the sort is part of what the literal
/// holds shut: the derivation sorted them before framing them.
fn fully_stated() -> Installation {
  Installation::new(CPPNIX, CPPNIX_VERSION)
    .experimental_features(["nix-command", "flakes"])
    .config_files([ConfigFile::present(ETC_NIX_CONF, CONF_ONE_FEATURE)])
    .nix_config_unset()
    .without_user_conf_files()
}

/// GIVEN an installation with all six of its inputs stated
/// WHEN it is keyed
/// THEN the key equals a digest derived by hand from the documented
///   framing
///
/// The one scenario in this file whose expected value does not come
/// from `Installation::key`, and the reason it had to be written is
/// recorded on bead `xi-jaia`: the two scenarios that looked like the
/// strongest guards over a composed key built their expected value with
/// `expected.push_str(installation.key().as_str())`, recomputing the
/// component the way the code does.
///
/// What this holds shut, each proven by breaking
/// `src/recipe/installation.rs` and watching this scenario go red: the
/// two environment variables' tags swapped, the LENGTHS dropped from
/// the framing while the tags stay, the TAGS dropped while the lengths
/// stay, and the experimental features left unsorted. The reverse is
/// worth saying too, because it is why nothing above is now redundant:
/// a red here cannot say WHICH of those happened.
#[test]
fn the_installation_digest_is_a_pinned_literal() {
  // GIVEN
  let installation = fully_stated();

  // THEN
  assert_eq!(
    installation.key().as_str(),
    FULLY_STATED_DIGEST,
    "the installation digest moved. If that was deliberate, every stored fact \
     in every family has just gone cold and the literal is rewritten in the \
     same edit; if it was not, two installations that differ now share one key"
  );
}

/// GIVEN two installations alike in every input but `NIX_CONFIG`
/// WHEN each is keyed
/// THEN the keys differ
///
/// `NIX_CONFIG` carries settings that change what Nix ANSWERS, so two
/// answers read under different values of it are answers to different
/// questions. Sharing a key between them is the wrong-build failure the
/// spec puts ahead of the speed-up this capability exists for.
#[test]
fn the_key_moves_when_nix_config_moves() {
  // GIVEN
  let unset = Installation::new(LIX, LIX_VERSION);
  let overridden = Installation::new(LIX, LIX_VERSION).nix_config(
    Installation::nix_config_value(
      "experimental-features = nix-command flakes",
    ),
  );

  // THEN
  assert_ne!(
    unset.key(),
    overridden.key(),
    "`NIX_CONFIG` changes what Nix answers, so it has to change the key"
  );
}

/// GIVEN two installations built from identical inputs
/// WHEN each is keyed
/// THEN the keys are equal
///
/// The other half of the same property, and the half that makes the
/// recipe worth having: a key that moved when nothing moved would leave
/// every tier cold forever, and the fact store would be pure cost.
#[test]
fn two_installations_with_identical_inputs_share_one_key() {
  // GIVEN
  let setting = "warn-dirty = false";
  let once = Installation::new(LIX, LIX_VERSION)
    .nix_config(Installation::nix_config_value(setting));
  let again = Installation::new(LIX, LIX_VERSION)
    .nix_config(Installation::nix_config_value(setting));

  // THEN
  assert_eq!(
    once.key(),
    again.key(),
    "identical inputs must key identically, or no tier can ever hit"
  );
}

/// GIVEN the installation `crates/xi-core/src/nix_trust.rs:114` asks
///   about, which clears `NIX_USER_CONF_FILES` to get the HOST's answer
///   rather than the invoking user's self-report
/// WHEN it is keyed beside the same installation with that variable left
///   alone
/// THEN the keys differ
///
/// This is the subtlety design.md section 2 names as the one a migration
/// must not flatten. `nix config show` reports the INVOKING USER's
/// effective settings, and `trusted-users` read back out of the invoking
/// user's own `nix.conf` is worthless - any user can write
/// `trusted-users = me` there, and the daemon ignores that line just as
/// thoroughly as it ignores their substituters. So the override is part
/// of the QUESTION and not of the invocation, and two questions sharing
/// one key is how trust detection starts answering "yes" to everyone
/// out of a fact filed under the other question's name.
///
/// Note the direction this fails in if the recipe cannot EXPRESS the
/// override: it does not compile. That is the point of writing it as a
/// scenario rather than a note, because the alternative - an
/// `Installation` with no way to say it - keys the trust question as if
/// it had never been asked, and nothing complains.
#[test]
fn clearing_nix_user_conf_files_is_a_different_installation() {
  // GIVEN
  let as_the_user = Installation::new(LIX, LIX_VERSION);
  let as_the_host =
    Installation::new(LIX, LIX_VERSION).without_user_conf_files();

  // THEN
  assert_ne!(
    as_the_user.key(),
    as_the_host.key(),
    "clearing `NIX_USER_CONF_FILES` asks a different question, so it has to \
     key differently"
  );
}

/// GIVEN an installation with an environment variable UNSET, and one
///   with that same variable set to the EMPTY STRING
/// WHEN each is keyed
/// THEN the keys differ
///
/// Checked on its own because the two are one `unwrap_or_default()`
/// apart in any implementation, and collapsing them is the one bug the
/// scenario above cannot see: `nix_trust.rs` sets `NIX_USER_CONF_FILES`
/// to `""`, so EMPTY is the override and UNSET is its absence. A digest
/// that fed both as zero bytes would satisfy the scenario above only by
/// accident of the other fields differing.
#[test]
fn an_unset_variable_is_not_the_same_as_an_empty_one() {
  for (unset, empty, variable) in [
    (
      Installation::new(LIX, LIX_VERSION),
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value("")),
      "NIX_CONFIG",
    ),
    (
      Installation::new(LIX, LIX_VERSION),
      Installation::new(LIX, LIX_VERSION)
        .user_conf_files(Installation::user_conf_files_value("")),
      "NIX_USER_CONF_FILES",
    ),
  ] {
    assert_ne!(
      unset.key(),
      empty.key(),
      "`{variable}` unset and `{variable}` set to the empty string are \
       different questions and must key differently"
    );
  }
}

/// GIVEN two installations whose experimental features are the same SET
///   in a different order, and once with a repeat
/// WHEN each is keyed
/// THEN all of them share one key
///
/// design.md section 2 says SORTED experimental features, and this is
/// what sorted buys. `nix config show experimental-features` prints the
/// features in whatever order it holds them, which is not a promise, so
/// a list-shaped key would go cold on a Nix release that reordered them
/// while nothing an answer depends on had changed. The set is the fact;
/// the order is an artefact of how it was printed.
#[test]
fn the_experimental_features_are_a_set_and_not_a_list() {
  // GIVEN
  let one_order = Installation::new(LIX, LIX_VERSION)
    .experimental_features(["nix-command", "flakes"]);
  let the_other = Installation::new(LIX, LIX_VERSION)
    .experimental_features(["flakes", "nix-command"]);
  let with_a_repeat = Installation::new(LIX, LIX_VERSION)
    .experimental_features(["flakes", "nix-command", "flakes"]);

  // THEN
  assert_eq!(
    one_order.key(),
    the_other.key(),
    "the print order of `experimental-features` is not a fact, so it must not \
     reach the key"
  );
  assert_eq!(
    one_order.key(),
    with_a_repeat.key(),
    "a feature named twice is the same set, so it must not reach the key"
  );
}

/// GIVEN two installations whose experimental features differ as SETS
/// WHEN each is keyed
/// THEN the keys differ
///
/// The half that makes the scenario above safe rather than merely
/// stable. An experimental feature decides whether an invocation is
/// accepted at all and what its output looks like - `flakes` is why
/// `flake metadata` exists - so an answer read with one set is not an
/// answer to the question asked with another.
#[test]
fn the_key_moves_when_the_feature_set_moves() {
  // GIVEN
  let two = Installation::new(LIX, LIX_VERSION)
    .experimental_features(["nix-command", "flakes"]);
  let one =
    Installation::new(LIX, LIX_VERSION).experimental_features(["flakes"]);
  let none = Installation::new(LIX, LIX_VERSION);

  // THEN
  assert_ne!(two.key(), one.key(), "dropping a feature must move the key");
  assert_ne!(
    one.key(),
    none.key(),
    "having no features at all is its own answer and must key as one"
  );
}

/// GIVEN the three runtimes the measurement found reachable from this
///   one devshell
/// WHEN each is keyed
/// THEN no two of them share a key
///
/// This is the claim design.md section 2 rests the whole recipe on: the
/// installation is mixed into every other key, so a Nix upgrade
/// invalidates everything, which trades an unbounded correctness risk -
/// Nix changing what an answer MEANS - for a bounded cold-start cost. If
/// two runtimes could share a key, that trade is not made and the cost
/// was paid for nothing.
///
/// The three values are not invented. `measurement-invalidation-key.md`
/// found `CppNix` 2.34.7, `CppNix` 2.34.8 and Lix 2.95.2 all reachable
/// at once, with `XI_NIX_BIN` deciding which one xi actually invokes -
/// and the two `CppNix` releases are the hard pair, because they differ
/// by a patch version and agree about everything else. They also differ
/// measurably in behaviour this store depends on: `fingerprint` is
/// present on both `CppNix` runtimes and absent on Lix in all sixteen
/// states measured.
#[test]
fn no_two_runtimes_on_this_machine_share_a_key() {
  // GIVEN
  let runtimes = [
    (CPPNIX, CPPNIX_VERSION),
    ("/nix/store/z268ylzv-nix-2.34.8/bin/nix", "nix (Nix) 2.34.8"),
    (LIX, LIX_VERSION),
  ];

  // WHEN
  let keys: Vec<_> = runtimes
    .iter()
    .map(|&(binary, version)| Installation::new(binary, version).key())
    .collect();

  // THEN
  for (left, &(binary, _)) in keys.iter().zip(runtimes.iter()) {
    let shared = keys.iter().filter(|other| *other == left).count();
    assert_eq!(
      shared, 1,
      "{binary} shares its key with another runtime, so an answer it gave \
       could be served as if a different Nix had given it"
    );
  }
}

/// GIVEN the two `CppNix` 2.34.7 binaries at DIFFERENT store paths that
///   `measurement-invalidation-key.md` found in this one devshell
/// WHEN each is keyed
/// THEN the keys differ
///
/// Written because the scenario above does not check this and reads as
/// if it did. **PROVEN:** with the binary path removed from the digest
/// entirely, every other scenario in this file stayed green, because the
/// three runtimes it compares also differ in their version strings and
/// the version alone separated them. The path was unguarded and the
/// suite said otherwise.
///
/// The case is measured rather than hypothetical. That run recorded
/// `XI_NIX_BIN` pointing at `/nix/store/2gkq62yz...-nix-2.34.7/bin/nix`
/// while `PATH` discovery found `/nix/store/yr2bi0ih...-nix-2.34.7` -
/// two store paths, one version string. A store path is
/// content-addressed over the whole closure, so those are different
/// builds of 2.34.7 with different dependencies, and `--version` cannot
/// tell them apart. Keying only on the version would file one's answers
/// under the other's name.
#[test]
fn two_builds_of_one_version_at_two_store_paths_key_differently() {
  // GIVEN
  let on_path = Installation::new(CPPNIX, CPPNIX_VERSION);
  let from_xi_nix_bin =
    Installation::new("/nix/store/2gkq62yz-nix-2.34.7/bin/nix", CPPNIX_VERSION);

  // THEN
  assert_ne!(
    on_path.key(),
    from_xi_nix_bin.key(),
    "a store path is content-addressed over the whole closure, so two paths \
     are two runtimes however they answer `--version`"
  );
}

/// GIVEN one store path, and two different `--version` answers from it
/// WHEN each is keyed
/// THEN the keys differ
///
/// Separated from the scenario above because the two inputs can fail
/// independently and the store path alone looks sufficient: a Nix build
/// is content-addressed, so a new version is a new store path and
/// digesting the path would seem to cover the version. It does not cover
/// the case this guards, which is a wrapper, a symlink or a
/// `/nix/var/nix/profiles/default/bin/nix` whose target was swapped
/// under it - and `measurement-invalidation-key.md` records exactly that
/// shape in this tree, where xi's `#!` shim stands in front of three
/// real runtimes and answers `--version` for whichever one
/// `XI_NIX_BIN` names. Two design rounds reported the shim's answer as
/// the runtime's.
#[test]
fn the_key_moves_when_one_path_starts_answering_a_new_version() {
  // GIVEN
  let profile = "/nix/var/nix/profiles/default/bin/nix";
  let before = Installation::new(profile, "nix (Lix, like Nix) 2.95.2");
  let after = Installation::new(profile, "nix (Lix, like Nix) 2.96.0");

  // THEN
  assert_ne!(
    before.key(),
    after.key(),
    "one path can answer two versions over its life, so the version has to \
     reach the key on its own"
  );
}

/// GIVEN two installations whose `nix.conf` files hold different bytes
/// WHEN each is keyed
/// THEN the keys differ
///
/// `nix.conf` is where `substituters`, `trusted-users` and
/// `experimental-features` actually come from, so editing one changes
/// what the same invocation answers. design.md section 2 therefore puts
/// a content hash of each file in play into the recipe, and content
/// rather than mtime for the reason the whole key rests on: a gate in
/// front of a recomputation inherits the GATE's blindness, not the
/// computation's exactness.
#[test]
fn the_key_moves_when_a_nix_conf_changes_content() {
  // GIVEN
  let before = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::present(ETC_NIX_CONF, CONF_ONE_FEATURE)]);
  let after = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::present(ETC_NIX_CONF, CONF_TWO_FEATURES)]);

  // THEN
  assert_ne!(
    before.key(),
    after.key(),
    "a `nix.conf` edit changes what Nix answers, so it has to move the key"
  );
}

/// GIVEN the same bytes read from two different `nix.conf` paths
/// WHEN each is keyed
/// THEN the keys differ
/// AND reordering the same two files moves the key as well
///
/// WHICH file said a thing is a fact and not bookkeeping, because Nix's
/// config files have PRECEDENCE: a later file overrides an earlier one,
/// and `/etc/nix/nix.conf` is the host's word while
/// `~/.config/nix/nix.conf` is the invoking user's. That is the same
/// distinction `crates/xi-core/src/nix_trust.rs` exists to keep, and
/// it is why this sequence is NOT treated as a set the way the
/// experimental features are: for features the print order is an
/// artefact, here the order IS the fact.
#[test]
fn which_nix_conf_said_it_reaches_the_key_and_so_does_the_order() {
  // GIVEN
  let line = CONF_SUBSTITUTER;
  let from_host = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::present(ETC_NIX_CONF, line)]);
  let from_user = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::present(USER_NIX_CONF, line)]);
  let host_then_user = Installation::new(LIX, LIX_VERSION).config_files([
    ConfigFile::present(ETC_NIX_CONF, line),
    ConfigFile::present(USER_NIX_CONF, line),
  ]);
  let user_then_host = Installation::new(LIX, LIX_VERSION).config_files([
    ConfigFile::present(USER_NIX_CONF, line),
    ConfigFile::present(ETC_NIX_CONF, line),
  ]);

  // THEN
  assert_ne!(
    from_host.key(),
    from_user.key(),
    "the host's word and the invoking user's are different facts even when \
     they are the same bytes"
  );
  assert_ne!(
    host_then_user.key(),
    user_then_host.key(),
    "Nix's config files have precedence, so their order has to reach the key"
  );
}

/// GIVEN a `nix.conf` path that does not exist, and the same path
///   holding zero bytes
/// WHEN each is keyed
/// THEN the keys differ
///
/// Both describe a file that contributes no settings, so this difference
/// buys nothing but a cold start - and that is the whole argument for
/// keeping it. The asymmetry of this recipe's two failure modes is not
/// close: a key that moves when it need not costs one recomputation,
/// while a key that fails to move serves a wrong answer. Anywhere the
/// distinction is cheap, it is kept.
#[test]
fn an_absent_nix_conf_is_not_an_empty_one() {
  // GIVEN
  let absent = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::absent(USER_NIX_CONF)]);
  let empty = Installation::new(LIX, LIX_VERSION)
    .config_files([ConfigFile::present(USER_NIX_CONF, b"")]);
  let none_in_play = Installation::new(LIX, LIX_VERSION);

  // THEN
  assert_ne!(
    absent.key(),
    empty.key(),
    "a missing file and an empty one are different readings of the host"
  );
  assert_ne!(
    absent.key(),
    none_in_play.key(),
    "a path that was looked for and not found is not the same as a path that \
     was never in play"
  );
}

/// GIVEN two installations whose inputs hold the same bytes distributed
///   across DIFFERENT fields
/// WHEN each is keyed
/// THEN the keys differ
///
/// Every scenario above varies one field and leaves the rest alone, so
/// all of them would pass over a digest that simply concatenated its
/// inputs. This one does not: under concatenation `NIX_CONFIG=a` with
/// `NIX_USER_CONF_FILES=b` and `NIX_CONFIG=ab` with
/// `NIX_USER_CONF_FILES` empty are the same bytes in the same order, and
/// the second pair is not a contrivance - `nix_trust.rs` sets
/// `NIX_USER_CONF_FILES` to the empty string, so the empty value is a
/// state this tree reaches on purpose.
///
/// The same hazard reaches the sequence-valued fields: one feature
/// `ab` and two features `a`, `b` are one string either way once the
/// separators are gone.
///
/// # The two halves of the framing fail separately
///
/// This doc read as though the three cases above proved both halves,
/// and bead `xi-jaia` MEASURED that they do not. With the tags AND the
/// lengths removed from `tagged` this scenario reds. With only the
/// LENGTHS removed and the tags left in place it was 80/80 green: a tag
/// standing between two values is itself a separator, so every attack
/// that merely moves a byte from one value to its neighbour is defeated
/// by the tag rather than by the length.
///
/// The fourth case closes that direction, and it is the only one where
/// a value absorbs the TAG that follows it instead of a neighbouring
/// value. It also does NOT collide once both halves are gone, so it is
/// complementary to the first three rather than a stronger version of
/// them.
#[test]
fn the_digest_cannot_be_fooled_by_moving_bytes_between_fields() {
  // GIVEN
  for (left, right, how) in [
    (
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value("a"))
        .user_conf_files(Installation::user_conf_files_value("b")),
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value("ab"))
        .user_conf_files(Installation::user_conf_files_value("")),
      "a byte moved from one environment variable to the one beside it",
    ),
    (
      Installation::new(LIX, LIX_VERSION).experimental_features(["ab"]),
      Installation::new(LIX, LIX_VERSION).experimental_features(["a", "b"]),
      "one feature split into two",
    ),
    (
      Installation::new(LIX, LIX_VERSION)
        .config_files([ConfigFile::present(ETC_NIX_CONF, b"")])
        .nix_config(Installation::nix_config_value("")),
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value(ETC_NIX_CONF)),
      "a config path reappearing as the value of `NIX_CONFIG`",
    ),
    (
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value("x"))
        .user_conf_files(Installation::user_conf_files_value(ABSORBED_TAG)),
      Installation::new(LIX, LIX_VERSION)
        .nix_config(Installation::nix_config_value(ABSORBING_TAG))
        .user_conf_files(Installation::user_conf_files_value("y")),
      "a value swallowing the TAG of the field after it",
    ),
  ] {
    assert_ne!(
      left.key(),
      right.key(),
      "the digest collided on {how}, so it is concatenating its inputs rather \
       than framing them, and two different installations share a key"
    );
  }
}

/// GIVEN the `--version` lines the three reachable runtimes actually
///   printed
/// WHEN each installation is asked which variant it is
/// THEN Lix reads as Lix and both `CppNix` releases read as `CppNix`
///
/// The variant is DECODED from the version rather than handed in beside
/// it, which is what keeps the two from disagreeing: an installation
/// cannot be built claiming Lix out of a `CppNix` version string.
/// Decoding is also this crate's own job, which is the half of the ADR
/// that is not about invalidation at all.
///
/// The fixture strings are the bytes the runtimes printed, recorded in
/// `measurement-invalidation-key.md`, and the Lix one carries the trap:
/// `nix (Lix, like Nix) 2.95.2` CONTAINS the word `Nix`, so a reading
/// that looked for `Nix` before `Lix` would call Lix `CppNix` and be
/// wrong about the runtime whose `fingerprint` behaviour differs. That
/// is not a hypothetical confusion - two rounds of this effort
/// mis-identified the runtime in this tree, one of them by reading a
/// version through xi's `#!` shim.
#[test]
fn the_variant_is_read_out_of_the_version_the_runtime_printed() {
  for (version, expected) in [
    ("nix (Nix) 2.34.7", Variant::CppNix),
    ("nix (Nix) 2.34.8", Variant::CppNix),
    (LIX_VERSION, Variant::Lix),
    // The line as a capture actually holds it, newline and all. A
    // FIXTURE rather than a guard, and labelled so: the vendor is
    // delimited by the parens, which both fall before the newline, so
    // no reading that passes the line above can fail this one. It is
    // here because the shape a caller will hand in is worth writing
    // down, not because anything hangs on it.
    ("nix (Lix, like Nix) 2.95.2\n", Variant::Lix),
  ] {
    assert_eq!(
      Installation::new(LIX, version).variant(),
      expected,
      "{version:?} should read as {expected:?}"
    );
  }
}

/// GIVEN a `--version` line from a runtime this effort has not measured
/// WHEN its variant is read
/// THEN it reads as unknown
///
/// Unknown rather than a guess, and that is the interesting half. A
/// `CppNix` fork that printed `nix (Determinate Nix 3.11.2) 2.34.7`
/// almost certainly behaves like `CppNix`, and saying so here would be
/// a guess dressed as a reading - while every behaviour the fact store
/// branches on, `fingerprint` first among them, was measured per
/// runtime rather than per family. So an unmeasured runtime says so,
/// and a caller that needs to know can look at the version string that
/// is kept verbatim beside it.
///
/// Nothing is lost from the key by this: the version string reaches the
/// digest whole, so two unknown runtimes still key differently.
///
/// One case was dropped from this list after it failed, and the test was
/// the thing that was wrong. `nix (Nix) ` - the vendor with no version
/// number after it - was asserted to read as unknown and reads as
/// `CppNix`, which is correct: the vendor is what names the runtime, and
/// a truncated version number is a different complaint. Making the
/// reader demand a version as well would have been code written to
/// satisfy an expectation nothing had argued for.
#[test]
fn an_unmeasured_runtime_reads_as_unknown_rather_than_as_a_guess() {
  for version in [
    "nix (Determinate Nix 3.11.2) 2.34.7",
    // A wrapper printing its own line, with no parenthesised vendor at
    // all. xi ships one: `measurement-invalidation-key.md` records the
    // `#!` shim standing in front of all three real runtimes.
    "nix 2.34.7",
    "some other program entirely",
    "",
  ] {
    assert_eq!(
      Installation::new(LIX, version).variant(),
      Variant::Unknown,
      "{version:?} names no runtime this effort has measured, so it must not \
       be read as one"
    );
  }
}
