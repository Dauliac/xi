//! The key a duration is filed under: `(pname, system, builder)`.
//!
//! # Why not the derivation path
//!
//! A `.drv` hash covers every input, so it changes on exactly the
//! rebuilds worth comparing. Keying history by store path yields a store
//! whose hit rate equals the rate at which the comparison was not
//! needed.
//!
//! The three components are each here for a measured reason:
//!
//! * `pname`, because it is what survives the rebuild.
//! * `system`, because an aarch64 build is not a comparison for an `x86_64`
//!   one.
//! * `builder`, because comparing a laptop against a 64-core remote builder
//!   produces a delta that is entirely about the hardware. It comes free from a
//!   build start's `fields[1]`.
//!
//! Concurrency is deliberately **not** here. A derivation built at
//! `max-jobs 16` contends for cores against fifteen siblings and is
//! legitimately slower, so it is recorded against a
//! [`Sample`](crate::Sample) and suppresses the delta when it differs,
//! rather than splitting the history into buckets that never accumulate
//! enough samples to have a median.

use core::fmt;

use xi_view::Origin;

/// The characters a nix store hash is written in.
///
/// Nix's base32 alphabet, which omits `e`, `o`, `u` and `t`. It is named
/// here because recognising the hash is the whole of what lets this
/// module throw it away: a prefix left on by accident would put the hash
/// back into the key, silently, and the only symptom would be a history
/// that never hits.
const NIX_BASE32: &str = "0123456789abcdfghijklmnpqrsvwxyz";

/// How many of those characters a store hash is.
const HASH_LEN: usize = 32;

/// The derivation xi builds to submit a whole flake in one evaluation.
///
/// `crates/flake-mirror/mirror.nix` declares `name = "flake-mirror";` on
/// its aggregate, and that aggregate is itself BUILT: a measured ten
/// leaves emit eleven `actBuild` events, one per leaf plus the
/// aggregate. So without this refusal xi's own scaffolding accumulates a
/// history under a name nobody asked to build, looking like a package
/// that always finishes instantly, and skewing every statistic taken
/// over the whole history.
///
/// # Why the refusal is here rather than separable
///
/// For the reason [`is_one_filing_component`] gives: an invariant that
/// holds at the first writer has to be re-established at the second.
/// Nothing in the workspace calls into this crate yet, so a predicate a
/// caller could opt out of would be a knob with no caller, and the only
/// thing it would buy is a second answer to "is this a package".
///
/// # Why the name is written twice in the workspace
///
/// Because both manifest gates refuse the edge that would let one copy
/// serve: `tests/bdd_manifest_discipline.rs` allows `xi-view` and
/// nothing else in ANY table here, and `flake-mirror`'s gate forbids
/// everything spelled `xi-*`. The two are siblings by design and the
/// composition root is what joins them. What keeps the copies honest is
/// `crates/flake-mirror/tests/bdd_consumer_flake_text.rs`, which pins
/// the skeleton's spelling and names this constant as what a rename
/// there breaks here.
const XI_AGGREGATE: &str = "flake-mirror";

/// A package's name, with its store hash and its version discarded.
///
/// There is no constructor taking a bare name, because every name this
/// crate sees arrives inside a store path and the discarding is the
/// point.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pname(String);

impl Pname {
  /// The package name a derivation path builds, or nothing.
  ///
  /// Four things are removed, in this order:
  ///
  /// 1. every path component but the last;
  /// 2. a `.drv` suffix, so a derivation and the output it produces file under
  ///    one name;
  /// 3. the 32-character store hash and the `-` after it;
  /// 4. the version, split the way nix's own `parseDrvName` splits it: at the
  ///    first `-` whose next character is not an ASCII letter. That is what
  ///    keeps `firefox-unwrapped-115.0` as `firefox-unwrapped` and not as
  ///    `firefox`.
  ///
  /// # Why an unrecognised hash yields nothing
  ///
  /// A path whose name component does not carry a store hash returns
  /// [`None`] rather than falling back to the component as written. The
  /// fallback would be the failure that cannot be seen: the key would
  /// still be built, it would still look right, and it would contain a
  /// hash, so every lookup would miss and the display would simply go
  /// quiet. Silence that a caller can observe is the designed failure
  /// mode of this crate; silence that pretends to be a working history
  /// is not.
  ///
  /// # Why one name yields nothing whatever its shape
  ///
  /// [`XI_AGGREGATE`] is xi's own aggregate derivation. It is built like
  /// any other node of the goal graph, so it arrives here as a build of
  /// its own, and it is not a package anybody asked for.
  #[must_use]
  pub fn of_derivation(path: &str) -> Option<Self> {
    let component = path.rsplit('/').next().unwrap_or(path);
    let named = component.strip_suffix(".drv").unwrap_or(component);
    let without_hash = strip_store_hash(named)?;
    // Matched BEFORE the version split and against the whole name, so
    // the refusal is exactly the spelling the skeleton declares. The
    // aggregate carries no version; splitting first would have refused a
    // third-party `flake-mirror-1.0` along with it, which is a package
    // and does deserve a history.
    //
    // shortcut: an unversioned third-party derivation named exactly
    // `flake-mirror` is refused too, upgrade when a collection site
    // exists in the composition root, which may name both sides and can
    // therefore recognise the aggregate by its store path.
    if without_hash == XI_AGGREGATE {
      return None;
    }
    let pname = split_version(without_hash);
    is_one_filing_component(pname).then(|| Self(pname.to_owned()))
  }

