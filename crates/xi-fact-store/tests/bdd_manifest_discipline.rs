//! The store may name an xi crate. It may never name a CONSUMER.
//!
//! `docs/adr/0001-three-crates-for-nix-state.md` gives the three crates
//! two different disciplines, and this file is the second one:
//!
//! > `nix-command` and `nix-facts` stay xi-agnostic and publishable, so
//! > neither may name an xi crate [...] The fact store is xi-specific,
//! > because it knows xi's state directory and the develop daemon; it may
//! > name xi crates but must not name a consumer, which is the same shape
//! > as the existing `renderer-names-consumer` rule and is intended to
//! > become a gate class.
//!
//! `crates/nix-facts/tests/bdd_manifest_discipline.rs` checks the first.
//! It can state its rule as a PREFIX, because the answer there is "no xi
//! crate, ever". Here the answer is "an xi crate, but not that one", so
//! the rule needs a definition of which ones, and that is the whole
//! difficulty of this file.
//!
//! "Is intended to become" is still the right tense, MEASURED with the
//! prebuilt `./target/debug/xtask arch --json`: the report has ten classes
//! and none of them is this rule. `nix-command-outside-facts` is about who
//! may name the RUNNER, which is a different question. So
//! [`NAMEABLE_MEMBERS`] below is the only thing enforcing the ADR's second
//! discipline today, and a reader should know that before deciding this
//! file is belt and braces.
//!
//! # What a consumer is, and why it is defined by exclusion
//!
//! A consumer is a crate that ASKS for facts. There is no manifest field
//! for that, and a crate becomes one by calling `Facts::get`, which is a
//! source fact and not a manifest fact. So the rule is stated
//! the way `crates/xtask/src/arch/edges.rs` states its own: by naming the
//! complement. [`NAMEABLE_MEMBERS`] lists the workspace members that are
//! NOT consumers, and every other member of this workspace is one.
//!
//! That is deliberately the strict direction. `crates/xtask/src/arch/
//! graph.rs`'s `Role::of` does the same arithmetic for the output
//! ladder, "everything else: code that knows what happened", and it
//! classifies `nix-command`, `nix-facts` and `xtask` as consumers too,
//! which is correct for the EDGE rule it serves and wrong for this one.
//! Two rules can use one word for two sets; what they cannot do is share
//! a list. So this file keeps its own, and keeps it short.
//!
//! `GLOSSARY.md` USED TO carry a third definition unqualified, "any crate
//! under `crates/` that is not the facade", which is the output ladder's
//! and which would forbid `nix-facts` - the one edge this crate cannot do
//! without. bd:xi-5m1q split that entry in two: **Consumer** now opens "In
//! the OUTPUT LADDER, and only there", and a separate **Fact consumer**
//! entry under "Nix state" carries the asking sense and points at
//! [`NAMEABLE_MEMBERS`] by name. So the hazard is recorded rather than
//! live, and the glossary is now the place the two senses are told apart
//! rather than the place they are confused. This file still does not use
//! the word as its test: the assertion is against [`NAMEABLE_MEMBERS`], and
//! the prose is what explains it.
//!
//! # Why a crate that names three dependencies needs twelve scenarios
//!
//! This heading said "two dependencies" and "nine scenarios" and was wrong
//! on both counts before anything in that round touched it: the parser swap
//! added `toml_edit` and a tenth scenario in the same commit that wrote the
//! sentence. Counting is the cheapest thing in this file to get wrong and
//! the easiest to check, so it is now checked when it is written - three
//! names in [`ALLOWED`] and twelve `#[test]` functions, counted at the
//! commit that says so.
//!
//! Because the hole this file guards has now been found twelve times by
//! this enumeration's own count. Eleven were found by someone attacking the
//! previous fix; the twelfth was found by READING the reader, which is the
//! one way none of the first eleven were found. A forbidden crate's name can
//! hide in
//!
//! 1. the dependency KEY, which is the spelling everybody checks;
//! 2. a member-local rename, `[dependencies.state]` with `package = "xi-core"`,
//!    where the key is an alias and the name is a VALUE;
//! 3. an INHERITED rename, where the root `[workspace.dependencies]` carries
//!    `package = "xi-core"` and this manifest writes only `workspace = true`,
//!    so the real name appears nowhere in this file at all;
//! 4. any of five further SPELLINGS of 2 and 3 - a quoted key, spaces around a
//!    dot, a quoted first header segment, and the dotted form of an inline
//!    rename on either side of the inheritance. Those are not five more hiding
//!    places, they are one defect: the reader compared a TOML key as a string,
//!    and TOML normalizes what `==` does not. bd:xi-c9xu is where they were
//!    found;
//! 5. a rename value written as a TOML LITERAL string, `package = 'xi-core'`,
//!    where the key reader had been taught to strip both quote styles and the
//!    VALUE reader had not;
//! 6. a top-level DOTTED key that NAMES the dependency table instead of heading
//!    it, with the `[dependencies]` header deleted. The worst of them: no
//!    rename, no alias, a plain forbidden name, [`ALLOWED`] untouched, and
//!    [`declared_dependencies`] returning NOTHING, because both readers only
//!    ever entered a table through a `[` line;
//! 7. a multi-line basic string, or a hyphen written as a backslash-escaped
//!    code point. These two were CAUGHT, but only by the catch-all and only
//!    under a MANGLED name, while the consumer rule saw nothing. Then the
//!    catch-all's own remedy text, "add the name to `ALLOWED`", took both to
//!    exit 0 with the edge live - the remedy was the exploit path for the rule
//!    it is meant to be independent of;
//! 8. a rename on the CONTINUATION line of a multi-line inline table, which the
//!    root manifest already writes three of its own entries in. Found while
//!    fixing 5 to 7, and the same mistake as 4 one level up: a KEY is not a
//!    string, and a LINE is not an entry;
//! 9. a dotted key naming a dependency table under a header whose own segments
//!    do not contain `dependencies`, with the rename written as a dotted FIELD:
//!    `[target.'cfg(unix)']` then `dependencies.state.package = "xi-core"`.
//!    MEASURED at exit 0, 8 of 8 scenarios passing, with `cargo tree -p
//!    xi-fact-store --depth 1` listing `xi-core v4.5.0`. The bead that reported
//!    it spelled the second line with an INLINE value, and that spelling
//!    reddened at exit 100 - which is the whole lesson about hand-rolled
//!    readers, so both are fixtured below;
//! 10. a multi-line inline table whose CONTINUATION line begins with `[`. The
//!     refusal rule read PHYSICAL lines, so `[ ] }` was taken for a table
//!     header and the rule disabled itself for the whole rest of a real
//!     `[dependencies]` table, which let spelling 7 back in. MEASURED at exit 0
//!     with `xi-core v4.5.0` listed;
//! 11. root-side: `[workspace]` with `dependencies.state = { package =
//!     "xi-core" }` resolved to nothing, because the inherited-rename reader
//!     grew no dotted-table-key branch. Reproduced as a red fixture in both
//!     guards rather than end to end, because an end-to-end run would have
//!     meant editing the workspace manifest, which bd:xi-pjlg's partition did
//!     not include;
//! 12. the first one that was not about TOML at all: a member writing BOTH
//!     `workspace = true` and a local `package =`. Both keys were already read;
//!     their PRECEDENCE was backwards, so the reader answered the local value
//!     where cargo answers the root's and discards the local one. MEASURED end
//!     to end on this crate with the rename the real root carries -
//!     `[target.'cfg(unix)'.dependencies]` with `rnix-parser = { workspace =
//!     true, package = "nix-facts" }` - at exit 0, 11 of 11 passing, while
//!     `cargo tree -p xi-fact-store --depth 1` listed `rnix v0.15.1`. Two
//!     controls: without the local override, exit 100; with `package =
//!     "zzz-nothing-argues-for-this"`, exit 100 - so the reader did read the
//!     entry and did trust the value cargo throws away. bd:xi-1hxb, and the one
//!     spelling the architecture gate shared, which is why it is also the
//!     counterexample to the section below.
//!
//! The first three were live bypasses of the neighbouring guard, the third
//! proven with `cargo tree` while four scenarios stayed green; spellings 4
//! to 11 bypassed BOTH guards, because the reader below is that guard's,
//! copied rather than shared. The copy is deliberate, and what it costs is
//! that a defect in one is a defect in both, which is what happened three
//! times - so both now carry the same fixtures rather than a shared reader.
//!
//! The lesson that generalises is the DIRECTION the enumeration runs in.
//! A list of the places a name has been seen to hide finds the next place
//! it hid, five times running. A list of what the FORMAT normalizes is
//! finite - and bd:xi-pjlg measured that "finite" is not "finished" twice
//! over. So this file stopped enumerating and took the parser.
//!
//! # The parsing, which this file used to refuse to do
//!
//! `crates/xtask/src/arch/graph.rs` reads these same manifests with
//! `toml_edit`, and bd:xi-pjlg MEASURED that it catches every spelling
//! above. The gate these guards are modelled on was therefore strictly
//! STRONGER than they were, on exactly the spellings they had claimed to
//! have finished enumerating. That reader is now this one, in about forty
//! lines: [`declared_dependencies`], [`workspace_renames`], [`package_of`]
//! and [`member_package_of`].
//!
//! THAT CLAIM NOW HAS A MEASURED COUNTEREXAMPLE, and it is the reason
//! bd:xi-1hxb was a P1 rather than a tidy-up. [`member_package_of`] was
//! copied from that module along with everything else, precedence defect
//! included, so for the twelfth spelling the gate was not stronger: it was
//! identically wrong. Measured end to end with a root
//! `probe-door = { package = "nix-command", path = "crates/nix-command" }`
//! and `probe-door = { workspace = true, package = "serde" }` in
//! `crates/nix-facts/Cargo.toml`, `cargo tree -p nix-facts --depth 1` listed
//! `nix-command v0.2.3` as a direct edge of a crate not in `FACT_HOMES`
//! while `xtask arch --json` reported that class at 13 found / 13 known /
//! 0 new and PASSED at exit 0. Two controls: without the local `package =`,
//! exit 1 with one violation; with `package = "zzz-nothing-argues-for-this"`,
//! back to exit 0. The root manifest was restored and verified by sha256.
//! So "the gate is strictly stronger" is a claim about a shared reader, and
//! a shared reader shares its defects - which is an argument for keeping
//! these scenarios, not for deleting them.
//!
//! Three arguments had kept it out, and the record of what happened to each
//! is more useful than the conclusion:
//!
//! * **[`ALLOWED`] is table-blind.** The real one, and it was fixed FIRST so
//!   that this swap did not have to be argued around it. The catch-all counts
//!   `[dev-dependencies]` as an edge, so `toml_edit` there has to be argued
//!   for; while [`ALLOWED`] was a flat list of names, `toml_edit` in
//!   `[dependencies]` would have passed it silently from that commit on.
//!   [`ALLOWED`] now carries a [`Table`] per name, and
//!   [`the_argued_for_set_records_which_table_argued_for_a_name`] is the
//!   scenario that proves it.
//! * **"A test that needs a dependency to read a manifest can stop being
//!   runnable."** MEASURED FALSE as stated: this test binary already does not
//!   link unless `nix-command` and `nix-facts` resolve. The honest claim was
//!   the narrower "no dependency added FOR THE TEST", and that is what is
//!   traded away here, for a reader that decides what four rounds of special
//!   cases could not.
//! * **Partition.** bd:xi-pjlg could write this file and not `Cargo.toml`.
//!   bd:xi-2xli's partition is both, which is why the swap happens here.
//!
//! What the swap deleted: `key_segments`, `quoted_value`, `renamed_package`,
//! `inherited_rename`, `logical_lines`, `closed`, `UNDECODABLE` and
//! `unreadable_constructs`. Four of the eleven spellings existed only
//! because those functions did, and three of the declared blind spots below
//! went with them. What it did NOT delete is the fixtures: the next reader
//! this file gets should have to pass the same eleven.
//!
//! # Why there is no thirteenth spelling, stated so it can be falsified
//!
//! This heading said TWELFTH, and a twelfth was then found; it is the first
//! one whose defect was in the MODEL of cargo rather than in parsing TOML.
//! Twelve rounds of "this one is the last" are the evidence against any such
//! claim, so this one is not an enumeration. The reader no longer decides
//! spellings at all: it asks TOML for the normalized document and then
//! navigates it BY KEY, which is what cargo does. What is left is therefore
//! not "which spellings of a key" but "which KEYS in cargo's manifest schema
//! introduce an edge", and that set is [`TABLES`] at the top level and under
//! `[target.<cfg>]`, `package` as the rename field, and `workspace = true`
//! against the root's `[workspace.dependencies]`.
//!
//! WHAT THE TWELFTH FALSIFIED was not that set, which is why this section is
//! corrected rather than deleted. bd:xi-1hxb is a member writing
//! `workspace = true` AND `package =` in one entry: both keys are named just
//! above, the reader read both, and it resolved them in the WRONG ORDER -
//! answering the local value where cargo answers the root's and throws the
//! local one away. A set of keys says nothing about how two of them
//! INTERACT, and the paragraph above was read as though it did. So the claim
//! now has two halves, and the second is new:
//!
//! 1. the KEYS that introduce an edge are enumerated, which is the paragraph
//!    above;
//! 2. for every PAIR of them that can occupy one entry, the precedence is
//!    MEASURED against cargo rather than described. There is one such pair,
//!    `workspace` and `package`, and
//!    [`an_inherited_rename_outranks_a_members_own_package_field`] is where it
//!    is asserted.
//!
//! The second half is bounded by measurement rather than by argument.
//! TWELVE keys were written beside `workspace = true` one at a time -
//! `features`, `optional`, `default-features`, `public`, `package`, `path`,
//! `version`, `git`, `registry`, `lib`, `artifact` and an outright
//! `nonsense-key` - and cargo accepted all twelve and resolved the ROOT's
//! package for all twelve. So `workspace = true` discards the whole local
//! entry, not just its name, and no third key can change what the pair
//! resolves to. `workspace = false` and a `workspace = true` with no root
//! entry are both manifests cargo refuses outright, so the pair has exactly
//! one live combination and it is the one pinned.
//!
//! THREE THINGS WOULD FALSIFY IT, and two are declared blind spots below: a
//! fourth dependency table in cargo's schema, and a `[patch]` table or
//! `.cargo/config.toml` redirect. The third would be a dependency KEY that
//! resolves to a different package with NO `package =` field, and it is
//! MEASURED not to exist:
//! `repr = { path = "../xi-view" }` added to `crates/nix-facts`'s
//! `[target.'cfg(unix)'.dependencies]` makes cargo refuse outright, "no
//! matching package named `repr` found", so a differing name has to be
//! WRITTEN somewhere the reader looks.
//!
//! Two sweeps back that up rather than the sentence standing alone.
//!
//! * FIFTEEN further member-side spellings and three root-side ones were fed to
//!   the reader looking for a twelfth: the whole target chain as one dotted
//!   key, the `dependencies` segment quoted, a quoted top-level header, spaces
//!   inside the brackets, two escapes in one value, inline tables at every
//!   depth, and `metadata.dependencies` under `[package]` as a negative. The
//!   reader decided every one correctly. The four that are structurally
//!   different from an existing row were kept as rows.
//! * EIGHT mutations of the reader were each run against this file's scenarios
//!   as they then were, and each was killed. One SURVIVED at first - demanding
//!   a real TOML table where the reader accepts anything table-LIKE - because a
//!   header and a dotted key both build a `Table` and no fixture used an inline
//!   one. The two root-side inline rows below are that mutant's killers, and
//!   they are the only thing in this file that was found by attacking the
//!   reader rather than the manifest. THREE NO-OP MUTATIONS were run in the
//!   same sweep, so that a harness scoring everything as a kill could not have
//!   produced the result; all three stayed green.
//! * FIVE more mutations were run this round, each against the whole suite, and
//!   each was KILLED: restoring the old precedence outright, the naive swap of
//!   its two branches (killed only by the identity-root row, which is why that
//!   row exists), ignoring `package =` altogether, restoring
//!   [`member_entries`]' `strip_suffix` filter, and classifying an explicit
//!   member as a glob root. THREE NO-OP DECOYS ran in the same sweep - a
//!   trailing comment, a renamed local, and a reordered data table - and all
//!   three stayed green, so a harness scoring every run as a kill could not
//!   have produced that. The restore was verified byte-identical by sha256, and
//!   it rewrites the text and bumps mtime rather than copying with `cp -p`,
//!   because cargo fingerprints by mtime and a restored file older than the
//!   artifact built from the mutant is never rebuilt.
//!
//! # What this file cannot see
//!
//! Stated rather than left to be discovered, in the manner of the
//! architecture gate's declared blind spots, and in TWO lists - because the
//! single list this section used to be was dishonest about direction.
//! Everything it named errs toward REFUSING an edge that does not exist,
//! which is the safe direction for a rule that only ever refuses. Spellings
//! 5 to 11 erred the OTHER way: the guard refused nothing while `cargo tree`
//! printed the edge. None was declared, and a list naming only the safe
//! direction reads as though the unsafe direction were closed.
//!
//! ## Cannot see an edge that IS real, which is the direction that bites
//!
//! * **A `[patch]` table or a `.cargo/config.toml` redirect**, which can make
//!   one package name resolve to a different crate. The architecture gate
//!   declares the same hole in the same words.
//! * **A dependency table [`TABLES`] does not name.** The one list the reader
//!   still consults, and it is cargo's own schema rather than a guess at where
//!   a name might hide: three tables, each also read under every
//!   `[target.'cfg(...)']`. A fourth would be invisible here and equally
//!   invisible to `crates/xtask/src/arch/graph.rs`, which names the same three.
//! * **A TRANSITIVE path to a consumer.** Only this manifest's direct edges are
//!   read and `Cargo.lock` is not, so a consumer reached through some third
//!   crate is invisible here. It is also impossible for a different reason:
//!   every consumer will name this crate, so any edge back would be a cycle and
//!   Cargo refuses those outright. That is the one part of this rule that does
//!   not depend on this file being right.
//! * **A precedence between two keys that cargo changes.** The reader's model
//!   of `workspace = true` outranking a local `package =` is MEASURED against
//!   `cargo 1.95.0` and against nothing else, so a future cargo that resolved
//!   the pair differently would make this reader name the wrong package with no
//!   test here going red. That is the shape bd:xi-1hxb had, and it is the one
//!   item on this list that twelve rounds of attacking the manifest could not
//!   have surfaced: the defect was in the MODEL and not in the text.
//! * **Whether the edge is USED.** An unused dependency passes nothing here and
//!   is caught by clippy and review.
//!
//! ## Refuses more than it needs to, which is the safe direction
//!
//! * **A consumer that is not a workspace member.** The rule is about xi's own
//!   crates; a hypothetical published consumer outside this workspace would
//!   look like any other crates.io name and would be caught, if at all, by
//!   [`ALLOWED`].
//! * **A target the build never uses.** `[target.'cfg(windows)'.dependencies]`
//!   counts as an edge here, whatever the host is, because the rule is about
//!   what the manifest DECLARES.
//!
//! This list used to be two items longer, and the two that went are the
//! reason the section is worth keeping accurate: a dot inside a quoted key
//! segment, and a dotted key whose segment merely CONTAINED `dependencies`,
//! so `metadata.dependencies.x` under `[package]` read as an edge on `x`.
//! Both were artefacts of comparing a TOML key as text, and a parser decides
//! them.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::{Path, PathBuf},
};

