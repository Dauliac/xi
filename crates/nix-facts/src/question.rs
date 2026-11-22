//! One question, one type, one file.

use crate::Recipe;

/// Something xi can ask about Nix, together with what the answer is.
///
/// # Why this is a trait and not a variant
///
/// The store's `get` - `xi_fact_store::Facts::get`, one crate out and
/// so not linkable from here - is indexed by this trait's implementor
/// rather than matching on an enum, and that exclusion is structural
/// rather than a doc comment
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 3). An
/// enum of questions is one type that every family has to be added to,
/// so "ask Nix anything" accumulates behind one entry point and the
/// entry point's signature has to widen to carry the union of every
/// answer. Here a new family is a new file: one type, one `impl`, no
/// change to any interface and nothing for an existing caller to read.
///
/// The cost is that a question cannot be chosen at runtime from a
/// string. That is accepted, and it is the half of the trade a reader
/// should know about, because it means a `--json` flag cannot be
/// handed a family name and asked to go fetch it.
///
/// # What is missing, and it is a gap rather than a choice
///
/// There is NO method here that produces an [`Self::Answer`]. The trait
/// is quoted verbatim from design.md section 3, which fixes it at an
/// associated type, two associated constants and
/// [`Self::discriminant`], none of which can build an answer. So the
/// store's `get` cannot return `Ok` for any question yet, and today it
/// does not.
///
/// This is left as the design wrote it rather than patched over,
/// because the shape of the missing method is the next real decision
/// and guessing it here would commit the bead that lands the first
/// question to the guess. It takes the bytes some other crate
/// obtained, since this one performs no IO, and the open question is
/// what "bytes" is: `&[u8]` is what a process writes and what a path
/// on Linux is allowed to be, while `&str` is what `serde_json` wants
/// and would move the UTF-8 decision out of each question and into the
/// seam.
/// Whichever it is, it belongs on this trait, since dispatch is by
/// type and so the decode has to hang off the type too.
///
/// The thing it must NOT be is an answer handed in through
/// [`crate::Env`]. An `Env` that could carry answers is a swappable
/// store wearing data's clothes, and it would hand every consumer the
/// power to inject a lying one - which is the exact capability the
/// absence of a `trait FactStore` exists to withhold.
pub trait Question {
  /// What this question comes back as.
  ///
  /// It is per-question rather than a shared union, so a caller of
  /// `get` gets the one type it asked about and never has to unwrap a
  /// variant it knows cannot occur.
  type Answer;

  /// The family of questions this one belongs to.
  ///
  /// Mixed into the key, so it partitions facts: two questions with
  /// the same discriminant and different families cannot collide.
  /// Stable across releases by intent, since renaming one invalidates
  /// every fact in its family.
  const FAMILY: &'static str;

  /// How the subject of this question is identified.
  ///
  /// Chosen by the question's author, never by the caller. See
  /// [`Recipe`].
  const RECIPE: Recipe;

  /// What distinguishes this instance from the others in its family.
  ///
  /// A `String` rather than a borrow because most discriminants are
  /// built rather than stored: a question about a flake output is
  /// keyed by an attribute path it assembles, not by a field it holds.
  /// The allocation is once per ask, against a key computation that is
  /// at minimum a digest and at worst a subprocess.
  fn discriminant(&self) -> String;
}