  /// The name, as it will be filed.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl fmt::Display for Pname {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

/// A nix system double, such as `x86_64-linux`.
///
/// Carried verbatim. This crate does not decide what nix's systems are
/// called, for the same reason the activity model does not decide what a
/// builder is called: a validator that is narrower than the thing it
/// validates turns a working machine into a silent one. The one
/// refusal, [`is_one_filing_component`], is not an opinion about
/// platforms; it is about what can safely become a file name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct System(String);

impl System {
  /// A system double, or nothing if the string is not one word.
  ///
  /// Surrounding whitespace is trimmed; embedded whitespace is a
  /// refusal, because a system double has none and a value that does is
  /// a shell quoting accident rather than a platform. So is a value
  /// that is not a single filing component: see
  /// [`is_one_filing_component`].
  #[must_use]
  pub fn new(system: &str) -> Option<Self> {
    let trimmed = system.trim();
    (!trimmed.contains(char::is_whitespace) && is_one_filing_component(trimmed))
      .then(|| Self(trimmed.to_owned()))
  }

  /// The double, as it will be filed.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl fmt::Display for System {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

/// What a duration is filed under.
///
/// The fields are private and there is no struct literal, so a store
/// path has nowhere to be written even by a later caller who thinks it
/// would be useful.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HistoryKey {
  /// The package, hash and version already gone.
  pname:   Pname,
  /// The system it was built for.
  system:  System,
  /// Where it ran, as the build start said.
  builder: Origin,
}

impl HistoryKey {
  /// The three components, already resolved.
  #[must_use]
  pub const fn new(pname: Pname, system: System, builder: Origin) -> Self {
    Self {
      pname,
      system,
      builder,
    }
  }

  /// The key for a build of `path`, or nothing if `path` carries no
  /// recognisable package name.
  ///
  /// `builder` is an [`Origin`], which is what a build start's machine
  /// field becomes. There is no parameter for a flag, a configuration
  /// value or a hostname, because the machine is a fact of the event and
  /// anything else would be an inference dressed as one.
  #[must_use]
  pub fn of_derivation(
    path: &str,
    system: System,
    builder: Origin,
  ) -> Option<Self> {
    Some(Self::new(Pname::of_derivation(path)?, system, builder))
  }

  /// The package component.
  #[must_use]
  pub const fn pname(&self) -> &Pname {
    &self.pname
  }

  /// The system component.
  #[must_use]
  pub const fn system(&self) -> &System {
    &self.system
  }

  /// The builder component.
  #[must_use]
  pub const fn builder(&self) -> &Origin {
    &self.builder
  }
}

/// Whether `value` is a single thing that can be filed under.
///
/// Both key components become a directory or a file name the moment
/// anything persists the key. The refusal is here, where the types are
/// defined, rather than at the first writer, because the alternative is
/// an invariant that holds in this crate and has to be re-established
/// in the next one. [`store`](crate::store) is that writer, and it
/// reuses this function rather than restating it.
///
/// `..` is not hypothetical: `<hash>-...drv` is a syntactically valid
/// store path whose name component is exactly two dots, and it reached
/// `Pname("..")` before this check existed.
///
/// Crate-visible rather than private, because [`store`](crate::store)
/// asks the same question of the third component. `builder` is an
/// [`Origin`] carrying a [`String`] that `xi-nixlog` read verbatim out
/// of a build start's machine field, so `../../..` is representable
/// there and would file one key on top of another. A second copy of
/// this test next to the writer is a second answer to "can this be a
/// file name", which is the shape of defect the `Elision`, `Origin` and
/// `Outcome` duplications each cost once already.
pub(crate) fn is_one_filing_component(value: &str) -> bool {
  !value.is_empty()
    && value != "."
    && value != ".."
    && !value.contains(['/', '\\'])
    && !value.contains(char::is_control)
}

/// Remove a leading store hash and the `-` after it.
///
/// Returns [`None`] when the prefix is not 32 characters of nix base32
/// followed by `-`, which is how an input that is not a store path stays
/// out of the history rather than entering it wrong.
fn strip_store_hash(name: &str) -> Option<&str> {
  let (hash, rest) = name.split_at_checked(HASH_LEN)?;
  hash
    .chars()
    .all(|c| NIX_BASE32.contains(c))
    .then(|| rest.strip_prefix('-'))
    .flatten()
}

/// Split a store name at its version, nix's way.
///
/// `parseDrvName` cuts at the first `-` whose following character is not
/// a letter. Everything before the cut is the name.
fn split_version(name: &str) -> &str {
  let bytes = name.as_bytes();
  for (at, byte) in bytes.iter().enumerate() {
    if *byte == b'-' && !bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic)
    {
      return name.get(..at).unwrap_or(name);
    }
  }
  name
}
