//! Turning what the operator typed into exactly one derivation, or
//! refusing to.
//!
//! > A short reference that could match more than one derivation MUST be
//! > refused rather than resolved.
//!
//! # The shape of the guarantee
//!
//! [`Catalogue::resolve`] returns a `Result`, and the error side has no
//! variant that carries a chosen answer. There is no "best match", no
//! `resolve_or_first` and no `Option` that a caller could unwrap into a
//! guess. A collision therefore cannot be silent, because the only way
//! past one is a value that says what it collided with.
//!
//! # Two kinds of reference, and only one of them is a guess
//!
//! A complete store path is the identity of a store object. It needs no
//! catalogue to disambiguate and no minimum length to be safe, so
//! [`Catalogue::resolve`] answers it without consulting either. That is
//! "the one form that is always unambiguous", and it is why the
//! length rule below is a rule about *prefixes* rather than about
//! references.
//!
//! A hash prefix is a guess that happened to be right. It is checked
//! for length first and matched second, so a prefix below the minimum
//! is refused even when the catalogue it was about to be matched
//! against holds exactly one candidate. Resolving it would be the
//! session teaching the operator that four characters are enough, in a
//! session where they happened to be.

use core::num::NonZeroUsize;

use xi_view::{Note, Outcome, PathRef};

/// Nix's base32 alphabet, which omits `e`, `o`, `u` and `t`.
///
/// Checked rather than assumed, because the check is what makes
/// `/nix/store/hello-2.12` a malformed reference rather than a store
/// path whose hash happens to be four characters long.
const NIX_BASE32: &str = "0123456789abcdfghijklmnpqrsvwxyz";

/// How many characters a nix store hash has.
const HASH_LEN: usize = 32;

/// The default store directory.
///
/// A default and not a constant: `NIX_STORE_DIR` can move the store,
/// and a hardcoded prefix would refuse a complete path in a relocated
/// store. That is the one form the requirement says must always work,
/// so it is the one place a hardcoded assumption would be worst.
pub const STORE_DIR: &str = "/nix/store";

/// Why a reference was not resolved.
///
/// # What is not a variant
///
/// Anything carrying the answer. A refusal that handed back a
/// derivation would be a collision resolved quietly with a warning
/// attached, which is the thing being forbidden.
///
/// # What this does not claim
///
/// That a caller cannot pick one anyway. [`Self::Ambiguous`] carries
/// every derivation the prefix hit, because an operator who is told
/// only that their prefix was ambiguous has to go and find the
/// candidates themselves. A caller holding that list can of course
/// take the first of them; what it cannot do is get *this crate* to do
/// it, which is the half a type can hold. Stating the limit is part of
/// the requirement: a guarantee read wider than it is, is the kind that
/// fails quietly.
///
/// ```compile_fail
/// use xi_debug::Unresolved;
/// use xi_view::{Note, Outcome, PathRef};
/// // A refusal cannot carry the thing it refused to pick.
/// let _ = Unresolved::Resolved(PathRef::store("/nix/store/aaa-a.drv"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
  /// A hash prefix shorter than the configured minimum.
  ///
  /// Refused before it is matched, so a prefix that would have hit
  /// exactly one candidate in this catalogue is refused too.
  TooShort {
    /// How many characters were given.
    given:   usize,
    /// How many are required.
    minimum: usize,
  },
  /// A hash prefix that matched more than one derivation.
  Ambiguous {
    /// Every derivation it matched, so the operator can lengthen the
    /// prefix rather than guess again.
    matches: Vec<PathRef>,
  },
  /// A hash prefix that matched nothing in the catalogue.
  Unknown {
    /// The prefix, as it was typed.
    prefix:  String,
    /// How many derivations it was matched against.
    against: usize,
  },
  /// Not a store path and not a hash prefix.
  NotAReference {
    /// What was typed.
    offending: String,
    /// Why it is neither.
    because:   String,
  },
}

impl Unresolved {
  /// The refusal as a sentence an operator can act on.
  #[must_use]
  pub fn describe(&self) -> String {
    match self {
      Self::TooShort { given, minimum } => {
        format!(
          "{given} characters is below the minimum of {minimum}; a shorter \
           prefix is refused rather than resolved, because a collision that \
           resolves is a collision nobody sees"
        )
      },
      Self::Ambiguous { matches } => {
        format!("matches {} derivations, not one", matches.len())
      },
      Self::Unknown { prefix, against } => {
        format!("`{prefix}` matches none of the {against} derivations here")
      },
      Self::NotAReference { offending, because } => {
        format!("`{offending}` is not a reference: {because}")
      },
    }
  }

  /// The refusal as a note the session can show.
  ///
  /// [`Outcome::Fail`] in every case, because every case is the
  /// session declining to act. A refusal rendered as a warning would
  /// read as something that happened anyway, which is the spelling
  /// this requirement exists to prevent.
  #[must_use]
  pub fn note(&self) -> Note {
    Note::new(Outcome::Fail, self.describe())
  }
}

