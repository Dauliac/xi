//! A path in the Nix store, taken as its own key.

use std::{io, path::Path};

/// The default store directory.
///
/// A DEFAULT and not a constant, which is the same decision
/// `crates/xi-debug/src/resolve.rs:45-51` already made and pins with
/// `a_relocated_store_still_resolves_a_complete_path`. `NIX_STORE_DIR`
/// moves the store, and a hardcoded prefix would refuse every real path
/// on a host that has moved one - which for this recipe is worse than
/// slow. A tier whose key cannot be computed at all is a tier that is
/// absent, and the disk tier of bead `xi-watm.3.1` is built on this
/// family first, so the hardcoded form would take the whole migration's
/// first step out on such a host.
///
/// An earlier revision of this file held `/nix/store/` in a `const`
/// NAMED `NIX_STORE_DIR` - the name of the variable that moves it - and
/// `strip_prefix`ed that. It is a parameter now. The trailing slash went
/// with it, because the separator belongs to the join and not to the
/// directory.
pub const STORE_DIR: &str = "/nix/store";

/// How many characters Nix's hash encoding puts in a store path.
const HASH_LEN: usize = 32;

/// The alphabet Nix encodes a store-path hash in.
///
/// It omits `e`, `o`, `u` and `t`. Checked rather than assumed, because
/// the check is what makes `hello-2.12` a malformed path rather than one
/// whose hash happens to be five characters long.
const NIX_BASE32: &str = "0123456789abcdfghijklmnpqrsvwxyz";

/// Why a path was refused, in the voice of the sentence it completes.
///
/// Each of these is asserted by a scenario in
/// `tests/bdd_store_path.rs`, which spells the expected wording as its
/// own literal rather than importing the constant - importing it would
/// assert the code against itself, and these being private makes the
/// compiler enforce that.
///
/// NONE of the four was asserted until bead `xi-3nfe`. A 32-mutant
/// sweep blanked [`INSIDE_A_STORE_PATH`], [`NO_NAME`] and [`HASH`] to
/// the empty string and the whole suite stayed green, and [`NOT_UTF8`]
/// had no coverage at all despite being live code. The only pinned
/// refusal was the formatted `it is not under {store}/`. So the
/// argument on [`MalformedStorePath::new`] - that the message is all a
/// mis-keying consumer has to go on - held for one refusal class in
/// five.
const NOT_UTF8: &str = "its bytes are not UTF-8";
const INSIDE_A_STORE_PATH: &str =
  "it names something inside a store path rather than the store path";
const NO_NAME: &str = "it carries no derivation name after its hash";
const HASH: &str = "its hash is not 32 characters of Nix's base-32 alphabet";

/// A path in the Nix store, which is immutable for all time.
///
/// This is the output of [`crate::Recipe::StorePath`], and
/// `openspec/changes/xi-nix-fact-repository/design.md` section 2 gives
/// its key as the path string itself: FREE, because the subject is
/// already content-addressed. Every other recipe pays a digest because
/// its subject's identity is not.
///
/// # Why this parses rather than wrapping
///
/// Nothing about design.md section 2 requires a check, and a newtype
/// over any string would satisfy "the key is the path". The check is
/// here because of what this recipe's key PROMISES: it never expires.
/// A name whose target can move must therefore not be allowed to take
/// one, and the existence predicate cannot catch that case - a
/// repointed symlink still exists, so every read would validate and
/// serve the previous build's answer forever.
///
/// `./result` is that name, and it is not hypothetical: `nix build`
/// leaves one in every xi worktree, anything that resolves it spells it
/// as an absolute path, and it POINTS at a store path. Accepted here it
/// would take a never-expiring key for a target that moves on the next
/// build. What refuses it is the store-directory rule, because
/// `/home/someone/xi/result` is not under `/nix/store/`; the TARGET is
/// content-addressed, so the target is the one that may be keyed.
///
/// That narrative used to live in `tests/bdd_store_path.rs` as
/// `a_build_result_symlink_is_not_a_store_path`, and bead `xi-3nfe`
/// moved it here and removed the `#[test]`. Mutation testing could not
/// get its first assertion to fail under ANY single-rule removal, nor
/// under the removal of the directory and subpath rules together: a
/// path outside the store is over-determined, because with the
/// directory rules gone the leading directories inflate the candidate
/// hash past 32 characters and the hash rule refuses it instead. So the
/// scenario reported a guard that did not exist, which is the one
/// failure this recipe's suite is not allowed to have. The rule it was
/// reaching for is isolated by `a_bare_basename_is_not_a_store_path`,
/// the only scenario that reds when the directory rule alone is
/// deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePath {
  path: String,
}