/// Which dependency table an edge was declared in.
///
/// [`ALLOWED`] pairs a name with one of these, and that pairing is the
/// whole of bd:xi-2xli. Without it, arguing for a test-only helper in
/// `[dev-dependencies]` also argues for it as a SHIPPED edge, and the
/// catch-all cannot tell the two apart - which is what made swapping a
/// parser in cost something.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Table {
  /// `[dependencies]`. Ships in the artifact.
  Normal,
  /// `[dev-dependencies]`. Ships in no artifact, and is still an edge: it
  /// is a crate this repository has to be able to build.
  Dev,
  /// `[build-dependencies]`. `crates/nix-command` has one.
  Build,
}

impl Table {
  /// The header a reader will go looking for in the manifest.
  ///
  /// Failure messages name this rather than the variant, because the
  /// reader of a failure is holding a `Cargo.toml` and not this file.
  const fn header(self) -> &'static str {
    match self {
      Self::Normal => "[dependencies]",
      Self::Dev => "[dev-dependencies]",
      Self::Build => "[build-dependencies]",
    }
  }
}

/// The dependency tables cargo has, and the kind each one is.
///
/// Read at the top level and again under every `[target.'cfg(...)']`.
/// `crates/xtask/src/arch/graph.rs` names the same three; this file's
/// declared blind spots say what a fourth would cost.
const TABLES: &[(&str, Table)] = &[
  ("dependencies", Table::Normal),
  ("dev-dependencies", Table::Dev),
  ("build-dependencies", Table::Build),
];

/// Everything this crate may name, and in which table, and why each one.
///
/// A name missing from here fails the build, so adding an edge means
/// writing the sentence in the same commit. This is the catch-all, and
/// it is the half that keeps the list honest rather than the half that
/// carries the rule: a reader who needs one more crate can satisfy it by
/// editing it, which is exactly what [`NAMEABLE_MEMBERS`] may not allow.
///
/// The TABLE is half of the entry: `(PARSER, Table::Dev)` argues for a
/// test helper and says nothing about shipping one.
///
/// * `nix-command` - how a `nix` invocation is spelled, and the thing that
///   spawns one. This crate is the only module that may obtain a fact, and
///   obtaining means running Nix, so this is the edge the whole split exists to
///   put in exactly one place. It arrived in bead `xi-yrrm`, in the same commit
///   that moved `FACT_HOMES` in `crates/xtask/src/arch/facts.rs` to this
///   crate's name - the two halves of one question, "who may name the runner",
///   and landing either alone leaves the architecture gate either red or green
///   about the wrong crate.
/// * `nix-facts` - the vocabulary a question is stated in: `Question`,
///   `Recipe`, `Env`, the fact types and the decode. It performs no IO and
///   names no xi crate, so this edge is the direction the inversion runs in.
///   Without it this crate could not name the thing it stores.
/// * `toml_edit`, and ONLY in `[dev-dependencies]` - this file reads two
///   manifests, and eleven spellings got past it while it read them with `std`
///   alone. The module docs carry the measurement. It ships in nothing, and
///   [`the_argued_for_set_records_which_table_argued_for_a_name`] is what makes
///   that sentence enforceable rather than a promise.
///
/// One name a reader will look for and will not find:
///
/// * no tempfile, no `serde` - the disk tier is bead `xi-watm.3.1`, and the
///   format it writes is that bead's decision. An entry kept warm for work that
///   has not landed is an entry nobody will remember to delete.
///
/// A note on what `nix-command`'s arrival here WAS, in the past tense
/// because the present tense stopped being true. It read "It is not a
/// claim that this crate invokes Nix today: nothing does, because
/// `Facts::get` returns `Error::NoAnswerObtained` unconditionally until a
/// `Question` can produce an answer." Bead `xi-lyxl` is that `until`:
/// `run` in `src/facts.rs` builds a `NixCommand` and spawns it, so the
/// edge is now USED and this entry argues for a dependency rather than
/// for a permission. What the line originally fixed was a PERMISSION
/// granted to `crates/nix-facts`, which could not use it. MEASURED on
/// that crate:
/// `nix_command` appeared in two doc comments and nowhere else, and
/// dropping the dependency left `cargo check -p nix-facts --all-targets` at
/// exit 0. The gate read PASS throughout, because a permission on the wrong
/// crate changes no count.
const ALLOWED: &[(&str, Table)] = &[
  ("nix-command", Table::Normal),
  ("nix-facts", Table::Normal),
  (PARSER, Table::Dev),
];

