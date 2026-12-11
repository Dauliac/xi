//! How big the closure of a store path is: the first real question.

use serde_json::Value;

use crate::{Invocation, NoAnswer, Question, Recipe, StorePath};

/// The field Nix spells a closure size in.
///
/// A `const` rather than a literal at the use site because
/// `tests/bdd_closure_size.rs` spells it as its OWN literal and must not
/// be able to import this one: a decode asserted against the name it
/// reads is a decode asserted against itself.
const CLOSURE_SIZE: &str = "closureSize";

/// The field Lix names the subject of a record with.
///
/// `CppNix` has no such field, because it makes the store path the
/// record's KEY instead. See [`ClosureSize::decode`] for the
/// measurement.
const PATH: &str = "path";

/// How many bytes the closure of one store path occupies.
///
/// # Why this is the first question with a real invocation
///
/// It is the cheapest honest one. Its recipe is
/// [`Recipe::StorePath`], whose key is the path itself and therefore
/// FREE (`openspec/changes/xi-nix-fact-repository/design.md` section 2),
/// and whose fact never expires, so the mechanism bead `xi-lyxl` landed
/// can be proven end to end without the two recipes that need a
/// subprocess before a key exists. Section 6 of the same document
/// insists on that ordering: "prove the memo end to end on free keys,
/// then prove the disk format on the family that cannot go stale, and
/// only then introduce a key that costs a subprocess."
///
/// It is also a question xi already asks. `crates/xi-nixos`'s
/// `generations.rs` runs `nix path-info -Sh --json` for a closure size
/// in two places, which is the migration this family exists for; the
/// `-h` there is human-readable formatting, and formatting a number is
/// not a fact.
///
/// # Why the answer is immortal, which is what licenses never expiring
///
/// A store path's content cannot change, and its closure is the set of
/// paths reachable through its references, which are recorded at
/// registration and are equally immutable. So the only thing that can
/// happen to this answer is that the path is collected, and that is the
/// read predicate [`crate::Validity`] carries rather than an expiry.
///
/// NOT YET CONSULTED, and said here rather than left to be assumed.
/// `xi_fact_store::Facts::get` does not call [`crate::StorePath::validity`]
/// before serving a held answer. What that costs is bounded and is not a
/// wrong answer about the closure: the size of a collected path's
/// closure is still what it was, so a served answer is true about the
/// content and stale only about the path's presence. A consumer that
/// needs the path to BE there asks that separately. The predicate earns
/// its wiring with the disk tier of bead `xi-watm.3.1`, where a stored
/// fact outlives the process and prune-on-write is what reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureSize {
  path: StorePath,
}

impl ClosureSize {
  /// Ask how big `path`'s closure is.
  ///
  /// It takes a [`StorePath`] and not a string, so the refusal that
  /// type performs has already happened: a question cannot be built
  /// about `./result`, whose target moves on the next build and which
  /// must therefore never take a never-expiring key.
  #[must_use]
  pub const fn of(path: StorePath) -> Self {
    Self { path }
  }

  /// The path this question is about.
  #[must_use]
  pub const fn path(&self) -> &StorePath {
    &self.path
  }
}

impl Question for ClosureSize {
  type Answer = u64;

  const FAMILY: &'static str = "nix.store-path.closure-size";
  const RECIPE: Recipe = Recipe::StorePath;

  fn discriminant(&self) -> String {
    self.path.as_str().to_owned()
  }

