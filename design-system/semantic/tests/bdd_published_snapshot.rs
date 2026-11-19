//! Bead `xi-1jrz`: the palette has two copies, and this is the thing that
//! compares them.
//!
//! `crates/xi-repl/src/theme.rs` holds a verbatim duplicate of this
//! layer's resolution table. It is not laziness: `reedline`'s
//! `Highlighter` hands back a `StyledText` built from
//! `nu_ansi_term::Style`, so the repl needs the channel triple as a value
//! it can construct, and `xi-repl` is a *consumer*, which
//! `crates/xtask/src/arch/edges.rs` forbids from naming any of the three
//! design-system crates in any dependency table, `[dev-dependencies]`
//! included. The copy is the only shape that edge rule leaves.
//!
//! What was missing was the comparison. `xi-repl` joins its table
//! against three vendored `.tsv` snapshots and its own documentation
//! says the limit out loud: "a snapshot cannot notice the day
//! `xi-design-semantic` changes". Nothing noticed, so both copies held a
//! stale value, agreed with each other, and the suite stayed green. When
//! this file was first written the drift had already happened twice over:
//! the snapshot was missing the fifth hue entirely (no `p-violet-l`, no
//! `p-violet-d`, no `in-flight`) and still claimed `warning` resolved
//! `p-amber-d`, which this layer stopped doing when task 4.3 landed.
//!
//! # Why the check lives here and not there
//!
//! A drift detector has to see both sides. `xi-repl` cannot see this one
//! without the dependency edge the architecture exists to forbid. This
//! crate can see the other, because reading a file creates no edge in a
//! cargo graph and `cargo run -p xtask -- arch` reads manifests. So the
//! authority publishes, and the authority checks that what it published
//! is current. The consumer's own join test then does the second hop: the
//! snapshot against `theme.rs`. Repaint the palette and hop one fails;
//! regenerate and hop two fails until `theme.rs` is updated too.
//!
//! The honest limit, stated the way the corpus README states its own:
//! the chain is two tests in two crates, so running only
//! `-p xi-repl` still passes after a repaint. `just test` runs the
//! workspace, which is where the pair closes.
//!
//! # Regenerating
//!
//! ```text
//! XI_REWRITE_PUBLISHED_SNAPSHOTS=1 cargo nextest run -p xi-design-semantic
//! ```
//!
//! which rewrites the three files from this layer and then reports what
//! it changed. A rewrite is never silent and never happens by default:
//! the whole point is that the day the two disagree is a day somebody has
//! to look.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::BTreeMap,
  env,
  fs,
  path::{Path, PathBuf},
};

use xi_design_primitive::{
  AMBER_D,
  AMBER_L,
  ASH_100,
  ASH_300,
  ASH_500,
  ASH_700,
  CYAN_D,
  CYAN_L,
  GREEN_D,
  GREEN_L,
  GREY_400,
  GREY_500,
  GREY_700,
  GREY_900,
  Primitive,
  RED_D,
  RED_L,
  VIOLET_D,
  VIOLET_L,
};
use xi_design_semantic::{ComponentToken, GlyphRole, Intention, Scheme};

/// The environment variable that turns the check into a generator.
const REWRITE: &str = "XI_REWRITE_PUBLISHED_SNAPSHOTS";

/// Where the consumer keeps its copies.
///
/// Climbing out of the crate, which `xi-repl`'s own corpus test forbids
/// *for itself* and for a reason that does not apply here: that rule is
/// about `nix/crane.nix` building a member with only its own sources
/// beside it, and `crane.nix` reads `crates/` alone, so it does not build
/// this crate at all. If that changes, the guard below fails loudly
/// rather than skipping, because a check that silently does not run is
/// the exact defect this file was written about. This crate already has
/// one of those: `bdd_manifest_discipline.rs`'s facade comparison looked
/// for `../xi-view`, which stopped existing when the tier split moved
/// these three crates out of `crates/`, and it has been returning early
/// ever since.
fn corpus_dir() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("../../crates/xi-repl/tests/corpus")
}

/// Every entry the resolution table can reach, by name.
///
/// Hand-listed because `xi_design_primitive::PALETTE` is `#[cfg(test)]`
/// at its own crate, which is deliberate there (an enumerable palette
/// outside tests would be a handle on the tier this crate exists to keep
/// unreachable) and means a dependent cannot see it. The list cannot
/// silently fall behind: `every_published_entry_is_resolved` below fails
/// if any of these stops being the answer to some intention, and an entry
/// no intention resolves is by definition not in the published table.
const ENTRIES: &[Primitive] = &[
  RED_L, RED_D, AMBER_L, AMBER_D, GREEN_L, GREEN_D, CYAN_L, CYAN_D, VIOLET_L,
  VIOLET_D, GREY_900, GREY_700, GREY_500, GREY_400, ASH_100, ASH_300, ASH_500,
  ASH_700,
];

