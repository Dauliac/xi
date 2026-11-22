//! The one entry point.
//!
//! Was `crates/nix-facts/src/facts.rs` until bead `xi-c39m`. It moved
//! because [`Facts::get`] OBTAINS a fact and that crate performs no IO, so
//! the `get` written there could only ever fail; the crate docs carry the
//! full account.

use nix_facts::{Env, Error, Question};

/// The facts xi has learned from Nix, read by question type.
///
/// One constructor and one reader is the whole interface a consumer
/// learns, which is the depth this module is argued from
/// (`openspec/changes/xi-nix-fact-repository/design.md` section 3).
///
/// # There is deliberately no `trait FactStore`
///
/// This is a concrete struct and cannot be swapped, and that is the
/// point rather than an oversight. A swappable store hands every
/// consumer the power to inject one that lies - which destroys the
/// exact property the module exists to provide, since the property is
/// "a stale fact is never served" and a substitute implementation is
/// under no obligation to provide it. One adapter is a hypothetical
/// seam; here the "variation" is a capability nobody should have.
///
/// Testability does not need it. A fact is a plain value, so a test
/// constructs the answer it wants directly and asserts over it, and
/// the invalidation rules are reachable from that literal with no Nix
/// at all. That is what buying three crates bought.
pub struct Facts {
  env: Env,
}

impl Facts {
  /// Open the facts that are true of `env`.
  ///
  /// Takes the `Env` rather than sampling one. See [`Env`] for why
  /// that is load-bearing and not a convenience.
  #[must_use]
  pub const fn open(env: Env) -> Self {
    Self { env }
  }

  /// Answer `q`.
  ///
  /// Dispatch is by TYPE: the family, the recipe and the answer type
  /// all come from `Q` rather than from anything this function
  /// matches on, so adding a question changes no interface and gives
  /// no existing caller anything new to read. See [`Question`].
  ///
  /// # Errors
  ///
  /// Today, always, and structurally rather than as a gap in this
  /// function. The reason CHANGED with this file's home and the old one
  /// is worth recording, because it is what made the move necessary: in
  /// `crates/nix-facts` the reason was that the crate performs no IO,
  /// which is a reason no code there could have removed. Here IO is
  /// allowed, and what is missing instead is that [`Question`] has no
  /// method that can produce an answer, so a cold miss has nothing to
  /// call and no tier would have anything to retain. Every ask returns
  /// [`Error::NoAnswerObtained`], naming the question it came from.
  ///
  /// That is worth having before it works. A consumer compiled against
  /// this signature is compiled against the final one, so the migration
  /// in design.md section 6 can move call sites across while the old
  /// door is still open - and because nothing can yet be served, no
  /// step of it can accidentally serve something stale.
  pub fn get<Q: Question>(&self, q: &Q) -> Result<Q::Answer, Error> {
    Err(Error::NoAnswerObtained {
      family:       Q::FAMILY,
      recipe:       Q::RECIPE,
      discriminant: q.discriminant(),
      nix:          self.env.nix().to_path_buf(),
    })
  }
}
