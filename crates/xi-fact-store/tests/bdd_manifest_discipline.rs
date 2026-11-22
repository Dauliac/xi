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
//! `GLOSSARY.md` has a third definition again - "any crate under
//! `crates/` that is not the facade" - which is the output ladder's and
//! which would forbid `nix-facts`, the one edge this crate cannot do
//! without. Three definitions of one word is a hazard this file answers
//! by not using the word as its test: the assertion is against
//! [`NAMEABLE_MEMBERS`], and the prose is what explains it.
//!
//! # Why a crate that names two dependencies needs seven scenarios
//!
//! Because the hole this file guards has now been found eight times next
//! door, each time by someone attacking the previous fix rather than
//! reading it. A forbidden crate's name can hide in
//!
//! 1. the dependency KEY, which is the spelling everybody checks;
//! 2. a member-local rename, `[dependencies.repr]` with `package = "xi-core"`,
//!    where the key is an alias and the name is a VALUE;
//! 3. an INHERITED rename, where the root `[workspace.dependencies]` carries
//!    `package = "xi-core"` and this manifest writes only `workspace = true`,
//!    so the real name appears nowhere in this file at all;
//! 4. any of five further SPELLINGS of 2 and 3 - a quoted key, spaces around a
//!    dot, a quoted first header segment, and the dotted form of an inline
//!    rename on either side of the inheritance. Those are not five more hiding
//!    places, they are one defect: the reader compared a TOML key as a string,
//!    and TOML normalizes what `==` does not. [`key_segments`] carries the
//!    measurement, and bd:xi-c9xu is where they were found.
//!
//! The first three were live bypasses of the neighbouring guard, the third
//! proven with `cargo tree` while four scenarios stayed green; the next
//! five bypassed BOTH guards, because the reader below is that guard's,
//! copied rather than shared. The copy is deliberate, for the reason it
//! gives: a test that needed a dependency in order to read a manifest
//! would be a test that could stop being runnable. What a copy costs is
//! that a defect in one is a defect in both, which is what happened, so
//! both now carry the same fixtures rather than a shared reader.
//! `[dev-dependencies]` is empty here and this file names nothing but
//! `std`.
//!
//! The lesson that generalises is the DIRECTION the enumeration runs in.
//! A list of the places a name has been seen to hide finds the next place
//! it hid, five times running. A list of what the FORMAT normalizes is
//! finite and can be finished.
//!
//! # What this file cannot see
//!
//! Stated rather than left to be discovered, in the manner of the
//! architecture gate's declared blind spots.
//!
//! * **A `[patch]` table or a `.cargo/config.toml` redirect**, which can make
//!   one package name resolve to a different crate. The architecture gate
//!   declares the same hole in the same words.
//! * **A dot INSIDE a quoted key segment.** `["workspace.dependencies".state]`
//!   is a table whose name is literally `workspace.dependencies`, which is NOT
//!   `workspace.dependencies.state`, and [`key_segments`] splits on the dot
//!   without asking whether it was quoted. So the two read alike here. The
//!   error is in the direction of refusing an edge that does not exist, which
//!   is the safe direction for a rule that only ever refuses, and Cargo warns
//!   `unused manifest key` on such a table, so a manifest that reaches it is
//!   already wrong.
//! * **A TRANSITIVE path to a consumer.** Only this manifest's direct edges are
//!   read and `Cargo.lock` is not, so a consumer reached through some third
//!   crate is invisible here. It is also impossible for a different reason:
//!   every consumer will name this crate, so any edge back would be a cycle and
//!   Cargo refuses those outright. That is the one part of this rule that does
//!   not depend on this file being right.
//! * **Whether the edge is USED.** An unused dependency passes nothing here and
//!   is caught by clippy and review.
//! * **A consumer that is not a workspace member.** The rule is about xi's own
//!   crates; a hypothetical published consumer outside this workspace would
//!   look like any other crates.io name and would be caught, if at all, by
//!   [`ALLOWED`].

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
/// writing the sentence in the same commit. This is the catch-all, and
/// it is the half that keeps the list honest rather than the half that
/// carries the rule: a reader who needs one more crate can satisfy it by
/// editing it, which is exactly what [`NAMEABLE_MEMBERS`] may not allow.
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
///
/// One name a reader will look for and will not find:
///
/// * no tempfile, no `serde` - the disk tier is bead `xi-watm.3.1`, and the
///   format it writes is that bead's decision. An entry kept warm for work that
///   has not landed is an entry nobody will remember to delete.
///
/// A note on what `nix-command`'s arrival here is NOT. It is not a claim
/// that this crate invokes Nix today: nothing does, because `Facts::get`
/// returns `Error::NoAnswerObtained` unconditionally until a `Question` can
/// produce an answer. What it fixes is a PERMISSION that was granted to
/// `crates/nix-facts`, which could not use it. MEASURED on that crate:
/// `nix_command` appeared in two doc comments and nowhere else, and
/// dropping the dependency left `cargo check -p nix-facts --all-targets` at
/// exit 0. The gate read PASS throughout, because a permission on the wrong
/// crate changes no count.
const ALLOWED: &[&str] = &["nix-command", "nix-facts"];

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
/// only of shape: [`inherited_rename`] used to open the root itself and
/// return `None` when it could not, so an unreadable or moved root
/// manifest silently turned every rename spelling back into a bypass. A
/// guard that fails open on IO is a guard whose absence reads as a pass.
fn root_manifest() -> String {
  fs::read_to_string(workspace_root().join("Cargo.toml"))
    .expect("the workspace has a manifest")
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
/// one hiding place walked past it (bd:xi-c9xu). The bead proved two of
/// them here with `xi-core` in place of `xi-view`, and the measurement
/// that fixed them was taken next door, where
/// `cargo tree -p nix-facts --depth 1` listed `xi-view v4.5.0` for each
/// while the inline spelling, the control, reddened at exit 100:
///
/// * `[workspace.dependencies."state"]`, a quoted key. GREEN at exit 0.
/// * `[workspace.dependencies . state]`, spaces around the dots. GREEN.
/// * `["workspace".dependencies.state]`, a quoted FIRST segment. GREEN, and not
///   named by the bead: the same blindness allows it, which is the reason to
///   enumerate what the FORMAT normalizes rather than where a name has already
///   been seen to hide.
/// * `[dependencies . state]` in THIS manifest, where the spaces stopped the
///   header being read as a subtable at all. The reader then harvested
///   `workspace` out of the body - the field
///   [`the_reader_sees_every_table_a_dependency_could_hide_in`] asserts it
///   never harvests - so the catch-all reddened over a name that is not a
///   crate, while the consumer rule, the half that may not be negotiated, saw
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
/// rename can reach it. `state.package = "xi-core"` puts a dot immediately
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
/// `crates/nix-facts/tests/bdd_manifest_discipline.rs`'s reader, copied.
/// It reads every spelling TOML and Cargo offer: a
/// `[dependencies.xi-core]` subtable carries the name in its HEADER and
/// `workspace = true` in its body, so a scan of `key = value` lines
/// alone harvests the field and never sees the crate.
///
/// `root` is the workspace manifest's TEXT rather than a path, so that
/// [`the_root_reader_sees_every_spelling_of_an_inherited_rename`] can feed
/// this reader a root it wrote. Before that it opened the real root
/// itself, which left the inherited-rename half of the rule with no
/// fixture at all - and that is why five spellings of it had to be found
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
    // `state.package = "xi-core"` is the DOTTED spelling of a member-local
    // rename, and [`renamed_package`] cannot read it: the character before
    // `package` is the dot, which that function's key-boundary check
    // refuses so that `my-package = "1"` does not have its VERSION read as
    // a crate name. Here the key has already been split on the dot, so the
    // field name is known rather than guessed. MEASURED next door as a
    // live bypass at exit 0 with no root entry involved at all: `cargo
    // tree -p nix-facts --depth 1` listed `xi-view v4.5.0` while all four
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
/// The third of the three spellings, and the one with no trace in this
/// crate's own manifest: the rename lives in the root
/// `[workspace.dependencies]` and the member writes `workspace = true`.
/// Proven next door with `cargo tree` rather than argued: four scenarios
/// stayed green while the crate under test linked `xi-view`.
///
/// It was then WRONG FIVE MORE TIMES, and this file inherited every one of
/// them by copying the resolver. Four were one defect - the table header
/// was compared as a STRING, and [`key_segments`] carries the spellings
/// and the measurement - and the fifth was in this function's other half:
/// inside `[workspace.dependencies]` it read only an INLINE value, so
/// `state.package = "xi-core"`, which TOML reads as the same entry, was
/// GREEN at exit 0 with the edge real.
///
/// The chain ends here for the FILE, because the workspace manifest is the
/// root and there is no further file for a name to move into. The sentence
/// that used to stand here stopped at that and read as though the SPELLING
/// were settled too, which is what the five above cost: a file is not a
/// format.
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
/// The second spelling. Cargo lets a dependency KEY be an alias and
/// carry the real crate in a `package` value, so `repr = { package =
/// "xi-core", workspace = true }` declares an edge on a consumer under a
/// key that looks like nothing.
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
/// the one normalising would erase: `version = "4.5.0"` and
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

/// The directory globs the root manifest declares as member roots.
///
/// Read rather than hardcoded, because `crates/*` is not the only one:
/// `design-system/*` is a second root, and a reader that knew only the
/// first would call `xi-design-component` a non-member and let this
/// crate name a renderer. The root manifest states both, so it is what
/// gets read - the same choice `crates/xtask/src/arch/graph.rs` declines
/// to make, where `MEMBER_ROOTS` is a constant and a third root would be
/// invisible until somebody edited it.
fn member_roots() -> Vec<String> {
  let text = fs::read_to_string(workspace_root().join("Cargo.toml"))
    .expect("the workspace has a manifest");
  let mut out = Vec::new();
  let mut in_workspace = false;
  for line in text.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_workspace = trimmed == "[workspace]";
      continue;
    }
    if !in_workspace || !trimmed.starts_with("members") {
      continue;
    }
    for piece in trimmed.split('"') {
      if let Some(dir) = piece.strip_suffix("/*") {
        out.push(dir.to_owned());
      }
    }
  }
  out
}