fn values() -> BTreeMap<&'static str, Primitive> {
  ENTRIES.iter().map(|entry| (entry.name, *entry)).collect()
}

/// Every palette entry some intention resolves, in the order the two
/// schemes pair them: each intention's light entry, then its dark one.
///
/// Pairing rather than declaration order, because the thing a reader
/// checks by eye is "these two are the same meaning under two schemes",
/// and a file ordered that way makes a remapped half visible on adjacent
/// lines.
fn resolved_entries() -> Vec<&'static str> {
  let mut out: Vec<&'static str> = Vec::new();
  for row in Intention::inventory() {
    for scheme in [Scheme::Light, Scheme::Dark] {
      let name = row.palette_name(scheme);
      if !out.contains(&name) {
        out.push(name);
      }
    }
  }
  out
}

/// `palette entry name -> the intention that resolves it`, which is the
/// only route from a public `ComponentToken` or `GlyphRole` back to an
/// intention's *name*: `Intention::name` is `pub(crate)`, so a checker
/// outside this crate gets the entry and has to look it up here.
fn intention_of_entry() -> BTreeMap<&'static str, &'static str> {
  let mut out = BTreeMap::new();
  for row in Intention::inventory() {
    for scheme in [Scheme::Light, Scheme::Dark] {
      out.insert(row.palette_name(scheme), row.name());
    }
  }
  out
}

/// The column headers of the three generated files.
///
/// These live outside the banner literals that precede them, and the
/// reason is a defect this very test caught on its first real outing.
/// `rustfmt` wraps a long string literal by inserting a line
/// continuation, and it does not know an escape sequence is atomic: asked
/// to wrap a banner ending `...\nname\trgb\tansi_256\tansi_16\n`, it
/// chose a break point INSIDE the `\t` and emitted a backslash followed
/// by a newline followed by `tansi_256`, so the generated header read
/// `name<TAB>rgb\` and the two remaining columns vanished into the
/// indentation. The build still compiled and the corruption was visible
/// only in generated output.
///
/// A short literal has no wrap point, so there is nothing for `rustfmt`
/// to split. Keep them short.
const PALETTE_COLUMNS: &str = "name\trgb\tansi_256\tansi_16\n";
const INTENTION_COLUMNS: &str = "name\tis_hue\trecession\tlight\tdark\n";
const ROW_COLUMNS: &str = "kind\trow\tintention\n";

fn palette_tsv() -> String {
  let values = values();
  let mut out = String::from(
    "# A vendored snapshot of `xi_design_primitive::palette`'s entries, as\n# \
     `xi-design-semantic` resolves them.\n# Columns: name, 24-bit value, \
     nearest 256-colour entry, nearest\n# 16-colour entry. Light entry then \
     dark entry, one intention at a time.\n# GENERATED. Regenerate at the \
     source with\n# `XI_REWRITE_PUBLISHED_SNAPSHOTS=1 cargo nextest run -p \
     xi-design-semantic`;\n# editing here is caught by \
     design-system/semantic/tests/bdd_published_snapshot.rs.\n",
  );
  out.push_str(PALETTE_COLUMNS);
  for name in resolved_entries() {
    let entry = values[name];
    let rgb = entry.rgb;
    out.push_str(&format!(
      "{name}\t{:02X}{:02X}{:02X}\t{}\t{}\n",
      rgb.r, rgb.g, rgb.b, entry.ansi_256, entry.ansi_16
    ));
  }
  out
}

fn intentions_tsv() -> String {
  let mut out = String::from(
    "# A vendored snapshot of \
     `xi_design_semantic::Intention::inventory()`.\n# Columns: name, is_hue, \
     recession (- for a hue), light entry, dark\n# entry.\n# GENERATED. \
     Regenerate at the source with\n# `XI_REWRITE_PUBLISHED_SNAPSHOTS=1 cargo \
     nextest run -p xi-design-semantic`;\n# editing here is caught by \
     design-system/semantic/tests/bdd_published_snapshot.rs.\n",
  );
  out.push_str(INTENTION_COLUMNS);
  for row in Intention::inventory() {
    let recession = row
      .recession()
      .map_or_else(|| "-".to_owned(), |level| level.to_string());
    out.push_str(&format!(
      "{}\t{}\t{recession}\t{}\t{}\n",
      row.name(),
      if row.is_hue() { "yes" } else { "no" },
      row.palette_name(Scheme::Light),
      row.palette_name(Scheme::Dark),
    ));
  }
  out
}

