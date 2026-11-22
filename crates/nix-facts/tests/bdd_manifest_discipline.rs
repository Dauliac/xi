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
//! Three properties of one file, and two scenarios that are about this
//! file rather than about the manifest:
//!
//! * every declared dependency is one that was argued for, which is the
//!   catch-all and the thing that keeps [`ALLOWED`] honest;
//! * no `xi-*` crate appears in any dependency table, which is checked
//!   INDEPENDENTLY of [`ALLOWED`] because the catch-all can be satisfied by
//!   editing the list, and this half may not be;
//! * the crate is publishable on its own, which is what makes naming no xi
//!   crate mean something rather than being a habit;
//! * the reader sees every spelling a dependency can be written in, which is
//!   the only one of the four that would fail today if it were wrong, and
//!   therefore the only evidence that the other three read anything at all;
//! * the reader sees every spelling of an INHERITED rename, which is the same
//!   argument one file out. It is a scenario of its own because the rename
//!   lives in the ROOT manifest, so until the reader took that manifest's text
//!   as an argument there was no way to fixture it - and five spellings of it
//!   duly had to be found by hand.
//!
//! Deliberately absent: a banned-crate list, and any scan of `src/`.
//! `crates/xi-nixlog`'s equivalent file carries both because that crate
//! is allowed SOME edges and so needs a list of the wrong ones, and
//! because it holds a parser that could start emitting colour. This
//! crate holds nothing yet, and an allow-list of four subsumes every
//! ban-list: a crate that may name four things cannot name `yansi`.
//! (Five, until bead `xi-yrrm` measured that `nix-command` was declared
//! and never called and removed it.)
//! When types land, a source scan for the no-IO half is a separate
//! bead's work and a different kind of reading.
//!
//! # The reading, not the parsing
//!
//! The scan is `design-system/primitive`'s, copied rather than shared
//! because a test that needed a dependency in order to read a manifest
//! would be a test that could stop being runnable. That is why
//! `[dev-dependencies]` is empty and why this file names nothing but
//! `std`; the same scan that proves the dependency tables also reads
//! the dev table, so an edge added there later is caught by the
//! scenarios below rather than by a rule of its own.
//!
//! It reads every spelling TOML and Cargo offer, which this doc gave as
//! "both spellings" until a verifier found a third. A scan that
//! harvested only `key = value` lines from tables whose header contains
//! "dependencies" would read `workspace` out of a
//! `[dependencies.xi-view]` subtable and never see `xi-view`. A scan
//! that read keys and headers only would miss a RENAME, where the key
//! is an alias and `package = "xi-view"` carries the name - the one
//! spelling that let a real `xi-view` edge pass all four scenarios.
//!
//! It also reads DECLARED NAMES rather than raw manifest text, which
//! matters for the `xi-*` half specifically: the manifest argues its
//! own rule in a comment, and a scan of raw bytes would be tripped by
//! the sentence that states it. `crates/xi-nixlog`'s equivalent
//! scenario does match raw text, which is sound there only because the
//! names it forbids happen never to be mentioned in its manifest's
//! prose.
//!
//! "Every spelling" was then wrong FIVE more times, and all five were one
//! defect: a table header and a dependency key were compared as STRINGS,
//! and TOML normalizes quoting, whitespace around a dot, and the
//! difference between a dotted key and an inline table. [`key_segments`]
//! lists the measurement. The lesson that generalises is in which
//! direction the enumeration has to run: listing the places a name has
//! been seen to hide finds the next place it hid, while listing what the
//! FORMAT normalizes is finite and can be finished.
//!
//! # What this file cannot see
//!
//! Declared rather than left to be discovered, in the manner of the
//! architecture gate's own declared blind spots.
//!
//! * **A `[patch]` table or a `.cargo/config.toml` redirect**, either of which
//!   can make one package name resolve to a different crate. The architecture
//!   gate declares the same hole in the same words.
//! * **A dot INSIDE a quoted key segment.** `["workspace.dependencies".repr]`
//!   is a table whose name is literally `workspace.dependencies`, which is NOT
//!   `workspace.dependencies.repr`, and [`key_segments`] splits on the dot
//!   without asking whether it was quoted. So the two read alike here. The
//!   error is in the direction of refusing an edge that does not exist, which
//!   is the safe direction for a rule that only ever refuses, and Cargo warns
//!   `unused manifest key` on such a table, so a manifest that reaches it is
//!   already wrong.
//! * **Whether the edge is USED.** An unused dependency satisfies everything
//!   here, and that is not hypothetical: this manifest declared `nix-command`
//!   and called it from nothing but two doc comments until bd:xi-yrrm measured
//!   it. Clippy and review are what catch that, not this file.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{
  fs,
  path::{Path, PathBuf},
};

