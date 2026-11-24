//! The planner's inversion, as a regression rather than a convention.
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
//! # What this crate's manifest is claiming
//!
//! That deciding WHAT to submit to Nix is separable from submitting it.
//! A single `xi-*` edge makes the crate unpublishable on its own and
//! makes the separation a claim about intent rather than about the
//! build.
//!
//! The temptation is specific and worth naming rather than leaving for
//! someone to rediscover. The one existing "request" in this workspace
//! is `xi_flake::args::BuildArgs` (`crates/xi-flake/src/args.rs:237`),
//! and the output tree this crate reads is fetched by `xi-flake`'s own
//! `step_eval_all_systems` (`crates/xi-flake/src/ci.rs:205`). Both edges
//! would compile. `BuildArgs` is also a clap parser carrying a
//! `CiBackend` that task 2.7 deletes, so the edge would import a type
//! half of which is on its way out. `Request` is declared HERE for that
//! reason, and translating one into the other is the composition root's
//! job.
//!
//! This crate's NAME begins with `xi-` and that is not the property.
//! Task 5.6 bans `xi-*` in a dependency TABLE, not in the `name` field;
//! `nix-command` and `nix-facts` happen to be named for their subject
//! rather than for their owner, and `xi-build-plan` is not. What makes a
//! crate publishable on its own is what it names, not what it is called.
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
//! new crates are consumers, and an `xi-build-plan -> xi-flake` edge is
//! consumer-to-consumer: no class matches it and the gate passes.
//!
//! One class comes close and does not reach: `nix-command-outside-facts`
//! bans `nix-command` outside the fact store's homes, which is the edge
//! that would end this crate's no-IO promise. This crate is not in that
//! class's scope, so [`FORBIDDEN`] names it here and this file is the
//! only thing holding it.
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
//! * every declared dependency is one that was argued for IN THE TABLE it
//!   is declared in, which is the catch-all. It is doing real work beyond
//!   the prefix rule: "no IO" is a property a dependency can take away
//!   without naming an xi crate at all, and `subprocess`, `tempfile` or
//!   `reqwest` would each pass a prefix check while falsifying this crate's
//!   first promise;
//! * no `xi-*` crate and no name in [`FORBIDDEN`] appears in any dependency
//!   table, which is checked INDEPENDENTLY of [`ALLOWED`] because a list can
//!   be edited by whoever wants the edge, and this half may not be;
//! * [`ALLOWED`] argues for nothing this manifest does not declare, the one
//!   rule here that reads the list in the other direction. `crates/nix-facts`
//!   records what its absence cost: four entries "warmed" for types that had
//!   not landed, one of which was still unused when they did and was deleted
//!   a bead later (bd:xi-yrrm). It is also this file's non-vacuity anchor -
//!   it cannot pass over a manifest the reader failed to read;
//! * the crate is publishable on its own, which is what makes naming no xi
//!   crate mean something rather than being a habit.
//!
//! And the six that are about this file, every one of which would fail
//! today if the reader were broken, and which are therefore the only
//! evidence that the four above read anything at all:
//!
//! * [`ALLOWED`] records WHICH table argued for a name, so an entry argued
//!   for as a shipped edge is refused in `[dev-dependencies]` and the other
//!   way round. This manifest's `[dev-dependencies]` table is deliberately
//!   EMPTY, and the pairing is what makes that emptiness enforceable rather
//!   than a habit (bd:xi-2xli);
//! * a forbidden consumer is REFUSED, in three spellings per name, which is
//!   the non-vacuity proof for the rule that matters most: a refusal rule
//!   over a manifest that declares two innocent names refuses nothing, and
//!   would look identical if it could refuse nothing;
//! * the reader sees a dependency in every table and every spelling TOML
//!   allows, including three that were MEASURED as live bypasses of a
//!   hand-rolled reader in `crates/nix-facts`, with `cargo tree` printing
//!   the edge while the suite stayed green;
//! * a RENAME cannot hide a consumer, in five local spellings and three
//!   inherited ones. The inherited ones are the live case here: both of this
//!   manifest's entries are spelled `<name>.workspace = true`, which holds no
//!   occurrence of the package it resolves to, so a root entry renaming an
//!   already-argued-for key would otherwise bypass both rules at once;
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
//! manifest owned by another bead. An earlier draft of this file argued
//! for `std` on the merits - "a test that needed a dependency in order
//! to read a manifest would be a test that could stop being runnable" -
//! and `crates/nix-facts` has MEASURED that claim false: a test binary
//! already does not link unless the crate's shipped edges resolve. The
//! honest claim is the narrower "no dependency added FOR THE TEST", and
//! it is not worth eleven spellings.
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
//!
//! # What this file cannot see
//!
//! Declared rather than left to be discovered, and in the direction that
//! bites. Every bypass anyone has measured against these guards erred
//! toward PASSING.
//!
//! * **Whether an edge is USED.** An unused dependency satisfies everything
//!   here. `crates/nix-facts` declared `nix-command` and called it from
//!   nothing but two doc comments until bd:xi-yrrm measured it. Clippy and
//!   review catch that, not this file.
//! * **Whether the crate performs IO.** This file can refuse the NAMES that
//!   make IO possible, and it cannot see `std::process::Command` or
//!   `std::fs` - both of which are in `std` and need no manifest entry. The
//!   no-IO half of this crate's promise is asserted by its module docs and
//!   would need a source scan, which is a different kind of reading and a
//!   different bead.
//! * **A transitive path.** Only this manifest's direct edges are read, and
//!   `Cargo.lock` is not read at all.
//! * **A `[patch]` table or a `.cargo/config.toml` redirect**, either of
//!   which can make one package name resolve to a different crate. The
//!   architecture gate declares the same hole in the same words.
//! * **A fourth dependency table** in a future cargo schema, which would be
//!   invisible here and equally invisible to
//!   `crates/xtask/src/arch/graph.rs`, which names the same three.
//! * **A target the build never uses.** `[target.'cfg(windows)'.dependencies]`
//!   counts as an edge here whatever the host is. That is deliberate: the
//!   rule is about what the manifest DECLARES, and a crate that is
//!   xi-agnostic only on Linux is not xi-agnostic.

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

