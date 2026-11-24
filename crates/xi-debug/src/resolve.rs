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
//!
//! # Whose grammar decides what a complete store path is
//!
//! `nix_facts::StorePath`'s, and not this module's. This file used to
//! hold a second copy of the whole thing - its own `NIX_BASE32`, its
//! own `HASH_LEN`, its own `STORE_DIR` and its own spelling of the five
//! rules - and bead `xi-xf9e` deleted all of it.
//!
//! THE TWO COPIES HAD ALREADY DRIFTED, which is why this is a bug fix
//! and not a tidy-up. The bead and the audit that filed it both said no
//! input could be constructed that the two disagreed about. MEASURED
//! FALSE by a 168-row differential probe over eight spellings of the
//! store directory crossed with twenty-one references: 24 rows
//! disagreed, in three classes, and the first of them is an input an
//! operator can reach:
//!
//! * A store directory spelled with a TRAILING SEPARATOR - the ordinary shape
//!   of an environment variable - made this module refuse the canonical
//!   spelling of every complete path in it (`it starts with the store directory
//!   but names nothing in it`) while ACCEPTING the doubled spelling
//!   `<store>//<name>`. It had the rule exactly inverted: the doubled spelling
//!   is a second name for one path, and the single one is what Nix emits.
//!   `nix-facts` normalises the directory and gets both right, so taking its
//!   grammar fixes this rather than merely sharing it.
//! * A RELATIVE store directory resolved against whatever directory xi was
//!   invoked in. `nix-facts` refuses it, by the decision on
//!   `StorePath::parse_in`, and [`Catalogue::in_store`] records what that
//!   costs.
//! * An EMPTY store directory accepted any absolute path as a path in the
//!   store, because every string starts with the empty string.
//!
//! What this module still owns is the HASH PREFIX: how long one has to
//! be, what it is matched against, and what happens when it hits more
//! than one. A prefix is something an operator typed, not a store path,
//! so no other crate has an opinion about it. `NIX_BASE32` is the one
//! piece of vocabulary the two halves share, and
//! `tests/bdd_reference.rs` pins it to the grammar's own answer rather
//! than trusting two literals to stay equal.

use core::num::NonZeroUsize;

use nix_facts::{MalformedStorePath, StorePath};
use xi_view::{Note, Outcome, PathRef};