/// Everything this crate may name, and why each one.
///
/// A name missing from here fails the build, so adding an edge means
/// writing the sentence in the same commit. None of these is used yet:
/// this crate is an empty representation at the bead that creates it,
/// and the entries are the ones
/// `openspec/changes/xi-nix-fact-repository/design.md` commits the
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
/// opposite: with the runner gone, every name left below is arithmetic or
/// serialisation, so this manifest comes much closer to carrying "no IO"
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
const ALLOWED: &[&str] = &["serde", "serde_json", "sha2", "thiserror"];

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
/// only of shape: [`inherited_rename`] used to open the root itself and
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

/// One TOML key, in the segments TOML reads it as.
///
/// Split on the dots, then each segment stripped of the whitespace and
/// the quoting TOML allows around it, so that two spellings of one key
/// compare equal.
///
/// This replaced a raw string comparison, and a measurement is what moved
/// it rather than an argument. [`inherited_rename`] used to decide which
/// entry it was reading with
/// `header == format!("workspace.dependencies.{key}")`; TOML normalizes
/// such a key and `==` normalizes nothing, so FOUR further spellings of
/// one hiding place walked past it (bd:xi-c9xu). Each was confirmed a real
/// edge by `cargo tree -p nix-facts --depth 1` listing `xi-view v4.5.0`,
/// against the inline spelling as a control, which reds at exit 100:
///
/// * `[workspace.dependencies."repr"]`, a quoted key. GREEN at exit 0.
/// * `[workspace.dependencies . repr]`, spaces around the dots. GREEN.
/// * `["workspace".dependencies.repr]`, a quoted FIRST segment. GREEN, and not
///   named by the bead: the same blindness allows it, which is the reason to
///   enumerate what the FORMAT normalizes rather than where a name has already
///   been seen to hide.
/// * `[dependencies . repr]` in THIS manifest, where the spaces stopped the
///   header being read as a subtable at all. The reader then harvested
///   `workspace` out of the body - the field
///   [`the_reader_sees_every_table_a_dependency_could_hide_in`] asserts it
///   never harvests - so the catch-all reddened over a name that is not a
///   crate, while the prefix rule, the half that may not be negotiated, saw
///   nothing.
///
/// Still `std` alone, deliberately. A TOML parser would decide all of this
/// correctly and would cost the property this module's docs claim: a test
/// that needs a dependency in order to read a manifest is a test that can
/// stop being runnable. So the normalising happens here, and what it still
/// cannot do is written down in this module's docs.
fn key_segments(key: &str) -> Vec<String> {
  key
    .split('.')
    .map(|segment| {
      segment
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_owned()
    })
    .collect()
}

/// The string literal a `key = "value"` line carries, if it carries one.
///
/// Split out of [`renamed_package`] so that the DOTTED spelling of a
/// rename can reach it. `repr.package = "xi-view"` puts a dot immediately
/// before `package`, and [`renamed_package`]'s key-boundary check refuses
/// that on purpose, because a dot there can also be the tail of a longer
/// key. So the dotted form is recognised by splitting the key first and
/// reading the value here.
fn quoted_value(value: &str) -> Option<String> {
  let (literal, _) = value.trim().strip_prefix('"')?.split_once('"')?;
  Some(literal.to_owned())
}