/// The one dev-only edge, named once so that the scenario about tables and
/// the entry in [`ALLOWED`] cannot drift apart.
const PARSER: &str = "toml_edit";

/// The workspace members this crate may name: the ones that are not
/// consumers of facts.
///
/// A name added here is a PERMISSION, which is the opposite direction
/// from [`ALLOWED`], where a name is an obligation to explain. That
/// asymmetry is why `the_nameable_set_cannot_grow_quietly` pins this list
/// by equality: removing a name can only raise findings, which fails
/// loudly, while ADDING one removes a finding, and nothing anywhere can
/// tell that from the rule having been satisfied.
/// `crates/xtask/src/arch/facts.rs` pins its `FACT_HOMES` in both
/// directions for the same reason and says so in the same words.
///
/// * `nix-command` - how a `nix` invocation is spelled. It spawns, and it names
///   no xi crate; nothing in it can ask this crate for anything, so it cannot
///   be a consumer however the word is defined.
/// * `nix-facts` - the representation. Same argument, and this is the edge that
///   actually exists today.
///
/// Every other member of this workspace is treated as a consumer,
/// including the ones that do not ask for a fact today. That
/// over-approximates on purpose: a crate that does not consume facts yet
/// is one commit away from doing so, and the cost of being wrong in this
/// direction is that somebody has to come here and argue for an edge.
const NAMEABLE_MEMBERS: &[&str] = &["nix-command", "nix-facts"];

/// Workspace members, by name, as their own manifests spell them.
///
/// Four names from the two member roots, which is what makes
/// `the_member_reader_sees_both_member_roots` able to disagree with a
/// reader that stopped reading one of them. Not a full list: the point is
/// coverage of the ROOTS and of the one name this crate legitimately
/// declares, not a census that a new crate would invalidate.
const KNOWN_MEMBERS: &[&str] =
  &["nix-facts", "xi-core", "xi-view", "xi-design-primitive"];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("the workspace root, two above this crate")
    .to_path_buf()
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The workspace's own manifest, where an INHERITED rename is written.
///
/// Read eagerly and with `expect`, which is a change of behaviour and not
/// only of shape: the rename reader used to open the root itself and
/// return `None` when it could not, so an unreadable or moved root
/// manifest silently turned every rename spelling back into a bypass. A
/// guard that fails open on IO is a guard whose absence reads as a pass.
fn root_manifest() -> String {
  fs::read_to_string(workspace_root().join("Cargo.toml"))
    .expect("the workspace has a manifest")
}

/// One manifest, parsed, or a message saying why it could not be.
///
/// A `Result` rather than a panic because the scenario
/// [`the_manifests_are_text_this_readers_parser_accepts`] needs to assert
/// the ERROR, and a reader whose failure mode is "returns nothing" is the
/// shape every one of the eleven bypasses had. Every other caller in this
/// file turns the error into a failure.
fn document(text: &str) -> Result<toml_edit::DocumentMut, String> {
  text.parse().map_err(|e| format!("{e}"))
}

/// The package a dependency entry resolves to by its own text alone.
///
/// `state = { package = "xi-core" }` is an edge on `xi-core` and not on
/// `state`, so a rename cannot hide one. The value is what `toml_edit`
/// DECODED, which is why a multi-line basic string and a `-` escape need
/// no rule of their own: they were spelling 7, and the hand-rolled reader
/// could only refuse them.
fn package_of(key: &str, item: &toml_edit::Item) -> String {
  item
    .as_table_like()
    .and_then(|entry| entry.get("package"))
    .and_then(toml_edit::Item::as_str)
    .unwrap_or(key)
    .to_owned()
}

/// The package a MEMBER's dependency entry resolves to, inherited renames
/// included.
///
/// `workspace = true` decides FIRST, and it decides alone:
///
/// 1. with `workspace = true`, the answer is the root's for this key - the
///    rename if it has one, otherwise the key. A `package =` written beside it
///    is NOT consulted;
/// 2. without it, the entry speaks for itself, which is [`package_of`].
///
/// THIS ORDER USED TO BE THE OTHER WAY ROUND, and the doc stated it as
/// fact: "a local `package =` wins outright, which is [`package_of`]",
/// with `workspace = true` reached only when no local `package =` was
/// found. That is bd:xi-1hxb, the twelfth spelling, and the first defect
/// in this file that was in the MODEL of cargo rather than in parsing
/// TOML. All three readers of these manifests carried it character for
/// character, including `crates/xtask/src/arch/graph.rs` - so for this
/// spelling the gate was NOT the strictly stronger reader these guards
/// had been argued for by.
///
/// What moved it is measurement, since a sentence about cargo is what
/// failed: under `cargo 1.95.0`, a root
/// `alias = { package = "aaa", path = "aaa" }` with a member
/// `alias = { workspace = true, package = "bbb" }` resolves to `aaa`.
/// Not silently, which bd:xi-1hxb asserted and which is measured FALSE:
/// `cargo check` prints `warning: <manifest>: unused manifest key:
/// dependencies.alias.package`. It is a WARNING and not an error, so it
/// fails no build and no gate, and `cargo tree` and `cargo metadata` do
/// not print it at all - which is why nothing in twelve rounds of
/// attacking these readers had seen it. Written as the identity
/// `aaa = { path = "aaa" }` in the root, the same member still resolves to
/// `aaa` and not to `bbb` - which is why step 1 answers the KEY when there
/// is no rename, instead of falling back to the local value. The two
/// neighbouring cases are not manifests cargo accepts at all: no root
/// entry for an inherited key is an error, and so is `workspace = false`.
/// [`an_inherited_rename_outranks_a_members_own_package_field`] is where
/// all of that is asserted rather than described.
///
/// Step 2 is what keeps step 1 from being a lookup on the key alone: a
/// member declaring its own `state = { path = "..." }` beside a root that
/// renames the key `state` resolves to `state`, because that member is not
/// inheriting anything. The negative controls in
/// [`the_root_reader_sees_every_spelling_of_an_inherited_rename`] are what
/// hold that apart.
fn member_package_of(
  key: &str,
  item: &toml_edit::Item,
  inherited: &BTreeMap<String, String>,
) -> String {
  let inherits = item
    .as_table_like()
    .and_then(|table| table.get("workspace"))
    .and_then(toml_edit::Item::as_bool)
    .unwrap_or(false);
  if inherits {
    inherited
      .get(key)
      .map_or_else(|| key.to_owned(), String::clone)
  } else {
    package_of(key, item)
  }
}

/// Every key the root's `[workspace.dependencies]` renames, mapped to the
/// package it renames to.
///
/// Only the entries where the two differ, because the rest are the identity
/// and a member inheriting one of those already resolves to its own key.
/// This is the only thing that can see the inherited spelling of a rename:
/// a member writing `state.workspace = true` holds no occurrence of the
/// real name at all.
///
/// It replaced a function that compared the table header as a STRING, and a
/// measurement is what moved that rather than an argument. FIVE spellings of
/// one entry walked past `header == format!("workspace.dependencies.{key}")`
/// (bd:xi-c9xu), and a sixth, bd:xi-pjlg's eleventh, was a dotted key under
/// `[workspace]` NAMING the table instead of heading it. The measurements
/// were taken next door, where `cargo tree -p nix-facts --depth 1` listed
/// `xi-view v4.5.0` for each while the inline spelling, the control,
/// reddened at exit 100; this file had the same defects because it had the
/// same copy, which is the argument for fixturing all six here rather than
/// trusting the two files to drift together.
///
/// # Errors
///
/// Fails if `root` is not TOML.
fn workspace_renames(root: &str) -> Result<BTreeMap<String, String>, String> {
  let doc = document(root)?;
  let mut out = BTreeMap::new();
  if let Some(table) = doc
    .get("workspace")
    .and_then(toml_edit::Item::as_table_like)
    .and_then(|workspace| workspace.get("dependencies"))
    .and_then(toml_edit::Item::as_table_like)
  {
    for (key, item) in table.iter() {
      let package = package_of(key, item);
      if package != key {
        out.insert(key.to_owned(), package);
      }
    }
  }
  Ok(out)
}

/// Every package this manifest names, mapped to the tables that name it.
///
/// The tables are the half bd:xi-2xli added, and they are what let
/// [`ALLOWED`] argue for a test helper without arguing for a shipped edge.
/// `root` is the workspace manifest's TEXT rather than a path, so that the
/// fixtures below can feed this reader a root they wrote. Before that it
/// opened the real root itself, which left the inherited-rename half of the
/// rule with no fixture at all - and that is why five spellings of it had to
/// be found by hand instead of by a test.
///
/// # Errors
///
/// Fails if either text is not TOML. That is the whole of what used to be
/// `unreadable_constructs`: a construct the reader cannot decide is a
/// FAILURE and never an empty answer.
fn declared_dependencies(
  manifest: &str,
  root: &str,
) -> Result<BTreeMap<String, BTreeSet<Table>>, String> {
  let doc = document(manifest)?;
  let inherited = workspace_renames(root)?;
  let mut out: BTreeMap<String, BTreeSet<Table>> = BTreeMap::new();

  let mut collect = |item: Option<&toml_edit::Item>, table: Table| {
    if let Some(deps) = item.and_then(toml_edit::Item::as_table_like) {
      for (key, value) in deps.iter() {
        out
          .entry(member_package_of(key, value, &inherited))
          .or_default()
          .insert(table);
      }
    }
  };

  for (name, table) in TABLES {
    collect(doc.get(name), *table);
  }
  if let Some(targets) =
    doc.get("target").and_then(toml_edit::Item::as_table_like)
  {
    for (_, cfg) in targets.iter() {
      if let Some(cfg) = cfg.as_table_like() {
        for (name, table) in TABLES {
          collect(cfg.get(name), *table);
        }
      }
    }
  }

  Ok(out)
}

/// [`declared_dependencies`] for a fixture, where a parse error is this
/// test's own mistake rather than a finding.
fn edges(manifest: &str, root: &str) -> BTreeMap<String, BTreeSet<Table>> {
  declared_dependencies(manifest, root)
    .unwrap_or_else(|e| panic!("the fixture is not TOML: {e}\n{manifest}"))
}

/// Every (name, table) pair that [`ALLOWED`] does not argue for.
///
/// One function behind both the catch-all scenario and the scenario that
/// proves the catch-all is table-aware, so a fixture that reds here is
/// evidence about the rule the real manifest is held to. Two scenarios
/// asserting two copies of this arithmetic would be two rules.
fn unargued_edges(declared: &BTreeMap<String, BTreeSet<Table>>) -> Vec<String> {
  let mut out = Vec::new();
  for (name, tables) in declared {
    for table in tables {
      if ALLOWED.contains(&(name.as_str(), *table)) {
        continue;
      }
      let elsewhere: Vec<&str> = ALLOWED
        .iter()
        .filter(|(allowed, _)| *allowed == name.as_str())
        .map(|(_, argued)| argued.header())
        .collect();
      let header = table.header();
      out.push(if elsewhere.is_empty() {
        format!("`{name}` in {header} is in no argued-for table")
      } else {
        format!(
          "`{name}` is argued for in {} and declared in {header}",
          elsewhere.join(", ")
        )
      });
    }
  }
  out
}

/// Every declared name that is a workspace member this crate may not
/// name.
///
/// A function rather than a filter written out inside the scenario, so
/// that the scenario and the fixture proving the reader reaches it are
/// asserting ONE rule. With the filter inline, any fixture about it was
/// asserting a copy of it.
///
/// `members` is passed in rather than read here, because the fixture that
/// exercises this with a hand-written root has no reason to walk the
/// workspace twice.
///
/// TWO conditions since
/// [`the_consumer_rule_refuses_on_either_condition_alone`]. The member read was
/// the only one, and "a consumer that is not a workspace member" was
/// DECLARED as a blind spot in the wrong list, under "refuses more than it
/// needs to" rather than "cannot see an edge that IS real". A rule that
/// sees nothing is the unsafe direction whatever list it is filed under.
/// Neither name in [`NAMEABLE_MEMBERS`] is spelled `xi-*`, which is why
/// the second condition costs no permission.
fn forbidden_members(
  declared: &BTreeMap<String, BTreeSet<Table>>,
  members: &[String],
) -> Vec<String> {
  declared
    .keys()
    .filter(|name| {
      (members.contains(name) || name.starts_with("xi-"))
        && !NAMEABLE_MEMBERS.contains(&name.as_str())
    })
    .cloned()
    .collect()
}

