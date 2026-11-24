//! The runtime's own identity, taken as given and digested.

use std::{
  fmt,
  path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

/// Which Nix answered, in enough detail that a different one keys
/// differently.
///
/// This is the output of [`crate::Recipe::Installation`], which
/// `openspec/changes/xi-nix-fact-repository/design.md` section 2 mixes
/// into every OTHER key. So a Nix upgrade invalidates everything, which
/// trades an unbounded correctness risk - Nix changing what an answer
/// MEANS - for a bounded cold-start cost. The mixing itself is
/// `xi_fact_store::Facts::key_of`, one crate out, because composing a
/// key means knowing which question is being asked; see
/// [`InstallationKey`] for what makes the claim checkable rather than
/// asserted.
///
/// # Taken, never sampled
///
/// Every input is handed in. Nothing here resolves a binary, runs
/// `--version` or reads a `nix.conf`, because all three are IO and this
/// crate performs none. See [`crate::Env`] for the argument, which is
/// the same one.
///
/// The resolving the caller must do is not incidental. It walks `PATH`
/// skipping anything whose first two bytes are `#!`, the way
/// `nix_command::find_real_nix_binary` does, AND it honours `XI_NIX_BIN`
/// first, because `crates/nix-command/src/lib.rs:306-313` checks that
/// variable BEFORE walking `PATH` and xi's own devshell sets it. A
/// resolver that implemented only the `PATH` half measures a runtime xi
/// is not using: `measurement-invalidation-key.md` records that exact
/// mistake, made by the script written to avoid it.
///
/// # What this identity cannot see
///
/// Declared here rather than left for a reader to find, in the manner
/// the architecture gate declares its own blind spots.
///
/// * **A path that is not valid UTF-8.** Paths reach the digest through
///   `to_string_lossy`, so two paths differing only in invalid bytes collide.
///   Accepted rather than worked around: a store path is `/nix/store/` plus a
///   base-32 hash plus a derivation name, all ASCII, and avoiding it would mean
///   either a `#[cfg(unix)]` byte path in a crate that is meant to be
///   publishable or a lossless encoding nothing here needs.
/// * **Anything the caller did not look up.** This is a digest over what it was
///   told, so a `nix.conf` the caller never read is not a `nix.conf` that does
///   not exist - it is a file this key is blind to. The recipe cannot detect
///   that, and no key can; it is a property of the sampling, which lives one
///   crate out with the rest of the IO.
///
///   What the TYPE can detect, and now does, is a whole INPUT nobody looked at.
///   See [`Self::unsampled`]: the four inputs beyond the binary and the version
///   each remember whether they were stated, and `xi_fact_store::Facts::open`
///   refuses an installation that cannot answer for all four. That is narrower
///   than the blind spot above and it is the half that was costing a composed
///   key its meaning.
/// * **A setting changed through any mechanism not listed here.** The inputs
///   are the six design.md section 2 names. A `nix.conf` that `include`s
///   another file, for instance, is covered only if the caller lists the
///   included file too.
///
///   The COUNT was right and the citation was not, which is bead `xi-npda`'s
///   finding and worth recording because a reader who checked it would have
///   found two lists that disagreed. design.md section 2's `Installation` row
///   named `variant` - which [`Self::variant`] argues at length is DERIVED and
///   deliberately not digested - and omitted `NIX_USER_CONF_FILES`, which
///   [`Self::key`] does digest. Six items either way, which is why it read as
///   correct. The row was corrected to the six this file actually feeds
///   `tagged`: `binary`, `version`, the experimental features, the `nix.conf`
///   files, `NIX_CONFIG` and `NIX_USER_CONF_FILES`.
///
///   RE-CHECKED while swap 1 below was closed, because a brief arrived
///   asserting the sentence above was still wrong and said this file repeated
///   it twice. Neither holds, and both were read rather than reasoned about:
///   design.md's `Installation` row and the tags [`Self::key`] feeds name the
///   same six, `variant` is in neither, and the claim appears HERE and
///   nowhere else in this file. Typing the two environment variables did not
///   move the list - `NixConfigValue` changes how an input is STATED and not
///   which inputs there are.
///
///   What IS still wrong is the copy in `crate::Recipe::Installation`'s own
///   doc, which was outside the partition that fixed design.md and outside
///   the one that closed swap 1. Re-read in that pass: it still names `its
///   variant` and still omits `NIX_USER_CONF_FILES`.
/// * **WHICH input a value was stated as.** Declared because it was MEASURED
///   and not because it is theoretical. Three pairs of this type's arguments
///   were mutually substitutable, so a caller that paired them wrongly got a
///   key that is WRONG and STABLE - and a stable wrong key is this recipe's
///   worst failure, because every process computes the same wrong answer and
///   nothing downstream disagrees, so the store looks healthy while it serves
///   one runtime's answers under another's name. ONE OF THE THREE IS NOW
///   CLOSED; the other two are still open and are still here because a declared
///   blind spot is worth more than a silent one.
///
///   1. **CLOSED.** [`Self::nix_config`] and [`Self::user_conf_files`] both
///      took `impl Into<String>`, so the builder chain with the two values
///      exchanged compiled with no error and no warning - both chains reported
///      [`Self::unsampled`] empty, both produced a 64-character key, and the
///      two keys differed. They now take `NixConfigValue` and
///      `UserConfFilesValue`, which are different types, and the same exchanged
///      chain answers `error[E0308]`. See `NixConfigValue` for the
///      before-and-after measurement and for why the fix needed no new export
///      line after three attempts had concluded it did.
///   2. [`Self::new`] takes `impl Into<PathBuf>` then `impl Into<String>`, and
///      a `&str` satisfies both, so `Installation::new(version, binary)`
///      compiles and keys. Bead `xi-0qif` named the first pair and not this
///      one. STILL OPEN, and the reason is partition rather than design: this
///      constructor is called with two `&str` literals THIRTEEN times from
///      `crates/xi-fact-store/tests/bdd_seam.rs`, which also NAMES
///      `Installation` in five `fn` signatures, so narrowing either parameter
///      breaks a file the fix could not be written to and splitting the type in
///      two does not help either. The same wall blocks making [`Self::key`]
///      unavailable to a partial value; design.md section 3 carries the
///      measurement, including the `error[E0624]` that names
///      `crates/xi-fact-store/src/facts.rs` as the first file past it.
///   3. [`Self::config_files`] takes the files in Nix's own precedence order,
///      so two correctly-typed files in the wrong order key wrongly too. That
///      one is held in `tests/bdd_installation.rs` by
///      `which_nix_conf_said_it_reaches_the_key_and_so_does_the_order`, which
///      pins that the order reaches the key. What no test can pin is which
///      order the CALLER meant. Not closable by a type at all: a sequence whose
///      order is meaning has no wrong-order variant to refuse.
///
///   CONTROL for all three: a genuinely ill-typed argument
///   (`Installation::new(path, 7u8)`) answers `error[E0277]` and the crate
///   fails to build, so "it compiled" above is a result and not a harness that
///   cannot fail. A planted comment compiles, so a no-op is not scored as one
///   either. Both were re-run after the first row was closed, so the row's
///   `error[E0308]` is a kill and not a build that was broken anyway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
  binary:                PathBuf,
  version:               String,
  /// Sorted and deduplicated on the way in, so the field holds a set
  /// and the key cannot depend on the order Nix happened to print.
  experimental_features: Stated<Vec<String>>,
  /// In the order Nix reads them, because that order is precedence and
  /// therefore part of the answer rather than bookkeeping.
  config_files:          Stated<Vec<ConfigFile>>,
  nix_config:            Stated<Option<String>>,
  user_conf_files:       Stated<Option<String>>,
}