/// The dependency keys declared under any `*dependencies*` table.
///
/// Reads every spelling TOML and Cargo offer, for the reason this
/// module's docs give: a `[dependencies.xi-view]` subtable declares
/// `xi-view` in its HEADER, and a scan of `key = value` lines alone
/// would harvest `workspace` from its body and never see the name. A
/// RENAME hides the name on the other side of the `=` instead, which is
/// what [`renamed_package`] and [`inherited_rename`] read.
///
/// `root` is the workspace manifest's TEXT rather than a path, so that
/// [`the_root_reader_sees_every_spelling_of_an_inherited_rename`] can feed
/// this reader a root it wrote. Before that it opened the real root
/// itself, which left the inherited-rename half of the rule with no
/// fixture at all - and that is why four spellings of it had to be found
/// by hand instead of by a test.
fn declared_dependencies(manifest: &str, root: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_keys = false;
  let mut in_table = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']');
      let segments = key_segments(header);
      let at = segments.iter().position(|s| s.contains("dependencies"));
      let named = at
        .and_then(|index| segments.get(index + 1))
        .filter(|name| !name.is_empty());
      if let Some(name) = named {
        if let Some(real) = inherited_rename(root, name) {
          out.push(real);
        }
        out.push(name.clone());
        // A subtable body holds the dependency's own fields, so a key
        // there is `workspace` or `version` and never a crate name -
        // except `package`, which the two rename readers handle.
        in_keys = false;
        in_table = true;
      } else {
        in_keys = at.is_some();
        in_table = in_keys;
      }
      continue;
    }
    if !in_table || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some(name) = renamed_package(trimmed) {
      out.push(name);
    }
    if !in_keys {
      continue;
    }
    let Some((key, value)) = trimmed.split_once('=') else {
      continue;
    };
    let segments = key_segments(key);
    let Some(name) = segments.first().filter(|name| !name.is_empty()) else {
      continue;
    };
    // `repr.package = "xi-view"` is the DOTTED spelling of a member-local
    // rename, and [`renamed_package`] cannot read it: the character before
    // `package` is the dot, which that function's key-boundary check
    // refuses so that `my-package = "1"` does not have its VERSION read as
    // a crate name. Here the key has already been split on the dot, so the
    // field name is known rather than guessed. MEASURED as a live bypass
    // at exit 0 with no root entry involved at all: `cargo tree -p
    // nix-facts --depth 1` listed `xi-view v4.5.0` while all four
    // scenarios passed.
    if segments.get(1).is_some_and(|field| field == "package")
      && let Some(real) = quoted_value(value)
    {
      out.push(real);
    }
    // The key, AND whatever the workspace says that key means. An
    // inherited rename puts the real name in the root manifest and
    // leaves nothing here but `workspace = true`.
    if let Some(real) = inherited_rename(root, name) {
      out.push(real);
    }
    out.push(name.clone());
  }
  out
}