/// Every workspace member's package name.
///
/// By reading each member's own `[package] name` rather than its
/// directory name, because the two are allowed to differ -
/// `design-system/primitive` is `xi-design-primitive` - and a rule that
/// compared directories would miss every crate whose folder is spelled
/// short.
fn workspace_members() -> Vec<String> {
  let root = workspace_root();
  let mut out = Vec::new();
  for member_root in member_roots() {
    let entries = fs::read_dir(root.join(&member_root)).unwrap_or_else(|e| {
      panic!("member root `{member_root}` is readable: {e}")
    });
    for entry in entries {
      let dir = entry.expect("a readable directory entry").path();
      let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else {
        continue;
      };
      if let Some((_, value)) = package_table(&text)
        .into_iter()
        .find(|(key, _)| key == "name")
      {
        out.push(value.trim_matches('"').to_owned());
      }
    }
  }
  out
}

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN that this crate owns the lifetime of a fact and nothing else
/// WHEN its dependency tables are read, in every spelling TOML allows
/// AND a declared name is not in [`ALLOWED`]
/// THEN the build fails, naming the dependency
///
/// An allow-list rather than a ban-list, for the reason the neighbouring
/// file gives: a ban-list is a guess at what the next person reaches for
/// and is out of date the moment they reach for something else.
#[test]
fn the_store_declares_only_the_dependencies_it_argued_for() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency keys are read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN each one was argued for
  for dependency in &declared {
    assert!(
      ALLOWED.contains(&dependency.as_str()),
      "`{dependency}` is not in the argued-for set {ALLOWED:?}.\n\nThis crate \
       owns three things: how long a fact lives, when it is stale, and the \
       invocation that obtains it. Add the name to `ALLOWED` with a sentence \
       saying which of the three it serves, in this commit, or drop the \
       edge.\n\nIf the thing you need is a fact TYPE or a decode, it is not \
       an edge here: those live in `nix-facts`, which this crate already \
       names."
    );
  }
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
/// in code either.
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
  let members = workspace_members();

  // WHEN its dependency keys are read, in every spelling TOML allows
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN none of them is a member this crate may not name
  let named: Vec<&String> = declared
    .iter()
    .filter(|d| members.contains(d) && !NAMEABLE_MEMBERS.contains(&d.as_str()))
    .collect();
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
#[test]
fn the_store_takes_its_version_from_the_workspace() {
  // GIVEN this crate's package table
  let package = package_table(&manifest());
  let value = |key: &str| {
    package
      .iter()
      .find(|(k, _)| k == key)
      .map(|(_, v)| v.as_str())
  };

  // THEN the version comes from the workspace
  assert_eq!(
    value("version.workspace"),
    Some("true"),
    "`version.workspace` is {:?}, not `true`. This crate moves when xi moves, \
     because what it holds is xi's policy about which facts xi trusts; \
     `crates/nix-facts` carries its own 0.1.0 for the opposite reason and is \
     the manifest somebody will copy.",
    value("version.workspace")
  );

  // AND not from a literal of its own
  assert!(
    value("version").is_none(),
    "`[package] version` is {:?}, a literal of this crate's own. That is \
     `crates/nix-facts`' spelling, and it is the one a copy of that manifest \
     brings along.",
    value("version")
  );
}

