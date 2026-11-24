//! The dependency inversion, as a regression rather than a convention.
//!
//! `docs/adr/0001-three-crates-for-nix-state.md` opens its Consequences
//! on a sentence this file is the whole implementation of (this doc
//! said "ends on", which a reader checking it finds is three paragraphs
//! short of the end): "`nix-command` and
//! `nix-facts` stay xi-agnostic and publishable, so neither may name an
//! xi crate - the inversion is a property of the manifests, not a
//! convention." A convention is a thing a reader has to already know.
//! The manifest is a file, so it can be read, and a property that can
//! be read can fail the build instead of a review.
//!
//! # Why this file lands before there is any code to invert
//!
//! `design-system/primitive/tests/bdd_manifest_discipline.rs`, the file
//! this one is modelled on, exists because its crate's
//! zero-dependency property was cited as checked in two places and was
//! checked in neither for as long as the crate existed. An adversarial
//! verifier found the first citation while checking something else.
//!
//! The repair there was to add the guard late, against a crate that
//! already had readers. Here the guard arrives with the directory, so
//! the first edge anyone adds has to be argued for in [`ALLOWED`] in
//! the commit that adds it, rather than argued with afterwards.
//!
//! # What it guards
//!
//! FOUR properties of the manifest, and SEVEN scenarios that are about this
//! file rather than about the manifest - eleven bullets over eleven
//! `#[test]` functions, counted at the commit that says so.
//!
//! This sentence said "Three properties of one file, and three scenarios",
//! which is six, and stood over EIGHT bullets in a file that then held TEN
//! tests: three numbers and three different wrong answers, with two
//! scenarios bulleted nowhere at all. bd:xi-npda, and the twin one crate
//! over fixed the same class the round before while writing that counting
//! "is the cheapest thing in this file to get wrong and the easiest to
//! check".
//!
//! The four properties of the manifest:
//!
//! * every declared dependency is one that was argued for IN THE TABLE it is
//!   declared in, which is the catch-all and the thing that keeps [`ALLOWED`]
//!   honest;
//! * no `xi-*` crate appears in any dependency table, which is checked
//!   INDEPENDENTLY of [`ALLOWED`] because the catch-all can be satisfied by
//!   editing the list, and this half may not be;
//! * no WORKSPACE MEMBER appears either, which is the same rule widened past
//!   the prefix: `nix-command` and `design-system/primitive` are xi's crates
//!   and only one of them is spelled `xi-*`. This was the first of the two
//!   bullets the old count had lost;
//! * the crate is publishable on its own, which is what makes naming no xi
//!   crate mean something rather than being a habit.
//!
//! And the seven that are about this file:
//!
//! * the reader sees every spelling a dependency can be written in, which was
//!   the only scenario here that would fail today if it were wrong, and
//!   therefore the only evidence that the four above read anything at all;
//! * the reader sees every spelling of an INHERITED rename, which is the same
//!   argument one file out. It is a scenario of its own because the rename
//!   lives in the ROOT manifest, so until the reader took that manifest's text
//!   as an argument there was no way to fixture it - and five spellings of it
//!   duly had to be found by hand;
//! * an inherited rename OUTRANKS a member's own `package =`, which is the
//!   twelfth spelling and the first one that was not about TOML: both keys were
//!   read and their precedence was backwards. It is a scenario of its own
//!   because what it pins is a measurement of cargo, and the sentence it
//!   replaced was a description of cargo (bd:xi-1hxb);
//! * [`ALLOWED`] records WHICH table argued for a name, so a name argued for as
//!   a test helper is refused in a shipped table. That scenario is the
//!   deliverable of bd:xi-2xli and the reason the swap below was affordable;
//! * [`ALLOWED`] argues for nothing this manifest does not declare, the one
//!   scenario here that reads that list in the other direction. It exists
//!   because three entries written for a bypass MEASUREMENT shipped in it, and
//!   one of them was then measured taking a real, undocumented `semver` edge to
//!   exit 0 (see
//!   [`the_argued_for_set_holds_no_permission_this_manifest_does_not_use`]);
//! * the MEMBER reader sees both glob roots and an explicit, non-glob `members`
//!   entry alike, without which the widened rule passes trivially on an empty
//!   member list. The second clause is bd:xi-u8co, and it is the other bullet
//!   the old count had lost;
//! * both manifests are text this file's parser accepts, and text it does not
//!   accept is an ERROR rather than an empty answer. That is the descendant of
//!   the hand-rolled reader's `unreadable_constructs`, and it is the scenario
//!   that stops a guard reporting green over a file it never read.
//!
//! Deliberately absent: a banned-crate list, and any scan of `src/`.
//! `crates/xi-nixlog`'s equivalent file carries both because that crate
//! is allowed SOME edges and so needs a list of the wrong ones, and
//! because it holds a parser that could start emitting colour. This
//! crate holds nothing yet, and an allow-list of five subsumes every
//! ban-list: a crate that may name five things cannot name `yansi`.
//! (Four, until bd:xi-pjlg added the one dev-only edge below; five, until
//! bead `xi-yrrm` measured that `nix-command` was declared and never
//! called and removed it.)
//! When types land, a source scan for the no-IO half is a separate
//! bead's work and a different kind of reading.
//!
//! # Twelve spellings, and the reader that ended the TOML ones
//!
//! A forbidden crate's name can hide in the dependency KEY, in a
//! member-local `package =` rename, in an INHERITED rename the member
//! writes only `workspace = true` for, and in eight further SPELLINGS of
//! those three. The eight were not eight hiding places. They were two
//! defects: a TOML key was compared as a STRING, and a physical LINE was
//! taken for a TOML entry. Each was found by someone attacking the previous
//! fix, each measured at exit 0 with `cargo tree -p nix-facts --depth 1`
//! listing `xi-view v4.5.0` while the double-quoted inline rename, the
//! control, reddened at exit 100.
//!
//! The last four are worth naming. Three (bd:xi-pjlg, bd:xi-2xli) are what
//! moved this file off a hand-rolled reader, and the fourth is what showed
//! that a correct parser is not a correct model:
//!
//! 9. a dotted key naming a dependency table under a header whose own segments
//!    do not contain `dependencies`: `[target.'cfg(unix)']` then
//!    `dependencies.repr.package = "xi-view"`. MEASURED at exit 0, 6 of 6
//!    scenarios passing, with the edge listed by `cargo tree`. The bead that
//!    reported it spelled the second line `dependencies.repr = { package =
//!    "xi-view" }`, and THAT spelling reddened at exit 100: the inline value
//!    reached `renamed_package` and the fully dotted one did not. The
//!    difference is the whole lesson about hand-rolled readers, so both
//!    spellings are fixtured below.
//! 10. a multi-line inline table whose CONTINUATION line begins with `[`. The
//!     refusal rule read PHYSICAL lines, so `[ ] }` was taken for a table
//!     header, its `in_deps` went false, and the rule was disabled for the
//!     whole rest of a real `[dependencies]` table - which let the escaped
//!     spelling `package = "xi-view"` back in. MEASURED at exit 0 with the edge
//!     listed.
//! 11. root-side: `[workspace]` with `dependencies.repr = { package = "xi-view"
//!     }` resolved to nothing, because the inherited-rename reader had no
//!     dotted-table-key branch. Reproduced as a fixture rather than end to end,
//!     because the root manifest is not in bd:xi-pjlg's partition and a guard
//!     measurement that edits a file the bead may not write is not a
//!     measurement anyone can repeat.
//! 12. the first one that was not about TOML at all: a member writing BOTH
//!     `workspace = true` and a local `package =`. Both keys were already read;
//!     their PRECEDENCE was backwards, so the reader answered the local value
//!     where cargo answers the root's and discards the local one. MEASURED end
//!     to end on this crate with the rename the real root carries -
//!     `[target.'cfg(unix)'.dependencies]` with `rnix-parser = { workspace =
//!     true, package = "serde" }` - at exit 0, 10 of 10 passing, while `cargo
//!     tree -p nix-facts --depth 1` listed `rnix v0.15.1`. Two controls:
//!     without the local override, exit 100; with `package =
//!     "zzz-nothing-argues-for-this"`, exit 100 - so the reader did read the
//!     entry and did trust the value cargo throws away. bd:xi-1hxb, and the one
//!     spelling the architecture gate shared, which is why it is also the
//!     counterexample to the section below.
//!
//! # The parsing, which this file used to refuse to do
//!
//! `crates/xtask/src/arch/graph.rs` reads these same manifests with
//! `toml_edit`, and bd:xi-pjlg MEASURED that it catches every spelling above.
//! The gate these guards are modelled on was therefore strictly STRONGER
//! than they were, on exactly the spellings they had claimed to have
//! finished enumerating. That reader is now this one, in about forty lines:
//! [`declared_dependencies`], [`workspace_renames`], [`package_of`] and
//! [`member_package_of`].
//!
//! THAT CLAIM NOW HAS A MEASURED COUNTEREXAMPLE, and it is the reason
//! bd:xi-1hxb was a P1 rather than a tidy-up. `member_package_of` was copied
//! from that module along with everything else, precedence defect included,
//! so for the twelfth spelling the gate was not stronger: it was identically
//! wrong. Measured end to end with a root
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
//!   `[dependencies]` would have passed it silently from that commit on, in the
//!   crate whose promise is the shortness of that list. [`ALLOWED`] now carries
//!   a [`Table`] per name and
//!   [`the_argued_for_set_records_which_table_argued_for_a_name`] is the
//!   scenario that proves it, with the shipped-table spelling reading.
//! * **"A test that needs a dependency to read a manifest can stop being
//!   runnable."** MEASURED FALSE as stated: this test binary already does not
//!   link unless this crate's four shipped dependencies resolve. The honest
//!   claim was the narrower "no dependency added FOR THE TEST", and that is
//!   what this file now trades away, for a reader that decides what four rounds
//!   of special cases could not.
//! * **Partition.** bd:xi-pjlg could write this file and not `Cargo.toml`.
//!   bd:xi-2xli's partition is both, which is why the swap happens here.
//!
//! What the swap deleted, which is the other half of its price: `key_segments`,
//! `quoted_value`, `renamed_package`, `inherited_rename`, `logical_lines`,
//! `closed`, `UNDECODABLE` and `unreadable_constructs`. Four of the eleven
//! spellings existed only because those functions did, and two of the declared
//! blind spots below went with them.
//!
//! What it did NOT delete is the fixtures. Every spelling above is still a row
//! in [`the_reader_sees_every_table_a_dependency_could_hide_in`] or in
//! [`the_root_reader_sees_every_spelling_of_an_inherited_rename`], because a
//! correct reader that agrees with a correct manifest is still a guard with no
//! evidence, and because the next reader this file gets should have to pass
//! the same eleven.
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
//! `repr = { path = "../xi-view" }` in this manifest's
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
//! * EIGHT mutations of the reader were each run against the ten scenarios that
//!   then existed, and each was killed. One SURVIVED at first - demanding a
//!   real TOML table where the reader accepts anything table-LIKE - because a
//!   header and a dotted key both build a `Table` and no fixture used an inline
//!   one. The two root-side inline rows below are that mutant's killers, and
//!   the only thing in this file that was found by attacking the reader rather
//!   than the manifest. THREE NO-OP MUTATIONS were run in the same sweep, so
//!   that a harness scoring everything as a kill could not have produced the
//!   result; all three stayed green.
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
//! The copy is still a copy. `crates/xi-fact-store/tests/
//! bdd_manifest_discipline.rs` holds the same reader with its own
//! [`ALLOWED`] and its own rule, and a defect in one is a defect in both -
//! which has happened twice. Sharing it would mean a crate of test
//! helpers that both manifests would then have to argue for, and the
//! shortness of these two lists is the property both files exist to
//! protect. So both carry the same fixtures instead.
//!
//! # What this file cannot see
//!
//! Declared rather than left to be discovered, in the manner of the
//! architecture gate's own declared blind spots, and in TWO lists - because
//! the single list this section used to be was dishonest about direction.
//! Everything it named errs toward REFUSING an edge that does not exist,
//! which is the safe direction for a rule that only ever refuses. All three
//! spellings bd:xi-pjlg found erred the OTHER way: the guard refused nothing
//! while `cargo tree -p nix-facts --depth 1` printed the edge. None was
//! declared, and a list naming only the safe direction reads as though the
//! unsafe direction were closed.
//!
//! ## Cannot see an edge that IS real, which is the direction that bites
//!
//! * **A `[patch]` table or a `.cargo/config.toml` redirect**, either of which
//!   can make one package name resolve to a different crate. The architecture
//!   gate declares the same hole in the same words.
//! * **A dependency table [`TABLES`] does not name.** This is the one list the
//!   reader still consults, and it is cargo's own schema rather than a guess at
//!   where a name might hide: the three tables, each also read under every
//!   `[target.'cfg(...)']`. A fourth would be invisible here, and would equally
//!   be invisible to `crates/xtask/src/arch/graph.rs`, which names the same
//!   three.
//! * **A precedence between two keys that cargo changes.** The reader's model
//!   of `workspace = true` outranking a local `package =` is MEASURED against
//!   `cargo 1.95.0` and against nothing else, so a future cargo that resolved
//!   the pair differently would make this reader name the wrong package with no
//!   test here going red. That is the shape bd:xi-1hxb had, and it is the one
//!   item on this list that twelve rounds of attacking the manifest could not
//!   have surfaced: the defect was in the MODEL and not in the text.
//! * **Whether the edge is USED.** An unused dependency satisfies everything
//!   here, and that is not hypothetical: this manifest declared `nix-command`
//!   and called it from nothing but two doc comments until bd:xi-yrrm measured
//!   it. Clippy and review are what catch that, not this file.
//! * **A transitive path.** Only this manifest's direct edges are read, and
//!   `Cargo.lock` is not read at all, so an xi crate reached through a third
//!   crate is invisible. For this crate it is also impossible for another
//!   reason: every xi crate that could be reached would have to not name this
//!   one, and the ones that matter do.
//!
//! ## Refuses more than it needs to, which is the safe direction
//!
//! * **A target the build never uses.** `[target.'cfg(windows)'.dependencies]`
//!   counts as an edge here, whatever the host is. That is deliberate: the rule
//!   is about what the manifest DECLARES, and a crate that is xi-agnostic only
//!   on Linux is not xi-agnostic.
//!
//! This list used to be two items longer, and the two that went are the
//! reason the section is worth keeping accurate: a dot inside a quoted key
//! segment, and a dotted key whose segment merely CONTAINED `dependencies`,
//! so `metadata.dependencies.x` under `[package]` read as an edge on `x`.
//! Both were artefacts of comparing a TOML key as text. A parser decides
//! them, so they are gone rather than mitigated.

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
  /// `[dependencies]`. Ships in the artifact and in the published crate.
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
/// writing the sentence in the same commit. The TABLE is half of the
/// entry: `("toml_edit", Table::Dev)` argues for a test helper and says
/// nothing about shipping one, which is the asymmetry bd:xi-2xli exists
/// to restore.
///
/// None of the shipped four is used yet: this crate is an empty
/// representation at the bead that creates it, and the entries are the
/// ones `openspec/changes/xi-nix-fact-repository/design.md` commits the
/// types to needing. An entry that is still unused when the types land
/// should be deleted rather than kept warm.
///
/// `nix-command` WAS here, and bead `xi-yrrm` removed it. The sentence
/// above is the rule being applied rather than an exception to it: the
/// entry argued that "a question's RECIPE names the invocation whose output
/// answers it (design.md section 2), so that vocabulary has to be nameable
/// from here", and the types landed without ever naming it. MEASURED -
/// `nix_command` appears in this crate in two doc comments, `src/env.rs:68`
/// and `src/recipe/installation.rs:28`, and dropping the dependency leaves
/// `cargo check -p nix-facts --all-targets` at exit 0. The manifest's own
/// comment had conceded it: "running one happens a crate out".
///
/// Where it went: `crates/xi-fact-store`, which declares it and is now the
/// single entry in `FACT_HOMES` (`crates/xtask/src/arch/facts.rs`). That
/// list named THIS crate until the same bead moved it, which is the half of
/// the change nothing could have noticed from a count - the class read
/// 13 found / 13 known / 0 new before and after.
///
/// One consequence worth stating, because the removed entry stated the
/// opposite: with the runner gone, every SHIPPED name below is arithmetic
/// or serialisation, so this manifest comes much closer to carrying "no IO"
/// than it did. It still does not carry it - `serde_json` has reader and
/// writer entry points, and a manifest holds no call site - so the second
/// half of this crate's promise is still asserted by its module docs and
/// checked by a source scan that has not been written.
///
/// * `serde` and `serde_json` - Nix's machine-readable output is JSON, which is
///   what decode reads. The same derives are what the fact store's disk tier
///   writes back, and they belong on the types rather than beside them, or the
///   on-disk shape becomes a second declaration of one fact.
/// * `sha2` - a key is a digest over the recipe's output, the question's
///   discriminant and the installation (design.md section 2). Digesting is
///   arithmetic over bytes, so it belongs on the side of the seam that performs
///   no IO: the fact store hands over the bytes and asks for the key, rather
///   than deciding how a key is built.
/// * `thiserror` - decode fails on input it did not expect, and a caller has to
///   be able to tell that apart from an invocation failing. The same argument
///   put `thiserror` in `nix-command`, whose whole `[dependencies]` table is
///   that crate and `subprocess`. This doc said "entire dependency list", which
///   is wrong by one: `nix-command` also declares `serde_json` under
///   `[build-dependencies]`, and the scenario below counts a build table as an
///   edge, so the two sentences contradicted each other.
/// * `toml_edit`, and ONLY in `[dev-dependencies]` - this file reads two
///   manifests, and eleven spellings got past it while it read them with `std`
///   alone. The module docs carry the measurement and the three arguments that
///   had kept it out. It ships in nothing, and
///   [`the_argued_for_set_records_which_table_argued_for_a_name`] is what makes
///   that sentence enforceable rather than a promise.
const ALLOWED: &[(&str, Table)] = &[
  ("serde", Table::Normal),
  ("serde_json", Table::Normal),
  ("sha2", Table::Normal),
  ("thiserror", Table::Normal),
  (PARSER, Table::Dev),
];