/// One input, and whether anybody ever looked it up.
///
/// A `Vec::new()` and a `None` are what a builder leaves behind when a
/// step is forgotten, and they are ALSO legitimate answers - a host with
/// no experimental features, a process with `NIX_CONFIG` unset. Those
/// are two different states of the world and the old fields could not
/// hold both, so "the caller forgot" and "the caller looked and found
/// nothing" were one value. This enum is the smallest thing that
/// separates them.
///
/// It is PRIVATE and the digest cannot see it: [`Installation::key`]
/// feeds [`Self::Never`] exactly what it feeds a sampled-and-empty
/// input, so every key this type has ever produced is byte-identical to
/// the key it produces now. That is deliberate in both directions.
/// Keeping the digest stable means nothing stored goes cold for a change
/// that is about the TYPE and not about Nix; and a digest that could
/// tell the two apart would be the wrong place for the distinction
/// anyway, because a key is consulted after the damage - what has to
/// happen is that the composed key is never built at all, which is
/// [`Installation::unsampled`]'s job and `xi_fact_store::Facts::open`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stated<T> {
  /// Nobody looked. This is the absence of a sampling and not a value.
  Never,
  /// Somebody looked, and this is what they found.
  Sampled(T),
}

/// How the experimental features are named when a refusal lists them.
///
/// These four are MESSAGE text and deliberately not the digest's tags,
/// which are spelled a few lines down in [`Installation::key`]. The tags
/// are mixed into every key, so rewording one invalidates every fact
/// that carried it; these are read by whoever has to go and sample the
/// input, so they should be reworded freely when a clearer word turns
/// up. Two spellings for two jobs, because one spelling would make a
/// message improvement a cold start.
const EXPERIMENTAL_FEATURES: &str = "experimental-features";

/// How the `nix.conf` files are named when a refusal lists them.
const CONFIG_FILES: &str = "nix.conf files";

/// How `NIX_CONFIG` is named when a refusal lists it.
const NIX_CONFIG: &str = "NIX_CONFIG";

/// How `NIX_USER_CONF_FILES` is named when a refusal lists it.
const USER_CONF_FILES: &str = "NIX_USER_CONF_FILES";