/// How a manifest answers who decides this crate's version.
///
/// An enum rather than the spelling of a value, because the distinction
/// this crate and `crates/nix-facts` are held to is exactly the one a
/// string comparison kept losing: `version = "0.1.0"` and
/// `version.workspace = true` are the same FIELD and opposite answers.
/// Making "both at once" unrepresentable is cheaper than a doc comment
/// saying it would be wrong.
#[derive(Debug, PartialEq, Eq)]
enum Version {
  /// `version = "4.5.0"`, a literal of this crate's own.
  Own(String),
  /// `version.workspace = true`, the workspace's.
  Inherited,
  /// No `version` field, or one in neither of those two shapes. The
  /// scenario that reads this treats both as a failure, so they need no
  /// telling apart.
  Neither,
}

/// Who decides this manifest's version, read structurally.
///
/// # Errors
///
/// Fails if `manifest` is not TOML.
fn version_of(manifest: &str) -> Result<Version, String> {
  let doc = document(manifest)?;
  let Some(item) = doc
    .get("package")
    .and_then(toml_edit::Item::as_table_like)
    .and_then(|package| package.get("version"))
  else {
    return Ok(Version::Neither);
  };
  if let Some(literal) = item.as_str() {
    return Ok(Version::Own(literal.to_owned()));
  }
  let inherits = item
    .as_table_like()
    .and_then(|table| table.get("workspace"))
    .and_then(toml_edit::Item::as_bool)
    .unwrap_or(false);
  Ok(if inherits {
    Version::Inherited
  } else {
    Version::Neither
  })
}

/// The `[package] name` a member manifest declares, when it has one.
///
/// `None` for a manifest that declares only a `[workspace]` table. Read
/// rather than inferred from the directory, because cargo links by package
/// name and the two are allowed to differ: `design-system/primitive` is
/// `xi-design-primitive`.
///
/// # Errors
///
/// Fails if `manifest` is not TOML.
fn package_name(manifest: &str) -> Result<Option<String>, String> {
  let doc = document(manifest)?;
  Ok(
    doc
      .get("package")
      .and_then(toml_edit::Item::as_table_like)
      .and_then(|package| package.get("name"))
      .and_then(toml_edit::Item::as_str)
      .map(ToOwned::to_owned),
  )
}

/// One entry of the root manifest's `members` array.
///
/// Cargo accepts both spellings and they mean different things. `crates/*`
/// names a DIRECTORY whose every child holding a manifest is a member;
/// `tools/foo` names one member outright. An enum rather than a string,
/// because the two arms need different arithmetic and a reader that forgot
/// one of them is bd:xi-u8co: this list USED TO be built with
/// `.filter_map(|member| member.strip_suffix("/*"))`, which discarded every
/// non-glob entry silently, so the crate it named never reached
/// [`workspace_members`] and `the_store_names_no_consumer_of_facts` could
/// not refuse it.
///
/// Nothing was lost on today's root, which lists two globs and nothing
/// else, and the meta-guard could not have noticed: it asserted only that
/// `crates` and `design-system` were PRESENT, and both of those ARE globs,
/// so a dropped third entry passed it. That is the same failure shape as
/// all twelve dependency bypasses - a reader that answers "nothing here"
/// reads as a PASS - which is why this is a type and not a comment.
#[derive(Debug, PartialEq, Eq)]
enum Member {
  /// `crates/*`: a directory to look inside.
  Root(String),
  /// `crates/nix-command`: one member, named outright.
  Named(String),
}

/// Every entry of the root manifest's `members` array, classified.
///
/// Read rather than hardcoded, because `crates/*` is not the only one:
/// `design-system/*` is a second root, and a reader that knew only the
/// first would call `xi-design-component` a non-member and let this crate
/// name a renderer. The root manifest states both, so it is what gets
/// read - the same choice `crates/xtask/src/arch/graph.rs` declines to
/// make, where `MEMBER_ROOTS` is a constant and a third root would be
/// invisible until somebody edited it.
///
/// Parsed rather than scanned since bd:xi-2xli. The hand-rolled version
/// read the `members` line as text, so a MULTI-LINE array would have
/// yielded nothing and `the_store_names_no_consumer_of_facts` would have
/// passed over an empty member list. That was a declared blind spot; it is
/// now simply gone.
///
/// `root` is the workspace manifest's TEXT rather than a path, for the same
/// reason [`declared_dependencies`] takes one: while this function opened
/// the real root itself, the non-glob branch had no fixture at all, and an
/// unfixturable branch is how its absence survived.
///
/// # Panics
///
/// If `root` is not TOML. The caller is either the real root, which cargo
/// has already parsed, or a fixture, where unparsable text is this file's
/// own mistake.
fn member_entries(root: &str) -> Vec<Member> {
  let doc = document(root).expect("the root is TOML");
  doc
    .get("workspace")
    .and_then(toml_edit::Item::as_table_like)
    .and_then(|workspace| workspace.get("members"))
    .and_then(|members| members.as_array())
    .map(|members| {
      members
        .iter()
        .filter_map(|member| member.as_str())
        .map(|member| {
          member.strip_suffix("/*").map_or_else(
            || Member::Named(member.to_owned()),
            |dir| Member::Root(dir.to_owned()),
          )
        })
        .collect()
    })
    .unwrap_or_default()
}

/// The package name `dir`'s manifest declares, if `dir` holds one.
///
/// # Panics
///
/// If the manifest is there and is not TOML.
fn member_at(dir: &Path) -> Option<String> {
  let text = fs::read_to_string(dir.join("Cargo.toml")).ok()?;
  package_name(&text)
    .unwrap_or_else(|e| panic!("{} is TOML: {e}", dir.display()))
}

/// Every workspace member's package name.
///
/// By reading each member's own `[package] name` rather than its
/// directory name, because the two are allowed to differ -
/// `design-system/primitive` is `xi-design-primitive` - and a rule that
/// compared directories would miss every crate whose folder is spelled
/// short.
///
/// Both arms of [`Member`] are read. A directory under a glob root that
/// holds no manifest is skipped, because `crates/` holds grouping
/// directories; a member NAMED outright and holding no manifest is a
/// failure, because cargo refuses such a root and a reader that shrugged
/// at it would be answering "nothing here" again.
fn workspace_members(root: &str) -> Vec<String> {
  let tree = workspace_root();
  let mut out = Vec::new();
  for member in member_entries(root) {
    match member {
      Member::Root(dir) => {
        let entries = fs::read_dir(tree.join(&dir))
          .unwrap_or_else(|e| panic!("member root `{dir}` is readable: {e}"));
        for entry in entries {
          let child = entry.expect("a readable directory entry").path();
          out.extend(member_at(&child));
        }
      },
      Member::Named(path) => {
        let dir = tree.join(&path);
        out.push(member_at(&dir).unwrap_or_else(|| {
          panic!("member `{path}` names a directory holding a manifest")
        }));
      },
    }
  }
  out
}

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN that this crate owns the lifetime of a fact and nothing else
/// WHEN its dependency tables are read, in every spelling TOML allows
/// AND a declared name is not in [`ALLOWED`] for the table it is in
/// THEN the build fails, naming the dependency and the table
///
/// An allow-list rather than a ban-list, for the reason the neighbouring
/// file gives: a ban-list is a guess at what the next person reaches for
/// and is out of date the moment they reach for something else.
#[test]
fn the_store_declares_only_the_dependencies_it_argued_for() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read
  let declared = edges(&manifest, &root_manifest());

  // THEN each one was argued for, in the table it is declared in
  let unargued = unargued_edges(&declared);
  assert!(
    unargued.is_empty(),
    "{} edge(s) this crate did not argue for: {}\n\nThis crate owns three \
     things: how long a fact lives, when it is stale, and the invocation that \
     obtains it. Add the name to `ALLOWED` WITH THE TABLE it belongs in, and \
     a sentence saying which of the three it serves, in this commit, or drop \
     the edge.\n\nIf an entry says a name is argued for in another table, \
     that is the rule working: `toml_edit` reads manifests in this test and \
     ships in nothing.\n\nIf the thing you need is a fact TYPE or a decode, \
     it is not an edge here: those live in `nix-facts`, which this crate \
     already names.",
    unargued.len(),
    unargued.join("; ")
  );
}

/// Scenario: the store cannot name a consumer.
///
/// GIVEN `crates/xi-fact-store/Cargo.toml`
/// WHEN any workspace member that is not in [`NAMEABLE_MEMBERS`] is
///   added to any of its dependency tables, in any spelling
/// THEN this test fails the build, naming the dependency
/// AND the failure is not a lint, so no attribute allows it
///
/// This is NOT subsumed by the scenario above, and the asymmetry is the
/// reason it is worth a second test. [`ALLOWED`] is satisfiable by
/// editing [`ALLOWED`]: a reader who wants `xi-core`'s state-dir helper
/// adds the name, writes a plausible sentence, and the catch-all agrees
/// with them. This one cannot be satisfied that way, because
/// [`NAMEABLE_MEMBERS`] is pinned by equality in a test of its own. Of
/// the two halves of this crate's discipline, this is the one the ADR
/// says is not negotiable, so it is the one that must not be negotiable
/// in code either - and, per this module's opening, the one no gate class
/// checks.
///
/// The failure a reader is most likely to hit is `xi-core`, for the
/// state directory. The answer is in `nix-facts`' `Env`: `open` takes
/// its environment and never samples one, so a path arrives as an
/// argument. A store that read `$XDG_STATE_HOME` for itself would also
/// make every consumer's BDD test pollute it.
#[test]
fn the_store_names_no_consumer_of_facts() {
  // GIVEN this crate's manifest and the workspace it sits in
  let manifest = manifest();
  let members = workspace_members(&root_manifest());

  // WHEN its dependency keys are read, in every spelling TOML allows
  let declared = edges(&manifest, &root_manifest());

  // THEN none of them is a member this crate may not name
  let named = forbidden_members(&declared, &members);
  assert!(
    named.is_empty(),
    "the fact store names {} consumer(s): {named:?}\n\nConsumers name this \
     crate; it names none of them. A store that can reach its own caller is a \
     store that caller cannot be changed without, and it is the edge that \
     would let one fact be obtained by two routes - which is the single \
     property this crate exists to provide \
     (docs/adr/0001-three-crates-for-nix-state.md).\n\nAdding the name to \
     `ALLOWED` does not settle this: that list is deliberately not consulted \
     here. The two ways out are to pass the thing in as an argument, the way \
     `Env` already carries the nix binary, or to move it DOWN into \
     `nix-facts` if it is a fact type with no IO.",
    named.len()
  );
}