/// Everything this crate may name, and in which table, and why each one.
///
/// A name missing from here fails the build, so adding an edge means
/// writing the sentence in the same commit. The TABLE is half of the
/// entry, which is the asymmetry bd:xi-2xli exists to restore: arguing
/// for a test helper must not also argue for a shipped edge.
///
/// * `nix-flake-output`, SHIPPED - `[BB-004]` requires the buildable set to
///   come from the workspace's single source of truth for output categories,
///   and forbids the build path re-deriving which categories are buildable.
///   Task 5.1 extracted that taxonomy out of `xi-core` for exactly this edge,
///   on the stated ground that "a generator cannot depend on `xi-core`
///   without pulling in the world". It is a workspace member and it is
///   deliberately not spelled `xi-*`, which is the whole reason the
///   extraction happened.
/// * `serde_json`, SHIPPED - the input is `nix flake show --json`.
///   `step_eval_all_systems` (`crates/xi-flake/src/ci.rs:205`) already parses
///   it into a `serde_json::Value` and drops the value; task 2.2 asks for
///   that value to be CONSUMED rather than for a second evaluation, so the
///   tree arrives here as the type it has already been parsed into. Taking
///   `&str` and parsing again would be a second parse of one document, and
///   taking a bespoke struct would make the caller convert.
///
/// Nothing is argued for in `[dev-dependencies]`, and that table's
/// emptiness is a claim rather than an absence: the whole crate is a
/// function from a committed JSON tree and a request to an argv, so its
/// scenarios need no temporary directory, no process and no fixture
/// flake. The moment an entry appears there, something in this crate
/// started touching the world.
const ALLOWED: &[(&str, Table)] = &[
  ("nix-flake-output", Table::Normal),
  ("serde_json", Table::Normal),
];

