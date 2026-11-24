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
//! The second half is ASSERTED, not checked, and this paragraph has been
//! wrong about WHY twice. A first draft claimed it was checked. A second
//! argued it from an edge that has since been deleted: "this crate names
//! `nix-command`, whose whole job is to spawn a process". Bead `xi-yrrm`
//! removed that dependency after measuring `nix_command` present in two
//! doc comments and in no code, so the premise went while the conclusion
//! stayed true. What the conclusion stands on now is a property a manifest
//! cannot lose: **a manifest holds no CALL SITE.** Two things follow, and
//! the second cannot be closed by editing a dependency table.
//!
//! * Every name left - `serde`, `serde_json`, `sha2`, `thiserror` - is
//!   serialisation or arithmetic, so the list comes CLOSER to carrying no-IO
//!   than the deleted sentence allowed, and still does not carry it.
//!   `serde_json` 1.0.151 is built with its default `std` feature and exposes
//!   `from_reader` (`src/de.rs:2624`) and `to_writer` (`src/ser.rs:2177`), so
//!   an argued-for edge is enough to reach a file.
//! * `std::fs` and `std::process::Command` need no edge at all. That is the
//!   same blind spot `crates/xtask/src/arch/facts.rs` declares for its own
//!   class - "an invocation that names `nix-command` NOWHERE [...] leaves no
//!   manifest edge at all" - and no dependency rule can see past it.
//!
//! The `ALLOWED` const in `tests/bdd_manifest_discipline.rs` says this
//! where it argues its own set, so the test was honest while this file was
//! not. It is NOT in that file's declared blind spots, which this paragraph
//! used to point at: those cover `[patch]`, a quoted dot, and whether an
//! edge is used.
//!
//! That citation is by SYMBOL and not by line, which is the durable form
//! and the correction of a defect this paragraph carried. It read
//! `tests/bdd_manifest_discipline.rs:154-160`, exact when written; the file
//! then grew from 893 lines to 1329 and the cited passage moved to 258-264,
//! so the reference pointed a reader at unrelated code. A line range is a
//! claim about a file somebody else is editing, and in this tree somebody
//! usually is.
//!
//! What carries the second half instead is review, plus one gate class that
//! forbids a single door rather than the property.
//! `nix-command-outside-facts` (design.md section 5,
//! `crates/xtask/src/arch/facts.rs`) fails the build if this crate
//! re-declares the runner, because its `FACT_HOMES` is `["xi-fact-store"]`
//! and this crate is not in it - but a spawn that names the runner nowhere
//! passes it. The class that would see that one is
//! `nix-resolve-outside-facts`, task 3.4 of tasks.md and still unchecked.
//! Note that design.md section 5 words that class as "no source outside
//! `nix-facts`", which predates section 3's own correction moving the
//! obtaining to the store, so as written it exempts the crate that cannot
//! use the exemption. A source scan over this crate for the filesystem and
//! process modules would make the half checkable, the way the architecture
//! gate's stream class already is (`crates/xtask/src/arch/streams.rs:12`).
//! Until then the evidence is a measurement, and the measurement has to be
//! stated carefully enough to be true. NO CODE in `src/**` here reaches
//! `std`'s filesystem, process, io or network modules: not a `use`, not a
//! call, not a path expression. A grep for those four module paths over
//! `src/**` returns ONE hit at this commit, and it is the second bullet
//! above - a doc comment naming two of them in order to say that a
//! dependency rule cannot see them. This paragraph spells them in words
//! rather than in code so that it does not land in its own result set.
//!
//! The distinction is not pedantry, it is the correction of a false claim
//! this paragraph used to make. It read that `src/**` names those four
//! "zero times, by grep, at this commit", and reproducing that grep returns
//! three hits - every one of them inside the prose asserting the zero. The
//! claim a reader needed was about code; the claim as written was about the
//! file, and the file refutes it. A measurement whose own statement is in
//! its own result set has to say which it is counting.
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
//! NARROWED by bead `xi-lyxl`, which added the first shipped question.
//! A consumer does CONSTRUCT a type from here - [`ClosureSize`] - and
//! calls nothing on it: it hands the value to
//! `xi_fact_store::Facts::get` and gets a `u64` back. The sentence above
//! is about CAPABILITY and holds as written, because the two methods a
//! question has, [`Question::ask`] and [`Question::decode`], are called
//! by the store and not by the consumer. What a consumer may call here
//! is a constructor and an accessor.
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
//!   THE MIXING EXISTS, and this bullet used to deny it. It read "What is
//!   still missing is the MIXING. Nothing carries an [`InstallationKey`] or a
//!   [`StorePathKey`] into a composed key, because no composed key exists",
//!   which stopped being true one bead later. `xi_fact_store::Facts::key_of`
//!   is the one function that composes a key - one crate out, so not linkable
//!   from here - and it carries an [`InstallationKey`] into every key it
//!   builds. `Facts::open` will not hand out a `Facts` at all unless the
//!   [`Installation`] it was given can answer for every one of its inputs, so
//!   a composed key cannot be blind to the runtime that answered.
//!
//!   THE KEY NOW HAS SOMETHING TO BE FOR, and this paragraph used to say it
//!   did not. It read "No tier is consulted and `Facts::get` still returns
//!   `Error::NoAnswerObtained`, so a key is composed and compared and nothing
//!   is filed under one." Bead `xi-lyxl` closed that: `Facts::get` obtains,
//!   files the answer under the composed key in the memo tier, and
//!   `Error::NoAnswerObtained` is deleted. The two recipes whose output needs
//!   a subprocess, [`Recipe::FlakeSource`] and [`Recipe::Derivation`], still
//!   get no key at all, and a question keyed by neither is answered without
//!   being filed - which is what design.md section 1 asks for where a key
//!   cannot see its subject: ask, return, store nothing.
//!
//!   An earlier revision of this bullet named `xi-watm.2.4` as the bead that
//!   would close the mixing, which was a wrong forward-reference: that bead
//!   is the [`StorePath`] recipe and it deliberately stops short of storage,
//!   since the disk tier of bead `xi-watm.3.1` is sequenced behind it so that
//!   a format has a recipe to store.
//! * **No tier, and none belongs here.** This paragraph read "No tier. No
//!   in-process memo, nothing on disk, nothing from the develop daemon", then
//!   read "One tier, and it is not wired to `Facts`" once the memo landed
//!   beside these types. Both are superseded: bead `xi-c39m` moved the memo to
//!   `crates/xi-fact-store`, because a tier is a LIFETIME and lifetime is the
//!   store's job. The memo had looked like it belonged here only because it
//!   performs no IO, which says where a type may live and never where it
//!   should. No tier will come back; what this crate owes a tier is a key it
//!   can hash and an answer type it can hold.
//! * **A DECODE EXISTS**, and this bullet read "No decode. [`Question`] has no
//!   method that can produce an answer, which is how design.md section 3 states
//!   it. That is a gap rather than a choice". It was a gap for two beads and it
//!   was the blocker under three migrations, because a `get` with nothing to
//!   call can only fail. Bead `xi-lyxl` closed it with the split the no-IO rule
//!   forces: [`Question::ask`] STATES an [`Invocation`] and
//!   [`Question::decode`] reads the reply, and neither runs anything. The
//!   running is `xi_fact_store::Facts::get`'s, one crate out.
//!
//!   [`ClosureSize`] is the first question with a real one, and what it
//!   measured is worth knowing before writing a second: `nix path-info --json`
//!   answers with a JSON OBJECT keyed by store path on `CppNix` 2.34.7 and
//!   with a JSON ARRAY of records on Lix 2.95.2. Both fixtures are committed
//!   verbatim. A decode written against one supported runtime is a decode that
//!   works on some machines and not others, which is the `fingerprint`
//!   finding of design.md section 1 happening one layer down.
//!
//! Note the vocabulary, which is `GLOSSARY.md`'s and not a preference:
//! a fact is held in a FACT STORE, which is `crates/xi-fact-store` and
//! is one crate out, named by consumers and not by this one. In this
//! repo "cache" means the
//! BINARY cache - substituters, the push queue, `xi cache retry` - and
//! `crates/xi-core/src/cache.rs` uses it 126 times in exactly that
//! sense, including in remedy text an operator reads.
//!
//! "Consumer" above is a FACT CONSUMER, `GLOSSARY.md`'s "Nix state"
//! sense: a crate that asks the store for a fact. It is NOT the output
//! ladder's consumer, under which THIS crate is one - the architecture
//! gate's `Role::of` classifies `nix-command`, `nix-facts` and
//! `xi-fact-store` as consumers, and prints all three in a list of 23. One
//! word, two sets, and the two rules may never share a list: the store's
//! guard asserts against `NAMEABLE_MEMBERS`
//! (`crates/xi-fact-store/tests/bdd_manifest_discipline.rs`) rather than
//! against the word, and the glossary now carries both senses under
//! separate entries. Bead `xi-5m1q`.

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
mod closure_size;
mod env;
mod error;
mod invocation;
mod question;
mod recipe;

pub use crate::{
  closure_size::ClosureSize,
  env::Env,
  error::{Error, NoAnswer},
  invocation::Invocation,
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