impl StorePath {
  /// Read `path` as a path in the store at [`STORE_DIR`].
  ///
  /// # Errors
  ///
  /// [`MalformedStorePath`], as [`Self::parse_in`].
  pub fn parse(path: impl AsRef<Path>) -> Result<Self, MalformedStorePath> {
    Self::parse_in(STORE_DIR, path)
  }

  /// Read `path` as a path in the store at `store`.
  ///
  /// The store directory is taken rather than read from the
  /// environment, because reading it is IO and this crate performs
  /// none. See [`STORE_DIR`] for why it is a parameter at all, and
  /// [`crate::Env`] for the general form of the argument.
  ///
  /// # The store directory must be absolute
  ///
  /// A relative name resolves against the process's working directory,
  /// so a key built from one means a different path depending on where
  /// xi happened to be invoked - and this family's key never expires,
  /// so such a fact would be wrong forever. An earlier revision checked
  /// nothing, which bead `xi-ax51` found by probe rather than by
  /// mutant: `parse_in("nix/store", "nix/store/<hash>-hello-1.0")`
  /// returned `Ok` with that exact relative string as the key, and the
  /// `../../nix/store` spelling did too. [`Self::parse`] was never
  /// exposed to it, because it passes the absolute [`STORE_DIR`]; the
  /// exposed entry point is this one, which exists for the caller that
  /// assembled the directory from config.
  ///
  /// ONE CHECK CLOSES IT, and bead `xi-ax51` asked for two. The second
  /// was written, measured, and removed, because it took a guard away
  /// and gave none back. The record, so nobody adds it back:
  ///
  /// * The `store` check is load-bearing twice over. It refuses both probed
  ///   inputs, and it closes a second hole besides: `Path::new("")` is not
  ///   absolute (MEASURED), and an empty `store` makes `strip_prefix(store)`
  ///   succeed on every input, so `/<hash>-hello-1.0` parsed and took a key for
  ///   a path under no store directory at all.
  /// * A `path.is_absolute()` check cannot refuse anything this does not
  ///   already refuse. Once `store` is absolute, whatever survives
  ///   `strip_prefix(store)` plus a `/` begins with `store` and is therefore
  ///   absolute. The check would only ever change a MESSAGE.
  /// * And it cost the suite its one guard on the store-directory rule.
  ///   MEASURED, with a control: delete that rule with the path check in place
  ///   and only `the_refusal_names_the_path_and_the_reason` reds; delete it
  ///   with the path check gone and `a_bare_basename_is_not_a_store_path` reds
  ///   as well. A bare relative basename is the only input that isolates the
  ///   store-directory rule, and a path check standing in front of it
  ///   intercepts exactly that input. A better message is not worth a
  ///   correctness guard.
  ///
  /// THE INVARIANT THIS LEAVES, which [`Self::validity`] relies on:
  /// every accepted path is absolute, because it begins with an
  /// absolute store directory and a separator. So the observer is never
  /// handed a name that resolves against the working directory.
  ///
  /// # Errors
  ///
  /// [`MalformedStorePath`] when `path` is not a store path in `store`,
  /// which is a refusal to key rather than a failure to work out how.
  /// A caller holding one of these has handed in the wrong thing; there
  /// is no recovery that produces a key, because any key invented here
  /// would be a never-expiring key for a mutable name.
  pub fn parse_in(
    store: &str,
    path: impl AsRef<Path>,
  ) -> Result<Self, MalformedStorePath> {
    let path = path.as_ref();
    // Checked before the trailing separator is trimmed, so a store
    // spelled `/` reads as absolute rather than as the empty string it
    // trims to. The store is quoted in the message because the empty
    // store is a real input and a bare interpolation renders it
    // invisibly.
    if !Path::new(store).is_absolute() {
      return Err(MalformedStorePath::new(
        path,
        format!("the store directory {store:?} is not absolute"),
      ));
    }
    // One directory spelled two ways is one store. Without this, a
    // `store` assembled from config rather than typed refuses EVERY
    // path in it, because the join produces `store//name` and the
    // separator is then looked for twice.
    let store = store.trim_end_matches('/');
    let Some(text) = path.to_str() else {
      return Err(MalformedStorePath::new(path, NOT_UTF8.to_owned()));
    };
    let Some(rest) = text
      .strip_prefix(store)
      .and_then(|rest| rest.strip_prefix('/'))
    else {
      return Err(MalformedStorePath::new(
        path,
        format!("it is not under {store}/"),
      ));
    };
    if rest.contains('/') {
      return Err(MalformedStorePath::new(
        path,
        INSIDE_A_STORE_PATH.to_owned(),
      ));
    }
    // DO NOT write a test for this refusal's own mutant, and do not
    // "fix" its absence. Bead `xi-3nfe`'s sweep replaced this arm with
    // `unwrap_or((rest, ""))` and the mutant SURVIVED, correctly: an
    // input with no `-` then reaches the empty-name rule below and is
    // refused there, with a message that says the same thing. It is a
    // genuine equivalent mutant, so a scenario written to kill it would
    // assert the order of two rules rather than either rule.
    let Some((hash, name)) = rest.split_once('-') else {
      return Err(MalformedStorePath::new(path, NO_NAME.to_owned()));
    };
    if hash.len() != HASH_LEN
      || !hash.chars().all(|char| NIX_BASE32.contains(char))
    {
      return Err(MalformedStorePath::new(path, HASH.to_owned()));
    }
    if name.is_empty() {
      return Err(MalformedStorePath::new(path, NO_NAME.to_owned()));
    }
    Ok(Self {
      path: text.to_owned(),
    })
  }