impl core::fmt::Display for Unresolved {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(&self.describe())
  }
}

impl core::error::Error for Unresolved {}

/// The derivations a reference can be resolved against.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
  store:   String,
  entries: Vec<PathRef>,
}

impl Catalogue {
  /// A catalogue over the default store directory.
  #[must_use]
  pub fn of(entries: Vec<PathRef>) -> Self {
    Self::in_store(STORE_DIR, entries)
  }

  /// A catalogue over a store at `store`.
  ///
  /// Taken rather than assumed: see [`STORE_DIR`].
  #[must_use]
  pub fn in_store(store: impl Into<String>, entries: Vec<PathRef>) -> Self {
    Self {
      store: store.into(),
      entries,
    }
  }

  /// The store directory references are read against.
  #[must_use]
  pub fn store(&self) -> &str {
    &self.store
  }

  /// Everything a prefix is matched against.
  #[must_use]
  pub fn entries(&self) -> &[PathRef] {
    &self.entries
  }

  /// Resolve `reference` to exactly one derivation.
  ///
  /// A complete store path answers itself, without the catalogue and
  /// without `minimum`. Anything else is a hash prefix, and is checked
  /// for length *before* it is matched.
  ///
  /// # Errors
  ///
  /// [`Unresolved`], whose variants name which of the four things went
  /// wrong and never carry a chosen derivation.
  pub fn resolve(
    &self,
    reference: &str,
    minimum: NonZeroUsize,
  ) -> Result<PathRef, Unresolved> {
    if reference.starts_with(&self.store) {
      return self.complete(reference);
    }
    self.by_prefix(reference, minimum)
  }

  /// A reference that claims to be a complete store path.
  fn complete(&self, reference: &str) -> Result<PathRef, Unresolved> {
    let not = |because: &str| {
      Err(Unresolved::NotAReference {
        offending: reference.to_owned(),
        because:   because.to_owned(),
      })
    };

    let Some(rest) = reference
      .strip_prefix(&self.store)
      .and_then(|rest| rest.strip_prefix('/'))
    else {
      return not("it starts with the store directory but names nothing in it");
    };
    // The first component only. A path *inside* a store object is a
    // file, not a derivation, and resolving it to the object around it
    // would be the session answering a question nobody asked.
    let name = rest.split('/').next().unwrap_or(rest);
    if name != rest {
      return not("it names a file inside a store object, not the object");
    }
    let Some((hash, suffix)) = name.split_at_checked(HASH_LEN) else {
      return not("its hash is shorter than a store hash");
    };
    if !hash.chars().all(|c| NIX_BASE32.contains(c)) {
      return not("its hash is not in nix's base32 alphabet");
    }
    let Some(suffix) = suffix.strip_prefix('-') else {
      return not("its hash is not followed by `-` and a name");
    };
    if suffix.is_empty() {
      return not("it has a hash and no name");
    }

    // Answered from the reference itself. The catalogue is not
    // consulted, which is what "always" means in "the one form that is
    // always unambiguous": a complete path resolves in a session that
    // has never heard of it.
    Ok(PathRef::store(reference))
  }

  /// A reference that is a prefix of a store hash.
  fn by_prefix(
    &self,
    prefix: &str,
    minimum: NonZeroUsize,
  ) -> Result<PathRef, Unresolved> {
    if prefix.is_empty() || !prefix.chars().all(|c| NIX_BASE32.contains(c)) {
      return Err(Unresolved::NotAReference {
        offending: prefix.to_owned(),
        because:   "it is neither a store path nor a nix base32 hash prefix"
          .to_owned(),
      });
    }

    // Length first, match second. The order is the requirement: a
    // prefix below the minimum is refused even where it would have hit
    // exactly one candidate, because resolving it teaches the operator
    // that it was long enough.
    if prefix.len() < minimum.get() {
      return Err(Unresolved::TooShort {
        given:   prefix.len(),
        minimum: minimum.get(),
      });
    }

    let matches: Vec<PathRef> = self
      .entries
      .iter()
      .filter(|entry| {
        self
          .hash_of(entry)
          .is_some_and(|hash| hash.starts_with(prefix))
      })
      .cloned()
      .collect();

    match matches.as_slice() {
      [] => {
        Err(Unresolved::Unknown {
          prefix:  prefix.to_owned(),
          against: self.entries.len(),
        })
      },
      [one] => Ok(one.clone()),
      _ => Err(Unresolved::Ambiguous { matches }),
    }
  }

  /// The store hash of `entry`, when it has one.
  fn hash_of<'a>(&self, entry: &'a PathRef) -> Option<&'a str> {
    entry
      .path()
      .strip_prefix(&self.store)?
      .strip_prefix('/')?
      .get(..HASH_LEN)
  }
}
