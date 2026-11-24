//! The taxonomy's zero-dependency property, as a regression rather than
//! a convention.
//!
//! `openspec/changes/xi-single-build-backend/tasks.md` task 5.6: "each
//! new crate's own manifest test pins its dependency list and refuses
//! any `xi-*` entry, in the shape `nix-facts`'s
//! `bdd_manifest_discipline.rs` already uses, with a prose reason per
//! entry." `design.md` is where the property itself is written, on the
//! line under its three-crate table: "All three are `publish = true` and
//! name no `xi-*` consumer, copying `nix-command`, which is already
//! exactly that."
//!
//! A convention is a thing a reader has to already know. A manifest is a
//! file, so it can be read, and a property that can be read can fail the
//! build instead of a review.
//!
//! # Why this file exists at all, when the manifest is nine lines
//!
//! Because the nine lines are the claim. `crates/nix-flake-output`
//! declares NO dependency table - not an empty one, none - and task 5.1
//! extracted it from `xi-core` for a reason that is void the moment that
//! stops being true: "a generator cannot depend on `xi-core` without
//! pulling in the world". `crates/flake-mirror/src/generate.rs` is that
//! generator, and the one edge it is allowed is this crate. If this
//! crate acquires an edge back to `xi-core`, the extraction has moved
//! the import and kept the coupling, and nothing in the build would say
//! so.
//!
//! `design-system/primitive/tests/bdd_manifest_discipline.rs` is the
//! precedent, and its history is the argument: that crate's
//! zero-dependency property was cited as checked in two places and was
//! checked in NEITHER, for as long as the crate existed. An adversarial
//! verifier found the first citation while checking something else. The
//! repair there was a guard added late, against a crate that already had
//! readers; here the guard arrives before the first edge, so the first
//! edge anyone adds has to be argued for in [`ALLOWED`] in the commit
//! that adds it rather than argued with afterwards.
//!
//! # MEASURED: nothing else holds this
//!
//! `design.md` says of the three crates that "`xtask arch`'s edge class
//! keeps it true rather than leaving it to convention". That sentence is
//! FALSE as written, measured against the gate itself:
//! `crates/xtask/src/arch/` holds five classes -
//! `formatting-outside-layers`, `nix-command-outside-facts`,
//! `layer-reexport-leak`, `presentation-above-facade` and
//! `stream-write-outside-root` - and the edge classes in
//! `crates/xtask/src/arch/edges.rs` are about the facade and the
//! renderers. `Role::of` (`crates/xtask/src/arch/graph.rs:242`)
//! classifies every crate that is not the composition root, the facade,
//! the value tier or a UI-definition crate as a `Consumer`, so all three
//! new crates are consumers, and a `nix-flake-output -> xi-core` edge is
//! consumer-to-consumer: no class matches it and the gate passes.
//!
//! So this file and its two siblings in `crates/flake-mirror` and
//! `crates/xi-build-plan` are the ONLY thing holding the inversion
//! today. A reader who assumed the gate had it too - which `design.md`
//! invites - would be reading a guard that does not exist.
//!
//! # What it guards
//!
//! FOUR properties of the manifest and SIX scenarios that are about this
//! file rather than about the manifest: ten bullets over ten `#[test]`
//! functions, counted at the commit that says so.
//! `crates/nix-facts`'s copy carries a paragraph of corrections to its
//! own count - three numbers and three different wrong answers over one
//! list - which is the cheapest thing in a file like this to get wrong
//! and the easiest to check.
//!
//! The four properties of the manifest:
//!
//! * the manifest declares no dependency AT ALL, which is the strongest
//!   available form of the rule and the reason no banned-crate list is
//!   needed here: a crate that may name nothing cannot name `xi-core`;
//! * every declared dependency is one that was argued for IN THE TABLE it
//!   is declared in, which is the catch-all and the thing that keeps
//!   [`ALLOWED`] honest. Today, with [`ALLOWED`] empty, it is the same
//!   arithmetic as the bullet above - deliberately: the day somebody argues
//!   for a first edge, the emptiness scenario is the one they have to
//!   DELETE, and the catch-all is what remains;
//! * no `xi-*` crate and no name in [`FORBIDDEN`] appears in any dependency
//!   table, which is checked INDEPENDENTLY of [`ALLOWED`] because a list can
//!   be edited by whoever wants the edge, and this half may not be;
//! * the crate is publishable on its own, which is what makes naming no xi
//!   crate mean something rather than being a habit.
//!
//! And the six that are about this file, every one of which would fail
//! today if the reader were broken, and which are therefore the only
//! evidence that the four above read anything at all:
//!
//! * a forbidden consumer is REFUSED, in three spellings per name. This is
//!   the non-vacuity proof for the rule that matters most: a refusal rule
//!   over a manifest with no dependency table refuses nothing, and would
//!   look identical if it could refuse nothing;
//! * the reader is pointed at THIS crate's own manifest, which is this
//!   file's answer to the specific way a guard over a zero-dependency crate
//!   goes vacuous. Every rule above passes over an empty answer. A crate
//!   with a non-empty [`ALLOWED`] catches that with the reverse check -
//!   `crates/flake-mirror`'s and `crates/xi-build-plan`'s copies assert that
//!   every argued-for name is actually declared, which cannot pass over a
//!   file the reader failed to read - and this crate argues for nothing, so
//!   the anchor is the `[package]` table instead;
//! * the reader sees a dependency in every table and every spelling TOML
//!   allows, including three that were MEASURED as live bypasses of a
//!   hand-rolled reader in `crates/nix-facts`, with `cargo tree` printing
//!   the edge while the suite stayed green;
//! * a RENAME cannot hide a consumer, in five local spellings and three
//!   inherited ones. The inherited ones matter most to the two sibling
//!   crates, where every entry is spelled `<name>.workspace = true` and
//!   therefore holds no occurrence of the package it resolves to;
//! * an inherited rename OUTRANKS a member's own `package =`, which pins a
//!   measurement of cargo rather than a description of it. All three readers
//!   of these manifests in this workspace had that precedence backwards for
//!   twelve rounds (bd:xi-1hxb);
//! * the reader's blind spots are the ones it DECLARES, and text it cannot
//!   decide is a refusal rather than an empty answer. That is the descendant
//!   of the hand-rolled reader's `unreadable_constructs`, and it is what
//!   stops a guard reporting green over a file it never read.
//!
//! # Why the reader is hand-rolled, and what that costs
//!
//! `crates/nix-facts/tests/bdd_manifest_discipline.rs` parses with
//! `toml_edit`, having MEASURED eleven TOML spellings that walked past a
//! `std`-only scan while `cargo tree` printed the edge. That is the
//! stronger reader and it should be this one.
//!
//! It is not, for a reason that is a partition and not an argument: the
//! bead that writes this file (xi-v9n9.6.6) owns these three test files
//! and no manifest, and `toml_edit` is a `[dev-dependencies]` entry in a
//! manifest owned by another bead. The claim `crates/nix-facts` once
//! made for `std` - "a test that needs a dependency in order to read a
//! manifest can stop being runnable" - it later measured FALSE, so it is
//! not repeated here.
//!
//! What was done instead of repeating it: the three defect CLASSES behind
//! those eleven spellings were fixed rather than their instances. A TOML
//! key is split into segments and compared segment-wise rather than as
//! text; a LINE is a logical line with inline tables joined rather than a
//! physical one; and a dependency table is located by cargo's own
//! POSITION in the key path rather than by searching it for a segment
//! spelled `dependencies`. The remaining difference is value DECODING,
//! and that one is refused rather than mitigated: a backslash or a
//! multi-line basic string anywhere in the manifest panics
//! [`without_comments`] with a message naming the repair.
//!
//! The honest next step is recorded here rather than in a report nobody
//! reads: add `toml_edit.workspace = true` to this crate's
//! `[dev-dependencies]`, delete the reader, and keep every scenario -
//! they are written against the reader's INTERFACE and not its guts.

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