/// What a caller read out of `NIX_CONFIG`.
///
/// The whole content of this type is that it is NOT
/// `UserConfFilesValue`. Two `Option<String>`-shaped environment
/// variables sit next to each other in this builder, and before these
/// two types existed `Installation::nix_config("AAA")` followed by
/// `.user_conf_files("BBB")` and the SAME CHAIN WITH THE TWO VALUES
/// EXCHANGED both compiled, at exit 0 with zero warnings, because both
/// methods took `impl Into<String>`. Both chains reported
/// [`Installation::unsampled`] empty, both produced a 64-character key,
/// and the two keys differed - which is the hazard rather than the
/// comfort. A key that is WRONG and STABLE is this recipe's worst
/// failure, because every process computes the same wrong answer and
/// nothing downstream disagrees, so the store looks healthy while it
/// serves one runtime's answers under another's name.
///
/// MEASURED both ways round, each run with a control and a decoy. With
/// `impl Into<String>` the swapped chain built at exit 0 with zero
/// warnings; with these two types it answers `error[E0308]` and the
/// crate does not compile. CONTROL, run before the change and after it:
/// `Installation::new(LIX, 7u8)` answers `error[E0277]`, so "it
/// compiled" is a result and not a harness that cannot fail. DECOY: a
/// planted comment compiles in both runs, so a no-op cannot score as a
/// kill.
///
/// # Why [`Installation::nix_config_value`] constructs it
///
/// Because a tuple-struct call would have to SPELL this type, and this
/// type has no name outside the crate: `mod recipe` is private in
/// `crates/nix-facts/src/lib.rs` and the crate root re-exports an
/// enumerated list, so `nix_facts::NixConfigValue` does not resolve.
/// design.md section 3 read that as proof these two newtypes needed two
/// new export lines and were therefore out of reach of the partition
/// that had to land them, and three attempts on bead `xi-0qif` stopped
/// there. The conclusion was WRONG, and what refutes it is a probe the
/// same section already carried: a `pub` type in a private module is
/// usable from an integration test for as long as no caller has to
/// WRITE its path, which an associated function returning it arranges.
/// Re-measured before this landed - a `pub struct ProbeTwo(String)`, an
/// associated function returning it, a method taking it, both called
/// from `tests/bdd_installation.rs` without naming the type:
/// `cargo clippy -p nix-facts --all-targets` exit 0, scenario green.
///
/// The same unnameability is why this type is written in BACKTICKS and
/// not as an intra-doc link wherever a public item mentions it. An
/// `[NixConfigValue]` link from `Installation`'s own doc raises
/// `private_intra_doc_links` and would take a reader of the rendered
/// docs to nothing, because rustdoc does not render a type the facade
/// does not export. MEASURED: written as links, the twelve mentions
/// across this file's public items produced TEN
/// `private_intra_doc_links` warnings from
/// `cargo doc -p nix-facts --no-deps`; written as code spans, that
/// command emits NONE. The file already spells
/// `xi_fact_store::Facts::key_of` the same way for the same reason, so
/// this is the existing convention and not a new one.
///
/// The cost is a longer call site. That is the hazard being made
/// visible rather than a price: the variable's name now appears beside
/// its value, which is exactly the pairing a swap gets wrong.
///
/// # What this does NOT close, measured rather than guessed
///
/// **A reading has to be typed where it is READ.** The wrapper closes
/// the swap only when it is built at the point the variable is sampled
/// and the typed value is then carried to the statement. Two locals
/// `nix_config_value("AAA")` and `user_conf_files_value("BBB")`
/// exchanged between the two statements answers `error[E0308]`; the two
/// RAW readings exchanged and each re-wrapped beside the method that
/// takes it compiles at exit 0 with zero warnings, because the wrapper
/// and the method then agree by construction. Both were written and
/// built.
///
/// So the type turns a silent wrong-and-stable key into a compile error
/// for the composition root that wraps at the read, and leaves it
/// silent for one that wraps at the use. That is a real narrowing and
/// not a closure, and it is written here because the second shape is
/// the one a caller reaches for when the first looks verbose.
pub struct NixConfigValue(String);

/// What a caller read out of `NIX_USER_CONF_FILES`.
///
/// The twin of `NixConfigValue`, which carries the argument for both.
///
/// Deliberately NOT one generic type parameterised by which variable it
/// belongs to. A `Variable<NixConfig>` and a `Variable<UserConfFiles>`
/// would refuse the same swap, and would also put the distinction
/// behind a type parameter a reader has to resolve before they can see
/// that the two call sites differ at all. Two named types cost one
/// struct each and are legible at a glance, which is the property being
/// bought.
pub struct UserConfFilesValue(String);

impl Installation {
  /// The installation at `binary` that answers `--version` with
  /// `version`.
  ///
  /// Both are required because an installation missing either is not
  /// identifiable, and an unidentifiable installation that still
  /// produced a key would hand out a key that does not move on an
  /// upgrade.
  ///
  /// # What this is NOT yet, and what refuses it
  ///
  /// The four remaining inputs are UNSAMPLED here, not empty. A value
  /// straight out of this constructor cannot open a fact store: see
  /// [`Self::unsampled`] for the list it answers with and for why the
  /// refusal lives there rather than in [`Self::key`]. That is a change
  /// from the first version of this type, where this constructor's
  /// defaults were indistinguishable from four samplings that found
  /// nothing - and where `Installation::new(binary, version)` alone
  /// therefore produced a complete-LOOKING key that could not move when
  /// a `nix.conf`, a feature set or either variable changed.
  #[must_use]
  pub fn new(binary: impl Into<PathBuf>, version: impl Into<String>) -> Self {
    Self {
      binary:                binary.into(),
      version:               version.into(),
      experimental_features: Stated::Never,
      config_files:          Stated::Never,
      nix_config:            Stated::Never,
      user_conf_files:       Stated::Never,
    }
  }