  /// This path's key, which is the path itself.
  #[must_use]
  pub fn key(&self) -> StorePathKey {
    StorePathKey(self.path.clone())
  }

  /// Whether an answer stored about this path may still be served.
  ///
  /// `exists` is handed the path to look for rather than asked for a
  /// verdict, and that direction is the point: the RECIPE decides what
  /// is looked for, never the caller. Here the path to check and the
  /// path that was keyed coincide, so a caller passing its own verdict
  /// would be indistinguishable - and `Recipe::Derivation` is where
  /// that stops being true, since its predicate is the existence of the
  /// OUTPUT path while the value the caller holds is the `.drv`.
  ///
  /// The observation is a closure because performing it is IO. The
  /// caller supplies [`Path::try_exists`], or whatever its own store
  /// connection answers with.
  ///
  /// # Why the observation returns a `Result` and not a `bool`
  ///
  /// An earlier signature was `impl FnOnce(&Path) -> bool` and the
  /// caller supplied `Path::exists`. MEASURED, and this is bead
  /// `xi-w8yv`: a file that EXISTS inside a directory `chmod`'d `000`
  /// answers `Path::exists() == false`, while `try_exists()` answers
  /// `Err(PermissionDenied)` with errno 13, and `exists()` returns to
  /// `true` the moment the mode is restored. A `bool` has no way to say
  /// "I could not look", so the verdict was
  /// [`Validity::GarbageCollected`] for a path that had not been
  /// collected, and that variant's own doc claimed a cause it could not
  /// establish.
  ///
  /// `false` was SAFE either way - an unreadable path yields a cold
  /// MISS and never a stale serve - so this was never a wrong answer.
  /// It was about to become a wrong ACTION. The disk tier of bead
  /// `xi-watm.3.1` prunes on write and `GarbageCollected` tells the
  /// store to drop the fact, so one transient `EACCES` or `ESTALE` -
  /// an unmounting volume, a daemon or remote store, a container whose
  /// Nix store was bind-mounted away - would discard an IMMORTAL fact
  /// and then re-obtain it by running Nix against the very store that
  /// had just refused a `stat`.
  ///
  /// Taking `io::Result` keeps this crate's no-IO rule. [`io::Error`]
  /// is a TYPE, and naming a type performs nothing; every byte of IO
  /// is still the caller's, and this function still decides only WHICH
  /// path is looked at and what the answer means.
  #[must_use]
  pub fn validity(
    &self,
    exists: impl FnOnce(&Path) -> io::Result<bool>,
  ) -> Validity {
    // `self.path` is absolute, and that is INHERITED rather than
    // checked here: `parse_in` refuses a relative store directory
    // (bead `xi-ax51`), so an accepted path begins with an absolute
    // directory and a separator. The observer is therefore never
    // handed a name that resolves against whatever directory xi was
    // invoked in - which it WAS before that bead, since
    // `Path::new("nix/store/...")` resolves against the working
    // directory just as the key did.
    match exists(Path::new(&self.path)) {
      Ok(true) => Validity::Valid,
      Ok(false) => Validity::GarbageCollected,
      // The error is deliberately not carried into the verdict. The
      // caller performed the IO and still holds its `io::Error`, so it
      // can report the errno itself; what this type owes it is what the
      // READ may do, and that is identical for every errno meaning "I
      // could not look". Keeping the error out also keeps `Validity`
      // `Copy` and comparable, which is what lets a tier test compare
      // verdicts as literals.
      Err(_) => Validity::Indeterminate,
    }
  }
}