/// The one dev-only edge, named once so that the scenario about tables and
/// the entry in [`ALLOWED`] cannot drift apart.
const PARSER: &str = "toml_edit";

/// Workspace members, by name, as their own manifests spell them.
///
/// Not a census: a new crate must not invalidate this. Four names chosen
/// for what each one would catch if the member reader broke.
///
/// * `xi` - the composition root, and the member that made the twelfth bypass
///   possible: it is not spelled `xi-*`, so the prefix half of the rule is
///   blind to it and only this list's arithmetic sees it.
/// * `xtask` - the other such member that is not one of the two xi-agnostic
///   crates, so a reader that special-cased `xi` alone would still be wrong.
/// * `xi-design-primitive` - its DIRECTORY is `design-system/primitive`, so a
///   reader that collected directory names fails here and nowhere else.
/// * `xi-core` - a plain `crates/*` member, which is the case a reader that
///   read only the second member root would miss.
const KNOWN_MEMBERS: &[&str] =
  &["xi", "xtask", "xi-design-primitive", "xi-core"];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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
  let root = crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("the workspace root, two above this crate")
    .join("Cargo.toml");
  fs::read_to_string(root).expect("the workspace has a manifest")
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
/// `repr = { package = "xi-view" }` is an edge on `xi-view` and not on
/// `repr`, so a rename cannot hide one. The value is what `toml_edit`
/// DECODED, which is why a multi-line basic string and a `-` escape
/// need no rule of their own: they were the seventh spelling, and the
/// hand-rolled reader could only refuse them.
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
/// member declaring its own `repr = { path = "..." }` beside a root that
/// renames the key `repr` resolves to `repr`, because that member is not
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
/// a member writing `repr.workspace = true` holds no occurrence of the real
/// name at all.
///
/// It replaced a function that compared the table header as a STRING, and a
/// measurement is what moved that rather than an argument. FIVE spellings of
/// one entry walked past `header == format!("workspace.dependencies.{key}")`,
/// each confirmed a real edge by `cargo tree -p nix-facts --depth 1` listing
/// `xi-view v4.5.0` against the inline spelling as a control, which reds at
/// exit 100: a quoted key, spaces around the dots, a quoted FIRST segment,
/// the dotted spelling of the inline entry, and a rename on the CONTINUATION
/// line of a multi-line inline table. A sixth, bd:xi-pjlg's eleventh, was a
/// dotted key under `[workspace]` NAMING the table instead of heading it.
/// All six are fixtured below, and `toml_edit` decides all six because TOML
/// normalizes every one of them into the same entry.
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