/// The crate a workspace-inherited dependency key really points at.
///
/// The THIRD spelling of one hole, each found by someone attacking the
/// previous fix rather than reading it. The name hid first in a key, then
/// in a member-local `package =` value, and then here: the rename lives in
/// the ROOT `[workspace.dependencies]` and the member writes only
/// `workspace = true`, so nothing in this crate's own manifest carries the
/// real name at all.
///
/// Proven before this existed, by the round's critic: with
/// `representation = { package = "xi-view", ... }` in the root manifest,
/// `[dependencies.representation]` plus `workspace = true` here, and
/// `representation` in ALLOWED, all four scenarios passed while
/// `cargo tree -p nix-facts --depth 1` listed `xi-view v4.5.0` and code
/// naming `xi_view::Json` compiled. The architecture gate was blind too:
/// its own disclosure says "a `package =` rename inside a dependency entry
/// IS resolved", which is true of a member entry and false of a workspace
/// entry the member inherits.
///
/// It was then WRONG FOUR MORE TIMES, all of them one defect: it compared
/// the table header as a STRING. [`key_segments`] carries those four
/// spellings and the measurement. A FIFTH was in this function's other
/// half: inside `[workspace.dependencies]` it read only an INLINE value,
/// so `repr.package = "xi-view"` - which TOML reads as the same entry -
/// was GREEN at exit 0 with the edge real.
///
/// This is where the chain ends for the FILE, because the workspace
/// manifest is the root and there is no further file for a name to move
/// into. The sentence that used to stand here, concluding that this is
/// therefore the last SPELLING, is what the five above cost: a file is not
/// a format.
fn inherited_rename(root: &str, key: &str) -> Option<String> {
  let mut in_ws_deps = false;
  let mut in_entry = false;
  for line in root.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']');
      let segments = key_segments(header);
      let is_ws_deps = segments.first().is_some_and(|s| s == "workspace")
        && segments.get(1).is_some_and(|s| s == "dependencies");
      in_ws_deps = is_ws_deps && segments.len() == 2;
      in_entry = is_ws_deps
        && segments.len() == 3
        && segments.get(2).is_some_and(|s| s == key);
      continue;
    }
    if in_entry {
      if let Some(name) = renamed_package(trimmed) {
        return Some(name);
      }
      continue;
    }
    if !in_ws_deps {
      continue;
    }
    let Some((lhs, rhs)) = trimmed.split_once('=') else {
      continue;
    };
    let segments = key_segments(lhs);
    if segments.first().is_none_or(|first| first != key) {
      continue;
    }
    // `key = { package = "..." }` on one line and `key.package = "..."`
    // on a line of its own are one TOML entry written two ways.
    let found = match segments.len() {
      1 => renamed_package(rhs),
      _ if segments.get(1).is_some_and(|field| field == "package") => {
        quoted_value(rhs)
      },
      _ => None,
    };
    if found.is_some() {
      return found;
    }
  }
  None
}

/// The crate a `package = "..."` rename points at, if a line has one.
///
/// Added by an adversarial verifier who broke the prefix scenario with
/// this spelling rather than arguing about it. Cargo lets a dependency
/// KEY be an alias and carry the real crate in a `package` value, so
/// `repr = { package = "xi-view", path = "../xi-view" }` declares an
/// edge on `xi-view` under a key that does not start with `xi-`.
/// Without this function that spelling passed all four scenarios here
/// once `repr` was added to [`ALLOWED`], while `cargo tree -p
/// nix-facts --depth 1` listed `xi-view v4.5.0`.
///
/// The key-boundary check is load-bearing, not defensive: a key such as
/// `my-package = "1"` contains `package`, and reading its value would
/// harvest a version string as if it were a crate name and fail the
/// build on a manifest that is correct. It is also why a DOT before
/// `package` is refused here and read by [`declared_dependencies`]
/// instead, where the key has already been split into segments.
fn renamed_package(line: &str) -> Option<String> {
  let (before, rest) = line.split_once("package")?;
  let is_key = before
    .chars()
    .next_back()
    .is_none_or(|c| c.is_whitespace() || c == '{' || c == ',');
  if !is_key {
    return None;
  }
  quoted_value(rest.trim_start().strip_prefix('=')?)
}