  /// The inputs nobody has sampled, in the order the digest reads them.
  ///
  /// Empty is the only state a composed key may be built from, and
  /// `xi_fact_store::Facts::open` is where that is enforced: it returns
  /// its refusal rather than a `Facts`, so a half-sampled installation
  /// has nothing to compose a key WITH. The names are
  /// `EXPERIMENTAL_FEATURES` and its three neighbours.
  ///
  /// # Why a list and not a `bool`
  ///
  /// Because the realistic mistake is forgetting ONE step of four, and
  /// a caller that is told only "incomplete" has to re-read the builder
  /// to find out which. A list also makes the per-input tracking
  /// assertable - `each_input_left_unsampled_is_named_on_its_own` in
  /// `crates/xi-fact-store/tests/bdd_seam.rs` builds four installations
  /// each missing exactly one input - and an all-or-nothing check would
  /// pass a test written against `Installation::new` alone while
  /// letting three-of-four through.
  ///
  /// # Why this is not spelled as a type instead
  ///
  /// The stronger shape is a value that cannot EXIST half-sampled: one
  /// constructor taking all six inputs at once, or a complete type that
  /// only a finished builder yields, so that [`Self::key`] is not a
  /// method a partial value has. That is the right end state and it is
  /// recorded as such in
  /// `openspec/changes/xi-nix-fact-repository/design.md` section 3. It
  /// was not taken here because it changes this type's constructor and
  /// therefore every scenario in `tests/bdd_installation.rs`, which was
  /// outside the partition this landed in; reported rather than taken,
  /// the way `Facts::open`'s own blind spot was. What IS held by the
  /// type today is the distinction the digest cannot carry, and what is
  /// held by the compiler is that `Facts::open` returns a `Result`, so
  /// no caller can ignore the refusal by accident.
  ///
  /// A SECOND attempt on bead `xi-0qif` stopped at the same wall and
  /// MEASURED where it is, so the third does not have to. A record of
  /// required fields is a new type, and a new type here is not nameable
  /// by the scenarios that must construct it: `mod recipe;` is private
  /// in `src/lib.rs` and the crate root re-exports an enumerated list,
  /// so a `pub struct` added to this file answers `error[E0425]` to an
  /// integration test and is reported as never constructed. The change
  /// needs `src/recipe.rs` and `src/lib.rs` as well, plus
  /// `crates/xi-fact-store/src/lib.rs`, which re-exports the
  /// `UnderSampled` this would delete. design.md section 3 carries the
  /// probe and the one in-partition shape that was weighed and refused.
  ///
  /// A THIRD attempt refined that measurement, because as stated it
  /// blocks more than it should. The wall is NAMING and nothing else. A
  /// `pub` type in this private module is perfectly usable from an
  /// integration test as long as no caller has to write its path: with
  /// an associated function on [`Installation`] returning it and a
  /// method taking it, `cargo clippy -p nix-facts --all-targets` exits
  /// 0 with zero warnings and the scenario passes, because
  /// `unnameable_types` is allow-by-default and `private_interfaces`
  /// does not fire on a type that is `pub` in a private module.
  ///
  /// A FOURTH attempt applied that refinement one step further than the
  /// third did, and the step was the whole of what unblocked the env-var
  /// half. The third wrote that the two newtypes "still cost two export
  /// lines, because a tuple-struct call has to spell the type" - true of
  /// a tuple-struct call and false of the change, since the caller never
  /// has to make one. [`Installation::nix_config_value`] is an
  /// associated function returning `NixConfigValue`, which is the
  /// shape the third attempt's own probe had already measured as costing
  /// nothing. So the newtypes landed inside this file, and what remains
  /// outside it is smaller than three attempts recorded.
  ///
  /// What is left is the completeness half, and it is blocked by FILES
  /// rather than by a naming rule. Making [`Self::key`] unavailable to a
  /// partial value, or narrowing [`Self::new`], breaks
  /// `crates/xi-fact-store/tests/bdd_seam.rs`: it writes
  /// `Installation::new(bin, ver)` with two `&str`s, it calls `.key()`
  /// on exactly such a value in
  /// `never_sampled_and_sampled_as_absent_digest_identically`, and it
  /// NAMES `Installation` in three `fn` signatures, so the type cannot
  /// be split into a partial one and a complete one either. That
  /// scenario going UNWRITABLE rather than red is this bead landing and
  /// not a regression - what must never happen is the DIGEST learning to
  /// tell the two apart - but it deletes a pinned guard, and with it
  /// `Stated`, [`Self::unsampled`], `Facts::open`'s `Result` and
  /// `UnderSampled` all at once. One change or none, in one partition.
  /// design.md section 3 carries the argument and the file list.
  #[must_use]
  pub fn unsampled(&self) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if matches!(self.experimental_features, Stated::Never) {
      missing.push(EXPERIMENTAL_FEATURES);
    }
    if matches!(self.config_files, Stated::Never) {
      missing.push(CONFIG_FILES);
    }
    if matches!(self.nix_config, Stated::Never) {
      missing.push(NIX_CONFIG);
    }
    if matches!(self.user_conf_files, Stated::Never) {
      missing.push(USER_CONF_FILES);
    }
    missing
  }

  /// The `nix.conf` files in play, in the order Nix reads them.
  ///
  /// A SEQUENCE and not a set, which is the opposite of
  /// [`Self::experimental_features`] and deliberately so: Nix's config
  /// files have precedence, so a later file overriding an earlier one
  /// makes the order part of what the installation answers.
  /// `/etc/nix/nix.conf` is the host's word and
  /// `~/.config/nix/nix.conf` is the invoking user's, which is the
  /// distinction `crates/xi-core/src/nix_trust.rs` exists to keep.
  #[must_use]
  pub fn config_files<I>(mut self, files: I) -> Self
  where
    I: IntoIterator<Item = ConfigFile>,
  {
    self.config_files = Stated::Sampled(files.into_iter().collect());
    self
  }

  /// The caller looked for every `nix.conf` Nix reads and there are
  /// none.
  ///
  /// A statement and not a default. It keys exactly as
  /// [`Self::config_files`] with an empty sequence does, and it exists
  /// because an empty sequence is awkward to spell through a generic
  /// `IntoIterator` and because the thing being said here is worth a
  /// name: this host has no `nix.conf` in play, as opposed to nobody
  /// having looked for one. The parallel is [`ConfigFile::absent`],
  /// which draws the same line one level down - a path looked for and
  /// not found is not a path nobody looked for.
  #[must_use]
  pub fn no_config_files(mut self) -> Self {
    self.config_files = Stated::Sampled(Vec::new());
    self
  }

  /// The experimental features this installation has enabled.
  ///
  /// Taken as a SET: the argument is sorted and deduplicated here, so
  /// the order `nix config show experimental-features` printed them in
  /// cannot reach the key. That order is not a promise, and a key that
  /// depended on it would go cold on a Nix release that reordered a
  /// list while nothing an answer depends on had changed.
  ///
  /// Replaces rather than extends, because an installation has one
  /// feature set and a second reading of it is a correction, not an
  /// addition.
  #[must_use]
  pub fn experimental_features<I, S>(mut self, features: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<String>,
  {
    let mut features: Vec<String> =
      features.into_iter().map(Into::into).collect();
    features.sort_unstable();
    features.dedup();
    self.experimental_features = Stated::Sampled(features);
    self
  }

  /// The caller asked which experimental features are enabled and the
  /// answer was none.
  ///
  /// Keys exactly as [`Self::experimental_features`] with an empty
  /// sequence does; see [`Self::no_config_files`] for why both exist.
  #[must_use]
  pub fn no_experimental_features(mut self) -> Self {
    self.experimental_features = Stated::Sampled(Vec::new());
    self
  }

  /// `NIX_CONFIG`, as the process that will invoke Nix has it.
  ///
  /// There are THREE states here and not two, which is the correction
  /// this doc comment carries: set to something, set to the empty
  /// string, and not set at all are three different questions and key
  /// differently - and "nobody read the variable" is a fourth state
  /// that is not a question at all. It used to be the DEFAULT, spelled
  /// identically to "not set", which is how an installation that had
  /// never been asked about `NIX_CONFIG` could still hand out a key.
  /// Say the third with [`Self::nix_config_unset`]; the fourth is what
  /// [`Self::unsampled`] reports and what a fact store refuses.
  ///
  /// The value arrives as a `NixConfigValue` and not as a string,
  /// which is what stops it from being the OTHER variable's value. That
  /// type carries the measurement.
  #[must_use]
  pub fn nix_config(mut self, value: NixConfigValue) -> Self {
    self.nix_config = Stated::Sampled(Some(value.0));
    self
  }

  /// Spell a `NIX_CONFIG` reading, so [`Self::nix_config`] cannot be
  /// handed the other variable's.
  ///
  /// An associated function rather than a `From` impl, and that is the
  /// load-bearing half of the choice. `impl From<&str> for
  /// NixConfigValue` would let [`Self::nix_config`] take
  /// `impl Into<NixConfigValue>` for the ergonomics, and the swap would
  /// compile again - a `&str` would convert into either variable's type,
  /// which is the state this change exists to leave. The conversion has
  /// to be NAMED for the variable or it buys nothing.
  ///
  /// It lives on [`Installation`] rather than on `NixConfigValue`
  /// because a caller outside this crate cannot name the latter; see
  /// `NixConfigValue` for the probe that measured that.
  #[must_use]
  pub fn nix_config_value(value: impl Into<String>) -> NixConfigValue {
    NixConfigValue(value.into())
  }

  /// The caller read `NIX_CONFIG` and it is not set.
  ///
  /// Keys differently from [`Self::nix_config`] with an empty string,
  /// and that distinction is `tagged_option`'s whole purpose.
  #[must_use]
  pub fn nix_config_unset(mut self) -> Self {
    self.nix_config = Stated::Sampled(None);
    self
  }

  /// `NIX_USER_CONF_FILES`, which decides which per-user `nix.conf`
  /// files Nix reads at all.
  ///
  /// Part of the QUESTION rather than of the invocation, which is the
  /// subtlety design.md section 2 names as the one a migration must not
  /// flatten. See [`Self::without_user_conf_files`] for the case that
  /// exists in this tree today.
  ///
  /// The value arrives as a `UserConfFilesValue` and not as a string,
  /// so it cannot be [`Self::nix_config`]'s. See `NixConfigValue` for
  /// the measurement that made the two types necessary.
  #[must_use]
  pub fn user_conf_files(mut self, value: UserConfFilesValue) -> Self {
    self.user_conf_files = Stated::Sampled(Some(value.0));
    self
  }

  /// Spell a `NIX_USER_CONF_FILES` reading, so [`Self::user_conf_files`]
  /// cannot be handed the other variable's.
  ///
  /// The twin of [`Self::nix_config_value`], which carries the argument
  /// for both.
  #[must_use]
  pub fn user_conf_files_value(value: impl Into<String>) -> UserConfFilesValue {
    UserConfFilesValue(value.into())
  }

  /// The caller read `NIX_USER_CONF_FILES` and it is not set, so Nix
  /// reads the invoking user's own `nix.conf`.
  ///
  /// NOT the same statement as [`Self::without_user_conf_files`], and
  /// the two are a hazard to each other's reader, so both docs say so.
  /// This one is the variable UNSET, which is the ordinary case and the
  /// one in which the user's own file counts. That one is the variable
  /// set to the EMPTY STRING, which is a deliberate instruction to Nix
  /// to read no per-user file at all. They are different questions,
  /// they get different answers, and `tagged_option` keeps their keys
  /// apart.
  #[must_use]
  pub fn user_conf_files_unset(mut self) -> Self {
    self.user_conf_files = Stated::Sampled(None);
    self
  }

  /// Ask the host what it is configured to do, not the invoking user.
  ///
  /// Spells `NIX_USER_CONF_FILES=""`, which tokenises to an empty list
  /// and so excludes the invoking user's own `nix.conf`. That is exactly
  /// what `crates/xi-core/src/nix_trust.rs:114` does and why: a trusted
  /// setting read back out of the user's own file is worthless, because
  /// any user can write `trusted-users = me` into it and the daemon
  /// ignores that line just as thoroughly as it ignores their
  /// substituters. A gate that believed the file would answer "yes" to
  /// everyone.
  ///
  /// It exists as its own method rather than leaving every caller to
  /// write `user_conf_files("")` because the empty string is the whole
  /// content of the decision, and an empty-string argument is the kind
  /// of thing a later reader tidies into an `Option::unwrap_or_default`.
  /// Named, it cannot be tidied by accident.
  ///
  /// Read [`Self::user_conf_files_unset`] before reaching for either:
  /// the variable SET TO EMPTY is this method and the variable NOT SET
  /// is that one, the two spellings look alike and they ask opposite
  /// questions about whose `nix.conf` counts.
  #[must_use]
  pub fn without_user_conf_files(self) -> Self {
    self.user_conf_files(UserConfFilesValue(String::new()))
  }

  /// Which Nix this is, read out of the version it printed.
  ///
  /// DECODED rather than taken as a seventh input, which is a departure
  /// from design.md section 2's list and the reason is worth stating.
  /// The variant is a function of the version string, so accepting it
  /// separately would make it possible to build an `Installation`
  /// claiming Lix out of a `CppNix` version - a disagreement between two
  /// inputs that no key can detect, because both would be digested and
  /// both would be wrong together.
  ///
  /// It is therefore NOT fed to [`Self::key`] either. The version string
  /// is digested whole, so a variant cannot change without the key
  /// moving, and digesting the derived value as well would add a claim
  /// to the key that no test could hold up. If this reading itself
  /// changes - a fork learns a name, say - what moved is xi's DECODE and
  /// not what Nix answered, and design.md section 2 gives a composed key
  /// its own `schema` component for exactly that.
  #[must_use]
  pub fn variant(&self) -> Variant {
    Variant::of(&self.version)
  }

  /// This installation's contribution to every key.
  ///
  /// Every input reaches it, and the framing is what makes the digest a
  /// function of the inputs rather than of the bytes they happen to
  /// concatenate to - see `tagged`, below. The one value that does NOT reach
  /// it is [`Self::variant`], which is derived from the version and
  /// therefore adds no information; that is argued where it is defined.
  ///
  /// The digest carries no format number of its own. It does not need
  /// one: a change to this encoding changes every digest it produces, so
  /// the old keys stop matching and the facts behind them go cold, which
  /// is the safe direction. design.md section 2 puts `format` and
  /// `schema` in the COMPOSED key, where they answer a different
  /// question - whether xi's own decode of an answer changed.
  ///
  /// # An UNSAMPLED input is digested as an empty one, on purpose
  ///
  /// `Stated::Never` contributes exactly what a sampling that found
  /// nothing contributes, so this digest is byte-identical to the one
  /// this type produced before it could tell the two apart. Two reasons,
  /// and the second is the load-bearing one.
  ///
  /// Keeping the bytes stable means a change about the TYPE does not
  /// invalidate a single stored fact. And a digest is the wrong place
  /// for the distinction anyway: a key is read after the fact has been
  /// filed, so a key that encoded "this was never sampled" would be a
  /// correctly-identified wrong answer. What has to happen is that the
  /// composed key is never built - which is [`Self::unsampled`] and the
  /// refusal in `xi_fact_store::Facts::open`.
  ///
  /// The equality is pinned by
  /// `never_sampled_and_sampled_as_absent_digest_identically` in
  /// `crates/xi-fact-store/tests/bdd_seam.rs`, because the tempting
  /// repair is to make the two differ and that would be a silent cold
  /// start for every family at once.
  ///
  /// # The output is pinned to a literal, so a WRONG BUT STABLE digest
  ///   reds
  ///
  /// `the_installation_digest_is_a_pinned_literal` in
  /// `tests/bdd_installation.rs` asserts one fully stated
  /// installation's key against a constant, and `CPPNIX_DIGEST` in
  /// `crates/xi-fact-store/tests/bdd_seam.rs` does the same for the
  /// composed key that carries it. Both are bead `xi-jaia` and both are
  /// derived from the framing rather than read off a run.
  ///
  /// They exist because every OTHER scenario over this function
  /// compares two keys, and a digest that is wrong but still a function
  /// of its inputs satisfies all of them. MEASURED: with `NIX_CONFIG`'s
  /// value fed under the `NIX_USER_CONF_FILES` tag and the other way
  /// round, all 76 key scenarios across the two crates stayed green. A
  /// stable wrong key is this recipe's worst failure mode, because
  /// every process computes the same wrong answer and nothing
  /// downstream disagrees, so the store looks healthy while it serves
  /// one runtime's answers under another's name.
  #[must_use]
  pub fn key(&self) -> InstallationKey {
    let mut digest = Sha256::new();
    tagged(
      &mut digest,
      "binary",
      self.binary.to_string_lossy().as_bytes(),
    );
    tagged(&mut digest, "version", self.version.as_bytes());
    if let Stated::Sampled(ref features) = self.experimental_features {
      for feature in features {
        tagged(&mut digest, "experimental-feature", feature.as_bytes());
      }
    }
    if let Stated::Sampled(ref files) = self.config_files {
      for file in files {
        tagged(
          &mut digest,
          "config-file-path",
          file.path.to_string_lossy().as_bytes(),
        );
        tagged_option(
          &mut digest,
          "config-file-contents",
          file.contents.as_deref(),
        );
      }
    }
    tagged_option(&mut digest, "NIX_CONFIG", stated_value(&self.nix_config));
    tagged_option(
      &mut digest,
      "NIX_USER_CONF_FILES",
      stated_value(&self.user_conf_files),
    );
    InstallationKey(format!("{:x}", digest.finalize()))
  }
}