/// Everything this crate may name, and in which table, and why.
///
/// EMPTY, and the emptiness is the claim rather than an accident of
/// nothing having been needed yet. `design.md`'s three-crate table says
/// this crate is testable "without Nix, a store, a network, fixtures.
/// Pure data", and pure data needs nothing: the whole crate is an enum,
/// its display order, two predicates over it and a system string.
///
/// A name missing from here fails the build, so adding an edge means
/// writing the sentence in the same commit. Two things that look like
/// edges and are not: `serde` - the taxonomy is not serialised, it is
/// GENERATED FROM, and `crates/flake-mirror/src/generate.rs` reads
/// `DISPLAY_ORDER` and `is_per_system` directly; and `thiserror` -
/// nothing here fails, because a category that Nix does not recognise is
/// `FlakeOutputKind::Unknown` and not an error.
const ALLOWED: &[(&str, Table)] = &[];

/// Crates this one may not name whatever [`ALLOWED`] says, beyond the
/// `xi-*` prefix, each with what the edge would cost.
///
/// The prefix is blind to four of this workspace's members, so a list is
/// needed for the ones that matter. `crates/nix-facts` MEASURED a live
/// edge on `xi`, the composition root, passing its prefix rule at exit 0
/// while `cargo tree` printed it.
const FORBIDDEN: &[(&str, &str)] = &[
  (
    "xi",
    "the composition root, which is not spelled `xi-*` and is the one \
     crate that names everything. An edge here would be a cycle before \
     it was anything else.",
  ),
  (
    "xtask",
    "the workspace's own tooling, including the architecture gate that \
     is supposed to be checking this. A taxonomy that names its own \
     checker is not publishable and not checkable.",
  ),
  (
    "nix-command",
    "the runner. This crate is pure data and performs no IO; naming the \
     thing that starts a process is how `crates/nix-facts` acquired a \
     dependency it never called, measured and removed a bead later in \
     bd:xi-yrrm.",
  ),
  (
    "flake-mirror",
    "the generator, which depends on THIS crate. The edge in this \
     direction is the inversion inverted, and it is not spelled `xi-*`, \
     so only this list sees it.",
  ),
];

// ---------------------------------------------------------------------
// THE READER. Byte-identical in `crates/flake-mirror`,
// `crates/xi-build-plan` and `crates/nix-flake-output`, and a defect in
// one is a defect in all three - which `crates/nix-facts` and
// `crates/xi-fact-store` have already paid for twice. Sharing it would
// mean a crate of test helpers that all three manifests would then have
// to argue for, and the shortness of those lists is the property these
// files exist to protect. So the copies carry the same fixtures instead,
// and `diff` is the thing that keeps them honest.
// ---------------------------------------------------------------------

/// Which dependency table an edge was declared in.
///
/// [`ALLOWED`] pairs a name with one of these, and the pairing is the
/// point. Arguing for a test helper in `[dev-dependencies]` must not
/// also argue for it as a SHIPPED edge: `crates/nix-facts` shipped a
/// flat list for twelve rounds and bd:xi-2xli is what split it, after
/// measuring that `toml_edit` moved into `[dependencies]` would have
/// passed silently in the crate whose promise is the shortness of that
/// list.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Table {
  /// `[dependencies]`. Ships in the artifact and in the published crate.
  Normal,
  /// `[dev-dependencies]`. Ships in no artifact, and is still an edge:
  /// it is a crate this repository has to be able to build.
  Dev,
  /// `[build-dependencies]`. `crates/nix-command` has one.
  Build,
}