/// The `[package]` entries, as the manifest spells their keys.
///
/// Keys are NOT normalised, because the distinction this file needs is
/// exactly the one normalising would erase: `version = "0.1.0"` and
/// `version.workspace = true` are the same field and are opposite
/// answers to who decides its value.
fn package_table(manifest: &str) -> Vec<(String, String)> {
  let mut out = Vec::new();
  let mut in_package = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_package = trimmed == "[package]";
      continue;
    }
    if !in_package || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((key, value)) = trimmed.split_once('=') {
      out.push((key.trim().to_owned(), value.trim().to_owned()));
    }
  }
  out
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
/// The version is pinned to a spelling rather than to a number, so a
/// bump to 0.1.1 is not a build failure while
/// `version.workspace = true` is. That spelling is the whole point:
/// `crates/nix-command` carries 0.2.3 against a workspace at 4.5.0, and
/// a crate released on its own cadence cannot take its version from a
/// release it is not part of.
#[test]
fn the_representation_is_publishable_on_its_own() {
  // GIVEN this crate's package table
  let package = package_table(&manifest());
  let value = |key: &str| {
    package
      .iter()
      .find(|(k, _)| k == key)
      .map(|(_, v)| v.as_str())
  };

  // THEN it is published
  assert_eq!(
    value("publish"),
    Some("true"),
    "`publish` is {:?}, not `true`. \
     docs/adr/0001-three-crates-for-nix-state.md requires this crate to stay \
     publishable on its own; a crate that cannot leave the workspace is \
     xi-agnostic only by habit, and every other scenario in this file would \
     stay green while that was lost.",
    value("publish")
  );

  // AND its version is its own, not the workspace's
  assert!(
    value("version.workspace").is_none(),
    "the version is taken from the workspace, so every xi release becomes a \
     release of this crate whether or not it changed. `crates/nix-command` \
     carries its own 0.2.3 against a workspace at 4.5.0 for that reason."
  );
  assert!(
    value("version").is_some_and(|v| v.starts_with('"')),
    "`[package] version` is {:?}; it should be this crate's own literal, as \
     `crates/nix-command`'s is.",
    value("version")
  );
}

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN that this crate is the representation consumers name, and so
/// may name none of them
/// WHEN its dependency tables are read, in every spelling TOML allows
/// AND a declared name is not in [`ALLOWED`]
/// THEN the build fails, naming the dependency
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
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN each one was argued for
  for dependency in &declared {
    assert!(
      ALLOWED.contains(&dependency.as_str()),
      "`{dependency}` is not in the argued-for set {ALLOWED:?}.\n\nThis crate \
       is the typed representation of what Nix said. It is named by consumers \
       and names none of them, and it performs no IO, so the set of things it \
       can legitimately need is small and closed. Add the name to `ALLOWED` \
       with a sentence saying what it is for, in this commit, or drop the \
       edge.\n\nIf the thing you need is a lifetime, a staleness decision or \
       an invocation, it is not an edge here: those live in the fact store, \
       one crate out."
    );
  }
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
/// The rule is unnegotiable only while the reader sees every way a name
/// can be written, so that spelling is now read by [`renamed_package`]
/// and fixtured in the scenario below. A prefix rule with one blind
/// spelling is still a list to edit, just a shorter one.
#[test]
fn the_representation_names_no_xi_crate_in_any_dependency_table() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read, in every spelling TOML allows
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN none of them is an xi crate
  let named: Vec<&String> =
    declared.iter().filter(|d| d.starts_with("xi-")).collect();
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