/// Which Nix is installed, as far as its own `--version` line says.
///
/// It matters because the runtimes disagree about things the fact store
/// branches on. `measurement-invalidation-key.md` probed all sixteen
/// measured flake states on each of the three runtimes reachable from
/// this one devshell: `fingerprint` is present in all sixteen on both
/// `CppNix` releases and absent in all sixteen on Lix. Which one a
/// consumer gets is decided by THEIR overlay order -
/// `nix/overlays.nix:38-46` wraps `prev.nix`, and its own comment
/// documents the Lix route - so this is a property of the host and not
/// of xi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
  /// Upstream Nix, which prints `nix (Nix) <version>`.
  CppNix,
  /// Lix, which prints `nix (Lix, like Nix) <version>`.
  Lix,
  /// Something that has not been measured by this effort.
  ///
  /// Not a failure and not a fallback to `CppNix`. Every behaviour the
  /// fact store branches on was measured per RUNTIME rather than per
  /// family, so a fork nobody has probed gets no inherited answer. A
  /// caller that needs more has the version string, kept verbatim.
  Unknown,
}

impl Variant {
  /// Read the variant out of what `nix --version` printed.
  ///
  /// Matches on the parenthesised vendor, because that is where both
  /// known runtimes put their name: `nix (Nix) 2.34.7` and
  /// `nix (Lix, like Nix) 2.95.2`.
  ///
  /// Lix is tested FIRST and that order is load-bearing: Lix's vendor
  /// CONTAINS `Nix`, so a reading that looked for `Nix` first would
  /// call Lix `CppNix` - and be wrong about precisely the runtime whose
  /// `fingerprint` behaviour differs from the other two. That is the
  /// mistake two rounds of this effort made about this very tree, and
  /// `tests/bdd_installation.rs` has been seen to go red when the two
  /// branches are swapped.
  ///
  /// An earlier revision took `version.lines().next()` and trimmed the
  /// vendor, on the stated grounds that a captured `--version` carries
  /// its newline. Both were removed: the newline falls after the `)`,
  /// so the parens already delimit the vendor, and no test could be
  /// written that either step made pass. They were defensive against
  /// nothing and read as if they were defending something.
  #[must_use]
  pub fn of(version: &str) -> Self {
    let Some(vendor) = version
      .split_once('(')
      .and_then(|(_, rest)| rest.split_once(')'))
      .map(|(vendor, _)| vendor)
    else {
      return Self::Unknown;
    };
    if vendor.starts_with("Lix") {
      Self::Lix
    } else if vendor == "Nix" {
      Self::CppNix
    } else {
      Self::Unknown
    }
  }