/// Every declared name that is an xi crate, which this crate may name
/// none of.
///
/// A function rather than a filter written out inside the scenario, so
/// that the scenario and the fixture proving the reader reaches it are
/// asserting ONE rule. With the filter inline, any fixture about it was
/// asserting a copy of it.
///
/// TWO conditions, and the second one is here because the first was not
/// enough. "An xi crate" was read as `starts_with("xi-")` for twelve
/// rounds, and `cargo metadata --no-deps` reports that four of this
/// workspace's 29 members do not match it: `xi`, `xtask`, `nix-command`
/// and `nix-facts`. An edge on `xi`, the composition root, was MEASURED
/// live at exit 0 with the suite at 44 of 44 and `cargo tree` printing the
/// edge; the only rule that reddened was the catch-all, which is the half
/// this file's own docs say may be satisfied by editing a list.
///
/// Neither condition is a list this file holds. `members` is read from the
/// root manifest and the member manifests, so a new crate is covered the
/// commit it lands, and there is no permission list to add a name to: the
/// entry `nix-command` once had in [`ALLOWED`] is gone, bead `xi-yrrm`
/// having measured that nothing in this crate ever called it. If a future
/// bead needs that edge back it has to come here and say so, which is the
/// behaviour this half is for.
///
/// The prefix condition is kept rather than replaced, because it catches
/// the one case the member read cannot: an `xi-*` crate published OUTSIDE
/// this workspace.
fn forbidden_crates(
  declared: &BTreeMap<String, BTreeSet<Table>>,
  members: &[String],
) -> Vec<String> {
  declared
    .keys()
    .filter(|name| name.starts_with("xi-") || members.contains(name))
    .cloned()
    .collect()
}