/// Scenario: the consumer rule refuses on either condition alone.
///
/// GIVEN that [`forbidden_members`] holds two conditions, a workspace
/// MEMBER and an `xi-*` name
/// WHEN a name satisfies only the first, and then only the second
/// THEN each is refused on its own, without [`ALLOWED`] being consulted
/// AND a crates.io name that is neither is still let through
///
/// Both halves are here because of a MEASURED negative result rather than
/// for symmetry. The `xi-*` condition landed first, and mutating the
/// member read out of the rule afterwards left this crate's whole suite
/// GREEN at exit 0: every fixture the consumer rule had was spelled
/// `xi-core` or `xi-view`, so the new condition MASKED the old one and the
/// member read - the only thing that can see `xi` or `xtask` - became
/// unproven. Variant green alone is ambiguous; the control is what said
/// so. The `xi` row below is that control, and `member_read_dropped` reds
/// on it.
///
/// This closed a gap that was DECLARED and mis-filed. The section below
/// used to list "a consumer that is not a workspace member" under
/// "refuses more than it needs to", the SAFE direction. It is the unsafe
/// direction: the rule saw nothing while the edge could be real, and the
/// only thing left holding was [`ALLOWED`], the half this file says may be
/// satisfied by editing a list.
///
/// It is fixtured rather than measured end to end, and the reason is worth
/// stating because every other finding in this file was measured live: a
/// crate published as `xi-*` outside this workspace does not exist, so
/// there is no edge `cargo tree` could print. The claim this scenario
/// makes is therefore only about the rule's arithmetic, which is also all
/// the mis-filed declaration ever claimed.
///
/// The neighbouring guard went the other way in the same round: its rule
/// was a PREFIX test, `xi` was measured past it live, and it gained the
/// member read. The two rules now hold both conditions, which is the first
/// time the copy has been a copy in the part that matters.
#[test]
fn the_consumer_rule_refuses_on_either_condition_alone() {
  // GIVEN a member whose name is NOT spelled `xi-*`
  let members = workspace_members(&root_manifest());
  let member = "xi";
  assert!(
    members.iter().any(|name| name == member),
    "`{member}` is not among the {} members this reader found, so the row \
     that holds the member read cannot hold it. It found {members:?}",
    members.len()
  );

  // THEN it is refused by the member read alone
  assert_eq!(
    forbidden_members(&edges("[dependencies]\nxi = \"4\"\n", ""), &members),
    vec![member.to_owned()],
    "`{member}`, the composition root, is not refused. It is not spelled \
     `xi-*`, so the prefix condition cannot see it and the member read is the \
     only thing that can - which is exactly what the mutation that dropped \
     the member read proved was unasserted before this row existed."
  );

  // AND GIVEN a name that is `xi-*` and is not a member of this workspace
  let outside = "xi-elsewhere";
  assert!(
    !members.iter().any(|name| name == outside),
    "`{outside}` is a member of this workspace now, so this scenario is \
     testing the member read rather than the prefix condition. Pick a name \
     that is not a member."
  );

  // WHEN it is declared
  let fixture = format!("[dependencies]\n{outside} = \"1\"\n");

  // THEN the rule refuses it without consulting `ALLOWED`
  assert_eq!(
    forbidden_members(&edges(&fixture, ""), &members),
    vec![outside.to_owned()],
    "an `xi-*` crate that is not a workspace member is invisible to the half \
     of this rule that has no list to edit, so the only thing refusing it is \
     `ALLOWED` - and the failure text there tells the reader to add the name"
  );

  // AND the widening did not turn the rule into "refuse everything"
  assert!(
    forbidden_members(&edges("[dependencies]\nserde = \"1\"\n", ""), &members)
      .is_empty(),
    "the rule refused `serde`, so it is no longer about xi crates and the \
     assertion above passes for the wrong reason"
  );

  // AND the two names this crate MAY name are still allowed, neither of
  // which is spelled `xi-*` - which is why the prefix condition can be
  // added without moving `NAMEABLE_MEMBERS`.
  for nameable in NAMEABLE_MEMBERS {
    let allowed = format!("[dependencies]\n{nameable}.workspace = true\n");
    assert!(
      forbidden_members(&edges(&allowed, ""), &members).is_empty(),
      "`{nameable}` is a permission this crate holds and the rule refused it, \
       so adding the prefix condition took an edge the ADR grants"
    );
  }
}

/// Scenario: the nameable set cannot grow quietly.
///
/// GIVEN that a name in [`NAMEABLE_MEMBERS`] is a permission
/// WHEN one is added or removed
/// THEN this test fails, so the edit is deliberate and argued
///
/// Both directions, which is one more than the catch-all above needs.
/// Shrinking removes a permission and can only raise findings, which
/// fails loudly. GROWING removes a finding, and nothing else in this
/// workspace can tell that from the rule having been satisfied: adding
/// `xi-core` here would delete a failure and leave every number looking
/// better. `crates/xtask/src/arch/facts.rs` pins its own `FACT_HOMES`
/// list in both directions and gives this same reason.
#[test]
fn the_nameable_set_cannot_grow_quietly() {
  assert_eq!(
    NAMEABLE_MEMBERS,
    ["nix-command", "nix-facts"],
    "the set of members the fact store may name has changed. Both of these \
     spawn or represent, and neither can ask this crate for anything, which \
     is what makes them not consumers. A third name needs the same argument \
     written down."
  );
}

/// Scenario: the store is released with xi, not on its own.
///
/// GIVEN that `nix-facts` carries its own literal version because it is
///   published on its own cadence
/// WHEN this crate's `[package]` table is read
/// THEN its version is the WORKSPACE's
///
/// The mirror image of the neighbouring file's publishability scenario,
/// and it guards the mistake that file's existence invites: copying
/// `crates/nix-facts/Cargo.toml` wholesale. That would bring
/// `version = "0.1.0"` with it and quietly claim this crate is released
/// independently of xi - which is false, because what it encodes is xi's
/// own policy about which facts xi trusts for how long. A crate whose
/// content is one program's policy cannot have a release cadence of its
/// own.
///
/// `publish` is deliberately NOT asserted. Publishability is load-
/// bearing next door, where it is what makes "names no xi crate" mean
/// something rather than being a habit. Here it decides nothing: this
/// crate may name xi crates, so it is not independent whatever the field
/// says.
///
/// The spelling used to be asserted as text, `version.workspace` being
/// `Some("true")`. [`Version`] is the same rule with the invalid state
/// removed: a manifest cannot be read as carrying both answers at once.
#[test]
fn the_store_takes_its_version_from_the_workspace() {
  // WHEN this crate's version field is read
  let version = version_of(&manifest()).expect("this manifest is TOML");

  // THEN it comes from the workspace, and not from a literal of its own
  assert_eq!(
    version,
    Version::Inherited,
    "the version is {version:?}. This crate moves when xi moves, because what \
     it holds is xi's policy about which facts xi trusts; `crates/nix-facts` \
     carries its own 0.1.0 for the opposite reason and is the manifest \
     somebody will copy."
  );
}

/// Scenario: the argued-for set records which table argued for a name.
///
/// GIVEN that the catch-all above counts `[dev-dependencies]` as an edge
/// WHEN a name argued for ONLY as a test helper is declared in
/// `[dependencies]`
/// THEN the catch-all reds, naming the table it was argued for
/// AND the same name in `[dev-dependencies]` passes
///
/// The deliverable of bd:xi-2xli, and the reason this file could afford
/// `toml_edit` at all. While [`ALLOWED`] was a flat list of names, arguing
/// for the parser as a test helper would have argued for it as a SHIPPED
/// edge in the same breath. The information was never missing -
/// [`declared_dependencies`] knew which table it was reading - it was
/// thrown away at the seam.
///
/// The first two assertions are not decoration. They are what stops this
/// scenario passing because somebody added `(PARSER, Table::Normal)` to
/// [`ALLOWED`]: if the parser were argued for in a shipped table, the third
/// assertion would red and a reader would be told the rule is broken rather
/// than that the list is.
#[test]
fn the_argued_for_set_records_which_table_argued_for_a_name() {
  // GIVEN a name argued for in `[dev-dependencies]` and nowhere else
  assert!(
    ALLOWED.contains(&(PARSER, Table::Dev)),
    "`{PARSER}` is not argued for as a dev-only edge, so this scenario is \
     about nothing. It is the parser this file reads manifests with."
  );
  for shipped in [Table::Normal, Table::Build] {
    assert!(
      !ALLOWED.contains(&(PARSER, shipped)),
      "`{PARSER}` is argued for in {}, a table that SHIPS. It reads manifests \
       in a test and belongs in no artifact; if it is really needed in a \
       shipped table, that is a different argument and this scenario is the \
       place it has to be made.",
      shipped.header()
    );
  }

  // WHEN it is declared in the table it was argued for
  let dev = format!("[dev-dependencies]\n{PARSER}.workspace = true\n");

  // THEN nothing is refused
  assert!(
    unargued_edges(&edges(&dev, "")).is_empty(),
    "the catch-all refused `{PARSER}` in the very table `ALLOWED` argues for \
     it in, so the pairing is not being read as a pair."
  );

  // AND WHEN the same name is declared in a table that ships
  let shipped = format!("[dependencies]\n{PARSER}.workspace = true\n");
  let found = unargued_edges(&edges(&shipped, ""));

  // THEN the catch-all reds, and says where the name was argued for
  assert_eq!(
    found.len(),
    1,
    "a name argued for only in `[dev-dependencies]` was accepted in \
     `[dependencies]`, so `ALLOWED` is table-blind again and arguing for one \
     test helper silently argues for a shipped edge. It reported {found:?}"
  );
  assert!(
    found[0].contains("[dev-dependencies]"),
    "the failure does not say which table argued for `{PARSER}`, so whoever \
     hits it will add the name again rather than move the edge. It said: {}",
    found[0]
  );
}

/// Scenario: the argued-for set holds no permission this manifest does not
/// use.
///
/// GIVEN that [`ALLOWED`] is read only to EXCUSE a declared edge, so an
/// entry for an edge that is NOT declared can only ever excuse a future one
/// WHEN each pair in [`ALLOWED`] is looked for in this manifest
/// THEN every one is really declared, in the table it is argued for
///
/// The only thing in this file that reads [`ALLOWED`] in the other
/// direction, and it is here because the leftover it catches was real
/// rather than hypothetical. Proving a bypass end to end means putting the
/// alias AND the real package name in [`ALLOWED`] so that the catch-all
/// cannot mask the independent rule, which is the right technique and
/// leaves entries behind in a list whose whole job is to be short. A round
/// of this work shipped exactly that in
/// `crates/nix-facts/tests/bdd_manifest_discipline.rs`:
/// `("repr", Table::Normal)`, `("xi-view", Table::Normal)` and
/// `("semver", Table::Normal)` survived with no sentence anywhere arguing
/// for them.
///
/// MEASURED there, because an unused permission sounds harmless until
/// somebody uses it: `semver.workspace = true` appended to that crate's
/// `[dependencies]` left the guard at exit 0, 46 of 46 scenarios passing,
/// with `cargo tree -p nix-facts --depth 1` printing `semver v1.0.28`.
/// Dropping the one [`ALLOWED`] line reddened the catch-all at exit 100.
/// This file's own [`ALLOWED`] was clean, and it gets the scenario anyway,
/// for the reason the whole reader below is duplicated: a defect in one of
/// these two files has been a defect in both every time.
///
/// Note that this is NOT [`the_nameable_set_cannot_grow_quietly`]'s
/// arithmetic in the other list. That scenario pins [`NAMEABLE_MEMBERS`] by
/// equality because a name added there is a PERMISSION that removes a
/// finding. [`ALLOWED`] is an obligation to explain, so pinning it by
/// equality would mean editing a test to add any edge; what this asserts is
/// only that no entry outlives the edge it was written for.
///
/// What it does NOT catch, stated because the direction matters: somebody
/// adding an entry AND the edge in one commit. The catch-all is satisfiable
/// by editing the catch-all; the half that cannot be edited is
/// [`the_store_names_no_consumer_of_facts`].
#[test]
fn the_argued_for_set_holds_no_permission_this_manifest_does_not_use() {
  // GIVEN the list is not empty, or this scenario is about nothing and
  // the catch-all would be refusing every edge this crate has.
  assert!(
    !ALLOWED.is_empty(),
    "`ALLOWED` is empty, so this scenario passes vacuously and the catch-all \
     refuses every edge this manifest declares"
  );

  // WHEN this manifest's edges are read
  let declared = edges(&manifest(), &root_manifest());

  // THEN every argued-for pair is one of them
  let warm: Vec<String> = ALLOWED
    .iter()
    .filter(|(name, table)| {
      !declared
        .get(*name)
        .is_some_and(|tables| tables.contains(table))
    })
    .map(|(name, table)| format!("`{name}` in {}", table.header()))
    .collect();
  assert!(
    warm.is_empty(),
    "{} entry(ies) in `ALLOWED` argue for an edge this manifest does not \
     declare: {}\n\nAn entry here is read only to excuse a declared edge, so \
     one that matches nothing is a permission waiting for a future commit to \
     use it without arguing for it. The usual way one gets here is a bypass \
     measurement: proving the independent rule fires ALONE means adding the \
     alias and the real package name to this list, and those two lines have \
     to leave with the measurement. Delete the entry, or declare the edge and \
     say why in the same commit.",
    warm.len(),
    warm.join("; ")
  );
}