  /// The name this variant is spelled with in a message.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::CppNix => "cppnix",
      Self::Lix => "lix",
      Self::Unknown => "unknown",
    }
  }
}

impl fmt::Display for Variant {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// One `nix.conf` Nix reads, identified by WHERE it is and WHAT it says.
///
/// The contents arrive as bytes and are digested here, which is the
/// division of labour this crate exists for: the fact store opens the
/// file, because that is IO, and this side turns the bytes into a value
/// that can be compared. Keeping the digest on this side also means the
/// bytes never have to be held or written anywhere, which matters
/// because a `nix.conf` can hold a `netrc-file` path or an access-token
/// line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
  path:     PathBuf,
  /// `None` means the path was looked for and was not there, which is a
  /// different reading of the host from a file that exists and is
  /// empty. Both contribute no settings, so keeping them apart costs at
  /// most one cold start - against a key that fails to move, which
  /// costs a wrong answer.
  contents: Option<String>,
}

impl ConfigFile {
  /// A file that exists, holding `contents`.
  ///
  /// The bytes are digested immediately and not retained.
  #[must_use]
  pub fn present(path: impl Into<PathBuf>, contents: &[u8]) -> Self {
    let mut digest = Sha256::new();
    digest.update(contents);
    Self {
      path:     path.into(),
      contents: Some(format!("{:x}", digest.finalize())),
    }
  }