impl Table {
  /// The header a reader will go looking for in the manifest.
  ///
  /// Failure messages name this rather than the variant, because
  /// whoever reads the failure is holding a `Cargo.toml` and not this
  /// file.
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
/// Matched against a path SEGMENT and never against a header's text, so
/// `[package]` + `metadata.dependencies.x` is not an edge on `x` - the
/// false positive `crates/nix-facts` carried until it stopped comparing
/// keys as strings. `crates/xtask/src/arch/graph.rs` names the same
/// three tables; a fourth in a future cargo schema would be invisible
/// here and equally invisible there.
const TABLES: &[(&str, Table)] = &[
  ("dependencies", Table::Normal),
  ("dev-dependencies", Table::Dev),
  ("build-dependencies", Table::Build),
];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// This crate's own manifest.
///
/// `panic` rather than a default, because the single worst outcome for
/// a file like this one is a green run over a manifest it never opened.
/// Every bypass `crates/nix-facts` has recorded had that same shape: a
/// reader that answered "nothing here" and a rule that read the answer
/// as a pass.
fn manifest() -> String {
  let path = crate_root().join("Cargo.toml");
  fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// The workspace's own manifest, which is where an INHERITED rename is
/// written.
///
/// Read because every entry in this crate's manifest is spelled
/// `<name>.workspace = true`, and that spelling holds no occurrence of
/// the package it resolves to. Without this file, a root entry renaming
/// an already-argued-for key to an xi crate is a bypass of both rules at
/// once.
fn root_manifest() -> String {
  let path = crate_root()
    .parent()
    .and_then(Path::parent)
    .unwrap_or_else(|| panic!("the workspace root, two above this crate"))
    .join("Cargo.toml");
  fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// `manifest` with every comment removed.
///
/// These manifests argue for their edges in prose, so the comments name
/// the very crates the rules refuse - `crates/flake-mirror/Cargo.toml`
/// says "`toml_edit` appearing in `[dependencies]` reds" in a comment -
/// and a scan that read comments would flag its own rule.
///
/// # Panics
///
/// On a backslash or a multi-line basic string anywhere in the file.
/// Both are TOML this reader decides wrongly: it compares value TEXT
/// rather than a decoded value, so `"xi\u{2d}view"` would get past it.
/// Neither appears in any manifest in this workspace, and a REFUSAL is
/// the honest answer for text a reader cannot decide - the alternative
/// is the empty answer that every recorded bypass returned.
fn without_comments(manifest: &str) -> String {
  assert!(
    !manifest.contains('\\'),
    "a manifest carries a backslash, which this reader cannot decode: it \
     compares the TEXT of a value, so an escaped package name would get \
     past every rule in this file. The file is either this crate's \
     `Cargo.toml` or the WORKSPACE root, which this reader also opens in \
     order to resolve inherited renames - check both. Swap the reader \
     for `toml_edit` (which \
     `crates/nix-facts/tests/bdd_manifest_discipline.rs` already uses) \
     rather than deleting this assertion."
  );
  assert!(
    !manifest.contains("\"\"\""),
    "a manifest carries a multi-line basic string, whose quotes this \
     reader's comment stripper tracks per LINE and therefore cannot \
     decide. The file is either this crate's `Cargo.toml` or the \
     WORKSPACE root. Swap the reader for `toml_edit` rather than \
     deleting this assertion."
  );
  let mut out = String::new();
  for line in manifest.lines() {
    let mut quote: Option<char> = None;
    let mut end = line.len();
    for (at, ch) in line.char_indices() {
      match (quote, ch) {
        (None, '"' | '\'') => quote = Some(ch),
        (Some(open), _) if ch == open => quote = None,
        (None, '#') => {
          end = at;
          break;
        },
        _ => {},
      }
    }
    out.push_str(&line[..end]);
    out.push('\n');
  }
  out
}

/// One logical TOML line per element: a table header, or one
/// `key = value`, with multi-line inline tables and arrays JOINED.
///
/// Joining is not cosmetic. A reader of PHYSICAL lines was bypassed in
/// `crates/nix-facts` by an inline table whose continuation line began
/// with `[`: the continuation was taken for a table header, the
/// in-a-dependency-table flag went false, and the rule was disabled for
/// the whole rest of a real `[dependencies]` table. Depth is tracked
/// instead, so a newline inside brackets is not a line ending and
/// nothing inside an inline table can look like a header.
#[expect(
  clippy::match_same_arms,
  reason = "the quoted arm and the plain arm push the same character for \
            opposite reasons: inside a string every character is \
            literal, INCLUDING a bracket, and that is precisely why the \
            depth arms below are gated on an unquoted state. Merged \
            into one catch-all the behaviour is identical and the reason \
            the gating exists is gone."
)]
fn logical_lines(text: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut current = String::new();
  let mut depth = 0_i32;
  let mut quote: Option<char> = None;
  for ch in text.chars() {
    match (quote, ch) {
      (None, '"' | '\'') => {
        quote = Some(ch);
        current.push(ch);
      },
      (Some(open), _) if ch == open => {
        quote = None;
        current.push(ch);
      },
      (Some(_), _) => current.push(ch),
      (None, '{' | '[') => {
        depth += 1;
        current.push(ch);
      },
      (None, '}' | ']') => {
        depth -= 1;
        current.push(ch);
      },
      (None, '\n') => {
        if depth <= 0 {
          depth = 0;
          let line = current.trim().to_owned();
          if !line.is_empty() {
            out.push(line);
          }
          current.clear();
        } else {
          current.push(' ');
        }
      },
      (None, _) => current.push(ch),
    }
  }
  let line = current.trim().to_owned();
  if !line.is_empty() {
    out.push(line);
  }
  out
}

/// A dotted key, or the inside of a table header, split into segments.
///
/// Quotes are STRUCTURE and are dropped, so `"xi-view"` and `xi-view`
/// are one segment and `'cfg(unix)'` is one segment whose dot-free
/// spelling is an accident of this workspace rather than a rule. A dot
/// inside a quoted segment does not split, which is the other false
/// positive a text comparison carried.
fn segments(key: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut current = String::new();
  let mut quote: Option<char> = None;
  for ch in key.chars() {
    match (quote, ch) {
      (None, '"' | '\'') => quote = Some(ch),
      (Some(open), _) if ch == open => quote = None,
      (None, '.') => {
        out.push(current.trim().to_owned());
        current.clear();
      },
      _ => current.push(ch),
    }
  }
  out.push(current.trim().to_owned());
  out
}

/// The segments of a table header, `[[array]]` spelling included.
fn header_segments(line: &str) -> Vec<String> {
  segments(line.trim_start_matches('[').trim_end_matches(']'))
}

/// A TOML string value without its quotes, or the value's own text.
fn unquote(value: &str) -> String {
  let trimmed = value.trim();
  for quote in ['"', '\''] {
    if let Some(inner) = trimmed
      .strip_prefix(quote)
      .and_then(|rest| rest.strip_suffix(quote))
    {
      return inner.to_owned();
    }
  }
  trimmed.to_owned()
}

/// The `key = value` pairs of an inline table, or nothing if `value` is
/// not one.
///
/// Splitting on commas at depth zero rather than on every comma,
/// because a dependency entry can carry
/// `features = ["a", "b"]` beside the key this file cares about.
#[expect(
  clippy::match_same_arms,
  reason = "as in `logical_lines`: the quoted arm and the plain arm push \
            the same character for opposite reasons, and merging them \
            deletes the record of why the depth and comma arms are gated \
            on an unquoted state."
)]
fn inline_fields(value: &str) -> Vec<(String, String)> {
  let trimmed = value.trim();
  let Some(inner) = trimmed
    .strip_prefix('{')
    .and_then(|rest| rest.strip_suffix('}'))
  else {
    return Vec::new();
  };
  let mut fields = Vec::new();
  let mut current = String::new();
  let mut depth = 0_i32;
  let mut quote: Option<char> = None;
  for ch in inner.chars() {
    match (quote, ch) {
      (None, '"' | '\'') => {
        quote = Some(ch);
        current.push(ch);
      },
      (Some(open), _) if ch == open => {
        quote = None;
        current.push(ch);
      },
      (Some(_), _) => current.push(ch),
      (None, '{' | '[') => {
        depth += 1;
        current.push(ch);
      },
      (None, '}' | ']') => {
        depth -= 1;
        current.push(ch);
      },
      (None, ',') if depth == 0 => {
        fields.push(current.clone());
        current.clear();
      },
      (None, _) => current.push(ch),
    }
  }
  fields.push(current);
  fields
    .iter()
    .filter_map(|field| field.split_once('='))
    .map(|(key, value)| (segments(key).join("."), value.trim().to_owned()))
    .collect()
}