  /// `nix path-info --json --closure-size <path>`, plus the one feature
  /// that makes `nix path-info` exist.
  ///
  /// `--extra-experimental-features nix-command` is passed for the
  /// reason `nix_command::FLAKE_EVAL_FEATURES` is passed on every pure
  /// eval: the machine being asked may be a fresh install whose
  /// `nix.conf` enables nothing, and a question that cannot run there is
  /// worse than one that states its requirement. MEASURED accepted by
  /// both runtimes on this machine, `CppNix` 2.34.7 and Lix 2.95.2.
  ///
  /// `--json-format 1` is NOT passed, and this is the same shape as the
  /// `fingerprint` finding that cost design.md section 1 its first key.
  /// `CppNix` 2.34.7 warns on stderr that `--json` without it is
  /// deprecated; Lix 2.95.2 answers `error: unrecognised flag
  /// '--json-format'` and exits 1. MEASURED, both. A flag that exists on
  /// one supported runtime and fails the invocation on another cannot be
  /// part of a recipe, so the deprecation warning is inherited
  /// deliberately and the day `--json` stops working on `CppNix` is the
  /// day this question needs a per-runtime argv.
  ///
  /// `--closure-size` rather than `-S`, because both work on both
  /// runtimes (MEASURED) and the long form says what it asks for in a
  /// key that an operator reads back.
  fn ask(&self) -> Invocation {
    Invocation::new([
      "path-info",
      "--json",
      "--closure-size",
      "--extra-experimental-features",
      "nix-command",
      self.path.as_str(),
    ])
  }

  /// Read the closure size out of one of the TWO shapes Nix answers in.
  ///
  /// # The two shapes, which are the reason this is not a derive
  ///
  /// MEASURED on this machine, one store path, the same argv, the two
  /// runtimes `XI_NIX_BIN` and `PATH` resolve to here. Both fixtures are
  /// committed verbatim under `tests/fixtures`.
  ///
  /// * `CppNix` 2.34.7 answers a JSON OBJECT whose keys are store paths:
  ///   `{"/nix/store/...-source": {"closureSize": 6840, ...}}`, and ends its
  ///   output with a newline.
  /// * Lix 2.95.2 answers a JSON ARRAY of records, each naming its own subject:
  ///   `[{"closureSize": 6840, "path": "/nix/store/...-source", ...}]`, and
  ///   ends its output with the closing bracket and no newline.
  ///
  /// This is the same hazard as the `fingerprint` measurement in
  /// design.md section 1, one layer down: a decode written against
  /// either runtime alone is a decode that works on some supported
  /// machines and not others. It is also the clearest argument there is
  /// for mixing the installation into every key - what Nix's answer
  /// MEANS moves between runtimes, so a fact keyed without the runtime
  /// that produced it would be read back under a different shape's
  /// assumptions.
  ///
  /// # The subject is CHECKED and not assumed
  ///
  /// Both shapes name which path each record is about, and this looks
  /// for the one that was asked. A decode that took the only record, or
  /// the first, would answer about the wrong path the day an invocation
  /// carries two - and `nix path-info` takes any number of paths, so
  /// that day is one argument away. The check costs a string comparison
  /// against a path this question already holds.
  ///
  /// # Errors
  ///
  /// A sentence, as [`Question::decode`] requires: the bytes are not
  /// JSON, the JSON is neither shape, no record names the path that was
  /// asked about, or the record carries no non-negative integer
  /// closure size.
  fn decode(&self, answer: &[u8]) -> Result<u64, NoAnswer> {
    let subject = self.path.as_str();
    let said: Value = serde_json::from_slice(answer)
      .map_err(|why| format!("{subject} is not described by JSON: {why}"))?;
    let record = match said {
      // CppNix: the subject is the key.
      Value::Object(by_path) => by_path.get(subject).cloned(),
      // Lix: the subject is a field.
      Value::Array(records) => {
        records.into_iter().find(|record| {
          record.get(PATH).and_then(Value::as_str) == Some(subject)
        })
      },
      _ => {
        return Err(
          format!(
            "the answer about {subject} is neither an object keyed by path \
             nor an array of records"
          )
          .into(),
        );
      },
    };
    let record = record
      .ok_or_else(|| format!("the answer describes no path {subject}"))?;
    record
      .get(CLOSURE_SIZE)
      .and_then(Value::as_u64)
      .ok_or_else(|| {
        NoAnswer::from(format!(
          "the record for {subject} carries no {CLOSURE_SIZE}"
        ))
      })
  }
}