  /// A file Nix would have read at `path`, which is not there.
  #[must_use]
  pub fn absent(path: impl Into<PathBuf>) -> Self {
    Self {
      path:     path.into(),
      contents: None,
    }
  }

  /// Where Nix would have read it.
  #[must_use]
  pub fn path(&self) -> &Path {
    &self.path
  }
}

/// What [`Installation::key`] produces, and the only way to produce it.
///
/// A newtype rather than a `String` so that a key composed elsewhere has
/// to be handed this value rather than any string that looks like one. A
/// composer that could pass a placeholder would silently opt its family
/// out of upgrade invalidation.
///
/// # Where the mixing happens, because this used to be a claim and not a
/// fact
///
/// This paragraph read "the installation is mixed into every other key
/// by design" while NOTHING mixed it. Bead `xi-watm.2.3` was reopened
/// for exactly that: the recipe had landed, the mixing had not, and the
/// sentence described an intention in the present tense. What it
/// describes now is `xi_fact_store::Facts::key_of` - one crate out, so
/// not linkable from here - which is the one function that composes a
/// key, and the composition cannot be reached except through a `Facts`,
/// which cannot be built without an [`Installation`]. So a key that
/// omits this value is not something a caller can ask for.
///
/// Two of the four recipes take no key at all rather than an incomplete
/// one: [`crate::Recipe::FlakeSource`] and [`crate::Recipe::Derivation`]
/// each need a subprocess before their recipe output exists, and a key
/// composed without it would be blind to the very thing it tracks. So
/// "every other key" is literal rather than approximate - every key that
/// exists carries this value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstallationKey(String);