/// Scenario: the reader sees every table a dependency could hide in.
///
/// GIVEN that the two rule scenarios read whatever
///   [`declared_dependencies`] returns, and today's manifest is correct
/// WHEN each spelling TOML offers is fed to the reader as a fixture
/// THEN every one yields the dependency's PACKAGE NAME
/// AND none of them yields `workspace`, which is a field and not a name
///
/// Written because the rule scenarios pass over a correct manifest, and
/// a guard whose only evidence is that it agrees with a correct file has
/// not been shown to read anything. The expected values come from TOML's
/// own spelling rules rather than from re-running the reader, so a
/// reader that stopped seeing a shape disagrees with this test instead of
/// agreeing with itself.
///
/// `xi-core` is the needle throughout, because it is the consumer this
/// crate would reach for first: it holds the state-directory helper. Every
/// row was a live bypass or a shape one of them generalises, and the rows
/// survived the swap to `toml_edit` deliberately: the next reader this file
/// gets should have to pass the same eleven.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  for (fixture, names, spelling) in [
    (
      "[dependencies]\nxi-core = \"4\"\n",
      &["xi-core"][..],
      "a plain dependency",
    ),
    (
      "[dependencies]\nxi-core.workspace = true\n",
      &["xi-core"][..],
      "the dotted-key spelling this manifest uses",
    ),
    (
      "[dev-dependencies]\nxi-develop = \"4\"\n",
      &["xi-develop"][..],
      "a dev dependency, which ships in no artifact and is still an edge",
    ),
    (
      "[build-dependencies]\nxi-core = \"4\"\n",
      &["xi-core"][..],
      "a build dependency",
    ),
    (
      "[target.'cfg(unix)'.dependencies]\nxi-core = \"4\"\n",
      &["xi-core"][..],
      "a target-specific dependency",
    ),
    (
      "[dependencies.xi-core]\nworkspace = true\n",
      &["xi-core"][..],
      "a subtable, whose name is in the HEADER and not in a key",
    ),
    (
      "[target.'cfg(unix)'.dev-dependencies.xi-develop]\nversion = \"4\"\n",
      &["xi-develop"][..],
      "a target-specific dev subtable, both shapes at once",
    ),
    (
      "[dependencies]\nstate = { package = \"xi-core\", version = \"4\" }\n",
      &["xi-core"][..],
      "a rename, whose key is an alias and whose name is a VALUE",
    ),
    (
      "[dependencies.state]\npackage = \"xi-core\"\n",
      &["xi-core"][..],
      "a renamed subtable, where neither header nor key is the name",
    ),
    (
      "[dependencies]\nstate.package = \"xi-core\"\n",
      &["xi-core"][..],
      "a rename written as a DOTTED key, which no root entry is involved in \
       at all",
    ),
    (
      "[dependencies . xi-core]\nworkspace = true\n",
      &["xi-core"][..],
      "a subtable header with spaces around its dot, which TOML reads as the \
       subtable above and a string comparison read as a plain table",
    ),
    (
      "[dependencies.\"xi-core\"]\nworkspace = true\n",
      &["xi-core"][..],
      "a subtable whose key is QUOTED, the spelling the member side had never \
       been attacked with",
    ),
    (
      "[dependencies]\nstate = { package = 'xi-core' }\n",
      &["xi-core"][..],
      "a rename whose value is a TOML LITERAL string. The old reader stripped \
       a double quote and nothing else, so this was GREEN at exit 0 with the \
       edge real (bd:xi-pjlg, spelling 5)",
    ),
    (
      "dependencies.xi-core = { path = \"../xi-core\" }\n",
      &["xi-core"][..],
      "a dotted key that NAMES the dependency table instead of heading it, \
       with no `[dependencies]` line in the file at all - spelling 6, and the \
       only one of the first seven to hide a PLAIN forbidden name with \
       `ALLOWED` untouched",
    ),
    (
      "[dependencies]\nstate = { features = [\n], package = \"xi-core\" }\n",
      &["xi-core"][..],
      "a rename on the CONTINUATION line of a multi-line inline table, the \
       shape `clap`, `nix` and `reqwest` are already written in in the real \
       root manifest. Spelling 8, and the one that showed a LINE is not an \
       entry",
    ),
    (
      TARGET_DOTTED_INLINE,
      &["xi-core"][..],
      "a dotted key naming a dependency table under a header whose segments \
       do not contain `dependencies`, with an INLINE value. This is the \
       spelling bd:xi-pjlg reported as the ninth; re-measured, it reds at \
       exit 100, because the inline value reached the old rename reader",
    ),
    (
      TARGET_DOTTED_FIELD,
      &["xi-core"][..],
      "the same ninth spelling with the rename written as a dotted FIELD, \
       which is the one that was really green: exit 0, 8 of 8 scenarios \
       passing, `cargo tree -p xi-fact-store --depth 1` listing `xi-core \
       v4.5.0`",
    ),
    (
      BRACKET_CONTINUATION,
      &["xi-core", "nix-command"][..],
      "spelling 10: a continuation line beginning with `[`, which the old \
       refusal rule read as a table header and so disabled itself for the \
       whole rest of a real `[dependencies]` table. Both names are asserted, \
       because the point is that the folded entry AND the entry after it are \
       still read",
    ),
    (
      ESCAPED_RENAME,
      &["xi-core"][..],
      "spelling 7, now READ rather than refused: a hyphen written as a \
       backslash escape. The old reader could only refuse it, and its \
       catch-all's own remedy text took it to exit 0 under a mangled name",
    ),
    (
      TRIPLE_RENAME,
      &["xi-core"][..],
      "spelling 7's other half, also read now: a multi-line basic string",
    ),
    (
      TARGET_FULLY_DOTTED,
      &["xi-core"][..],
      "spelling 9 generalised: the WHOLE chain written as one dotted key, \
       with no table header in the file at all. Found by sweeping for a \
       twelfth spelling rather than by a bypass, and the reader already \
       decided it",
    ),
    (
      QUOTED_DEPS_SEGMENT,
      &["xi-core"][..],
      "the same with the `dependencies` SEGMENT ITSELF quoted. This is the \
       key-as-a-string defect one level up from spelling 4, and the only \
       reason it is not a twelfth bypass is that TOML normalizes it and the \
       reader no longer compares text",
    ),
    (
      INLINE_DEPS_TABLE,
      &["xi-core"][..],
      "the whole dependency table as ONE top-level inline value, which has \
       neither a header nor a dotted key to recognise",
    ),
    (
      INLINE_TARGET_CHAIN,
      &["xi-core"][..],
      "the target chain inline the whole way down. With the rows above, this \
       is what makes the reader's `as_table_like` calls load-bearing rather \
       than habit: a mutation demanding a real TOML table at any step reds \
       here",
    ),
  ] {
    let seen = edges(fixture, "");
    for name in names {
      assert!(
        seen.contains_key(*name),
        "the reader is blind to {spelling}, so this file's rule scenarios \
         could pass over a manifest that declares `{name}` that way. It \
         returned {seen:?} for:\n{fixture}"
      );
    }
    assert!(
      !seen.contains_key("workspace"),
      "the reader harvested `workspace` - a field - instead of a package \
       name, which is the exact blindness it was written to avoid. It \
       returned {seen:?} for:\n{fixture}"
    );
  }

  // AND a key that merely CONTAINS `package` does not get its VALUE read
  // as a crate name. That is the one way the rename reader can be wrong
  // in the harmful direction: it would fail the build on a correct
  // manifest, and whoever hit that would delete the reader rather than
  // the boundary check, taking the rename rule with it.
  let ordinary = edges("[dependencies]\nmy-package = \"1\"\n", "");
  assert_eq!(
    ordinary.keys().collect::<Vec<&String>>(),
    vec!["my-package"],
    "the reader harvested a version string as a dependency name, so a \
     manifest with a key such as `my-package` fails a rule it does not break"
  );

  // AND `metadata.dependencies` under `[package]` is not an edge. This
  // was one of the two blind spots the swap deleted, and the docs above
  // say both are gone rather than mitigated - which until now was a
  // claim with no test. It errs in the SAFE direction, so it would not
  // have let an edge through; it would have failed the build on a
  // correct manifest, and whoever hit that deletes the reader.
  assert!(
    edges("[package]\nmetadata.dependencies.xi-core = \"1\"\n", "").is_empty(),
    "`metadata.dependencies.xi-core` under `[package]` was read as an edge on \
     `xi-core`. It is cargo metadata and not a dependency table, and a guard \
     that reds on a correct manifest gets deleted rather than fixed"
  );

  // AND the table is recorded, which is what the catch-all now pairs a
  // name with. A reader that returned one table for everything would
  // pass every row above.
  for (fixture, table) in [
    ("[dependencies]\nx = \"1\"\n", Table::Normal),
    ("[dev-dependencies]\nx = \"1\"\n", Table::Dev),
    ("[build-dependencies]\nx = \"1\"\n", Table::Build),
    (
      "[target.'cfg(unix)'.dev-dependencies]\nx = \"1\"\n",
      Table::Dev,
    ),
  ] {
    assert_eq!(
      edges(fixture, "")
        .get("x")
        .map(|tables| tables.iter().copied().collect()),
      Some(vec![table]),
      "the reader did not record {} for:\n{fixture}",
      table.header()
    );
  }
}

/// The ninth spelling as bd:xi-pjlg reported it, with an inline value. Its
/// own const because `.rustfmt.toml` sets `format_strings = true` and these
/// carry escapes: rustfmt does not treat an escape as atomic, so a literal
/// long enough to wrap can have a `\n` split across the continuation and
/// still compile.
const TARGET_DOTTED_INLINE: &str =
  "[target.'cfg(unix)']\ndependencies.state = { package = \"xi-core\" }\n";

/// The ninth spelling that was actually green, with the rename as a dotted
/// FIELD rather than an inline value.
const TARGET_DOTTED_FIELD: &str =
  "[target.'cfg(unix)']\ndependencies.state.package = \"xi-core\"\n";

/// Spelling 9 with the WHOLE chain as one dotted key.
const TARGET_FULLY_DOTTED: &str =
  "target.'cfg(unix)'.dependencies.xi-core = { version = \"1\" }\n";

/// The same with the `dependencies` segment itself quoted.
const QUOTED_DEPS_SEGMENT: &str =
  "[target.'cfg(unix)']\n\"dependencies\".state.package = \"xi-core\"\n";

/// A whole dependency table written as one top-level inline value.
const INLINE_DEPS_TABLE: &str =
  "dependencies = { xi-core = { version = \"1\" } }\n";

/// The target chain written as inline tables the whole way down.
const INLINE_TARGET_CHAIN: &str = concat!(
  "target = { 'cfg(unix)' = { dependencies = ",
  "{ xi-core = { version = \"1\" } } } }\n"
);

/// The tenth spelling: a continuation line beginning with `[`.
const BRACKET_CONTINUATION: &str = concat!(
  "[dependencies]\n",
  "nix-command = { version = \"0\", features =\n",
  "[ ] }\n",
  "state = { package = \"xi-core\" }\n"
);

/// The seventh spelling's escape half, which the parser DECODES.
const ESCAPED_RENAME: &str =
  "[dependencies]\nstate = { package = \"xi\\u002Dcore\" }\n";

/// The seventh spelling's multi-line-string half, also decoded.
const TRIPLE_RENAME: &str =
  "[dependencies]\nstate = { package = \"\"\"xi-core\"\"\" }\n";