/// The workspace root, which is where the member roots are relative to.
fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("the workspace root, two above this crate")
    .to_path_buf()
}

/// The package name one manifest declares, read structurally.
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
/// [`workspace_members`] and no rule in this file could refuse it.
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
/// first would call `xi-design-component` a non-member.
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
/// By reading each member's own `[package] name` rather than its directory
/// name, because the two are allowed to differ: `design-system/primitive`
/// is `xi-design-primitive`, and a rule that compared directories would
/// miss every crate whose folder is spelled short.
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

/// How a manifest answers who decides this crate's version.
///
/// An enum rather than the spelling of a value, because the distinction
/// both this crate and `crates/xi-fact-store` are held to is exactly the
/// one a string comparison kept losing: `version = "0.1.0"` and
/// `version.workspace = true` are the same FIELD and opposite answers.
/// Making "both at once" unrepresentable is cheaper than a doc comment
/// saying it would be wrong.
#[derive(Debug, PartialEq, Eq)]
enum Version {
  /// `version = "0.1.0"`, this crate's own literal.
  Own(String),
  /// `version.workspace = true`, the workspace's.
  Inherited,
  /// No `version` field, or one in neither of those two shapes. Both
  /// scenarios that read this treat it as a failure, so the two cases need
  /// no telling apart.
  Neither,
}

/// Who decides this manifest's version, and `publish`, read structurally.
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

/// Whether this manifest says it is publishable.
///
/// `None` for a manifest with no `publish` field, which is cargo's default
/// of `true` and is NOT what this crate is allowed to rely on: the point of
/// the scenario below is that somebody wrote the word down.
///
/// # Errors
///
/// Fails if `manifest` is not TOML.
fn published(manifest: &str) -> Result<Option<bool>, String> {
  let doc = document(manifest)?;
  Ok(
    doc
      .get("package")
      .and_then(toml_edit::Item::as_table_like)
      .and_then(|package| package.get("publish"))
      .and_then(toml_edit::Item::as_bool),
  )
}

/// Scenario: the representation is publishable on its own.
///
/// GIVEN that the ADR requires `nix-command` and `nix-facts` to stay
/// "xi-agnostic and publishable"
/// WHEN this crate's `[package]` table is read
/// THEN `publish` is `true`
/// AND the version is this crate's own literal, not the workspace's
///
/// Publishability is half of what makes the inversion mean anything.
/// "It names no xi crate" is a claim about the dependency tables; "it
/// could be published alone" is the claim that makes the first one
/// consequential, because a crate that cannot leave the workspace is
/// only xi-agnostic by habit. `publish = false` would void it in one
/// word while every dependency scenario above stayed green.
///
/// The version is pinned to a SHAPE rather than to a number, so a bump to
/// 0.1.1 is not a build failure while `version.workspace = true` is. That
/// shape is the whole point: `crates/nix-command` carries 0.2.3 against a
/// workspace at 4.5.0, and a crate released on its own cadence cannot take
/// its version from a release it is not part of.
#[test]
fn the_representation_is_publishable_on_its_own() {
  // GIVEN this crate's package table
  let manifest = manifest();

  // THEN it is published
  assert_eq!(
    published(&manifest).expect("this manifest is TOML"),
    Some(true),
    "`publish` is not written as `true`. \
     docs/adr/0001-three-crates-for-nix-state.md requires this crate to stay \
     publishable on its own; a crate that cannot leave the workspace is \
     xi-agnostic only by habit, and every other scenario in this file would \
     stay green while that was lost."
  );

  // AND its version is its own, not the workspace's
  let version = version_of(&manifest).expect("this manifest is TOML");
  assert!(
    matches!(version, Version::Own(_)),
    "the version is {version:?}. It should be this crate's own literal, as \
     `crates/nix-command`'s 0.2.3 is: taken from the workspace, every xi \
     release becomes a release of this crate whether or not it changed."
  );
}

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN that this crate is the representation consumers name, and so
/// may name none of them
/// WHEN its dependency tables are read, in every spelling TOML allows
/// AND a declared name is not in [`ALLOWED`] for the table it is in
/// THEN the build fails, naming the dependency and the table
///
/// Stated as an allow-list rather than a ban-list on purpose. A
/// ban-list is a guess at what the next person will reach for and is
/// out of date the moment they reach for something else; this one is
/// wrong only in the direction of refusing a new edge until somebody
/// writes down why it exists.
#[test]
fn the_representation_declares_only_the_dependencies_it_argued_for() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read
  let declared = edges(&manifest, &root_manifest());

  // THEN each one was argued for, in the table it is declared in
  let unargued = unargued_edges(&declared);
  assert!(
    unargued.is_empty(),
    "{} edge(s) this crate did not argue for: {}\n\nThis crate is the typed \
     representation of what Nix said. It is named by consumers and names none \
     of them, and it performs no IO, so the set of things it can legitimately \
     need is small and closed. Add the name to `ALLOWED` WITH THE TABLE it \
     belongs in, and a sentence saying what it is for, in this commit, or \
     drop the edge.\n\nIf an entry says a name is argued for in another \
     table, that is the rule working: `toml_edit` reads manifests in this \
     test and ships in nothing.\n\nIf the thing you need is a lifetime, a \
     staleness decision or an invocation, it is not an edge here: those live \
     in the fact store, one crate out.",
    unargued.len(),
    unargued.join("; ")
  );
}

/// Scenario: the representation cannot name a consumer.
///
/// GIVEN `crates/nix-facts/Cargo.toml`
/// WHEN any `xi-*` crate is added to any of its dependency tables
/// THEN this test fails the build, naming the dependency
/// AND the failure is not a lint, so no attribute allows it
///
/// Verbatim from
/// `openspec/changes/xi-nix-fact-repository/specs/xi-nix-facts/spec.md`,
/// scenario "The representation cannot name a consumer".
///
/// This is NOT subsumed by the scenario above, which is the only reason
/// it is worth a second test. The allow-list is satisfiable by editing
/// the allow-list: a reader who needs one xi type adds the name to
/// [`ALLOWED`], writes a plausible sentence, and the catch-all agrees
/// with them. The prefix rule has no list to edit, so the only way to
/// satisfy it is to not have the edge. That asymmetry is deliberate: of
/// the two halves, this is the one the ADR says is not negotiable, so
/// it is the one that must not be negotiable in code either.
///
/// That last claim was FALSE as first shipped, and a verifier
/// demonstrated it rather than arguing it: a `package = "xi-view"`
/// rename under a non-`xi-` key left all four scenarios here green
/// while `cargo tree -p nix-facts --depth 1` listed `xi-view v4.5.0`.
/// The rule is unnegotiable only while the READER sees every way a name
/// can be written, and that took eleven spellings and a parser. A prefix
/// rule with one blind spelling is still a list to edit, just a shorter
/// one.
#[test]
fn the_representation_names_no_xi_crate_in_any_dependency_table() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read, in every spelling TOML allows
  let declared = edges(&manifest, &root_manifest());

  // THEN none of them is an xi crate
  let named = forbidden_crates(&declared, &workspace_members(&root_manifest()));
  assert!(
    named.is_empty(),
    "the representation names {} xi crate(s): {named:?}\n\nConsumers name \
     this crate; it names none of them. `nix-facts` stays publishable on its \
     own and xi-agnostic, which is the dependency inversion \
     docs/adr/0001-three-crates-for-nix-state.md required of the Nix internal \
     representation - and it is a property of this manifest rather than a \
     convention, which is what this test is.\n\nAdding the name to `ALLOWED` \
     does not settle this: that list is deliberately not consulted here. If a \
     type you need lives in an xi crate, then either it is a fact and belongs \
     HERE, or the code that needs both belongs in the fact store, which may \
     name xi crates.",
    named.len()
  );
}