impl InstallationKey {
  /// The key as it is spelled in a composed key.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// Feed one named record to `digest`: its tag and its value, each
/// length-prefixed.
///
/// This framing is the whole reason the helper exists rather than a
/// `format!`. Fed end to end, `NIX_CONFIG=a` with `NIX_USER_CONF_FILES=b`
/// and `NIX_CONFIG=ab` with `NIX_USER_CONF_FILES` empty produce the same
/// bytes, so two installations that differ share a key - which is the
/// wrong-build failure this recipe exists to prevent. The scenario
/// `the_digest_cannot_be_fooled_by_moving_bytes_between_fields` in
/// `tests/bdd_installation.rs` holds that shut.
///
/// # The two halves fail separately, which this doc used to blur
///
/// It said the scenario above "has been seen to fail with this framing
/// removed", which is true and reads as though either half alone were
/// covered. Bead `xi-jaia` MEASURED that they are not the same claim.
/// With both the tags and the lengths gone, that scenario reds. With
/// only the LENGTHS gone and the tags left in place, the whole suite
/// was 80/80 GREEN: a tag standing between two values is itself a
/// separator, so an attack that merely moves a byte from one value into
/// its neighbour is defeated by the tag and never reaches the length.
///
/// The length half needs a value that swallows the TAG that follows it,
/// which is the fourth case of that scenario now, and it is caught
/// independently by `the_installation_digest_is_a_pinned_literal`. The
/// reverse direction - tags gone, lengths kept - is caught by that
/// literal and by nothing else, and for a weaker reason that is worth
/// being honest about: the literal reds because the BYTES moved, not
/// because a collision was exhibited. No pair of records in the fixture
/// it is derived over shares both a tag length and a value length, so
/// no collision is available to exhibit there.
///
/// Because every record carries its own TAG as well as both lengths, the
/// stream is an unambiguous encoding of a sequence of records, and a
/// sequence-valued field needs no separate count: one more feature is
/// one more record and nothing can absorb it. An earlier revision wrote
/// such a count anyway, with a comment claiming the framing was
/// otherwise insufficient. That claim was false, no test could be
/// written that the count made pass, and it was deleted rather than
/// kept as an untestable reassurance.
fn tagged(digest: &mut Sha256, tag: &str, value: &[u8]) {
  digest.update(u64::try_from(tag.len()).unwrap_or(u64::MAX).to_be_bytes());
  digest.update(tag.as_bytes());
  digest.update(u64::try_from(value.len()).unwrap_or(u64::MAX).to_be_bytes());
  digest.update(value);
}

/// What an environment variable contributes to the digest, whether it
/// was sampled or not.
///
/// The collapse is here, in one named place, rather than inline twice:
/// `Stated::Never` and a sampling that found the variable unset both
/// come out as `None`, which is what [`Installation::key`] argues for at
/// length. Writing it once means the two variables cannot drift apart,
/// and naming it means the collapse is a line somebody can read rather
/// than a shape that falls out of two `match` arms.
fn stated_value(stated: &Stated<Option<String>>) -> Option<&str> {
  match *stated {
    Stated::Sampled(Some(ref value)) => Some(value),
    Stated::Sampled(None) | Stated::Never => None,
  }
}

/// Feed one named value that may be absent, distinguishing absent from
/// empty.
///
/// A one-byte discriminant in front of the value, so `None` is the
/// single byte `0` and `Some(v)` is `1` followed by `v`. `None` and
/// `Some("")` MUST key differently, and not as a nicety:
/// `crates/xi-core/src/nix_trust.rs:114` sets `NIX_USER_CONF_FILES` to
/// the EMPTY STRING deliberately, to ask for the host's answer instead
/// of the invoking user's self-report. Collapsing that into "unset"
/// would give the two questions one key and break trust detection,
/// which design.md section 2 names as the subtlety a migration must not
/// lose. `an_unset_variable_is_not_the_same_as_an_empty_one` in
/// `tests/bdd_installation.rs` is the guard.
///
/// This doc comment was attached to [`stated_value`] and not to this
/// function, so the file carried one paragraph describing two helpers
/// and this one had none. Nothing read it wrongly that anybody noticed;
/// it is recorded because a doc that is one item out of place is the
/// kind of thing a reader resolves by guessing.
fn tagged_option(digest: &mut Sha256, tag: &str, value: Option<&str>) {
  let mut framed = Vec::new();
  match value {
    None => framed.push(b'0'),
    Some(set) => {
      framed.push(b'1');
      framed.extend_from_slice(set.as_bytes());
    },
  }
  tagged(digest, tag, &framed);
}