/// Crates this one may not name whatever [`ALLOWED`] says, beyond the
/// `xi-*` prefix, each with what the edge would cost.
///
/// The prefix catches `xi-core`, `xi-flake` and `xi-view`. It is blind
/// to four members, so the ones that matter are named here, and the
/// first of them is not optional: task 5.4 says this crate "must NOT
/// depend on `flake-mirror`", and `flake-mirror` is not spelled `xi-*`.
/// `crates/nix-facts` MEASURED a live edge on `xi`, the composition
/// root, passing its prefix rule at exit 0 while `cargo tree` printed
/// it.
const FORBIDDEN: &[(&str, &str)] = &[
  (
    "flake-mirror",
    "the sibling, refused by name in task 5.4: \"`Plan::Aggregate` is \
     data, and the composition root hands it over, so the two new \
     crates stay siblings with no edge between them\". The aggregate \
     arrives here as an opaque argv fragment, which is what keeps \
     `Plan::argv` total - no `Option`, no error - while leaving the argv \
     contract a single declaration inside `flake-mirror`. An edge here \
     would make it two.",
  ),
  (
    "xi",
    "the composition root, which is not spelled `xi-*` and is the one \
     crate that names everything. It is also the crate that translates \
     `BuildArgs` into `Request` and splices the mirror's fragment into \
     `Plan::Aggregate`, so an edge in this direction would close a loop \
     the design draws open on purpose.",
  ),
  (
    "xtask",
    "the workspace's own tooling, including the architecture gate that \
     is supposed to be checking this. A crate that names its own \
     checker is not publishable and not checkable.",
  ),
  (
    "nix-command",
    "the runner, and the edge that would end this crate's no-IO \
     promise. A plan decides what to submit; submitting it is somebody \
     else's job, and `Plan::argv` deliberately omits `argv[0]` because \
     choosing the `nix` binary is `XI_NIX_BIN` plus `PATH`, which is \
     `nix-command`'s business and not a plan's. The architecture gate \
     bans this crate outside the fact store's homes under \
     `nix-command-outside-facts`, and this crate is not in that class's \
     scope, so this list is what holds it.",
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

/// Scenario: every dependency is one that was argued for.
///
/// GIVEN [`ALLOWED`], which carries a prose reason per entry and the
/// table that reason argues for
/// WHEN the manifest's dependency tables are read, in every spelling
/// TOML allows
/// AND a declared name is not in [`ALLOWED`] for the table it is in
/// THEN the build fails, naming the dependency and the table
///
/// Stated as an allow-list rather than a ban-list on purpose. A ban-list
/// is a guess at what the next person will reach for and is out of date
/// the moment they reach for something else; this one is wrong only in
/// the direction of refusing a new edge until somebody writes down why
/// it exists.
#[test]
fn the_planner_declares_only_the_dependencies_it_argued_for() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN its dependency tables are read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN each one was argued for, in the table it is declared in
  let unargued = unargued_edges(&declared);
  assert!(
    unargued.is_empty(),
    "{} edge(s) this crate did not argue for: {}\n\nAdd the name to \
     `ALLOWED` WITH THE TABLE it belongs in, and the sentence that \
     argues for it, in this commit, or drop the edge. This crate \
     promises no IO, and a crate that can start a process or open a \
     socket cannot keep that promise - so the sentence has to say why \
     the new name does not.\n\nIf an entry says a name is argued for \
     in another table, that is the rule working: this manifest's \
     `[dev-dependencies]` is empty on purpose, because a plan is a \
     function from a committed JSON tree to an argv and its scenarios \
     need nothing from the world.",
    unargued.len(),
    unargued.join("; ")
  );
}

/// Scenario: the planner cannot name a consumer.
///
/// GIVEN `design.md`: "All three are `publish = true` and name no
/// `xi-*` consumer"
/// WHEN any `xi-*` crate, or any name in [`FORBIDDEN`], is added to any
/// dependency table
/// THEN this test fails the build, naming it
/// AND the failure is not a lint, so no attribute allows it
///
/// NOT subsumed by the scenario above, which is the only reason it is
/// worth a second test. The allow-list is satisfiable by editing the
/// allow-list: a reader who needs one `xi-core` type adds the name to
/// [`ALLOWED`], writes a plausible sentence, and the catch-all agrees
/// with them. The prefix rule has no list to edit, so the only way to
/// satisfy it is to not have the edge. That asymmetry is deliberate: of
/// the two halves, this is the one `design.md` states as a property of
/// all three crates, so it is the one that must not be negotiable in
/// code either.
#[test]
fn the_planner_names_no_xi_crate_in_any_dependency_table() {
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
     `xi_view` and was the single method that stopped the taxonomy's \
     extraction compiling: a thing that needs BOTH sides belongs to \
     whoever depends on both, which is the composition root. Move the \
     type down into a crate that may be named, or define the subset of \
     it this crate actually uses - translating \
     `xi_flake::args::BuildArgs` into `Request` is the composition \
     root's job, and it is the reason `Request` is declared here.",
    forbidden.len(),
    forbidden
  );
}

/// Scenario: the argued-for set records which table argued for a name.
///
/// GIVEN that both of this crate's entries are argued for in
/// `[dependencies]`, and that its `[dev-dependencies]` table is empty on
/// purpose
/// WHEN a fixture declares one of them as a test-only edge instead
/// THEN the catch-all refuses it, and says where it WAS argued for
///
/// The deliverable of bd:xi-2xli. Here the pairing is what makes the
/// empty `[dev-dependencies]` table enforceable: with a flat list of
/// names, a test helper could be added under any name already argued
/// for as a shipped edge and nothing would notice. It also fires in the
/// direction this crate will meet first - a fixture test reaching for
/// `serde_json` as a dev edge is the same name in the wrong table, and
/// the message has to say so rather than reading as "undeclared".
#[test]
fn the_argued_for_set_records_which_table_argued_for_a_name() {
  // GIVEN a shipped entry, declared as a test-only one
  let dev = "[dev-dependencies]\nserde_json = \"1\"\n";

  // WHEN the catch-all reads it
  let unargued = unargued_edges(&declared_dependencies(dev, ""));

  // THEN it is refused, and the message says where it was argued for
  assert_eq!(
    unargued.len(),
    1,
    "`serde_json` in `[dev-dependencies]` is not refused, so this \
     manifest's empty test-only table is a habit rather than a rule: \
     {unargued:?}"
  );
  assert!(
    unargued[0].contains("[dependencies]"),
    "the refusal does not say which table argued for the name, which is \
     the half that tells a reader whether they moved an entry or added \
     one: {unargued:?}"
  );

  // AND the same name in the table it WAS argued for is accepted, so
  // that the assertion above is about the pairing and not about the
  // rule refusing everything.
  let shipped = "[dependencies]\nserde_json = \"1\"\n";
  assert!(
    unargued_edges(&declared_dependencies(shipped, "")).is_empty(),
    "`serde_json` in the table it is argued for is refused too, so this \
     rule refuses everything and proves nothing"
  );
}