/// Text that is not TOML at all, for the scenario that proves the reader
/// fails CLOSED on it.
const MALFORMED: &str = "[dependencies\nxi-core = ";

/// Scenario: the inherited-rename reader sees every spelling of one entry.
///
/// GIVEN that an inherited rename leaves no trace in this crate's own
/// manifest, so [`workspace_renames`] is the only thing that can see it
/// WHEN each spelling of one `[workspace.dependencies]` entry is fed to it
/// as a ROOT fixture
/// THEN every one resolves the alias to `xi-core`
/// AND a root that renames a DIFFERENT key resolves nothing
///
/// This scenario is what bd:xi-c9xu buys. Five of the spellings below were
/// live bypasses, each measured at exit 0 with the edge confirmed by
/// `cargo tree` while the rule that forbids it passed; the inline spelling
/// was the control and reddened at exit 100. The measurement was taken on
/// `crates/nix-facts`' copy of this reader, and this file had the defect
/// because it had the copy - which is the argument for fixturing it here
/// rather than trusting that the two files drift together.
///
/// The last two positives are bd:xi-pjlg's eleventh spelling, which was
/// still live when `toml_edit` replaced the reader: a dotted key under
/// `[workspace]` NAMING the dependency table instead of heading it. It was
/// reproduced as a red fixture in both guards rather than end to end,
/// because an end-to-end run would have meant editing the workspace
/// manifest, which that bead's partition did not include.
///
/// The negative controls are not decoration, they are what makes a green
/// run mean anything. A reader that returned the first `package` value it
/// found anywhere would pass all the positives, and would also resolve
/// `state` out of a root that renames `other` - which would turn every key
/// in this manifest into every rename in the root's.
#[test]
fn the_root_reader_sees_every_spelling_of_an_inherited_rename() {
  /// The member side of the last assertion, in a const of its own because
  /// it carries escapes: `.rustfmt.toml` sets `format_strings = true`, and
  /// rustfmt does not treat an escape as atomic, so a literal long enough
  /// to wrap can have a `\n` split across the continuation and still
  /// compile.
  const MEMBER: &str = "[dependencies.state]\nworkspace = true\n";

  // Each root fixture is built from two short pieces rather than written
  // out as one literal, for the same reason.
  let root_with = |header: &str, body: &str| format!("{header}\n{body}\n");

  for (header, body, spelling) in [
    (
      "[workspace.dependencies]",
      "state = { package = \"xi-core\" }",
      "the INLINE entry, which is the control: this one already reddened",
    ),
    (
      "[workspace.dependencies.state]",
      "package = \"xi-core\"",
      "a sub-table, the plainest spelling of the same entry",
    ),
    (
      "[workspace.dependencies.\"state\"]",
      "package = \"xi-core\"",
      "a QUOTED key, which TOML normalizes and `==` did not",
    ),
    (
      "[workspace.dependencies . state]",
      "package = \"xi-core\"",
      "SPACES around the dots, same defect",
    ),
    (
      "[\"workspace\".dependencies.state]",
      "package = \"xi-core\"",
      "a quoted FIRST segment, which the bead did not name",
    ),
    (
      "[workspace.dependencies]",
      "state.package = \"xi-core\"",
      "the DOTTED spelling of the inline entry, which the old reader's other \
       half could not see either",
    ),
    (
      "[workspace.dependencies]",
      "state = { package = 'xi-core' }",
      "a LITERAL-string rename value, which the old value reader could not \
       read because it stripped a double quote and nothing else",
    ),
    (
      "[workspace.dependencies]",
      "state = { features = [\n], package = \"xi-core\" }",
      "a rename on the CONTINUATION line of a multi-line inline table, which \
       the reader could not see while it read PHYSICAL lines",
    ),
    (
      "[workspace]",
      "dependencies.state = { package = \"xi-core\" }",
      "the ELEVENTH spelling: a dotted key NAMING the workspace dependency \
       table instead of heading it. Reproduced as a red fixture in both \
       guards before the parser landed",
    ),
    (
      "[workspace]",
      "dependencies.state.package = \"xi-core\"",
      "the eleventh with the rename as a dotted FIELD too, which is the \
       spelling that was green one file out",
    ),
    (
      "[workspace]",
      "dependencies = { state = { package = \"xi-core\" } }",
      "the whole workspace dependency table as one INLINE value. Added \
       because a mutation that demanded a real TOML table here, rather than \
       anything table-LIKE, survived every other row in this list: a header \
       and a dotted key both build a Table, and only this spelling and the \
       one below build an inline one",
    ),
    (
      "workspace = { dependencies = { state = { package = \"xi-core\" } } }",
      "# no second line; the entry above is the whole root",
      "the same one level up, with `[workspace]` itself inline. Same \
       mutation, and this is the row that pins the OUTER lookup",
    ),
  ] {
    let root = root_with(header, body);
    let renames = workspace_renames(&root).expect("the fixture is TOML");
    assert_eq!(
      renames.get("state").map(String::as_str),
      Some("xi-core"),
      "the reader is blind to {spelling}, so a member writing \
       `state.workspace = true` would declare an edge on `xi-core` - the \
       consumer this crate would reach for first - that no scenario in this \
       file can see. The root it read was:\n{root}"
    );
  }

  for (header, body, spelling) in [
    (
      "[workspace.dependencies]",
      "other = { package = \"xi-core\" }",
      "an inline rename of a DIFFERENT key",
    ),
    (
      "[workspace.dependencies]",
      "other.package = \"xi-core\"",
      "a dotted rename of a different key",
    ),
    (
      "[workspace.dependencies.other]",
      "package = \"xi-core\"",
      "a sub-table rename of a different key",
    ),
    (
      "[package.metadata.state]",
      "package = \"xi-core\"",
      "a `package =` outside `[workspace.dependencies]` entirely",
    ),
    (
      "[workspace.dependencies.state]",
      "path = \"crates/state\"",
      "an entry for this key that is not a rename at all",
    ),
    (
      "[workspace.dependencies]",
      "other = { features = [\n], package = \"xi-core\" }",
      "a MULTI-LINE rename of a different key, which must not be attributed \
       to this one",
    ),
  ] {
    let root = root_with(header, body);
    let renames = workspace_renames(&root).expect("the fixture is TOML");
    assert_eq!(
      renames.get("state"),
      None,
      "the reader resolved `state` out of {spelling}, so it is matching a \
       `package` value rather than the KEY, and every positive above passes \
       for the wrong reason. The root it read was:\n{root}"
    );
  }

  // AND the resolution is plumbed through the reader the scenarios use,
  // rather than only reachable from this test.
  let root = root_with(
    "[workspace.dependencies . \"state\"]",
    "package = \"xi-core\"",
  );
  let seen = edges(MEMBER, &root);
  assert!(
    seen.contains_key("xi-core"),
    "`declared_dependencies` did not resolve the inherited rename, so the two \
     rule scenarios are blind to it however well `workspace_renames` reads. \
     It returned {seen:?}"
  );

  // AND a member that declares its OWN entry for a renamed key does not
  // inherit. Without the `workspace = true` test, every key in this
  // manifest would resolve to every rename in the root's.
  let own = edges("[dependencies]\nstate = { path = \"x\" }\n", &root);
  assert!(
    !own.contains_key("xi-core"),
    "a member entry that inherits NOTHING was given the root's rename, so the \
     rename map is being applied by key alone. It returned {own:?}"
  );

  // AND the ELEVENTH spelling reaches the RULE, not only
  // `workspace_renames`. This is as far as that chain can be proven
  // without editing the workspace manifest, which bd:xi-2xli's partition
  // does not include: a member inheriting `state` from a root written
  // that way resolves to `xi-core`, and the assertion calls the rule's
  // own function rather than a copy of its filter.
  let dotted = root_with(
    "[workspace]",
    "dependencies.state = { package = \"xi-core\" }",
  );
  let through = edges(MEMBER, &dotted);
  assert_eq!(
    forbidden_members(&through, &workspace_members(&root_manifest())),
    vec!["xi-core".to_owned()],
    "the eleventh spelling resolves in `workspace_renames` and does not reach \
     the rule, so a root written that way would still be a bypass. \
     `declared_dependencies` returned {through:?}"
  );

  // AND the reader reads the workspace manifest this crate really sits
  // in. `rnix-parser = { package = "rnix", version = "0.15.1" }` is the
  // one real rename the root carries today, and `rnix` is that line's own
  // literal rather than anything this test computed.
  let real = workspace_renames(&root_manifest()).expect("the root is TOML");
  assert_eq!(
    real.get("rnix-parser").map(String::as_str),
    Some("rnix"),
    "the reader did not resolve the one rename the root manifest really \
     carries, so every fixture above could be agreeing with a reader that \
     never reads a real file"
  );

  // AND the three entries the real root writes as MULTI-LINE INLINE
  // TABLES are not mistaken for renames. This is a hard constraint on any
  // future rule here, not a curiosity: `clap`, `nix` and `reqwest` each
  // carry a `features` array over several lines with `version` after it
  // and no `package =` anywhere, so the brace-balance refusal a
  // hand-rolled reader would have needed for spelling 10 could not have
  // been applied to this root without failing the build on a correct
  // workspace manifest. The three names and the absence of `package =`
  // are read off the root's own text rather than computed here.
  for identity in ["clap", "nix", "reqwest"] {
    assert_eq!(
      real.get(identity),
      None,
      "the reader called `{identity}` a rename. The real root writes it as a \
       multi-line inline table with `features` and `version` and no `package \
       =`, and any rule this file grows has to accept that shape"
    );
  }
}