/// Nix's base32 alphabet, which omits `e`, `o`, `u` and `t`.
///
/// THE ALPHABET OF A PREFIX, which is all that is left of this
/// module's own vocabulary. Checked rather than assumed, because the
/// check is what makes `hello` something this crate refuses to read as
/// a hash prefix at all rather than a prefix that simply matches
/// nothing.
///
/// A complete store path's hash is checked by `nix_facts::StorePath`
/// against ITS copy of this alphabet, which is private to that crate.
/// Two copies of a literal drift, so
/// `the_prefix_alphabet_is_the_grammars_alphabet` in
/// `tests/bdd_reference.rs` asserts this one against what the grammar
/// actually accepts, character by character, rather than against the
/// other literal. That makes the duplication a guarded invariant
/// instead of a hazard, and bead `xi-xf9e` escalates the accessor that
/// would remove it outright.
const NIX_BASE32: &str = "0123456789abcdfghijklmnpqrsvwxyz";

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
  ///
  /// The default is `nix_facts::STORE_DIR`. This module held its own
  /// copy of that constant until bead `xi-xf9e`, with its own doc
  /// comment giving the same reason, and the two were a `git grep`
  /// apart from each other.
  #[must_use]
  pub fn of(entries: Vec<PathRef>) -> Self {
    Self::in_store(nix_facts::STORE_DIR, entries)
  }

  /// A catalogue over a store at `store`.
  ///
  /// Taken rather than assumed, because `NIX_STORE_DIR` can move the
  /// store and a hardcoded prefix would refuse a complete path in a
  /// relocated one - the single form this module's requirement says
  /// must always work, so the worst possible place for a hardcoded
  /// assumption. Pinned by
  /// `a_relocated_store_still_resolves_a_complete_path`.
  ///
  /// # One directory spelled two ways is one store
  ///
  /// A trailing separator is removed HERE, once, at this crate's
  /// composition root for the value. Two rules downstream read this
  /// field and they must read the same directory: [`Self::resolve`]
  /// decides from it whether a reference is a complete path or a hash
  /// prefix, and `nix_facts::StorePath::parse_in` then reads the path
  /// against it. `parse_in` normalises its own argument, so without
  /// this the two would disagree about `store` itself.
  ///
  /// MEASURED, on bead `xi-xf9e`, before the normalisation existed, and
  /// it is the reason that bead is a bug fix: with `store` spelled
  /// `/nix/store/`, this module REFUSED `/nix/store/<hash>-hello` with
  /// `it starts with the store directory but names nothing in it`, and
  /// ACCEPTED `/nix/store//<hash>-hello`. Exactly inverted. The
  /// doubled spelling is a second name for one path, which the fact
  /// store refuses because it would take a second never-expiring key;
  /// the single one is what Nix prints. A trailing separator is the
  /// ordinary shape of an environment variable, so this was reachable
  /// rather than theoretical.
  ///
  /// # A relative store directory refuses rather than guesses
  ///
  /// Not normalised here, and deliberately not refused here either.
  /// `parse_in` refuses one, so a complete reference under a relative
  /// store is answered with `the store directory "nix/store" is not
  /// absolute` rather than resolved against whatever directory xi
  /// happened to be invoked in. MEASURED on bead `xi-xf9e`: before the
  /// collapse this module ACCEPTED `nix/store/<hash>-hello` under a
  /// store of `nix/store`, and handed back a `PathRef` that means a
  /// different file per working directory.
  ///
  /// It stays a refusal at resolve time rather than becoming a
  /// `Result` here, because a catalogue is also built by
  /// [`Self::default`] and by `Session::over`, and a constructor that
  /// could fail would push a `Result` into both for an input no caller
  /// in this workspace passes. What the refusal costs is one message
  /// per reference instead of one at construction; what it buys is
  /// that the message names the directory.
  #[must_use]
  pub fn in_store(store: impl Into<String>, entries: Vec<PathRef>) -> Self {
    let store = store.into();
    // `trim_end_matches` and not `strip_suffix`, because `/nix/store//`
    // is the same hazard twice over and a single strip would leave one
    // separator behind.
    let trimmed = store.trim_end_matches('/');
    Self {
      // THE ROOT IS NOT THE EMPTY STRING, and keeping them apart is
      // the same distinction `parse_in` makes by checking absoluteness
      // BEFORE its own trim. `""` is the vacuous prefix that every
      // string starts with, and a catalogue over it must resolve
      // nothing; `/` is a real directory whose entries are the names
      // directly under it, and `parse_in("/", "/<hash>-hello")` is an
      // `Ok`. Trimming `/` to `""` would be this crate deciding the
      // grammar refuses an input the grammar accepts, which is the
      // disagreement bead `xi-xf9e` exists to remove.
      store: if trimmed.is_empty() && !store.is_empty() {
        "/".to_owned()
      } else {
        trimmed.to_owned()
      },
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
  ///
  /// The five rules are `nix_facts::StorePath`'s. This function held a
  /// second spelling of all five until bead `xi-xf9e`: strip the store
  /// directory and a separator, refuse a subpath, thirty-two
  /// characters of hash, the alphabet, a non-empty name after the
  /// hyphen. See this module's doc for the three classes of input the
  /// two spellings turned out to disagree about.
  ///
  /// WHAT THE REFUSAL SAYS CHANGED WITH IT, and that is a wording
  /// change rather than a behaviour one. `its hash is not in nix's
  /// base32 alphabet` and `its hash is shorter than a store hash` were
  /// two sentences for what the grammar states as one rule, and the
  /// grammar's version - `its hash is not 32 characters of Nix's
  /// base-32 alphabet` - names both halves. Nothing in this crate
  /// matched on the old strings;
  /// `a_malformed_store_path_is_not_a_reference` asserted the variant
  /// and the word "reference", both of which this still produces.
  fn complete(&self, reference: &str) -> Result<PathRef, Unresolved> {
    match StorePath::parse_in(&self.store, reference) {
      // Answered from the reference itself. The catalogue is not
      // consulted, which is what "always" means in "the one form that
      // is always unambiguous": a complete path resolves in a session
      // that has never heard of the derivation.
      //
      // `as_str` and not `key`: what is wanted here is the path as a
      // VALUE to hand on, and a key is what a fact would be filed
      // under. Bead `xi-3gwk` added this accessor for exactly this
      // reason, and reaching through `key()` for it is the conflation
      // that bead removed - design.md section 2 makes a key a TUPLE of
      // six things, of which `StorePathKey` is one component, so the
      // resemblance between the two spellings is a coincidence rather
      // than an interface.
      //
      // NO TEST CAN TELL THE DIFFERENCE, and that is said here rather
      // than papered over. MEASURED: the mutant that writes
      // `path.key().as_str()` here leaves all 60 scenarios green, and
      // it must, because `StorePath::key` clones the same string. It
      // is an equivalent mutant on the ANSWER and a different claim
      // about the INTERFACE. A source scan in
      // `tests/bdd_manifest_discipline.rs`'s shape was considered and
      // rejected: `.key()` is already five other things in this crate
      // - `PathMode::key` is a config key - so the scan would need an
      // exemption list per call site, and an exemption list is where
      // this kind of guard rots.
      Ok(path) => Ok(PathRef::store(path.as_str())),
      Err(refusal) => {
        Err(Unresolved::NotAReference {
          offending: reference.to_owned(),
          because:   reason_of(reference, &refusal),
        })
      },
    }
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
  ///
  /// Validated by the grammar and then sliced, rather than sliced at a
  /// length this module keeps its own copy of: `HASH_LEN` lived here
  /// for this one slice. The slice is sound because of what `parse_in`
  /// accepted - the whole of what follows the store directory is ONE
  /// component, so the text after the last separator IS that
  /// component, and the component is `<hash>-<name>` with a non-empty
  /// name - but both steps stay `Option`s rather than becoming
  /// `expect`s, because a guarantee read out of another crate's prose
  /// is not one a slice should assume.
  ///
  /// THIS IS STRICTER THAN IT WAS, and the stricter answer is the one
  /// this module already claimed to give. The old slice took the first
  /// thirty-two characters after the store directory and asked nothing
  /// else, so a catalogue entry that was NOT a store path could be hit
  /// by a prefix: `/nix/store/<hash>-hello/bin/hello` matched, and
  /// resolving a prefix to it is precisely "answering a question
  /// nobody asked" - the thing [`Self::complete`] refuses when the
  /// same spelling arrives as a reference. One rule, two answers,
  /// depending on which side of the catalogue the path was on. Pinned
  /// by `a_prefix_does_not_resolve_to_an_entry_that_is_not_a_store_path`.
  fn hash_of<'a>(&self, entry: &'a PathRef) -> Option<&'a str> {
    let text = entry.path();
    StorePath::parse_in(&self.store, text).ok()?;
    let (hash, _) = text.rsplit('/').next()?.split_once('-')?;
    Some(hash)
  }
}