/// Scenario: the argued-for set holds no permission this manifest does
/// not use.
///
/// GIVEN that an [`ALLOWED`] entry is a claim about a dependency this
/// crate needs
/// WHEN the manifest is read
/// THEN every entry is actually declared, in the table it argues for
///
/// The one rule here that reads the list in the other direction.
/// `crates/nix-facts` records what its absence cost: four entries
/// "warmed" for types that had not landed, one of which was still unused
/// when they did and was deleted a bead later (bd:xi-yrrm). An entry
/// kept warm for an edge that never arrived is a permission nobody
/// reviewed.
///
/// It is also this file's NON-VACUITY anchor, and that is the more
/// important of its two jobs. Every other rule here passes over an empty
/// answer, which is the shape every measured bypass of these guards had:
/// a reader that answered "nothing here" and a rule that read the answer
/// as a pass. This one cannot pass over an empty answer, because two
/// names have to be found in the file the reader opened.
#[test]
fn the_argued_for_set_holds_no_permission_this_manifest_does_not_use() {
  // GIVEN this crate's manifest
  let manifest = manifest();

  // WHEN it is read
  let declared = declared_dependencies(&manifest, &root_manifest());

  // THEN every argued-for pair is declared
  let stale: Vec<String> = ALLOWED
    .iter()
    .filter(|(name, table)| {
      !declared
        .get(*name)
        .is_some_and(|tables| tables.contains(table))
    })
    .map(|(name, table)| format!("`{name}` in {}", table.header()))
    .collect();
  assert!(
    stale.is_empty(),
    "`ALLOWED` argues for {}, which this manifest does not declare: \
     {}\n\nEither the edge was dropped and the sentence should go with \
     it, or the reader is not reading this manifest - and if it is the \
     second, every other scenario in this file is green over nothing. \
     Declared: {declared:?}",
    stale.len(),
    stale.join("; ")
  );
}

/// Scenario: a forbidden consumer is refused however it is spelled.
///
/// GIVEN that the refusal rule passes over a manifest declaring two
/// innocent names, so it refuses nothing and could refuse nothing
/// WHEN each forbidden name is written into a fixture manifest
/// THEN [`forbidden_crates`] names it
///
/// The non-vacuity proof for the rule that matters most. "Green" is
/// exactly the answer every measured bypass of these guards returned,
/// and the only way to know a refusal rule fires is to make it fire.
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

  // AND the prefix half, which needs no list and catches the two names
  // this crate would most plausibly reach for: the request type and the
  // crate that fetches the tree.
  for name in ["xi-core", "xi-flake"] {
    let prefixed = format!("[dependencies]\n{name}.workspace = true\n");
    assert_eq!(
      forbidden_crates(&declared_dependencies(&prefixed, "")),
      vec![name.to_owned()],
      "the `xi-*` prefix rule does not fire on `{name}`, so the only \
       thing refusing that edge is a list somebody can add a line to"
    );
  }

  // AND a name that is neither is NOT refused by this rule, so that a
  // green run above is evidence about the names and not about the
  // function answering yes to everything.
  let innocent = "[dependencies]\nnix-flake-output.workspace = true\n";
  assert!(
    forbidden_crates(&declared_dependencies(innocent, "")).is_empty(),
    "this crate's own argued-for taxonomy edge is refused by the \
     consumer rule, which means that rule answers yes to everything and \
     the scenarios above prove nothing"
  );
}

/// Scenario: the planner is publishable on its own.
///
/// GIVEN `design.md`: "All three are `publish = true`"
/// WHEN this crate's `[package]` table is read
/// THEN `publish` is written as `true`
/// AND the version is this crate's own literal, not the workspace's
///
/// Publishability is half of what makes the inversion mean anything.
/// "It names no xi crate" is a claim about the dependency tables; "it
/// could be published alone" is the claim that makes the first one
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
fn the_planner_is_publishable_on_its_own() {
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