/// Scenario: the reader sees every table a dependency could hide in.
///
/// GIVEN that both scenarios above read whatever
/// [`declared_dependencies`] returns, and today's manifest is correct
/// WHEN each spelling TOML offers is fed to the reader as a fixture
/// THEN every one yields the dependency's PACKAGE NAME
/// AND none of them yields `workspace`, which is a field and not a name
///
/// Written because the two scenarios above pass over a correct
/// manifest, and a guard whose only evidence is that it agrees with a
/// correct file has not been shown to read anything. The expected
/// values here come from TOML's own spelling rules rather than from
/// re-running the reader, so a reader that stopped seeing a shape
/// disagrees with this test instead of agreeing with itself.
///
/// The subtable case is the one that has actually been got wrong:
/// `[dependencies.xi-view]` carries the name in its HEADER and
/// `workspace = true` in its body, so a scan of `key = value` lines
/// alone harvests the field and never sees the crate. That is a
/// blindness in exactly the direction that matters, since it would let
/// the one forbidden edge in through the spelling the gate cannot read.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  for (fixture, name, spelling) in [
    (
      "[dependencies]\nxi-view = \"1\"\n",
      "xi-view",
      "a plain dependency",
    ),
    (
      "[dependencies]\nxi-view.workspace = true\n",
      "xi-view",
      "the dotted-key spelling this manifest uses",
    ),
    (
      "[dev-dependencies]\nxi-core = \"1\"\n",
      "xi-core",
      "a dev dependency, which ships in no artifact and is still an edge",
    ),
    (
      "[build-dependencies]\nserde_json = \"1\"\n",
      "serde_json",
      "a build dependency, as `crates/nix-command` has one",
    ),
    (
      "[target.'cfg(unix)'.dependencies]\nlibc = \"1\"\n",
      "libc",
      "a target-specific dependency",
    ),
    (
      "[dependencies.xi-view]\nworkspace = true\n",
      "xi-view",
      "a subtable, whose name is in the HEADER and not in a key",
    ),
    (
      "[target.'cfg(unix)'.dev-dependencies.xi-core]\nversion = \"4\"\n",
      "xi-core",
      "a target-specific dev subtable, both shapes at once",
    ),
    (
      "[dependencies]\nrepr = { package = \"xi-view\", version = \"4\" }\n",
      "xi-view",
      "a rename, whose key is an alias and whose name is a VALUE",
    ),
    (
      "[dependencies.repr]\npackage = \"xi-view\"\n",
      "xi-view",
      "a renamed subtable, where neither header nor key is the name",
    ),
    (
      "[dependencies]\nrepr.package = \"xi-view\"\n",
      "xi-view",
      "a rename written as a DOTTED key, which no root entry is involved in \
       at all",
    ),
    (
      "[dependencies . xi-view]\nworkspace = true\n",
      "xi-view",
      "a subtable header with spaces around its dot, which TOML reads as the \
       subtable above and this reader used to read as a plain table",
    ),
    (
      "[dependencies.\"xi-view\"]\nworkspace = true\n",
      "xi-view",
      "a subtable whose key is QUOTED, the spelling the member side had never \
       been attacked with",
    ),
  ] {
    let seen = declared_dependencies(fixture, "");
    assert!(
      seen.iter().any(|d| d == name),
      "the reader is blind to {spelling}, so this file's other scenarios \
       could pass over a manifest that declares `{name}` that way. It \
       returned {seen:?} for:\n{fixture}"
    );
    assert!(
      !seen.iter().any(|d| d == "workspace"),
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
  assert_eq!(
    declared_dependencies("[dependencies]\nmy-package = \"1\"\n", ""),
    vec!["my-package".to_owned()],
    "the reader harvested a version string as a dependency name, so a \
     manifest with a key such as `my-package` fails a rule it does not break"
  );
}

/// Scenario: the inherited-rename reader sees every spelling of one entry.
///
/// GIVEN that an inherited rename leaves no trace in this crate's own
/// manifest, so [`inherited_rename`] is the only thing that can see it
/// WHEN each spelling of one `[workspace.dependencies]` entry is fed to it
/// as a ROOT fixture
/// THEN every one resolves the alias to `xi-view`
/// AND a root that renames a DIFFERENT key resolves nothing
///
/// This scenario is what bd:xi-c9xu buys. FIVE of the spellings below were
/// live bypasses, each measured at exit 0 with
/// `cargo tree -p nix-facts --depth 1` listing `xi-view v4.5.0` while
/// [`the_representation_names_no_xi_crate_in_any_dependency_table`]
/// passed; the inline spelling was the control and reddened at exit 100.
/// They had to be found by hand because this half of the rule had no
/// fixture: the reader opened the real root manifest, so no test could
/// write one. Taking the root as an argument is what turns them into
/// regressions.
///
/// The negative controls are not decoration, they are what makes a green
/// run mean anything. A reader that returned the first `package` value it
/// found anywhere would pass all six positives, and would also resolve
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
  ] {
    let root = root_with(header, body);
    assert_eq!(
      inherited_rename(&root, "repr").as_deref(),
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
  ] {
    let root = root_with(header, body);
    assert_eq!(
      inherited_rename(&root, "repr"),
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
  let seen = declared_dependencies(MEMBER, &root);
  assert!(
    seen.iter().any(|d| d == "xi-view"),
    "`declared_dependencies` did not resolve the inherited rename, so the two \
     scenarios that call it are blind to it however well `inherited_rename` \
     reads. It returned {seen:?}"
  );

  // AND the reader reads the workspace manifest this crate really sits
  // in. `rnix-parser = { package = "rnix", version = "0.15.1" }` is the
  // one real rename the root carries today, and `rnix` is that line's own
  // literal rather than anything this test computed.
  assert_eq!(
    inherited_rename(&root_manifest(), "rnix-parser").as_deref(),
    Some("rnix"),
    "the reader did not resolve the one rename the root manifest really \
     carries, so every fixture above could be agreeing with a reader that \
     never reads a real file"
  );
}
