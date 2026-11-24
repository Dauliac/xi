//! What a caller can be told, chosen by what a caller can do.

use std::path::PathBuf;

use crate::Recipe;

/// Why a question did not come back as an answer.
///
/// # The variant that is not here
///
/// An earlier design carried an `Error::KeyUnavailable` whose
/// documented remedy was "fall back to `nix-command` directly". That
/// remedy is the one thing the gate class `nix-command-outside-facts`
/// forbids, in exactly the crates that would have to perform it
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 5), so
/// the variant was a self-contradiction: a caller reading it either
/// does nothing, or does the thing the build rejects. **A variant
/// whose only honest remedy is forbidden is a wrong variant**, so it
/// is absent and the test for the key failing is that the key is
/// recomputed rather than skipped.
///
/// # The variant that was here, and is gone
///
/// `Error::NoAnswerObtained` was returned by `Facts::get` for every
/// well-formed question, because [`crate::Question`] had no method that
/// could produce an answer. Its own doc said what to do about it: "an
/// error whose remedy is 'wait for a later bead' is a bug report wearing
/// a `Result`'s clothes. It should disappear in the commit that gives
/// `get` a tier to read, and if it is still here afterwards, that is a
/// finding." Bead `xi-lyxl` is that commit and this is that deletion.
///
/// The three below are what replaced it, and they are three rather than
/// one because they are three different things a caller can do. A
/// [`Self::NotAnswered`] is about the machine - a `nix` that is absent,
/// or a store that refused - and the sentence it carries is from Nix. A
/// [`Self::Absent`] is about the SUBJECT: Nix answered, and its answer
/// means the thing asked about is not in the store. A
/// [`Self::Unreadable`] is about xi: Nix answered and xi could not read
/// what it said, which is a defect in a decode or a schema that moved
/// under us, and no operator action fixes it.
///
/// # The variant that was MISSING, and the conflation that put it here
///
/// [`Self::Absent`] is bead `xi-pbj1`. Before it, an absent store path
/// came back as [`Self::Unreadable`] on BOTH supported runtimes,
/// measured end to end - and that variant's own doc says "the remedy is
/// never an operator's". An absent store path is precisely an
/// operator-fixable condition: the path was garbage-collected, or never
/// built, or named wrongly. So the error sent the operator away and sent
/// a maintainer hunting a decode bug that did not exist.
///
/// NOTE THE PRECEDENT, because this is one layer up from a decision
/// already taken. Bead `xi-w8yv` established that
/// [`crate::StorePath::validity`] must tell ABSENT apart from
/// UNREADABLE, since `Path::exists()` answers false for a file inside an
/// unreadable directory, and a third verdict was added for exactly that.
/// The obtaining path reintroduced the conflation, and this is the same
/// distinction restated where a caller of `get` meets it.
///
/// The condition this module states for adding a variant - a failure
/// naming something only the store knows - is met: only the store knows
/// it asked, and the first sentence above is the whole of what a
/// variant has to earn.
///
/// # Why they live in THIS crate when only the store can produce them
///
/// An error variant is a TYPE and a type performs no IO, so it belongs
/// on this side of the seam; it is also what a consumer matches on, and
/// a consumer names this crate. One error type for one call is the
/// depth this design is argued from (design.md section 3): a consumer
/// that had to match two error types to make one call would learn two
/// where one does.
///
/// THE CONDITION UNDER WHICH THAT STOPS HOLDING, written down so the
/// split is a decision rather than a drift. `crates/xi-fact-store`'s
/// own `Facts::get` doc anticipated "a store error that carries a decode
/// error of this type" once the store grew failures of its own, and
/// named two: a refused subprocess and an unreadable state dir. The
/// first is [`Self::NotAnswered`] and it is spellable here, because
/// everything it names - the question, the recipe, the runtime - is this
/// crate's vocabulary. The second is NOT: a state directory is the
/// store's own and this crate has no word for one. So the split lands
/// with the disk tier of bead `xi-watm.3.1`, and not before.
///
/// # Not `non_exhaustive`
///
/// Adding a variant here is a breaking change on purpose. The variant
/// set is this module's statement about what a caller can DO, so a
/// caller should have to look at a new one and decide, rather than
/// fall silently into a wildcard arm it wrote for a different world.
#[derive(Debug, thiserror::Error)]
pub enum Error {
  /// The invocation that would have answered did not.
  ///
  /// It carries the runtime because the first question anyone asks of
  /// an unexpected answer is which `nix` answered, and in this tree
  /// that question has a non-obvious answer: three runtimes are
  /// reachable from one devshell and `XI_NIX_BIN` picks between them.
  #[error(
    "{nix:?} did not answer {family}/{discriminant} ({recipe}): {because}"
  )]
  NotAnswered {
    /// The family of the question that was asked.
    family:       &'static str,
    /// How that question's subject was identified.
    recipe:       Recipe,
    /// Which instance within the family was asked for.
    discriminant: String,
    /// The `nix` binary that was asked.
    nix:          PathBuf,
    /// What went wrong, in the runner's own words.
    because:      String,
  },
  /// Nix answered, and its answer means the subject is not there.
  ///
  /// THE REMEDY IS AN OPERATOR'S, which is the whole reason this is not
  /// [`Self::Unreadable`]: the path was garbage-collected, or was never
  /// built, or was named wrongly, and all three are things the person
  /// holding the terminal can act on. Nothing is wrong with xi.
  ///
  /// It is reachable from BOTH supported runtimes, which is not
  /// automatic, because the two say it differently. MEASURED on this
  /// machine with one absent store path and one argv, both exiting 0:
  /// `CppNix` 2.34.7 answers `{"<path>":null}` - the subject is a key
  /// whose value is `null` - while Lix 2.95.2 answers
  /// `[{"path":"<path>","valid":false}]`. A decode that recognised one
  /// signal would report absence on one supported machine and a decode
  /// defect on the other. See [`crate::ClosureSize::decode`], which
  /// reads both.
  ///
  /// A fact is NOT retained for this, and that falls out of the tier
  /// rather than needing a rule: a tier holds answers and this is not
  /// one. It matters because a path can come back - `nix build` puts it
  /// there - and a store that had filed "absent" would keep saying so.
  #[error(
    "{nix:?} says {family}/{discriminant} ({recipe}) is not in its store"
  )]
  Absent {
    /// The family of the question that was asked.
    family:       &'static str,
    /// How that question's subject was identified.
    recipe:       Recipe,
    /// Which instance within the family was asked for, which for a
    /// store-path question is the path that is not there.
    discriminant: String,
    /// The `nix` whose store does not hold it.
    nix:          PathBuf,
  },
  /// Nix answered, and xi could not read what it said.
  ///
  /// The remedy is never an operator's. Either a decode is wrong, or
  /// the shape of Nix's output moved - which this tree has MEASURED
  /// happening between two supported runtimes rather than between two
  /// releases: `nix path-info --json` answers with a JSON object keyed
  /// by store path on `CppNix` 2.34.7 and with a JSON array of records
  /// on Lix 2.95.2.
  #[error(
    "could not read what {nix:?} said about {family}/{discriminant} \
     ({recipe}): {because}"
  )]
  Unreadable {
    /// The family of the question that was asked.
    family:       &'static str,
    /// How that question's subject was identified.
    recipe:       Recipe,
    /// Which instance within the family was asked for.
    discriminant: String,
    /// The `nix` binary whose output could not be read.
    nix:          PathBuf,
    /// Why the decode refused, in the question's own words.
    because:      String,
  },
}