/// One field of an inline table, by name.
fn inline_field(value: &str, name: &str) -> Option<String> {
  inline_fields(value)
    .into_iter()
    .find(|(key, _)| key == name)
    .map(|(_, field)| field)
}

/// One element of a manifest, with every key path made absolute.
///
/// Absolute is the half that matters. `[target.'cfg(unix)']` followed by
/// `dependencies.repr.package = "xi-view"` declares a real edge that
/// `cargo tree` prints, and a reader that asked only whether the HEADER
/// named a dependency table answered "no" and refused nothing. The
/// header's segments are prefixed onto the key's, so that spelling and
/// `[target.'cfg(unix)'.dependencies]` + `repr.package = "xi-view"`
/// become the same path and there is one rule rather than two.
enum Entry {
  /// A table header.
  Header(Vec<String>),
  /// A `key = value`, keyed by the header's segments plus the key's.
  Field(Vec<String>, String),
}

/// Every element of one manifest, in order.
fn entries(manifest: &str) -> Vec<Entry> {
  let mut out = Vec::new();
  let mut header: Vec<String> = Vec::new();
  for line in logical_lines(&without_comments(manifest)) {
    if line.starts_with('[') {
      header = header_segments(&line);
      out.push(Entry::Header(header.clone()));
      continue;
    }
    if let Some((key, value)) = line.split_once('=') {
      let mut path = header.clone();
      path.extend(segments(key));
      out.push(Entry::Field(path, value.trim().to_owned()));
    }
  }
  out
}

/// Where a dependency table appears in a key path, and which one it is.
///
/// The POSITION is cargo's schema and not a search. A dependency table
/// is the first segment of a path, or the third under `target`, and
/// nowhere else - so `[package]` with `metadata.dependencies.x = "1"` is
/// not an edge on `x`. That false positive is one of the two
/// `crates/nix-facts` carried for as long as it compared a key as text,
/// and searching the whole path for a segment spelled `dependencies`
/// would reintroduce it while looking stricter.
fn table_at(path: &[String]) -> Option<(usize, Table)> {
  let at = usize::from(path.first().map(String::as_str) == Some("target")) * 2;
  let segment = path.get(at)?;
  TABLES
    .iter()
    .find(|(name, _)| *name == segment.as_str())
    .map(|&(_, table)| (at, table))
}

/// Every key the root's `[workspace.dependencies]` renames, mapped to
/// the package it renames to.
///
/// Only the entries where the two differ: a member inheriting an
/// identity entry already resolves to its own key, and the real root
/// holds exactly one rename today (`rnix-parser` to `rnix`), which is
/// the fixture-able proof that this class is live in this workspace and
/// not hypothetical.
fn workspace_renames(root: &str) -> BTreeMap<String, String> {
  let mut out = BTreeMap::new();
  for entry in entries(root) {
    let Entry::Field(path, value) = entry else {
      continue;
    };
    if path.len() < 3 || path[0] != "workspace" || path[1] != "dependencies" {
      continue;
    }
    let name = path[2].clone();
    let tail: Vec<&str> = path[3..].iter().map(String::as_str).collect();
    let package = match tail.as_slice() {
      [] => inline_field(&value, "package").map(|field| unquote(&field)),
      ["package"] => Some(unquote(&value)),
      _ => None,
    };
    if let Some(package) = package
      && package != name
    {
      out.insert(name, package);
    }
  }
  out
}

/// Every package this manifest names, mapped to the tables naming it.
///
/// `root` is the workspace manifest's TEXT rather than a path, so the
/// fixtures below can hand this reader a root they wrote. While the
/// equivalent function in `crates/nix-facts` opened the real root
/// itself, the inherited-rename half of its rule had no fixture at all,
/// and five spellings of it had to be found by hand instead of by a
/// test.
///
/// A RENAMED entry contributes BOTH names when the two are written on
/// separate lines (`[dependencies.alias]` followed by
/// `package = "real"`), because each line is decided on its own. That
/// can only refuse more than cargo would, never less, and the inline
/// spelling - the one a rename is actually written in - resolves to
/// exactly one name. [`an_inherited_rename_outranks_a_members_own_package_field`]
/// is where that resolution is pinned against a measurement of cargo
/// rather than against a description of it.
fn declared_dependencies(
  manifest: &str,
  root: &str,
) -> BTreeMap<String, BTreeSet<Table>> {
  let inherited = workspace_renames(root);
  let mut out: BTreeMap<String, BTreeSet<Table>> = BTreeMap::new();
  for entry in entries(manifest) {
    match entry {
      Entry::Header(path) => {
        // `[dependencies.xi-view]` names the dependency in the HEADER,
        // and its body holds fields rather than package names. A reader
        // of `key = value` lines alone harvests `workspace` from that
        // body and never sees the name.
        if let Some((at, table)) = table_at(&path)
          && let Some(name) = path.get(at + 1)
        {
          out.entry(name.clone()).or_default().insert(table);
        }
      },
      Entry::Field(path, value) => {
        let Some((at, table)) = table_at(&path) else {
          continue;
        };
        let Some(name) = path.get(at + 1).cloned() else {
          continue;
        };
        let tail: Vec<&str> =
          path[at + 2..].iter().map(String::as_str).collect();
        let (inherits, renamed) = match tail.as_slice() {
          [] => (
            inline_field(&value, "workspace").as_deref() == Some("true"),
            inline_field(&value, "package").map(|field| unquote(&field)),
          ),
          ["workspace"] => (value.trim() == "true", None),
          ["package"] => (false, Some(unquote(&value))),
          _ => (false, None),
        };
        let resolved = if inherits {
          inherited.get(&name).cloned().unwrap_or(name)
        } else {
          renamed.unwrap_or(name)
        };
        out.entry(resolved).or_default().insert(table);
      },
    }
  }
  out
}

/// One field of the `[package]` table, by name, unquoted.
///
/// `name = "nix-flake-output"` and `publish = true` are both read
/// through here, so the quotes come off: a scenario comparing the value
/// is asserting what the field SAYS, and `"\"x\""` versus `"x"` is a
/// difference between this reader and TOML rather than a finding about
/// the manifest.
fn package_field(manifest: &str, name: &str) -> Option<String> {
  entries(manifest).into_iter().find_map(|entry| match entry {
    Entry::Field(path, value)
      if path.len() == 2 && path[0] == "package" && path[1] == name =>
    {
      Some(unquote(&value))
    },
    _ => None,
  })
}

