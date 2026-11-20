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
//! Three properties of one file, and a fourth scenario that is about
//! this file rather than about the manifest:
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
//!   therefore the only evidence that the other three read anything at all.
//!
//! Deliberately absent: a banned-crate list, and any scan of `src/`.
//! `crates/xi-nixlog`'s equivalent file carries both because that crate
//! is allowed SOME edges and so needs a list of the wrong ones, and
//! because it holds a parser that could start emitting colour. This
//! crate holds nothing yet, and an allow-list of five subsumes every
//! ban-list: a crate that may name five things cannot name `yansi`.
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
/// * `nix-command` - the only crate that knows how a `nix` invocation is
///   spelled. A question's RECIPE names the invocation whose output answers it
///   (design.md section 2), so that vocabulary has to be nameable from here.
///   Note what this edge does NOT buy: `nix-command` can also run a command, so
///   "no IO" is not a consequence of this manifest and is not claimed to be. It
///   is the gate class `nix-command-outside-facts` (design.md section 5) and
///   this crate's own module docs that carry it.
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
const ALLOWED: &[&str] =
  &["nix-command", "serde", "serde_json", "sha2", "thiserror"];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
  fs::read_to_string(crate_root().join("Cargo.toml"))
    .expect("this crate has a manifest")
}

/// The dependency keys declared under any `*dependencies*` table.
///
/// Reads every spelling TOML and Cargo offer, for the reason this
/// module's docs give: a `[dependencies.xi-view]` subtable declares
/// `xi-view` in its HEADER, and a scan of `key = value` lines alone
/// would harvest `workspace` from its body and never see the name. A
/// RENAME hides the name on the other side of the `=` instead, which is
/// what [`renamed_package`] reads.
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_keys = false;
  let mut in_table = false;
  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      if let Some((_, rest)) = header.split_once("dependencies.") {
        let name = rest
          .split('.')
          .next()
          .unwrap_or(rest)
          .trim()
          .trim_matches('"');
        if !name.is_empty() {
          if let Some(real) = workspace_rename(name) {
            out.push(real);
          }
          out.push(name.to_owned());
        }
        // A subtable body holds the dependency's own fields, so a key
        // there is `workspace` or `version` and never a crate name -
        // except `package`, which the rename reader below handles.
        in_keys = false;
        in_table = true;
      } else {
        in_keys = header.contains("dependencies");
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
    if let Some((key, _)) = trimmed.split_once('=') {
      let key = key.trim().trim_matches('"').split('.').next().unwrap_or("");
      if !key.is_empty() {
        // The key, AND whatever the workspace says that key means. An
        // inherited rename puts the real name in the root manifest and
        // leaves nothing here but `workspace = true`.
        if let Some(real) = workspace_rename(key) {
          out.push(real);
        }
        out.push(key.to_owned());
      }
    }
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
/// This is where the chain ends. The workspace manifest is the root, so
/// there is no further file for a name to move into - which is the only
/// reason to believe this spelling is the last one rather than merely the
/// most recent.
fn workspace_rename(key: &str) -> Option<String> {
  let root = crate_root()
    .parent()
    .and_then(Path::parent)
    .map(|w| w.join("Cargo.toml"))?;
  let text = fs::read_to_string(root).ok()?;

  let mut in_ws_deps = false;
  let mut in_entry = false;
  for line in text.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      in_entry = header == format!("workspace.dependencies.{key}");
      in_ws_deps = header == "workspace.dependencies";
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
    // An inline entry: `key = { package = "...", ... }` on one line.
    let Some((lhs, rhs)) = trimmed.split_once('=') else {
      continue;
    };
    if lhs.trim().trim_matches('"') == key {
      if let Some(name) = renamed_package(rhs) {
        return Some(name);
      }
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
/// build on a manifest that is correct.
fn renamed_package(line: &str) -> Option<String> {
  let (before, rest) = line.split_once("package")?;
  let is_key = before
    .chars()
    .next_back()
    .is_none_or(|c| c.is_whitespace() || c == '{' || c == ',');
  if !is_key {
    return None;
  }
  let rest = rest.trim_start().strip_prefix('=')?.trim_start();
  let (name, _) = rest.strip_prefix('"')?.split_once('"')?;
  Some(name.to_owned())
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
  let declared = declared_dependencies(&manifest);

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
  let declared = declared_dependencies(&manifest);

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
  ] {
    let seen = declared_dependencies(fixture);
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
    declared_dependencies("[dependencies]\nmy-package = \"1\"\n"),
    vec!["my-package".to_owned()],
    "the reader harvested a version string as a dependency name, so a \
     manifest with a key such as `my-package` fails a rule it does not break"
  );
}