/// What a decode produces when it produces no answer.
///
/// # Why this is not a `String`, which is what it was
///
/// [`crate::Question::decode`] used to refuse with a sentence, and
/// [`Error::Unreadable`] is what the store wrapped every sentence in.
/// That made ONE reading of Nix's output - "it answered, and its answer
/// means the subject does not exist" - indistinguishable from "it
/// answered and I could not parse it", even though the two send
/// different people to different places. Bead `xi-pbj1` is that
/// distinction, and it has to be made HERE because the decode is the
/// only thing that can read the answer: the store sees bytes and an exit
/// status, and MEASURED on both supported runtimes the exit status for
/// an absent store path is 0.
///
/// # Why it is told apart by a VARIANT and not by a sentence
///
/// The store has to branch on it, and branching on a sentence means
/// matching on prose somebody will reword. A variant also makes the set
/// of readings a decode may report finite and reviewable, which is the
/// same argument [`Error`] makes about not being `non_exhaustive`.
///
/// # The two names next to each other, deliberately
///
/// [`Self::Absent`] and [`Error::NotAnswered`] are easy to read as the
/// same thing and are not. [`Error::NotAnswered`] is the INVOCATION
/// failing - no `nix`, a store that refused, a non-zero exit - and
/// nothing was decoded at all. This type is only ever produced by a
/// decode, so reaching it means the invocation SUCCEEDED and its output
/// is what says the subject is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
  /// Nix answered, and its answer means the subject does not exist.
  ///
  /// A unit variant because that is the whole of what a decode knows. A
  /// decode does not know which `nix` produced the bytes or which
  /// `Facts` asked for them, and the store supplies both when it turns
  /// this into [`Error::Absent`].
  Absent,
  /// Nix answered and the bytes could not be read, saying why.
  ///
  /// The sentence is the one the old `String` channel carried, so a
  /// decode that has nothing new to say keeps saying it the same way.
  Unreadable(String),
}

impl From<String> for NoAnswer {
  /// Read a bare sentence as a refusal to READ the answer.
  ///
  /// It exists so that a decode's `?` on a `Result<_, String>` - which
  /// is what `serde_json` and `String::from_utf8` hand back after a
  /// `map_err` - keeps working without naming this type, and so that
  /// adding [`NoAnswer::Absent`] did not touch any decode that has no
  /// notion of absence. The DEFAULT reading of an unlabelled sentence is
  /// the conservative one: a sentence that does not say the subject is
  /// missing must not be taken to mean it is.
  fn from(because: String) -> Self {
    Self::Unreadable(because)
  }
}
