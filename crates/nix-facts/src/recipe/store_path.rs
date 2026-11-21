//! A path in the Nix store, taken as its own key.

use std::path::Path;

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
/// serve the previous build's answer forever. `./result` in any xi
/// worktree is that name, which is why `tests/bdd_store_path.rs` spells
/// it out.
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
    // One directory spelled two ways is one store. Without this, a
    // `store` assembled from config rather than typed refuses EVERY
    // path in it, because the join produces `store//name` and the
    // separator is then looked for twice.
    let store = store.trim_end_matches('/');
    let path = path.as_ref();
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
  /// caller supplies `Path::exists`, or whatever its own store
  /// connection answers with.
  #[must_use]
  pub fn validity(&self, exists: impl FnOnce(&Path) -> bool) -> Validity {
    if exists(Path::new(&self.path)) {
      Validity::Valid
    } else {
      Validity::GarbageCollected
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Validity {
  /// The path is still there, so an answer about it is still true.
  Valid,
  /// The path is gone, so an answer about it must be dropped.
  ///
  /// A cold MISS and never a stale serve. Naming the cause rather than
  /// calling it `Invalid` is deliberate: this is the only way a fact of
  /// this family can stop being servable, so a reader meeting the
  /// variant learns the whole invalidation rule from it.
  GarbageCollected,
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