fn rows_tsv() -> String {
  let by_entry = intention_of_entry();
  let mut out = String::from(
    "# A vendored snapshot of the two tables a crate outside\n# \
     `xi-design-semantic` can reach an intention through:\n# \
     `ComponentToken::class() -> intention()` and `GlyphRole::row() ->\n# \
     intention()`.\n# Columns: kind (component|glyph), row key, intention \
     name.\n# GENERATED. Regenerate at the source with\n# \
     `XI_REWRITE_PUBLISHED_SNAPSHOTS=1 cargo nextest run -p \
     xi-design-semantic`;\n# editing here is caught by \
     design-system/semantic/tests/bdd_published_snapshot.rs.\n",
  );
  out.push_str(ROW_COLUMNS);
  let name_of = |entry: &'static str| {
    *by_entry
      .get(entry)
      .unwrap_or_else(|| panic!("{entry} is resolved by some intention"))
  };
  for token in ComponentToken::ALL {
    let entry = token.intention().ink(Scheme::Dark).palette_name();
    out.push_str(&format!(
      "component\t{}\t{}\n",
      token.class(),
      name_of(entry)
    ));
  }
  for role in GlyphRole::ALL {
    let entry = role.intention().ink(Scheme::Dark).palette_name();
    out.push_str(&format!("glyph\t{}\t{}\n", role.row(), name_of(entry)));
  }
  out
}

/// The three published files and the function that regenerates each.
fn published() -> Vec<(&'static str, String)> {
  vec![
    ("xi-design-semantic-palette.tsv", palette_tsv()),
    ("xi-design-semantic-intentions.tsv", intentions_tsv()),
    ("xi-design-semantic-rows.tsv", rows_tsv()),
  ]
}

/// The first differing line, which is what a reader needs and a whole-file
/// diff buries.
fn first_difference(want: &str, got: &str) -> String {
  for (index, (expected, actual)) in want.lines().zip(got.lines()).enumerate() {
    if expected != actual {
      return format!(
        "line {}:\n  this layer says: {expected}\n  the copy says:   {actual}",
        index + 1
      );
    }
  }
  format!(
    "the copy has {} lines and this layer publishes {}",
    got.lines().count(),
    want.lines().count()
  )
}

/// Scenario: the consumer's copy of this layer is the layer.
///
/// GIVEN the three tables `crates/xi-repl` vendors because the edge rule
/// forbids it the dependency
/// WHEN each is regenerated from this crate and compared byte for byte
/// THEN they are identical
///
/// This is the whole bead. Before it, repainting an entry here changed
/// nothing the repl could notice, and the repl's own join test compared
/// the copy against the copy. The failure message names the first
/// differing line rather than dumping both files, because the useful
/// question is always "which row moved".
#[test]
fn the_published_snapshots_are_current() {
  let dir = corpus_dir();
  assert!(
    dir.is_dir(),
    "the consumer's corpus is not at {dir:?}. If `xi-repl` moved, follow it; \
     do not let this check return early, because a drift detector that \
     silently does not run is the defect it was written against"
  );

  let rewriting = env::var_os(REWRITE).is_some();
  let mut stale: Vec<String> = Vec::new();

  for (name, want) in published() {
    let path = dir.join(name);
    let got = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("the published {name} is readable: {e}"));
    if got == want {
      continue;
    }
    if rewriting {
      fs::write(&path, &want)
        .unwrap_or_else(|e| panic!("{name} is writable: {e}"));
      stale.push(format!("rewrote {name}"));
      continue;
    }
    stale.push(format!(
      "{name} is stale. {}",
      first_difference(&want, &got)
    ));
  }

  assert!(
    stale.is_empty(),
    "the copies `xi-repl` vendors no longer match this \
     layer:\n\n{}\n\nRegenerate with `{REWRITE}=1 cargo nextest run -p \
     xi-design-semantic`, then expect `xi-repl`'s own join test to fail until \
     `crates/xi-repl/src/theme.rs` carries the new values too. That second \
     failure is the point: it is the repaint reaching the surface an operator \
     actually looks at.",
    stale.join("\n")
  );
}

/// Scenario: every entry this file can name is still reachable.
///
/// GIVEN the hand-listed palette entries, which exist because the real
/// enumeration is `#[cfg(test)]` one tier down
/// WHEN each is looked for among the entries the intentions resolve
/// THEN every one is found
///
/// The guard on the hand-list. An entry that stops being resolved is
/// either a remapping or a dead palette entry, and both are things a
/// generator must not paper over by quietly publishing one row fewer.
#[test]
fn every_published_entry_is_resolved() {
  let resolved = resolved_entries();
  for entry in ENTRIES {
    assert!(
      resolved.contains(&entry.name),
      "`{}` is in this file's list of palette entries but no intention \
       resolves it, so either it has been remapped away or the list is stale",
      entry.name
    );
  }
  assert_eq!(
    resolved.len(),
    ENTRIES.len(),
    "the intentions resolve {} entries and this file knows {}; add the new \
     one to ENTRIES",
    resolved.len(),
    ENTRIES.len()
  );
}