/// Scenario: an inherited rename outranks the member's own `package =`.
///
/// GIVEN that cargo resolves `workspace = true` from the ROOT entry and
/// DISCARDS a `package =` written beside it in the member, over a
/// warning that fails nothing
/// WHEN a member writes both against a root that renames the key
/// THEN the reader answers the ROOT's package and not the local one
/// AND the rule sees the forbidden name
/// AND a member that writes `package =` WITHOUT `workspace = true` still
/// resolves to its own value
/// AND `workspace = true` against a root entry that is NOT a rename
/// resolves to the KEY, whatever the local `package =` says
///
/// The twelfth spelling, and the first where the defect was in the MODEL of
/// cargo rather than in parsing TOML. [`member_package_of`]'s doc USED TO
/// state the order as "a local `package =` wins outright", and three
/// readers implemented it: this guard, its `crates/nix-facts` twin and
/// `crates/xtask/src/arch/graph.rs`, the production gate whose being
/// "strictly stronger" had been the standing argument for the guards.
///
/// MEASURED, in a throwaway workspace of three path crates under
/// `cargo 1.95.0`, because a sentence about cargo is exactly what failed
/// here: a root `alias = { package = "aaa", path = "aaa" }` with a member
/// `alias = { workspace = true, package = "bbb" }` puts `aaa` in
/// `cargo tree -p mem --depth 1`. With the root entry written as the
/// identity `aaa = { path = "aaa" }` and the member unchanged the answer
/// is `aaa` again, so `workspace = true` is a hard OVERRIDE and not
/// merely a rename lookup - which is why the fix is not a swap of two
/// branches. TWELVE keys were then written beside `workspace = true` one
/// at a time - `features`, `optional`, `default-features`, `public`,
/// `package`, `path`, `version`, `git`, `registry`, `lib`, `artifact` and
/// an outright `nonsense-key` - and cargo accepted all twelve and
/// resolved `aaa` for all twelve, so the root entry decides the whole
/// entry and not only its name.
///
/// It is not SILENT, which bd:xi-1hxb asserted and which is measured
/// false: `cargo check` prints `warning: <manifest>: unused manifest
/// key: dependencies.alias.package`, and the same warning appears in
/// this crate's own build log for the end-to-end probe below. It is a
/// warning and not an error, it fails no build and no gate, and
/// `cargo tree` and `cargo metadata` do not print it - which is why
/// twelve rounds of attacking these readers never met it.
///
/// Two further rows of the same probe place the limits: a root with no
/// entry for the key is "`dependency.alias` was not found in
/// `workspace.dependencies`", and `workspace = false` is "`workspace`
/// cannot be false", so neither is a manifest cargo accepts.
///
/// And MEASURED on this crate, with the rename the real root already
/// carries at `Cargo.toml:93`: appending a
/// `[target.'cfg(unix)'.dependencies]` table with
/// `rnix-parser = { workspace = true, package = "nix-facts" }` took this
/// file to exit 0, 11 of 11 passing - the local value naming a crate
/// [`ALLOWED`] already argues for - while
/// `cargo tree -p xi-fact-store --depth 1` listed `rnix v0.15.1` as a
/// direct edge argued for by nothing. Two controls are what make that a
/// result rather than an anecdote: the same entry WITHOUT the local
/// override reddens at exit 100, and with
/// `package = "zzz-nothing-argues-for-this"` it reddens at exit 100 too -
/// so the reader did read the entry, and did trust the local value.
#[test]
fn an_inherited_rename_outranks_a_members_own_package_field() {
  /// The member side of the bypass: both keys in one inline entry. Its own
  /// const, like every escape-bearing literal here, because
  /// `.rustfmt.toml` sets `format_strings = true` and rustfmt does not
  /// treat an escape as atomic.
  const BOTH: &str =
    "[dependencies]\nstate = { workspace = true, package = \"serde\" }\n";

  /// The same two keys as a sub-table.
  const SUB_TABLE: &str =
    "[dependencies.state]\nworkspace = true\npackage = \"serde\"\n";

  /// The same two keys as dotted fields.
  const DOTTED: &str =
    "[dependencies]\nstate.workspace = true\nstate.package = \"serde\"\n";

  /// The two keys in the other ORDER, under a target table.
  const TARGET_SWAPPED: &str = concat!(
    "[target.'cfg(unix)'.dependencies]\n",
    "state = { package = \"serde\", workspace = true }\n"
  );

  /// The same bypass in the dev table, which is an edge here like any
  /// other.
  const DEV: &str =
    "[dev-dependencies]\nstate = { workspace = true, package = \"serde\" }\n";

  /// The entry without the inheritance, which is this scenario's control.
  const LOCAL_ONLY: &str = "[dependencies]\nstate = { package = \"serde\" }\n";

  /// A root that renames this key to a forbidden crate.
  const RENAMING_ROOT: &str =
    "[workspace.dependencies]\nstate = { package = \"xi-core\" }\n";

  /// A root whose entry for this key is the IDENTITY, which is the row
  /// that pins `workspace = true` as an override rather than a lookup.
  const IDENTITY_ROOT: &str =
    "[workspace.dependencies]\nstate = { path = \"crates/state\" }\n";

  // THEN the root's package wins, in every spelling the member side can be
  // written in. The sub-table and dotted rows are here because a fix that
  // only reached inside an inline table would pass the first row alone,
  // and the swapped row because a reader that took whichever key it met
  // first would be right by luck.
  for (member, spelling) in [
    (BOTH, "an inline entry carrying both keys"),
    (SUB_TABLE, "a sub-table carrying both"),
    (DOTTED, "two dotted fields"),
    (
      TARGET_SWAPPED,
      "a target table with the keys in the other order",
    ),
    (DEV, "the dev table"),
  ] {
    let seen = edges(member, RENAMING_ROOT);
    assert!(
      seen.contains_key("xi-core"),
      "the reader gave the member's own `package =` precedence over \
       `workspace = true` for {spelling}. Cargo does the opposite and says \
       nothing about it, so this is a real edge on `xi-core` that the rule \
       cannot see. It returned {seen:?} for:\n{member}"
    );
    assert!(
      !seen.contains_key("serde"),
      "the reader answered `serde`, the value cargo IGNORES, for {spelling}. \
       Answering both names would hide the real edge behind an argued-for \
       one. It returned {seen:?}"
    );
  }

  // AND the rule itself sees it, not only the reader. Without this the fix
  // could be right in `member_package_of` and unplumbed.
  let through = edges(BOTH, RENAMING_ROOT);
  assert_eq!(
    forbidden_members(&through, &workspace_members(&root_manifest())),
    vec!["xi-core".to_owned()],
    "the twelfth spelling resolves in the reader and does not reach the rule, \
     so a root written that way is still a bypass. `declared_dependencies` \
     returned {through:?}"
  );

  // AND the local value still decides when nothing is inherited. This is
  // the control for the whole scenario: a reader that simply ignored
  // `package =` would pass every assertion above.
  let local = edges(LOCAL_ONLY, RENAMING_ROOT);
  assert!(
    local.contains_key("serde") && !local.contains_key("xi-core"),
    "a member that inherits NOTHING was given the root's rename, so the \
     precedence fix overshot and `package =` is now ignored outright. It \
     returned {local:?}"
  );

  // AND `workspace = true` against an entry that is not a rename resolves
  // to the KEY. MEASURED above: cargo answers `aaa` for a root
  // `aaa = { path = "aaa" }` and a member `aaa = { workspace = true,
  // package = "bbb" }`. This is the row that a swap of the two branches
  // gets wrong, because there is no rename to find and the local value is
  // still not the answer.
  let identity = edges(BOTH, IDENTITY_ROOT);
  assert!(
    identity.contains_key("state") && !identity.contains_key("serde"),
    "`workspace = true` with no rename to inherit answered something other \
     than the key, so the reader is falling back to the local `package =` \
     cargo discards. It returned {identity:?}"
  );
}

/// Scenario: the member reader sees both member roots.
///
/// GIVEN that `the_store_names_no_consumer_of_facts` asks whether a
///   declared name is a workspace MEMBER
/// WHEN the member list is read
/// THEN it holds names from `crates/` and from `design-system/` alike
/// AND a crates.io dependency is not among them
/// AND an explicit, NON-GLOB `members` entry is a member too
///
/// The other half of the same worry: the consumer scenario passes
/// trivially if [`workspace_members`] returns nothing, and it would
/// return nothing on an unreadable directory or a renamed member root. A
/// reader that saw only `crates/*` would call `xi-design-component` a
/// non-member and let this crate name a renderer.
///
/// The expected names are literals taken from the four manifests, and
/// `xi-design-primitive` is there specifically because its DIRECTORY is
/// `design-system/primitive`: a reader that collected directory names
/// would fail here and nowhere else.
///
/// The last clause is bd:xi-u8co, and it is here because the first three
/// could not have caught it. [`member_entries`] was
/// `.filter_map(|member| member.strip_suffix("/*"))`, so a `members` entry
/// that is not a glob was dropped - and the two names this scenario went
/// looking for, `crates` and `design-system`, are both globs, so the
/// scenario passed over a dropped third. Today's root carries no explicit
/// member, which is why the clause plants one rather than reading the real
/// array.
#[test]
fn the_member_reader_sees_both_member_roots() {
  /// A `members` array with one glob and one explicit entry. Its own
  /// const, like every escape-bearing literal in this file, because
  /// `.rustfmt.toml` sets `format_strings = true` and rustfmt does not
  /// treat an escape as atomic.
  const PLANTED: &str = concat!(
    "[workspace]\n",
    "members = [ \"design-system/*\", \"crates/nix-command\" ]\n"
  );

  // WHEN the workspace members are read
  let members = workspace_members(&root_manifest());

  // THEN each known member is among them
  for known in KNOWN_MEMBERS {
    assert!(
      members.iter().any(|m| m == known),
      "`{known}` is a member of this workspace and the reader did not see it, \
       so `the_store_names_no_consumer_of_facts` would let this crate name \
       it. It saw {} member(s): {members:?}",
      members.len()
    );
  }

  // AND a crates.io dependency is not mistaken for one
  assert!(
    !members.iter().any(|m| m == "serde"),
    "the reader called `serde` a workspace member, so it is reading something \
     other than the member manifests and the consumer rule would refuse edges \
     that break nothing"
  );

  // AND both roots the workspace declares are read, not just the first.
  // `member_entries` is parsed rather than scanned since bd:xi-2xli, which
  // is what makes a multi-line `members` array safe; this is the
  // assertion that would notice it reverting.
  let entries = member_entries(&root_manifest());
  assert!(
    entries.contains(&Member::Root("crates".to_owned()))
      && entries.contains(&Member::Root("design-system".to_owned())),
    "the workspace declares two member roots and the reader saw {entries:?}"
  );

  // AND an explicit, non-glob entry is classified and then READ. The
  // planted array names `crates/nix-command`, a directory that really
  // exists, so the name that comes back is read off a real manifest and
  // not off this fixture. The glob is written FIRST and is the other one,
  // `design-system/*`, deliberately: an ordering or a hardcoded `crates`
  // would show up here and nowhere else.
  let planted = member_entries(PLANTED);
  assert_eq!(
    planted,
    vec![
      Member::Root("design-system".to_owned()),
      Member::Named("crates/nix-command".to_owned()),
    ],
    "the reader dropped or mis-classified an explicit member. A `members` \
     entry without the glob is a crate cargo builds, and one this reader \
     cannot see is a name `forbidden_members` will never refuse"
  );
  let both = workspace_members(PLANTED);
  assert!(
    both.iter().any(|m| m == "nix-command"),
    "`nix-command` is named outright by the planted `members` array and no \
     rule in this file can see it, so an explicit member is still invisible \
     however well it is classified. The reader saw {both:?}"
  );
  assert!(
    both.iter().any(|m| m == "xi-design-primitive"),
    "the glob root went missing while the explicit entry was handled, so the \
     two arms are exclusive rather than both read. The reader saw {both:?}"
  );
}

/// Scenario: both manifests are text this file's parser accepts.
///
/// GIVEN that every scenario here is evidence only about text the reader
/// actually READ
/// WHEN each manifest this file reads is parsed
/// THEN both parse
/// AND text that is not TOML is an ERROR rather than an empty answer
/// AND a malformed ROOT is an error too, not a silent absence of renames
///
/// The descendant of the hand-rolled reader's `unreadable_constructs`, and
/// a smaller thing than it was. That function existed because all eleven
/// bypasses worked the same way: the reader met a construct it could not
/// read, and an unreadable construct read as a PASS. With `toml_edit` the
/// only construct that cannot be read is text that is not TOML, which cargo
/// itself refuses, so what is left to prove is just that the reader fails
/// CLOSED on it.
///
/// The root half is the one with history. [`workspace_renames`] used to
/// open the root itself and return `None` when it could not, so an
/// unreadable or moved root manifest silently turned every rename spelling
/// back into a bypass, and a guard that fails open on IO is a guard whose
/// absence reads as a pass.
#[test]
fn the_manifests_are_text_this_readers_parser_accepts() {
  // GIVEN both manifests this file reads
  let root = root_manifest();
  for (label, text) in [
    ("this crate's manifest", manifest()),
    ("the workspace manifest", root.clone()),
  ] {
    // THEN both parse
    let read = declared_dependencies(&text, &root);
    assert!(
      read.is_ok(),
      "{label} is not text this file's parser accepts, so every other \
       scenario here is evidence about nothing: {}",
      read.unwrap_err()
    );
  }

  // AND text that is not TOML is an ERROR and not an empty answer. A
  // reader that returned no dependencies for text it could not read is
  // the exact shape of all eleven bypasses this guard has had.
  assert!(
    declared_dependencies(MALFORMED, "").is_err(),
    "the reader answered `no dependencies` for text that is not TOML, so a \
     manifest it cannot read passes every rule in this file"
  );

  // AND a malformed ROOT is an error too, rather than a silent absence of
  // renames - which would turn every inherited rename back into a bypass.
  assert!(
    declared_dependencies("[dependencies]\nx = \"1\"\n", MALFORMED).is_err(),
    "a root manifest that does not parse was read as `no renames`, so an \
     inherited rename becomes invisible whenever the root is unreadable. That \
     is the failure mode this reader was given its root as an ARGUMENT to \
     avoid"
  );
}
