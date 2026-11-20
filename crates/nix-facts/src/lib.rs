//! The typed representation of what Nix said, and the decode into it.
//!
//! A FACT is one piece of state xi learned from Nix, carried together
//! with the identity of the thing it was learned about. This crate owns
//! the types those facts are expressed in and the decode from Nix's own
//! output into them. It is the DATA facade's vocabulary: consumers name
//! it, and it names no consumer.
//!
//! # The one rule it lives by
//!
//! **It names no `xi-*` crate and it performs no IO.** The two halves are
//! NOT equally enforced, and saying which is which is the point of this
//! paragraph.
//!
//! The first half is CHECKED. `tests/bdd_manifest_discipline.rs` fails the
//! build on a dependency that was not argued for, and on any `xi-*` name in
//! any dependency table in any spelling - including Cargo's RENAME form,
//! where the key is an alias and a `package` value carries the real crate
//! name. That spelling was a live bypass when this crate was first written:
//! the scanner read keys and headers only, so a renamed edge to the view
//! facade resolved for real while four scenarios stayed green. It is
//! covered now, and the fixture records the proof.
//!
//! The second half is ASSERTED, not checked, and a draft of this very
//! paragraph claimed otherwise. A manifest cannot carry it: this crate
//! names `nix-command`, whose whole job is to spawn a process, so no
//! dependency rule can conclude anything about IO.
//! `tests/bdd_manifest_discipline.rs` says exactly that where it lists what
//! the manifest does not imply, so the test was honest while this file was
//! not. What carries the second half instead is the gate class
//! `nix-command-outside-facts` (design.md section 5) plus review. A source
//! scan over this crate for the filesystem and process modules would make
//! it checkable, the way the architecture gate's stream class already is.
//!
//! The reason is a test surface, not tidiness
//! (`docs/adr/0001-three-crates-for-nix-state.md`). Decode is verified
//! against output captured verbatim from a real `nix` invocation and
//! needs no Nix store. Invalidation is verified by CONSTRUCTING state
//! that ought to be stale, which needs no Nix at all - but only while
//! the construction does not have to go through something that runs
//! Nix. Fold the two together and the invalidation test has to own a
//! flake and a way to dirty it, so in practice it does not get written,
//! and invalidation is the half that can serve a wrong answer in
//! silence.
//!
//! So the lifetime of a fact, the staleness decision and every
//! invocation live in the fact store, one crate out. Nothing here
//! spawns a process, reads a path or samples an environment.
//!
//! # The seam
//!
//! [`Question`], [`Recipe`], [`Env`] and [`Facts`] are the interface
//! agreed in `openspec/changes/xi-nix-fact-repository/design.md`
//! section 3. The bead that created this directory said of them that
//! they "are the next bead's work and are not declared here", which was
//! true then and is what this paragraph replaces: they are declared
//! now, in one file each, and `tests/bdd_seam.rs` is the proof that a
//! question can be written and reached from outside the crate.
//!
//! Three properties of the seam carry the design, and each one is
//! argued for where it lives rather than here: dispatch is by TYPE
//! ([`Question`]), the environment is PASSED ([`Env`]), and there is no
//! swappable store trait ([`Facts`]).
//!
//! # What is deliberately not here yet
//!
//! * **One recipe of the four is computed, and it is not wired into a key
//!   yet.** This paragraph read "No recipe is computed", and that is now wrong:
//!   [`Installation`] digests the runtime's own identity and
//!   [`Installation::key`] produces the value design.md section 2 mixes into
//!   every OTHER key. The other three cannot be computed here, because getting
//!   anything to digest for them is IO. What is still missing is the MIXING.
//!   Nothing carries an [`InstallationKey`] into a composed key, because no
//!   composed key exists: [`Facts::get`] has no tier to read and no answer to
//!   file. Until a key type exists, the recipe is a value a consumer can
//!   compute and compare and nothing consults it, which is bead `xi-watm.2.4`'s
//!   ground rather than this one's.
//! * **One tier, and it is not wired to [`Facts`].** This paragraph read "No
//!   tier. No in-process memo, nothing on disk, nothing from the develop
//!   daemon", and the first clause of that is now wrong: [`Memo`] is here. The
//!   rest holds. Nothing on disk, nothing from the daemon, and [`Facts::get`]
//!   does not consult [`Memo`] - it cannot, because [`Question`] has no method
//!   that can produce an answer for a cold miss to call, so there would be
//!   nothing to retain. [`Facts::get`] still cannot return `Ok` for any
//!   question and the error it returns still says so by name.
//! * **No decode.** [`Question`] has no method that can produce an answer,
//!   which is how design.md section 3 states it. That is a gap rather than a
//!   choice and [`Question`]'s own docs record what has to be decided to close
//!   it.
//!
//! Note the vocabulary, which is `GLOSSARY.md`'s and not a preference:
//! a fact is held in a FACT STORE. In this repo "cache" means the
//! BINARY cache - substituters, the push queue, `xi cache retry` - and
//! `crates/xi-core/src/cache.rs` uses it 126 times in exactly that
//! sense, including in remedy text an operator reads.

// One concept per file, re-exported flat. A consumer writes
// `nix_facts::Facts` rather than `nix_facts::facts::Facts`, so the
// file layout stays a decision this crate can revisit without
// breaking a published path - which matters here, because the next
// beads add a file per question and the shape of that growth is not
// settled yet.
mod env;
mod error;
mod facts;
mod memo;
mod question;
mod recipe;

pub use crate::{
  env::Env,
  error::Error,
  facts::Facts,
  memo::Memo,
  question::Question,
  recipe::{ConfigFile, Installation, InstallationKey, Recipe, Variant},
};