/// How a manifest answers who decides this crate's version.
///
/// An enum rather than the spelling of a value, because
/// `version = "0.1.0"` and `version.workspace = true` are the same FIELD
/// and opposite answers, and a string comparison keeps losing the
/// difference.
#[derive(Debug, PartialEq, Eq)]
enum Version {
  /// `version = "0.1.0"`, this crate's own literal.
  Own(String),
  /// `version.workspace = true`, the workspace's.
  Inherited,
  /// No `version` field, or one in neither of those two shapes.
  Neither,
}

/// Who decides this manifest's version.
fn version_of(manifest: &str) -> Version {
  for entry in entries(manifest) {
    let Entry::Field(path, value) = entry else {
      continue;
    };
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    match path.as_slice() {
      ["package", "version"] => {
        return if inline_field(&value, "workspace").as_deref() == Some("true") {
          Version::Inherited
        } else {
          Version::Own(unquote(&value))
        };
      },
      ["package", "version", "workspace"] => {
        return if value.trim() == "true" {
          Version::Inherited
        } else {
          Version::Neither
        };
      },
      _ => {},
    }
  }
  Version::Neither
}

/// Every (name, table) pair [`ALLOWED`] does not argue for.
///
/// One function behind every scenario that reads [`ALLOWED`], so that a
/// fixture reddening here is evidence about the rule the real manifest
/// is held to. Two scenarios asserting two copies of this arithmetic
/// would be two rules.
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

/// Every declared name that is a consumer this crate may not name.
///
/// TWO conditions, and the second is here because the first is not
/// enough. `starts_with("xi-")` is blind to four of this workspace's
/// members - `xi` itself, `xtask`, `nix-command`, `nix-facts` - and
/// `crates/nix-facts` MEASURED a live edge on the composition root
/// passing its prefix rule at exit 0 while `cargo tree` printed it.
/// [`FORBIDDEN`] carries the ones that matter here, each with the
/// sentence saying what it would cost.
///
/// Neither condition can be satisfied by editing a permission: that is
/// the asymmetry with [`ALLOWED`], which is a list a reader who wants an
/// edge can add a plausible line to. Of the two halves, this is the one
/// the design says is not negotiable, so it is the one with nothing to
/// negotiate with.
fn forbidden_crates(
  declared: &BTreeMap<String, BTreeSet<Table>>,
) -> Vec<String> {
  declared
    .keys()
    .filter(|name| {
      name.starts_with("xi-") || FORBIDDEN.iter().any(|(bad, _)| bad == name)
    })
    .cloned()
    .collect()
}

/// Scenario: the taxonomy declares no dependency at all.
///
/// GIVEN `design.md`: this crate is testable "without Nix, a store, a
/// network, fixtures. Pure data"
/// WHEN its dependency tables are read, in every spelling TOML allows
/// THEN there is nothing in them
///
/// The strongest available form of the rule, and the reason this file
/// carries no banned-crate list where `crates/xi-nixlog`'s equivalent
/// does: a crate that may name NOTHING cannot name `xi-core`, and a
/// ban-list is a guess at what the next person will reach for that goes
/// out of date the moment they reach for something else.
///
/// Today this is the same arithmetic as the scenario below it, because
/// [`ALLOWED`] is empty. That is the point rather than a duplication:
/// the day a first edge is argued for, THIS scenario is the one that has
/// to be deleted, and deleting a test is a thing a reviewer sees.
#[test]
fn the_taxonomy_declares_no_dependency_at_all() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency tables are read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN they are empty
  assert!(
    declared.is_empty(),
    "this crate is meant to declare no dependency at all, and declares \
     {}: {:?}\n\nTask 5.1 extracted this taxonomy out of `xi-core` on \
     the ground that \"a generator cannot depend on `xi-core` without \
     pulling in the world\". The generator is \
     `crates/flake-mirror/src/generate.rs` and the one edge it is \
     allowed is this crate. An edge here is weight on every consumer of \
     the taxonomy, so if one is genuinely needed, argue for it in \
     `ALLOWED` and delete this scenario in the same commit - do not \
     widen the list and leave this assertion to be the thing that \
     reds.",
    declared.len(),
    declared
  );
}

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN [`ALLOWED`], which carries a prose reason per entry and is
/// today empty
/// WHEN the manifest's dependency tables are read
/// THEN every declared name is in that list, in the table it is
/// declared in
///
/// Stated as an allow-list rather than a ban-list on purpose: it is
/// wrong only in the direction of refusing a new edge until somebody
/// writes down why it exists. It is here, empty, so that the first edge
/// has a place to be argued for that already exists - which is exactly
/// what `design-system/primitive` did not have.
#[test]
fn the_taxonomy_declares_only_the_dependencies_it_argued_for() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency tables are read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN each one was argued for, in the table it is declared in
  let unargued = unargued_edges(&declared);
  assert!(
    unargued.is_empty(),
    "{} edge(s) this crate did not argue for: {}\n\nAdd the name to \
     `ALLOWED` WITH THE TABLE it belongs in and a sentence saying what \
     it is for, in this commit, or drop the edge. This crate is pure \
     data read by three others; a dependency here is a dependency \
     everywhere.",
    unargued.len(),
    unargued.join("; ")
  );
}

/// Scenario: the taxonomy cannot name a consumer.
///
/// GIVEN `design.md`: "All three are `publish = true` and name no
/// `xi-*` consumer"
/// WHEN any `xi-*` crate, or any name in [`FORBIDDEN`], is added to any
/// dependency table
/// THEN this test fails the build, naming it
///
/// NOT subsumed by the two scenarios above, which is the only reason it
/// is worth a third test. Both of those are satisfiable by editing a
/// list: a reader who needs one `xi-core` type adds the name to
/// [`ALLOWED`], writes a plausible sentence, deletes the emptiness
/// scenario, and the build agrees with them. This one has no list to
/// edit, so the only way to satisfy it is to not have the edge. Of the
/// two halves that asymmetry is deliberate - this is the half
/// `design.md` states as a property of all three crates, so it is the
/// half that must not be negotiable in code either.
#[test]
fn the_taxonomy_names_no_xi_crate_in_any_dependency_table() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency tables are read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN no consumer is among them
  let forbidden = forbidden_crates(&declared);
  assert!(
    forbidden.is_empty(),
    "this crate names {} consumer(s): {:?}\n\nThe repair is the one \
     task 5.1 made for `FlakeOutputKind::into_view`, which imported \
     `xi_view` and was the single method that stopped the extraction \
     compiling: the mapping belongs to whoever depends on BOTH sides, \
     which was `xi-flake`, and it landed there as the private \
     `output_kind_of`. Move the type down into a crate that may be \
     named, or define the subset of it this crate actually uses. Do not \
     add the name here.",
    forbidden.len(),
    forbidden
  );
}