/// Why a path was refused, without the path it already names.
///
/// `MalformedStorePath` exposes no accessor for its reason: its
/// `Display` is `{path} is not a Nix store path: {because}` and both
/// fields are private. [`Unresolved::describe`] already names the
/// offending reference, so carrying the whole sentence through as
/// `because` would print the path twice.
///
/// WHICH FAILURE MODE THE SURGERY HAS, since there is no way for it to
/// have none: when the prefix is not there the WHOLE sentence is kept,
/// so a change to that `Display` costs a repeated path rather than a
/// lost reason. `a_refusal_names_the_reference_once` in
/// `tests/bdd_reference.rs` pins the first branch, spelling the
/// grammar's sentence as its own literal.
///
/// THE SECOND BRANCH IS UNASSERTED, and said so rather than claimed. A
/// `MalformedStorePath` can only be got by refusing a path, and the
/// path it names is the `reference` this is called with, so no input
/// reaches the fallback through this crate's API. What would reach it
/// is an edit to `nix-facts`, which is the case it exists for; the arm
/// is a defensible default read by inspection rather than a guard, and
/// the worst it can do is name the path twice.
///
/// ESCALATED rather than settled: bead `xi-xf9e` asks for
/// `MalformedStorePath::because()` in `nix-facts`, which would delete
/// this function and the constant below outright. It is not written
/// here because that crate was read-only for this change.
fn reason_of(reference: &str, refusal: &MalformedStorePath) -> String {
  let sentence = refusal.to_string();
  sentence
    .strip_prefix(reference)
    .and_then(|rest| rest.strip_prefix(NOT_A_STORE_PATH))
    .map_or_else(|| sentence.clone(), ToOwned::to_owned)
}

/// What `nix_facts::MalformedStorePath` puts between the path and the
/// reason.
///
/// Spelled here rather than imported, because importing it is not
/// possible: it is half of a `#[error(...)]` format string in another
/// crate. [`reason_in`]'s fallback is what makes that safe.
const NOT_A_STORE_PATH: &str = " is not a Nix store path: ";