/// Scenario: the reader sees every table a dependency could hide in.
///
/// GIVEN that the two scenarios above read whatever
///   [`declared_dependencies`] returns, and today's manifest is correct
/// WHEN each spelling TOML offers is fed to the reader as a fixture
/// THEN every one yields the dependency's PACKAGE NAME
/// AND none of them yields `workspace`, which is a field and not a name
///
/// Written because the scenarios above pass over a correct manifest, and
/// a guard whose only evidence is that it agrees with a correct file has
/// not been shown to read anything. The expected values come from TOML's
/// own spelling rules rather than from re-running the reader, so a
/// reader that stopped seeing a shape disagrees with this test instead of
/// agreeing with itself.
///
/// `xi-core` is the needle throughout, because it is the consumer this
/// crate would reach for first: it holds the state-directory helper.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  for (fixture, name, spelling) in [
    (
      "[dependencies]\nxi-core = \"4\"\n",
      "xi-core",
      "a plain dependency",
    ),
    (
      "[dependencies]\nxi-core.workspace = true\n",
      "xi-core",
      "the dotted-key spelling this manifest uses",
    ),
    (
      "[dev-dependencies]\nxi-develop = \"4\"\n",
      "xi-develop",
      "a dev dependency, which ships in no artifact and is still an edge",
    ),
    (
      "[build-dependencies]\nxi-core = \"4\"\n",
      "xi-core",
      "a build dependency",
    ),
    (
      "[target.'cfg(unix)'.dependencies]\nxi-core = \"4\"\n",
      "xi-core",
      "a target-specific dependency",
    ),
    (
      "[dependencies.xi-core]\nworkspace = true\n",
      "xi-core",
      "a subtable, whose name is in the HEADER and not in a key",
    ),
    (
      "[target.'cfg(unix)'.dev-dependencies.xi-develop]\nversion = \"4\"\n",
      "xi-develop",
      "a target-specific dev subtable, both shapes at once",
    ),
    (
      "[dependencies]\nstate = { package = \"xi-core\", version = \"4\" }\n",
      "xi-core",
      "a rename, whose key is an alias and whose name is a VALUE",
    ),
    (
      "[dependencies.state]\npackage = \"xi-core\"\n",
      "xi-core",
      "a renamed subtable, where neither header nor key is the name",
    ),
    (
      "[dependencies]\nstate.package = \"xi-core\"\n",
      "xi-core",
      "a rename written as a DOTTED key, which no root entry is involved in \
       at all",
    ),
    (
      "[dependencies . xi-core]\nworkspace = true\n",
      "xi-core",
      "a subtable header with spaces around its dot, which TOML reads as the \
       subtable above and this reader used to read as a plain table",
    ),
    (
      "[dependencies.\"xi-core\"]\nworkspace = true\n",
      "xi-core",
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

  // AND a key that merely CONTAINS `package` does not get its VALUE read
  // as a crate name. That is the one way the rename reader can be wrong
  // in the harmful direction: it would fail the build on a correct
  // manifest, and whoever hit that would delete the reader rather than
  // the boundary check, taking the rename rule with it.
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
/// They had to be found by hand because this half of the rule had no
/// fixture: the reader opened the real root manifest, so no test could
/// write one. Taking the root as an argument is what turns them into
/// regressions.
///
/// The negative controls are not decoration, they are what makes a green
/// run mean anything. A reader that returned the first `package` value it
/// found anywhere would pass all six positives, and would also resolve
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
  ] {
    let root = root_with(header, body);
    assert_eq!(
      inherited_rename(&root, "state").as_deref(),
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
  ] {
    let root = root_with(header, body);
    assert_eq!(
      inherited_rename(&root, "state"),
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
  let seen = declared_dependencies(MEMBER, &root);
  assert!(
    seen.iter().any(|d| d == "xi-core"),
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

/// Scenario: the member reader sees both member roots.
///
/// GIVEN that `the_store_names_no_consumer_of_facts` asks whether a
///   declared name is a workspace MEMBER
/// WHEN the member list is read
/// THEN it holds names from `crates/` and from `design-system/` alike
/// AND a crates.io dependency is not among them
///
/// The other half of the same worry: the consumer scenario passes
/// trivially if [`workspace_members`] returns nothing, and it would
/// return nothing on an unreadable directory, a renamed member root or a
/// multi-line `members` array that [`member_roots`] cannot parse. A
/// reader that saw only `crates/*` would call `xi-design-component` a
/// non-member and let this crate name a renderer.
///
/// The expected names are literals taken from the four manifests, and
/// `xi-design-primitive` is there specifically because its DIRECTORY is
/// `design-system/primitive`: a reader that collected directory names
/// would fail here and nowhere else.
#[test]
fn the_member_reader_sees_both_member_roots() {
  // WHEN the workspace members are read
  let members = workspace_members();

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
}