/// Scenario: a forbidden consumer is refused however it is spelled.
///
/// GIVEN that the scenario above passes over a manifest with no
/// dependency table at all, so it refuses nothing and could refuse
/// nothing
/// WHEN each forbidden name is written into a fixture manifest
/// THEN [`forbidden_crates`] names it
///
/// This is the non-vacuity proof for the rule that matters most. A
/// refusal rule over a manifest that declares nothing is green whether
/// or not it works, and "green" is exactly the answer every measured
/// bypass of these guards returned. The only way to know the rule fires
/// is to make it fire.
#[test]
fn a_forbidden_consumer_is_refused_however_it_is_spelled() {
  for (name, reason) in FORBIDDEN {
    for spelling in [
      format!("[dependencies]\n{name}.workspace = true\n"),
      format!("[dev-dependencies]\n{name} = \"1\"\n"),
      format!("[dependencies]\nalias = {{ package = \"{name}\" }}\n"),
    ] {
      let declared = declared_dependencies(&spelling, "");
      assert!(
        !forbidden_crates(&declared).is_empty(),
        "`{name}` is not refused, and it must be: {reason}\n{spelling}"
      );
    }
  }

  // AND the prefix half, which needs no list and is the half that
  // catches an `xi-*` crate published outside this workspace.
  let prefixed = "[dependencies]\nxi-core.workspace = true\n";
  let declared = declared_dependencies(prefixed, "");
  assert_eq!(
    forbidden_crates(&declared),
    vec!["xi-core".to_owned()],
    "the `xi-*` prefix rule does not fire, so the only thing refusing \
     an edge to `xi-core` is a list somebody can add a line to"
  );

  // AND a name that is neither is NOT refused by this rule, so that a
  // green run above is evidence about the names and not about the
  // function always answering yes.
  let innocent = "[dependencies]\nserde.workspace = true\n";
  assert!(
    forbidden_crates(&declared_dependencies(innocent, "")).is_empty(),
    "`serde` is refused by the consumer rule, which means that rule \
     answers yes to everything and the scenarios above prove nothing. \
     It is still refused by `ALLOWED`, which is the rule that owns it."
  );
}

/// Scenario: the taxonomy is publishable on its own.
///
/// GIVEN `design.md`: "All three are `publish = true`"
/// WHEN this crate's `[package]` table is read
/// THEN `publish` is written as `true`
/// AND the version is this crate's own literal, not the workspace's
///
/// Publishability is half of what makes the inversion mean anything.
/// "It names no xi crate" is a claim about the dependency tables;
/// "it could be published alone" is the claim that makes the first one
/// consequential, because a crate that cannot leave the workspace is
/// xi-agnostic only by habit. `publish = false` would void it in one
/// word while every dependency scenario above stayed green.
///
/// Asserted and not assumed, although `true` is also cargo's default,
/// because the field is there to be READ by a person and this is what
/// stops it being deleted as redundant.
///
/// The version is pinned to a SHAPE and not to a number, so a bump to
/// 0.1.1 is not a build failure while `version.workspace = true` is.
/// That shape is the whole point: `crates/nix-command` carries 0.2.3
/// against a workspace at 4.5.0, and a crate released on its own cadence
/// cannot take its version from a release it is not part of.
#[test]
fn the_taxonomy_is_publishable_on_its_own() {
  // GIVEN this crate's package table
  let manifest = manifest();

  // THEN it says it is published
  assert_eq!(
    package_field(&manifest, "publish").as_deref(),
    Some("true"),
    "`publish` is not written as `true`. `design.md` requires all three \
     new crates to be publishable on their own; a crate that cannot \
     leave the workspace is xi-agnostic only by habit, and every other \
     scenario in this file would stay green while that was lost."
  );

  // AND its version is its own, not the workspace's
  let version = version_of(&manifest);
  assert!(
    matches!(version, Version::Own(_)),
    "the version is {version:?}. It should be this crate's own literal, \
     as `crates/nix-command`'s 0.2.3 is: taken from the workspace, \
     every xi release becomes a release of this crate whether or not it \
     changed."
  );
}

/// Scenario: the reader is pointed at this crate's own manifest.
///
/// GIVEN that every rule in this file passes over an empty answer, and
/// that this crate argues for nothing, so there is no argued-for set to
/// check in the other direction
/// WHEN the `[package]` table is read
/// THEN the name in it is this crate's
///
/// The anti-vacuity anchor, and the one scenario here that exists for a
/// failure mode of the TEST rather than of the manifest. A crate with a
/// non-empty [`ALLOWED`] gets this for free: `crates/flake-mirror`'s and
/// `crates/xi-build-plan`'s copies assert that every argued-for name is
/// actually declared, which cannot pass over a file the reader failed to
/// read. This crate declares nothing, so that check has nothing to say,
/// and without this one a reader pointed at the wrong path, or one
/// returning nothing for a reason nobody noticed, would report green
/// over a file it never read.
#[test]
fn the_reader_is_pointed_at_this_crates_own_manifest() {
  // GIVEN the manifest this file's rules are read from
  let manifest = manifest();

  // THEN it is this crate's
  assert_eq!(
    package_field(&manifest, "name").as_deref(),
    Some("nix-flake-output"),
    "the reader did not find this crate's own name in the file it \
     opened, so every green scenario in this file is green over \
     something else. Check `CARGO_MANIFEST_DIR`, and check that the \
     reader still parses a `[package]` table."
  );
}

// ---------------------------------------------------------------------
// THE SCENARIOS THAT ARE ABOUT THIS FILE RATHER THAN ABOUT THE MANIFEST.
// Byte-identical in all three copies, for the reason the reader above is.
// Without them the rules are only known to agree with a manifest of two
// or three lines, and a reader whose only evidence is that it agrees
// with a short file has not been shown to read anything at all.
// ---------------------------------------------------------------------

/// A root manifest that renames one key, as the real one renames
/// `rnix-parser` to `rnix`.
const RENAMING_ROOT: &str = concat!(
  "[workspace]\n",
  "members = [ \"crates/*\" ]\n",
  "\n",
  "[workspace.dependencies]\n",
  "decoy = { path = \"crates/decoy\", version = \"1\" }\n",
  "repr = { package = \"xi-view\", path = \"crates/xi-view\" }\n",
);

