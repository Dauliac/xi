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
//! # The seam, half of which is no longer here
//!
//! [`Question`], [`Recipe`] and [`Env`] are this crate's half of the
//! interface agreed in
//! `openspec/changes/xi-nix-fact-repository/design.md` section 3. The
//! bead that created this directory said of them that they "are the next
//! bead's work and are not declared here", which was true then and is
//! what this paragraph replaces: they are declared now, in one file each.
//!
//! `Facts` - the entry point the three are reached THROUGH - was here
//! too and is not any more. Bead `xi-c39m` moved it, with the memo tier,
//! to `crates/xi-fact-store`, because `Facts::get` obtains a fact and
//! obtaining runs Nix: a `get` written in a crate that performs no IO can
//! only ever fail, and the one that landed here did exactly that. So this
//! crate no longer holds a type a consumer calls. It holds the vocabulary
//! a consumer's question is WRITTEN in, and the proof that a question can
//! be written and reached from outside the crate moved with the entry
//! point, to `crates/xi-fact-store/tests/bdd_seam.rs`.
//!
//! Two of the three properties that carry the seam are still argued for
//! here, where they live: dispatch is by TYPE ([`Question`]) and the
//! environment is PASSED ([`Env`]). The third - that there is no
//! swappable store trait - is a property of the store, so it is argued
//! for there.
//!
//! # What is deliberately not here yet
//!
//! * **Two recipes of the four are computed, and neither is wired into a key
//!   yet.** This paragraph read "One recipe of the four is computed", and said
//!   of the rest that "the other three cannot be computed here, because getting
//!   anything to digest for them is IO". The count has moved and the reason was
//!   too broad. [`Installation`] digests the runtime's own identity, and
//!   [`StorePath`] computes bead `xi-watm.2.4`'s recipe, whose output is the
//!   path string a caller already holds - so it needs no IO either, and what
//!   decides computability here is whether the output has to be OBTAINED, not
//!   how cheap it is. [`Recipe::FlakeSource`] and [`Recipe::Derivation`] are
//!   the two that genuinely cannot be: each needs a subprocess first.
//!
//!   What is still missing is the MIXING. Nothing carries an
//!   [`InstallationKey`] or a [`StorePathKey`] into a composed key, because no
//!   composed key exists: composing one is `Facts::get`'s work and `get` has
//!   no tier to read and no answer to file. So both recipes are values a
//!   consumer can compute and compare while nothing consults them. This
//!   paragraph named `xi-watm.2.4` as the bead that would close that, which
//!   was a wrong forward-reference: that bead is the [`StorePath`] recipe and
//!   it deliberately stops short of a key type and of any storage, since the
//!   disk tier of bead `xi-watm.3.1` is sequenced behind it so that a format
//!   has a recipe to store.
//! * **No tier, and none belongs here.** This paragraph read "No tier. No
//!   in-process memo, nothing on disk, nothing from the develop daemon", then
//!   read "One tier, and it is not wired to `Facts`" once the memo landed
//!   beside these types. Both are superseded: bead `xi-c39m` moved the memo to
//!   `crates/xi-fact-store`, because a tier is a LIFETIME and lifetime is the
//!   store's job. The memo had looked like it belonged here only because it
//!   performs no IO, which says where a type may live and never where it
//!   should. No tier will come back; what this crate owes a tier is a key it
//!   can hash and an answer type it can hold.
//! * **No decode.** [`Question`] has no method that can produce an answer,
//!   which is how design.md section 3 states it. That is a gap rather than a
//!   choice and [`Question`]'s own docs record what has to be decided to close
//!   it.
//!
//! Note the vocabulary, which is `GLOSSARY.md`'s and not a preference:
//! a fact is held in a FACT STORE, which is `crates/xi-fact-store` and
//! is one crate out, named by consumers and not by this one. In this
//! repo "cache" means the
//! BINARY cache - substituters, the push queue, `xi cache retry` - and
//! `crates/xi-core/src/cache.rs` uses it 126 times in exactly that
//! sense, including in remedy text an operator reads.

// One concept per file, re-exported flat. A consumer writes
// `nix_facts::Question` rather than `nix_facts::question::Question`, so
// the file layout stays a decision this crate can revisit without
// breaking a published path - which matters here, because the next
// beads add a file per question and the shape of that growth is not
// settled yet.
//
// `facts` and `memo` were two of these until bead `xi-c39m` moved them
// to `crates/xi-fact-store`. Their re-exports went with them, which is
// the one externally visible part of that move: `nix_facts::Facts` and
// `nix_facts::Memo` no longer resolve, and nothing in this workspace
// named either, because no consumer has been migrated yet.
mod env;
mod error;
mod question;
mod recipe;

pub use crate::{
  env::Env,
  error::Error,
  question::Question,
  recipe::{
    ConfigFile,
    Installation,
    InstallationKey,
    MalformedStorePath,
    Recipe,
    STORE_DIR,
    StorePath,
    StorePathKey,
    Validity,
    Variant,
  },
};