/// Scenario: a workspace member is refused however it is spelled.
///
/// GIVEN that four of this workspace's 29 members are not spelled `xi-*`
/// WHEN one of them is declared in a dependency table
/// THEN the rule that does not consult [`ALLOWED`] refuses it
///
/// The TWELFTH bypass, and the first that is not a spelling: it is the
/// rule's SCOPE. `forbidden_crates` tested `starts_with("xi-")`, and
/// `cargo metadata --no-deps` reports that `xi`, `xtask`, `nix-command`
/// and `nix-facts` do not match it. MEASURED end to end before this
/// scenario existed: `xi = { path = "../xi" }` appended to this crate's
/// `[target.'cfg(unix)'.dependencies]`, with `("xi", Table::Normal)` added
/// to [`ALLOWED`] so only the independent half could object, left the suite
/// at exit 0, 44 of 44 passing, while `cargo tree -p nix-facts --depth 1`
/// printed `xi v4.5.0`. Without the [`ALLOWED`] entry the same edge
/// reddened at exit 100 on
/// [`the_representation_declares_only_the_dependencies_it_argued_for`]
/// ALONE - so the only thing holding was the half the file's own docs say
/// may be satisfied by editing a list.
///
/// `xi` is the composition root. An edge from the representation to it is
/// the inversion the ADR exists to forbid, stated as plainly as it can be
/// stated, and the unnegotiable half of the rule could not see it.
///
/// The spec does not catch it either, and that is worth recording rather
/// than quietly fixing: `openspec/changes/xi-nix-fact-repository/specs/
/// xi-nix-facts/spec.md` writes its WHEN as "any `xi-*` crate is added",
/// and `xi` is not `xi-*`. This guard is now STRICTER than the scenario it
/// was copied from, which is the safe direction for a widening but means
/// the spec's wording should follow.
#[test]
fn the_representation_names_no_workspace_member_either() {
  // GIVEN the workspace's own members, read rather than assumed
  let members = workspace_members(&root_manifest());
  assert!(
    members.iter().any(|name| name == "xi"),
    "`xi` is not among the {} members this reader found, so this scenario is \
     about nothing and `the_member_reader_sees_both_member_roots` should have \
     said so first. It found {members:?}",
    members.len()
  );
  // WHEN a member that is not spelled `xi-*` is declared
  let fixture = "[dependencies]\nxi = { path = \"../xi\" }\n";

  // THEN the rule that consults no list refuses it
  assert_eq!(
    forbidden_crates(&edges(fixture, ""), &members),
    vec!["xi".to_owned()],
    "an edge on `xi`, the composition root, is not refused by the half of \
     this rule that has no list to edit. MEASURED live at exit 0 with `cargo \
     tree -p nix-facts --depth 1` printing `xi v4.5.0`; the only thing that \
     reddened was the catch-all, which the docs above say may be satisfied by \
     adding a name to `ALLOWED`."
  );

  // AND the prefix half still refuses an `xi-*` crate that is NOT a
  // member, which is the case the member read cannot see.
  let published = "[dependencies]\nxi-elsewhere = \"1\"\n";
  assert_eq!(
    forbidden_crates(&edges(published, ""), &members),
    vec!["xi-elsewhere".to_owned()],
    "widening the rule to workspace members dropped the prefix half, so a \
     crate published as `xi-*` outside this workspace is now invisible"
  );

  // AND a name that is neither is still allowed through to the catch-all,
  // so the widening did not turn the rule into "refuse everything".
  assert!(
    forbidden_crates(&edges("[dependencies]\nserde = \"1\"\n", ""), &members)
      .is_empty(),
    "the rule refused `serde`, so it is no longer about xi crates and every \
     positive above passes for the wrong reason"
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
/// edge in the same breath, in the crate whose whole promise is that its
/// shipped list is `serde`, `serde_json`, `sha2`, `thiserror` and nothing
/// else. The information was never missing - [`declared_dependencies`] knew
/// which table it was reading - it was thrown away at the seam.
///
/// The first two assertions are not decoration. They are what stops this
/// scenario passing because somebody added `("toml_edit", Table::Normal)`
/// to [`ALLOWED`]: if the parser were argued for in a shipped table, the
/// third assertion would red and a reader would be told the rule is broken
/// rather than that the list is.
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
/// This scenario is the one thing in this file that reads [`ALLOWED`] in
/// the other direction, and it exists because the leftover it catches was
/// real rather than hypothetical. Proving a bypass end to end means putting
/// the alias AND the real package name in [`ALLOWED`] so that the catch-all
/// cannot mask the independent rule, which is the right technique and
/// leaves entries behind in a list whose whole job is to be short. A round
/// of this work shipped exactly that: `("repr", Table::Normal)`,
/// `("xi-view", Table::Normal)` and `("semver", Table::Normal)` survived in
/// [`ALLOWED`] with no sentence anywhere arguing for them.
///
/// MEASURED on that tree, because an unused permission sounds harmless
/// until somebody uses it. `semver.workspace = true` appended to
/// `[dependencies]`: guard exit 0, 46 of 46 scenarios passing, with
/// `cargo tree -p nix-facts --depth 1` printing `semver v1.0.28`. Dropping
/// the one [`ALLOWED`] line reddened
/// [`the_representation_declares_only_the_dependencies_it_argued_for`] at
/// exit 100, with "`semver` in [dependencies] is in no argued-for table".
/// A shipped, undocumented edge on the crate whose promise is the
/// shortness of that list, and the only thing holding the door was that
/// nobody had walked through it yet.
///
/// What it does NOT catch, stated because the direction matters: somebody
/// adding an entry AND the edge in one commit. The catch-all is satisfiable
/// by editing the catch-all, as this file's own docs say; the half that
/// cannot be edited is
/// [`the_representation_names_no_xi_crate_in_any_dependency_table`]. What
/// this scenario closes is narrower and was the live one: an entry that
/// outlives the measurement it was written for.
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
/// [`declared_dependencies`] returns, and today's manifest is correct
/// WHEN each spelling TOML offers is fed to the reader as a fixture
/// THEN every one yields the dependency's PACKAGE NAME
/// AND none of them yields `workspace`, which is a field and not a name
///
/// Written because the rule scenarios pass over a correct manifest, and
/// a guard whose only evidence is that it agrees with a correct file has
/// not been shown to read anything. The expected values here come from
/// TOML's own spelling rules rather than from re-running the reader, so a
/// reader that stopped seeing a shape disagrees with this test instead of
/// agreeing with itself.
///
/// Every row was a live bypass or is a shape one of them generalises, and
/// the rows survived the swap to `toml_edit` deliberately: the next reader
/// this file gets should have to pass the same eleven. The subtable case is
/// the one that has actually been got wrong most often -
/// `[dependencies.xi-view]` carries the name in its HEADER and
/// `workspace = true` in its body, so a scan of `key = value` lines alone
/// harvests the field and never sees the crate.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  for (fixture, names, spelling) in [
    (
      "[dependencies]\nxi-view = \"1\"\n",
      &["xi-view"][..],
      "a plain dependency",
    ),
    (
      "[dependencies]\nxi-view.workspace = true\n",
      &["xi-view"][..],
      "the dotted-key spelling this manifest uses",
    ),
    (
      "[dev-dependencies]\nxi-core = \"1\"\n",
      &["xi-core"][..],
      "a dev dependency, which ships in no artifact and is still an edge",
    ),
    (
      "[build-dependencies]\nserde_json = \"1\"\n",
      &["serde_json"][..],
      "a build dependency, as `crates/nix-command` has one",
    ),
    (
      "[target.'cfg(unix)'.dependencies]\nlibc = \"1\"\n",
      &["libc"][..],
      "a target-specific dependency",
    ),
    (
      "[dependencies.xi-view]\nworkspace = true\n",
      &["xi-view"][..],
      "a subtable, whose name is in the HEADER and not in a key",
    ),
    (
      "[target.'cfg(unix)'.dev-dependencies.xi-core]\nversion = \"4\"\n",
      &["xi-core"][..],
      "a target-specific dev subtable, both shapes at once",
    ),
    (
      "[dependencies]\nrepr = { package = \"xi-view\", version = \"4\" }\n",
      &["xi-view"][..],
      "a rename, whose key is an alias and whose name is a VALUE",
    ),
    (
      "[dependencies.repr]\npackage = \"xi-view\"\n",
      &["xi-view"][..],
      "a renamed subtable, where neither header nor key is the name",
    ),
    (
      "[dependencies]\nrepr.package = \"xi-view\"\n",
      &["xi-view"][..],
      "a rename written as a DOTTED key, which no root entry is involved in \
       at all",
    ),
    (
      "[dependencies . xi-view]\nworkspace = true\n",
      &["xi-view"][..],
      "a subtable header with spaces around its dot, which TOML reads as the \
       subtable above and a string comparison read as a plain table",
    ),
    (
      "[dependencies.\"xi-view\"]\nworkspace = true\n",
      &["xi-view"][..],
      "a subtable whose key is QUOTED, the spelling the member side had never \
       been attacked with",
    ),
    (
      "[dependencies]\nrepr = { package = 'xi-view' }\n",
      &["xi-view"][..],
      "a rename whose value is a TOML LITERAL string. The old reader stripped \
       a double quote and nothing else, so this was GREEN at exit 0 with the \
       edge real (bd:xi-pjlg, the fifth spelling)",
    ),
    (
      "dependencies.xi-view = { path = \"../xi-view\" }\n",
      &["xi-view"][..],
      "a dotted key that NAMES the dependency table instead of heading it, \
       with no `[dependencies]` line in the file at all - the sixth spelling, \
       and the only one of the first seven to hide a PLAIN forbidden name \
       with `ALLOWED` untouched",
    ),
    (
      "[dependencies]\nrepr = { features = [\n], package = \"xi-view\" }\n",
      &["xi-view"][..],
      "a rename on the CONTINUATION line of a multi-line inline table, the \
       shape `clap`, `nix` and `reqwest` are already written in in the real \
       root manifest. The eighth spelling, and the one that showed a LINE is \
       not an entry",
    ),
    (
      TARGET_DOTTED_INLINE,
      &["xi-view"][..],
      "a dotted key naming a dependency table under a header whose segments \
       do not contain `dependencies`, with an INLINE value. This is the \
       spelling bd:xi-pjlg reported as the ninth and MEASURED at exit 0; \
       re-measured, it reds at exit 100, because the inline value reached the \
       old rename reader",
    ),
    (
      TARGET_DOTTED_FIELD,
      &["xi-view"][..],
      "the same ninth spelling with the rename written as a dotted FIELD, \
       which is the one that was really green: exit 0, 6 of 6 scenarios \
       passing, `cargo tree -p nix-facts --depth 1` listing `xi-view v4.5.0`",
    ),
    (
      BRACKET_CONTINUATION,
      &["xi-view", "serde"][..],
      "the TENTH spelling: a continuation line beginning with `[`, which the \
       old refusal rule read as a table header and so disabled itself for the \
       whole rest of a real `[dependencies]` table. Both names are asserted, \
       because the point is that the folded entry AND the entry after it are \
       still read",
    ),
    (
      ESCAPED_RENAME,
      &["xi-view"][..],
      "the seventh spelling, now READ rather than refused: a hyphen written \
       as a backslash escape. The old reader could only refuse it, and its \
       catch-all's own remedy text took it to exit 0 under a mangled name",
    ),
    (
      TRIPLE_RENAME,
      &["xi-view"][..],
      "the seventh's other half, also read now: a multi-line basic string",
    ),
    (
      TARGET_FULLY_DOTTED,
      &["xi-view"][..],
      "the ninth spelling generalised: the WHOLE chain written as one dotted \
       key, with no table header in the file at all. Found by sweeping for a \
       twelfth spelling rather than by a bypass, and the reader already \
       decided it",
    ),
    (
      QUOTED_DEPS_SEGMENT,
      &["xi-view"][..],
      "the same, with the `dependencies` SEGMENT ITSELF quoted. This is the \
       key-as-a-string defect one level up from the five spellings bd:xi-c9xu \
       found, and the only reason it is not a twelfth bypass is that TOML \
       normalizes it and the reader no longer compares text",
    ),
    (
      INLINE_DEPS_TABLE,
      &["xi-view"][..],
      "the whole dependency table as ONE top-level inline value, which has \
       neither a header nor a dotted key to recognise",
    ),
    (
      INLINE_TARGET_CHAIN,
      &["xi-view"][..],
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

  // AND a key that merely CONTAINS `package` does not get its VALUE
  // read as a crate name. That is the one way the rename reader can be
  // wrong in the harmful direction: it would fail the build on a
  // correct manifest, and whoever hit that would delete the reader
  // rather than the boundary check, taking the rename rule with it.
  let ordinary = edges("[dependencies]\nmy-package = \"1\"\n", "");
  assert_eq!(
    ordinary.keys().collect::<Vec<&String>>(),
    vec!["my-package"],
    "the reader harvested a version string as a dependency name, so a \
     manifest with a key such as `my-package` fails a rule it does not break"
  );

  // AND `metadata.dependencies` under `[package]` is not an edge. This
  // was one of the two blind spots the swap deleted, and the docs above
  // say both are "gone rather than mitigated" - which until now was a
  // claim with no test. It errs in the SAFE direction, so it would not
  // have let an edge through; it would have failed the build on a
  // correct manifest, and whoever hit that deletes the reader.
  assert!(
    edges("[package]\nmetadata.dependencies.xi-view = \"1\"\n", "").is_empty(),
    "`metadata.dependencies.xi-view` under `[package]` was read as an edge on \
     `xi-view`. It is cargo metadata and not a dependency table, and a guard \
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
        .map(|t| t.iter().copied().collect()),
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
  "[target.'cfg(unix)']\ndependencies.repr = { package = \"xi-view\" }\n";

/// The ninth spelling that was actually green, with the rename as a dotted
/// FIELD rather than an inline value.
const TARGET_DOTTED_FIELD: &str =
  "[target.'cfg(unix)']\ndependencies.repr.package = \"xi-view\"\n";

/// The tenth spelling: a continuation line beginning with `[`.
const BRACKET_CONTINUATION: &str = concat!(
  "[dependencies]\n",
  "serde = { version = \"1\", features =\n",
  "[ ] }\n",
  "repr = { package = \"xi-view\" }\n"
);

/// The seventh spelling's escape half, which the parser DECODES.
const ESCAPED_RENAME: &str =
  "[dependencies]\nrepr = { package = \"xi\\u002Dview\" }\n";

/// The seventh spelling's multi-line-string half, also decoded.
const TRIPLE_RENAME: &str =
  "[dependencies]\nrepr = { package = \"\"\"xi-view\"\"\" }\n";

/// The ninth spelling with the WHOLE chain as one dotted key.
const TARGET_FULLY_DOTTED: &str =
  "target.'cfg(unix)'.dependencies.xi-view = { version = \"1\" }\n";

/// The same with the `dependencies` segment itself quoted.
const QUOTED_DEPS_SEGMENT: &str =
  "[target.'cfg(unix)']\n\"dependencies\".repr.package = \"xi-view\"\n";

/// A whole dependency table written as one top-level inline value.
const INLINE_DEPS_TABLE: &str =
  "dependencies = { xi-view = { version = \"1\" } }\n";

/// The target chain written as inline tables the whole way down.
const INLINE_TARGET_CHAIN: &str = concat!(
  "target = { 'cfg(unix)' = { dependencies = ",
  "{ xi-view = { version = \"1\" } } } }\n"
);

/// Text that is not TOML at all, for the scenario that proves the reader
/// fails CLOSED on it.
const MALFORMED: &str = "[dependencies\nxi-view = ";

/// Scenario: the inherited-rename reader sees every spelling of one entry.
///
/// GIVEN that an inherited rename leaves no trace in this crate's own
/// manifest, so [`workspace_renames`] is the only thing that can see it
/// WHEN each spelling of one `[workspace.dependencies]` entry is fed to it
/// as a ROOT fixture
/// THEN every one resolves the alias to `xi-view`
/// AND a root that renames a DIFFERENT key resolves nothing
///
/// This scenario is what bd:xi-c9xu buys. Five of the spellings below were
/// live bypasses, each measured at exit 0 with
/// `cargo tree -p nix-facts --depth 1` listing `xi-view v4.5.0` while
/// [`the_representation_names_no_xi_crate_in_any_dependency_table`]
/// passed; the inline spelling was the control and reddened at exit 100.
/// They had to be found by hand because this half of the rule had no
/// fixture: the reader opened the real root manifest, so no test could
/// write one. Taking the root as an argument is what turns them into
/// regressions.
///
/// The last positive row is bd:xi-pjlg's eleventh spelling, and it is the
/// one that was still live when `toml_edit` replaced the reader: a dotted
/// key under `[workspace]` NAMING the dependency table instead of heading
/// it. It was reproduced as a fixture and not end to end, because an
/// end-to-end run would have meant editing the workspace manifest, which
/// that bead's partition did not include.
///
/// The negative controls are not decoration, they are what makes a green
/// run mean anything. A reader that returned the first `package` value it
/// found anywhere would pass all the positives, and would also resolve
/// `repr` out of a root that renames `other` - which would turn every key
/// in this manifest into every rename in the root's.
#[test]
fn the_root_reader_sees_every_spelling_of_an_inherited_rename() {
  /// The member side of the last assertion, in a const of its own
  /// because it carries escapes: `.rustfmt.toml` sets
  /// `format_strings = true`, and rustfmt does not treat an escape as
  /// atomic, so a literal long enough to wrap can have a `\n` split
  /// across the continuation and still compile.
  const MEMBER: &str = "[dependencies.repr]\nworkspace = true\n";

  // Each root fixture is built from two short pieces rather than written
  // out as one literal, for the same reason.
  let root_with = |header: &str, body: &str| format!("{header}\n{body}\n");

  for (header, body, spelling) in [
    (
      "[workspace.dependencies]",
      "repr = { package = \"xi-view\" }",
      "the INLINE entry, which is the control: this one already reddened",
    ),
    (
      "[workspace.dependencies.repr]",
      "package = \"xi-view\"",
      "a sub-table, the plainest spelling of the same entry",
    ),
    (
      "[workspace.dependencies.\"repr\"]",
      "package = \"xi-view\"",
      "a QUOTED key, which TOML normalizes and `==` did not",
    ),
    (
      "[workspace.dependencies . repr]",
      "package = \"xi-view\"",
      "SPACES around the dots, same defect",
    ),
    (
      "[\"workspace\".dependencies.repr]",
      "package = \"xi-view\"",
      "a quoted FIRST segment, which the bead did not name",
    ),
    (
      "[workspace.dependencies]",
      "repr.package = \"xi-view\"",
      "the DOTTED spelling of the inline entry, which the old reader's other \
       half could not see either",
    ),
    (
      "[workspace.dependencies]",
      "repr = { package = 'xi-view' }",
      "a LITERAL-string rename value, which the old value reader could not \
       read because it stripped a double quote and nothing else",
    ),
    (
      "[workspace.dependencies]",
      "repr = { features = [\n], package = \"xi-view\" }",
      "a rename on the CONTINUATION line of a multi-line inline table, which \
       the reader could not see while it read PHYSICAL lines",
    ),
    (
      "[workspace]",
      "dependencies.repr = { package = \"xi-view\" }",
      "the ELEVENTH spelling: a dotted key NAMING the workspace dependency \
       table instead of heading it. Reproduced as a red fixture in both \
       guards before the parser landed",
    ),
    (
      "[workspace]",
      "dependencies.repr.package = \"xi-view\"",
      "the eleventh with the rename as a dotted FIELD too, which is the \
       spelling that was green one file out",
    ),
    (
      "[workspace]",
      "dependencies = { repr = { package = \"xi-view\" } }",
      "the whole workspace dependency table as one INLINE value. Added \
       because a mutation that demanded a real TOML table here, rather than \
       anything table-LIKE, survived every other row in this list: a header \
       and a dotted key both build a Table, and only this spelling and the \
       one below build an inline one",
    ),
    (
      "workspace = { dependencies = { repr = { package = \"xi-view\" } } }",
      "# no second line; the entry above is the whole root",
      "the same one level up, with `[workspace]` itself inline. Same \
       mutation, and this is the row that pins the OUTER lookup",
    ),
  ] {
    let root = root_with(header, body);
    let renames = workspace_renames(&root).expect("the fixture is TOML");
    assert_eq!(
      renames.get("repr").map(String::as_str),
      Some("xi-view"),
      "the reader is blind to {spelling}, so a member writing `repr.workspace \
       = true` would declare an edge on `xi-view` that no scenario in this \
       file can see. The root it read was:\n{root}"
    );
  }

  for (header, body, spelling) in [
    (
      "[workspace.dependencies]",
      "other = { package = \"xi-view\" }",
      "an inline rename of a DIFFERENT key",
    ),
    (
      "[workspace.dependencies]",
      "other.package = \"xi-view\"",
      "a dotted rename of a different key",
    ),
    (
      "[workspace.dependencies.other]",
      "package = \"xi-view\"",
      "a sub-table rename of a different key",
    ),
    (
      "[package.metadata.repr]",
      "package = \"xi-view\"",
      "a `package =` outside `[workspace.dependencies]` entirely",
    ),
    (
      "[workspace.dependencies.repr]",
      "path = \"crates/repr\"",
      "an entry for this key that is not a rename at all",
    ),
    (
      "[workspace.dependencies]",
      "other = { features = [\n], package = \"xi-view\" }",
      "a MULTI-LINE rename of a different key, which must not be attributed \
       to this one",
    ),
  ] {
    let root = root_with(header, body);
    let renames = workspace_renames(&root).expect("the fixture is TOML");
    assert_eq!(
      renames.get("repr"),
      None,
      "the reader resolved `repr` out of {spelling}, so it is matching a \
       `package` value rather than the KEY, and every positive above passes \
       for the wrong reason. The root it read was:\n{root}"
    );
  }

  // AND the resolution is plumbed through the reader the scenarios use,
  // rather than only reachable from this test.
  let root = root_with(
    "[workspace.dependencies . \"repr\"]",
    "package = \"xi-view\"",
  );
  let seen = edges(MEMBER, &root);
  assert!(
    seen.contains_key("xi-view"),
    "`declared_dependencies` did not resolve the inherited rename, so the two \
     rule scenarios are blind to it however well `workspace_renames` reads. \
     It returned {seen:?}"
  );

  // AND a member that declares its OWN entry for a renamed key does not
  // inherit. Without the `workspace = true` test, every key in this
  // manifest would resolve to every rename in the root's.
  let own = edges("[dependencies]\nrepr = { path = \"x\" }\n", &root);
  assert!(
    !own.contains_key("xi-view"),
    "a member entry that inherits NOTHING was given the root's rename, so the \
     rename map is being applied by key alone. It returned {own:?}"
  );

  // AND the ELEVENTH spelling reaches the RULE, not only
  // `workspace_renames`. This is as far as that chain can be proven
  // without editing the workspace manifest, which bd:xi-2xli's partition
  // does not include: a member inheriting `repr` from a root written that
  // way resolves to `xi-view`, and the assertion calls the rule's own
  // function rather than a copy of its filter.
  let dotted = root_with(
    "[workspace]",
    "dependencies.repr = { package = \"xi-view\" }",
  );
  let through = edges(MEMBER, &dotted);
  assert_eq!(
    forbidden_crates(&through, &workspace_members(&root_manifest())),
    vec!["xi-view".to_owned()],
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
  // hand-rolled reader would have needed for the tenth spelling could not
  // have been applied to this root without failing the build on a correct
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
/// readers implemented it: these two guards and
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
/// `rnix-parser = { workspace = true, package = "serde" }` took this file
/// to exit 0, 10 of 10 passing, while `cargo tree -p nix-facts --depth 1`
/// listed `rnix v0.15.1` as a direct edge argued for by nothing. Two
/// controls are what make that a result rather than an anecdote: the same
/// entry WITHOUT the local override reddens at exit 100, and with
/// `package = "zzz-nothing-argues-for-this"` it reddens at exit 100 too -
/// so the reader did read the entry, and did trust the local value.
#[test]
fn an_inherited_rename_outranks_a_members_own_package_field() {
  /// The member side of the bypass: both keys in one inline entry. Its own
  /// const, like every escape-bearing literal here, because
  /// `.rustfmt.toml` sets `format_strings = true` and rustfmt does not
  /// treat an escape as atomic.
  const BOTH: &str =
    "[dependencies]\nrepr = { workspace = true, package = \"serde\" }\n";

  /// The same two keys as a sub-table.
  const SUB_TABLE: &str =
    "[dependencies.repr]\nworkspace = true\npackage = \"serde\"\n";

  /// The same two keys as dotted fields.
  const DOTTED: &str =
    "[dependencies]\nrepr.workspace = true\nrepr.package = \"serde\"\n";

  /// The two keys in the other ORDER, under a target table.
  const TARGET_SWAPPED: &str = concat!(
    "[target.'cfg(unix)'.dependencies]\n",
    "repr = { package = \"serde\", workspace = true }\n"
  );

  /// The same bypass in the dev table, which is an edge here like any
  /// other.
  const DEV: &str =
    "[dev-dependencies]\nrepr = { workspace = true, package = \"serde\" }\n";

  /// The entry without the inheritance, which is this scenario's control.
  const LOCAL_ONLY: &str = "[dependencies]\nrepr = { package = \"serde\" }\n";

  /// A root that renames this key to a forbidden crate.
  const RENAMING_ROOT: &str =
    "[workspace.dependencies]\nrepr = { package = \"xi-view\" }\n";

  /// A root whose entry for this key is the IDENTITY, which is the row
  /// that pins `workspace = true` as an override rather than a lookup.
  const IDENTITY_ROOT: &str =
    "[workspace.dependencies]\nrepr = { path = \"crates/repr\" }\n";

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
      seen.contains_key("xi-view"),
      "the reader gave the member's own `package =` precedence over \
       `workspace = true` for {spelling}. Cargo does the opposite and says \
       nothing about it, so this is a real edge on `xi-view` that the rule \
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
    forbidden_crates(&through, &workspace_members(&root_manifest())),
    vec!["xi-view".to_owned()],
    "the twelfth spelling resolves in the reader and does not reach the rule, \
     so a root written that way is still a bypass. `declared_dependencies` \
     returned {through:?}"
  );

  // AND the local value still decides when nothing is inherited. This is
  // the control for the whole scenario: a reader that simply ignored
  // `package =` would pass every assertion above.
  let local = edges(LOCAL_ONLY, RENAMING_ROOT);
  assert!(
    local.contains_key("serde") && !local.contains_key("xi-view"),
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
    identity.contains_key("repr") && !identity.contains_key("serde"),
    "`workspace = true` with no rename to inherit answered something other \
     than the key, so the reader is falling back to the local `package =` \
     cargo discards. It returned {identity:?}"
  );
}

/// Scenario: the member reader sees both member roots.
///
/// GIVEN that [`the_representation_names_no_workspace_member_either`] asks
/// whether a declared name is a workspace MEMBER
/// WHEN the member list is read
/// THEN it holds names from `crates/` and from `design-system/` alike
/// AND a crates.io dependency is not among them
/// AND an explicit, NON-GLOB `members` entry is a member too
///
/// Without this, the widened rule passes trivially whenever
/// [`workspace_members`] returns nothing, and it would return nothing on
/// an unreadable directory or a renamed member root. That is the exact
/// failure shape all twelve bypasses had: a reader that answered "nothing
/// here" read as a PASS.
///
/// The expected names are literals taken from the four manifests.
/// `xi-design-primitive` is there specifically because its DIRECTORY is
/// `design-system/primitive`: a reader that collected directory names
/// would fail here and nowhere else. `xi` is there because it is the one
/// member whose name the prefix half of the rule cannot see.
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
       so `the_representation_names_no_workspace_member_either` would let \
       this crate name it. It saw {} member(s): {members:?}",
      members.len()
    );
  }

  // AND a crates.io dependency is not mistaken for one
  assert!(
    !members.iter().any(|m| m == "serde"),
    "the reader called `serde` a workspace member, so it is reading something \
     other than the member manifests and the widened rule would refuse edges \
     that break nothing"
  );

  // AND both roots the workspace declares are read, not just the first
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
     cannot see is a name `forbidden_crates` will never refuse"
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