/// Scenario: the reader sees every table a dependency could hide in.
///
/// GIVEN that the rules below pass over a manifest of a handful of
/// lines, so agreeing with it is no evidence of having read it
/// WHEN each spelling TOML and cargo allow is fed to the reader
/// THEN the forbidden name is seen in every one
///
/// Every row is a spelling that `crates/nix-facts` either measured as a
/// live bypass of a hand-rolled reader - `cargo tree` printing the edge
/// while the suite stayed green - or added as the killer of a mutation
/// of one. They are rows here rather than prose because the thing being
/// asserted is that THIS reader decides them, and the only honest way to
/// assert that is to ask it.
#[test]
fn the_reader_sees_every_table_a_dependency_could_hide_in() {
  // GIVEN each table, and the kind it is
  for (table, kind) in TABLES {
    let fixture = format!("[{table}]\nxi-view = \"1\"\n");
    let declared = declared_dependencies(&fixture, "");
    let seen: Vec<Table> = declared
      .get("xi-view")
      .map(|tables| tables.iter().copied().collect())
      .unwrap_or_default();
    assert_eq!(
      seen,
      vec![*kind],
      "the reader is blind to [{table}], or files it under the wrong \
       kind: {declared:?}"
    );
  }

  // AND each spelling of one entry
  for (fixture, spelling) in [
    (
      "[target.'cfg(unix)'.dependencies]\nxi-view = \"1\"\n",
      "a target-specific table",
    ),
    (
      "[dependencies.xi-view]\nworkspace = true\n",
      "a subtable, whose name is in the HEADER and not in any key",
    ),
    (
      "[dependencies]\n\"xi-view\" = \"1\"\n",
      "a quoted key, which xi's own config guard was bypassed by twice",
    ),
    (
      "[dependencies]\nxi-view.workspace = true\n",
      "a dotted key, whose name is the segment before the dot",
    ),
    (
      "[target.'cfg(unix)']\ndependencies.xi-view = \"1\"\n",
      "a dotted key naming a dependency table under a header whose own \
       segments do not, measured live at exit 0 against nix-facts",
    ),
    (
      "target.'cfg(unix)'.dependencies.xi-view = \"1\"\n",
      "the whole target chain as one dotted key, under no header at all",
    ),
    (
      "[target.'cfg(unix)'.\"dependencies\"]\nxi-view = \"1\"\n",
      "the `dependencies` segment itself quoted",
    ),
    (
      "[ dependencies ]\nxi-view = \"1\"\n",
      "spaces inside the brackets",
    ),
    (
      concat!(
        "[dependencies]\n",
        "decoy = { version = \"1\", features = [\n",
        "] }\n",
        "xi-view = \"1\"\n",
      ),
      "an entry AFTER an inline table whose array value spans lines. \
       MEASURED accepted by cargo 1.95.0, which reports both `decoy` \
       and the entry below it. This row does NOT by itself kill a \
       physical-line reader - a mutation that treated every newline as \
       a line ending passed it, and the two continuation-line rename \
       rows in `a_rename_cannot_hide_a_consumer` are what killed that \
       mutant - so it is kept as coverage and not as evidence",
    ),
  ] {
    let declared = declared_dependencies(fixture, "");
    assert!(
      declared.contains_key("xi-view"),
      "the reader is blind to {spelling}, so every rule in this file \
       could pass over a manifest that declares a consumer:\n\
       {fixture}\nsaw {declared:?}"
    );
  }

  // AND a dependency's own FIELDS are not package names, which is the
  // thing a reader of `key = value` lines alone gets wrong in the other
  // direction.
  let subtable = "[dependencies.xi-view]\nworkspace = true\n";
  let declared = declared_dependencies(subtable, "");
  assert!(
    !declared.contains_key("workspace"),
    "a subtable's fields are being read as package names: {declared:?}"
  );

  // AND a key that merely CONTAINS `dependencies` under `[package]` is
  // not an edge. Refusing an edge that does not exist is the safe
  // direction, but it is still a defect: it teaches the next reader
  // that the rule fires on text, and a rule that fires on text gets
  // switched off by rewording.
  let metadata = "[package]\nmetadata.dependencies.xi-view = \"1\"\n";
  let declared = declared_dependencies(metadata, "");
  assert!(
    declared.is_empty(),
    "`package.metadata.dependencies` is not a cargo dependency table, \
     and reading it as one is the false positive a text comparison \
     carries: {declared:?}"
  );
}

/// Scenario: a rename cannot hide a consumer.
///
/// GIVEN that a dependency entry resolves to its `package =` field and
/// not to its key, so `repr = { package = "xi-view" }` is an edge on
/// `xi-view`
/// WHEN each spelling of a rename is fed to the reader
/// THEN the package it resolves to is what the rules see
///
/// This is the half that makes [`ALLOWED`] worth more than a prefix
/// check. A new key is refused by [`ALLOWED`] whatever it resolves to,
/// so the only rename that could get an xi crate in is one written over
/// a key this crate has ALREADY argued for - and that is the spelling
/// these rows exist for.
#[test]
fn a_rename_cannot_hide_a_consumer() {
  for (fixture, spelling) in [
    (
      "[dependencies]\nrepr = { package = \"xi-view\", version = \"1\" }\n",
      "an inline rename",
    ),
    (
      "[dependencies]\nrepr.package = \"xi-view\"\nrepr.version = \"1\"\n",
      "a fully dotted rename, the spelling that reached nix-facts's \
       reader while the inline one did not",
    ),
    (
      "[dependencies.repr]\npackage = \"xi-view\"\nversion = \"1\"\n",
      "a rename in a subtable's body",
    ),
    (
      "[target.'cfg(unix)']\ndependencies.repr.package = \"xi-view\"\n",
      "a rename under a header that does not name a dependency table",
    ),
    (
      "[dependencies]\nrepr = { version = \"1\", package = \"xi-view\" }\n",
      "a rename that is not the first field of its inline table",
    ),
    (
      concat!(
        "[dependencies]\n",
        "repr = { version = \"1\",\n",
        "package = \"xi-view\" }\n",
      ),
      "a rename on the CONTINUATION LINE of a multi-line inline table. \
       MEASURED accepted by cargo 1.95.0: `cargo metadata --no-deps` \
       reports one dependency, name `serde`, rename `repr`, for the same \
       manifest with `serde` in place of `xi-view`. A reader of PHYSICAL \
       lines sees `repr = { version = \"1\",` - no closing brace, so no \
       inline field - and then reads `package = \"xi-view\" }` as an \
       entry of its own whose KEY is `package`, which declares a \
       package named `package` and loses the consumer entirely",
    ),
    (
      concat!(
        "[dependencies]\n",
        "repr = { version = \"1\", features = [\n",
        "], package = \"xi-view\" }\n",
      ),
      "a rename after an ARRAY that spans lines, also MEASURED accepted \
       by cargo, where the continuation line begins with the bracket \
       that closes the array",
    ),
  ] {
    let declared = declared_dependencies(fixture, "");
    assert!(
      declared.contains_key("xi-view"),
      "the reader resolves {spelling} to its KEY, so a consumer can be \
       named under any already-argued-for name:\n{fixture}\n\
       saw {declared:?}"
    );
  }

  // AND an INHERITED rename, which is the spelling that holds no
  // occurrence of the forbidden name anywhere in this crate's own
  // manifest. Every edge this crate declares is written
  // `<name>.workspace = true`, so this is not an exotic case: it is the
  // only case.
  for (fixture, spelling) in [
    (
      "[dependencies]\nrepr.workspace = true\n",
      "a dotted inheritance",
    ),
    (
      "[dependencies]\nrepr = { workspace = true }\n",
      "an inline one",
    ),
    (
      "[dependencies.repr]\nworkspace = true\n",
      "a subtable's body",
    ),
  ] {
    let declared = declared_dependencies(fixture, RENAMING_ROOT);
    assert!(
      declared.contains_key("xi-view"),
      "the reader does not resolve {spelling} through the root's \
       `[workspace.dependencies]`, so a rename written one file away is \
       invisible here:\n{fixture}\nsaw {declared:?}"
    );
  }

  // AND a member that declares its OWN entry under a key the root
  // renames is not inheriting anything, so it resolves to its own key.
  // Without this control the inherited lookup would be a lookup on the
  // key alone, which would refuse edges that do not exist and teach the
  // next reader that the two spellings are one.
  let own = "[dependencies]\nrepr = { path = \"../repr\" }\n";
  let declared = declared_dependencies(own, RENAMING_ROOT);
  assert!(
    declared.contains_key("repr") && !declared.contains_key("xi-view"),
    "a member's own entry is being resolved through the root's rename, \
     which it does not inherit: {declared:?}"
  );
}

