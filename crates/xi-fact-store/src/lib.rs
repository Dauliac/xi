//! How long a fact lives, when it is stale, and the one way to obtain one.
//!
//! A FACT is one piece of state xi learned from Nix, carried with the
//! identity of the thing it was learned about (`GLOSSARY.md`). The types a
//! fact is expressed in live in `nix-facts`, which performs no IO and names
//! no xi crate. This crate owns the three things that one deliberately does
//! not: the LIFETIME of a fact, the decision that it has gone stale, and
//! the invocation that obtains it when no tier can answer.
//!
//! # Why this is a crate of its own, and why two files moved into it
//!
//! [`Facts`] and [`Memo`] were committed in `crates/nix-facts` at 6c98ef6
//! and moved here by bead `xi-c39m`. The reason is a contradiction between
//! two sentences of one requirement in
//! `openspec/changes/xi-nix-fact-repository/specs/xi-nix-facts/spec.md`:
//! `nix-facts` "MUST perform no IO", and the fact store "is the only
//! module that obtains a fact by running anything". [`Facts::get`]
//! OBTAINS, and obtaining means running Nix, so `get` could not live
//! there.
//!
//! What makes that more than a tidiness argument is that the
//! implementation PROVED it rather than arguing it. The `get` that landed
//! in `nix-facts` returns [`nix_facts::Error::NoAnswerObtained`]
//! unconditionally, and no amount of care inside that crate could have
//! written anything else. It was found by the agent on bead `xi-watm.2.6`,
//! which tried to USE the interface to migrate three `OnceLock`s and could
//! not - and which refused the two available workarounds for reasons worth
//! keeping, because both are still forbidden from here:
//!
//! * calling [`Memo`] directly from a consumer compiles, and creates a SECOND
//!   access path. One access path is the property this whole design is for, so
//!   a consumer names [`Facts`] and never a tier.
//! * collapsing the three statics into one `OnceLock<Installation>` is unsafe
//!   for a subtler reason: a lazily filled installation has a key that silently
//!   omits the inputs it never sampled, which is the "key that fails to move"
//!   failure mode this design exists to prevent.
//!
//! [`Memo`] came across with [`Facts`] rather than staying beside the
//! types, because a tier is a lifetime concern and lifetime is this crate's
//! job. It only looked like it belonged next to the types because it was
//! the cheapest tier to write first.
//!
//! # The rule this crate lives by, which is not `nix-facts`' rule
//!
//! `nix-command` and `nix-facts` may name NO `xi-*` crate at all
//! (`docs/adr/0001-three-crates-for-nix-state.md`). This crate may, and is
//! held back from one thing instead: **it must never name a CONSUMER**, a
//! crate that asks for facts. A store that can reach its own caller is a
//! store that caller cannot be changed without, and the edge is also how a
//! fact would come to be obtained twice by two routes.
//!
//! That is the same shape as the architecture gate's
//! `renderer-names-consumer` class (`crates/xtask/src/arch/edges.rs`), and
//! `tests/bdd_manifest_discipline.rs` is where it fails the build instead
//! of a review. Today this crate names exactly one other crate,
//! `nix-facts`, so the permission is unused; that test is where the
//! conditions for using it are written down.
//!
//! # What is deliberately not here yet
//!
//! Bead `xi-c39m` MOVED a stub. Making it answer is section 4's recipes
//! plus the migrations of section 6, and both were sequenced behind this
//! move because neither can be written against a seam in the wrong crate.
//!
//! * **[`Facts::get`] still answers nothing**, and the error it returns still
//!   says so by name. The reason is no longer the one `nix-facts` had, since
//!   this crate is allowed to perform IO. It is that [`nix_facts::Question`]
//!   has no method that can produce an answer, so a cold miss has nothing to
//!   call and a tier would have nothing to retain.
//! * **One tier, and [`Facts`] does not consult it.** [`Memo`] is here; the
//!   disk tier is bead `xi-watm.3.1` and the daemon tier is sequenced behind
//!   it. Nothing composes a stack of them, which is why "a tier that is ABSENT
//!   costs time and not an answer" is still the one clause of the tier
//!   invariant with no shape here to be asserted in.
//! * **No key is composed.** `nix-facts`' `recipe/installation.rs` states that
//!   the installation is mixed into every other key, and nothing mixes it,
//!   because composing a key is [`Facts::get`]'s work and `get` has no answer
//!   to file under one. That is bead `xi-watm.2.3`, reopened for exactly this
//!   half of its title.

// One concept per file, re-exported flat, which is the layout `nix-facts`
// uses and for the same reason: a consumer writes `xi_fact_store::Facts`,
// so which file a tier is defined in stays a decision this crate can
// revisit without breaking a path somebody imported.
mod facts;
mod memo;

pub use crate::{facts::Facts, memo::Memo};