/// What a read of a stored answer about a store path is allowed to do.
///
/// This stands where every other recipe has an expiry. A store path's
/// content cannot change, so there is nothing for time to invalidate,
/// but the path can be collected out from under a stored answer - so
/// the read predicate is existence, and it is checked on READ rather
/// than on write (design.md section 2).
///
/// It is THREE-valued and not two, because an observation of a
/// filesystem has three outcomes and not two. Bead `xi-w8yv` records
/// the measurement that moved it;
/// [`StorePath::validity`] records why the observer's signature had to
/// change with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Validity {
  /// The path is still there, so an answer about it is still true.
  Valid,
  /// The path is gone, so an answer about it must be dropped.
  ///
  /// A cold MISS and never a stale serve. Naming the cause rather than
  /// calling it `Invalid` is deliberate, and it is now EARNED: the
  /// observation succeeded and found nothing, and nothing but the
  /// collector removes a store path.
  ///
  /// WHAT THIS DOC USED TO SAY, because the correction is the point:
  /// that this was "the only way a fact of this family can stop being
  /// servable, so a reader meeting the variant learns the whole
  /// invalidation rule from it". MEASURED FALSE. With a `bool`
  /// observer, a file inside a directory `chmod`'d `000` was still
  /// there and `Path::exists` answered `false`, so the reader learned a
  /// cause that had not happened. The rule is now split across this
  /// variant and [`Validity::Indeterminate`], and neither claims the
  /// other's half.
  GarbageCollected,
  /// The path could not be looked at, so the fact cannot be judged.
  ///
  /// WHAT THE STORE DOES WITH THIS, written down here because bead
  /// `xi-watm.3.1`'s prune-on-write is sequenced directly behind this
  /// recipe and needs the sentence: **serve nothing, obtain nothing,
  /// and above all drop nothing.**
  ///
  /// * Not SERVED, because the observation that would have licensed serving did
  ///   not happen. A fact is served on a verdict, never on the absence of one.
  /// * Not DROPPED, which is the whole reason the variant exists. A `StorePath`
  ///   fact is immortal and the only thing that may retire one is a successful
  ///   observation that found the path gone. An `EACCES` or an `ESTALE` is a
  ///   fact about the OBSERVER, and a store that pruned on it would discard a
  ///   correct answer it is about to be asked for again.
  /// * Not OBTAINED, because obtaining means running Nix against the same store
  ///   directory that just refused a `stat`: it buys a subprocess and the
  ///   identical failure with a worse message. The read reports its failure to
  ///   its caller rather than inventing an answer, which is the shape of a cold
  ///   miss whose obtain failed.
  ///
  /// The alternative was to obtain anyway and keep the stored fact if
  /// the obtain failed. It is not wrong, and it loses on cost: it pays
  /// a subprocess per read while the stored answer, which is still
  /// true, sits unused. Revisit it if a store is ever reachable by a
  /// route the existence observer cannot use - a daemon that can answer
  /// for a path the process may not `stat` is exactly that case, and it
  /// would make this verdict reachable while the fact is still
  /// confirmable.
  Indeterminate,
}

/// Why a path is not a path in the Nix store.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{path} is not a Nix store path: {because}")]
pub struct MalformedStorePath {
  path:    String,
  because: String,
}

impl MalformedStorePath {
  /// Refuse `path`, saying which rule it broke.
  ///
  /// The message names the PATH as well as the rule, because a
  /// consumer that mis-keyed a fact has nothing else to go on, and
  /// "not a store path" without the path is a sentence nobody can act
  /// on.
  fn new(path: &Path, because: String) -> Self {
    Self {
      path: path.to_string_lossy().into_owned(),
      because,
    }
  }
}

/// What [`StorePath::key`] produces, and the only way to produce it.
///
/// A newtype rather than a `String` for [`crate::InstallationKey`]'s
/// reason: a key composed elsewhere has to be handed this value rather
/// than any string that happens to look like one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StorePathKey(String);

impl StorePathKey {
  /// The key as it is spelled in a composed key.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}