/// Scenario: an inherited rename outranks a member's own `package =`.
///
/// GIVEN `workspace = true` and `package =` written in ONE entry, which
/// cargo accepts
/// WHEN the reader resolves it
/// THEN the ROOT's package is the answer and the local field is ignored
///
/// A scenario of its own because what it pins is a MEASUREMENT of cargo
/// rather than a description of one, and because the three readers of
/// these manifests in this workspace all had the precedence BACKWARDS
/// for twelve rounds (bd:xi-1hxb).
///
/// RE-MEASURED for this file rather than inherited, on `cargo 1.95.0`,
/// against a throwaway two-crate workspace outside this repository, by
/// reading `cargo metadata --no-deps` - which reports a dependency's
/// resolved `name` and its `rename` separately, so it answers this
/// question directly. Six cases, and all six are rows below or reasons
/// a row is absent:
///
/// 1. root `repr = { package = "serde" }`, member
///    `repr = { workspace = true, package = "zzz-nothing" }` - resolves to
///    name `serde`, rename `repr`. The root wins and the local field is
///    discarded;
/// 2. the same root, member `repr = { workspace = true }` - identical answer,
///    so the local field changes nothing;
/// 3. IDENTITY root `serde = { version = "1" }`, member
///    `serde = { workspace = true, package = "zzz-nothing" }` - resolves to
///    `serde`, the KEY. This is why the inheriting branch of
///    [`declared_dependencies`] answers the key when the root holds no
///    rename, instead of falling back to the local value;
/// 4. the rename root with a member declaring its OWN
///    `repr = { version = "1" }` - resolves to `repr`. A member that is not
///    inheriting resolves by its own text;
/// 5. `workspace = false` - cargo REFUSES the manifest: "`workspace` cannot
///    be false";
/// 6. `workspace = true` with no entry in the root for that key - cargo
///    refuses to load the member at all.
///
/// So the pair has exactly one live combination and it is the one
/// pinned. One claim is NOT reproduced here and is left attributed:
/// `crates/nix-facts` reports that for the first case `cargo check`
/// prints `warning: unused manifest key: dependencies.<key>.package`.
/// `cargo metadata` printed no warning at all, which is consistent with
/// their point - the warning fails no build and no gate - but this file
/// measured the resolution and not the diagnostic.
#[test]
fn an_inherited_rename_outranks_a_members_own_package_field() {
  // GIVEN both keys in one entry
  let both = "[dependencies]\nrepr = { workspace = true, package = \"zzz\" }\n";

  // WHEN it is resolved against a root that renames the key
  let declared = declared_dependencies(both, RENAMING_ROOT);

  // THEN the root's package is the answer
  assert!(
    declared.contains_key("xi-view"),
    "`workspace = true` resolves to the root's package, which cargo \
     measurably prefers: {declared:?}"
  );
  assert!(
    !declared.contains_key("zzz"),
    "the local `package =` is the field cargo throws away with a warning \
     nothing reads, so a reader that trusts it names a package the build \
     never resolves: {declared:?}"
  );

  // AND where the root entry is the IDENTITY, inheriting resolves to the
  // KEY rather than falling back to the local field. This row is the
  // killer of the naive repair - swapping the two branches - which
  // passes every other row here.
  let identity = concat!(
    "[workspace.dependencies]\n",
    "repr = { path = \"crates/repr\", version = \"1\" }\n",
  );
  let declared = declared_dependencies(both, identity);
  assert!(
    declared.contains_key("repr") && !declared.contains_key("zzz"),
    "an inherited entry with no rename resolves to its key, not to the \
     local `package =` cargo discards: {declared:?}"
  );
}

/// Scenario: the reader's blind spots are recorded rather than
/// discovered.
///
/// GIVEN that this reader compares the TEXT of a value, where
/// `crates/nix-facts` parses the document with `toml_edit`
/// WHEN the two spellings that difference is known to cost are fed to it
/// THEN the limit is asserted here, so that closing it reds this test
/// instead of going unnoticed
///
/// Declared in the manner of the architecture gate's own declared blind
/// spots, and for the reason `crates/nix-facts` gives: every bypass
/// anyone has measured against these guards erred toward passing, and a
/// file that listed only the safe direction read as though the unsafe
/// direction were closed. The honest cross-reference is in this file's
/// module docs: swapping in `toml_edit` costs one `[dev-dependencies]`
/// entry in a manifest this bead may not write.
#[test]
fn the_readers_blind_spots_are_the_ones_it_declares() {
  // An inline dependency TABLE. Tolerable only because cargo refuses
  // this spelling for a dependency table outright, so it cannot be a
  // live manifest.
  let inline = "dependencies = { xi-view = \"1\" }\n";
  assert!(
    declared_dependencies(inline, "").is_empty(),
    "the reader grew to see inline dependency tables - good, but this \
     assertion now records the opposite, so update it:\n{inline}"
  );

  // A value this reader cannot DECODE is refused rather than read, and
  // the refusal is a panic with a message naming the repair. An empty
  // answer here is the shape every recorded bypass had.
  let escaped = "[dependencies]\nrepr = { package = \"xi\\u{2d}view\" }\n";
  let refused = std::panic::catch_unwind(|| declared_dependencies(escaped, ""));
  assert!(
    refused.is_err(),
    "an escaped package name is text this reader decides WRONGLY, so it \
     has to be refused rather than read: {escaped}"
  );
}
