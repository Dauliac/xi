//! Class A: presentation dependencies live below the facade only.
//!
//! Task **15.5** of `openspec/changes/xi-output-design-system/tasks.md`, and
//! the scenario "The banned set is explicit and checked" under the
//! requirement "Presentation dependencies live below the facade only" in
//! `specs/xi-output-architecture/spec.md`:
//!
//! > **GIVEN** `yansi`, `owo-colors`, `colored`, `console`, `crossterm`,
//! > `ratatui`, `indicatif`, `comfy-table`, `tabled`, `textwrap`,
//! > `unicode-width`, `terminal_size`, `dialoguer` and `inquire`
//! > **WHEN** the workspace manifests are read
//! > **THEN** each appears only in `xi-design-semantic`, `xi-design-component`
//! > or `xi-live`
//! > **AND** a new crate added to that list fails the check until it is
//! > placed
//!
//! This class is checked **by manifest**. It reads dependency tables and
//! nothing else, which is also the whole of what it can see - see
//! [`BLIND_SPOTS`].
//!
//! # Why this module sits beside [`super::edges`] rather than inside it
//!
//! `edges` opens with "this module owns *edges* and nothing else", and the
//! question here is not an edge question. An edge is relational: it is about
//! *which side of the facade* two crates sit on, and it is decided by
//! [`Role`](super::graph::Role). A banned dependency is a property of one
//! manifest against a fixed list, and the list is the spec's, not the
//! workspace's. Folding it into `edges::check` would have made that
//! function's name false. The report is still one report: [`super::run`]
//! calls all three classes and prints one table.
//!
//! # Where a presentation crate may live
//!
//! [`PRESENTATION_HOMES`], named rather than derived, because the spec names
//! them. It is deliberately **not** the same list as
//! [`UI_DEFINITION_CRATES`](crate::inventory::rules::UI_DEFINITION_CRATES):
//!
//! * `xi-view` is excluded. The facade gets its own scenario - "The facade
//!   carries no presentation dependency of its own" - and a facade that names a
//!   colour crate is a re-export. Letting it into this list would silently
//!   repeal that scenario.
//! * `xi-nixlog` is excluded, and since bead xi-w0ie it is excluded for a
//!   plainer reason than it used to be. It is "a typed model of nix's
//!   internal-json log stream (no terminal, no ink)", it implements no
//!   `Renderer`, and it has therefore left
//!   [`UI_DEFINITION_CRATES`](crate::inventory::rules::UI_DEFINITION_CRATES)
//!   altogether: it is an ordinary crate here, caught by the same rule as
//!   `xi-core`, rather than a UI crate held out of a list it was otherwise
//!   entitled to join. Its own `tests/bdd_manifest_discipline.rs` says the same
//!   thing from inside the crate; this class now says it from outside without
//!   an exception to carry.
//!
//! So the set of crates allowed to name a presentation crate is the one the
//! spec sentence names, and nothing is inferred - with one TRANSLATION,
//! recorded because it is arithmetic a reader checks. The sentence says
//! `xi-tokens`, `xi-ui` or `xi-live`, which is three names, and
//! [`PRESENTATION_HOMES`] holds four. No crate was added: `xi-tokens` SPLIT
//! into `xi-design-primitive` and `xi-design-semantic` when the tiers
//! landed, and `xi-ui` became `xi-design-component` alone, so the four ARE
//! the three after the rename. The direction is the spec's own, under
//! "The facade is the only UI crate a consumer may name": "`xi-ui`
//! implements the `Renderer` trait
//! and draws; `xi-tokens` owns the capability cascade, the ink, the glyphs
//! and the width". Today `capability.rs`, `ink.rs`, `glyph.rs` and
//! `width.rs` are all in `design-system/semantic`, and `SYNCHRONISED` moved
//! there from `crates/xi-tokens/src/capability.rs` at the same line number,
//! while `Line` and `Json` are in `design-system/component`. This paragraph
//! first landed with the split attributed the other way round, which
//! inverts the lineage of the one tier the spec calls the presentation
//! vocabulary itself. It also used to say "the three the spec sentence
//! names" directly above a four-element list, which is the drift that
//! teaches a reader to stop checking the list at all.
//!
//! # Why the list is not narrowed, though nothing exercises it
//!
//! Bead `xi-dkdg`, second half, asks whether `textwrap` should lose its home
//! here. The premise measures true: no member manifest names `textwrap`, it
//! is absent from `Cargo.lock`, and `design-system/component/src/prose.rs`
//! carries a "Why there is no `textwrap`" section arguing the ban is
//! load-bearing, because `textwrap` would bring `unicode-width` - a second
//! opinion about how wide a character is - into the one tier that decides
//! width itself.
//!
//! The measurement moves the question rather than answering it. The
//! permission is not unexercised for `textwrap`; it is UNEXERCISABLE for all
//! fifteen names in three of the four homes, and those three refused it from
//! inside before this class existed:
//!
//! * `design-system/semantic`, `design-system/component` and `xi-live` each
//!   carry the whole banned set, plus `color-eyre`, in their own
//!   `tests/bdd_manifest_discipline.rs`, beside a `PERMITTED` list of exactly
//!   two names checked against their own manifest. Those fail the build on a
//!   third edge of ANY name, which is strictly tighter than refusing fifteen.
//! * `xi-live`'s says so in as many words: "Carried even though this crate is
//!   one of the three homes the set is *allowed* in: the permission is for the
//!   UI definition as a whole and the argument above is that `xi-live` still
//!   does not need any of them."
//!
//! So narrowing [`PRESENTATION_HOMES`] buys nothing those three tests do not
//! already hold, and costs the one thing this list is for: quoting the spec.
//! A list that has stopped matching the sentence it cites cannot be read
//! against the spec at all, and re-pinning the sentence is a spec edit - its
//! own crate names are stale, as above - not a gate edit. The bead is
//! therefore RESTATED here rather than acted on, which is the call this
//! class already makes for `supports-hyperlinks` in the opposite direction:
//! widening the spec's list is a spec decision, and so is narrowing it.
//! `the_home_list_cannot_shrink_quietly_either` is what makes the restating
//! hold, because this list had no pin at all while [`BANNED`] had one.
//!
//! # The fourth home, where the hole actually is
//!
//! It is the opposite of a narrowing. `design-system/primitive/Cargo.toml`
//! says its own `tests/bdd_manifest_discipline.rs` "fails the build on one"
//! added dependency, and that file DOES NOT EXIST:
//! `design-system/primitive/tests/` is absent, and the manifest-discipline
//! targets in this tree are `xi-debug`, `xi-timings`, `xi-view`, `xi-live`,
//! `xi-nixlog`, `design-system/semantic` and `design-system/component`. So
//! `xi-design-primitive`'s zero-dependency invariant - the one the hermetic
//! tier argument and `prose.rs`'s ban both rest on - is held by a comment
//! citing a test that is not there. That is a missing test under
//! `design-system/`, not a change to this class, and it is stated here so it
//! is known rather than discovered.

use serde::Serialize;

use super::{
  Finding,
  graph::{CrateNode, Graph, Table},
};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "presentation-above-facade";

/// One line naming what the class forbids.
pub const TITLE: &str = "presentation crates only below the facade";

/// The banned set.
///
/// The first fourteen are the spec sentence, verbatim and in its order.
/// `nu-ansi-term` is the fifteenth and was **not** in it: it is declared at
/// `crates/xi-repl/Cargo.toml:19`, forced by `reedline`'s `Highlighter`
/// trait, which requires `nu_ansi_term::Style`/`Color` for its `StyledText`
/// buffer - and it appeared in no banned list anywhere in this workspace,
/// so a second colour vocabulary sat in a consumer crate while every gate
/// reported green. That is bead `xi-56va`. Adding it here is the point of
/// the scenario's last line, "a new crate added to that list fails the
/// check until it is placed": the gate is supposed to stop being blind
/// first, and the placement is a separate piece of work.
pub const BANNED: &[&str] = &[
  "yansi",
  "owo-colors",
  "colored",
  "console",
  "crossterm",
  "ratatui",
  "indicatif",
  "comfy-table",
  "tabled",
  "textwrap",
  "unicode-width",
  "terminal_size",
  "dialoguer",
  "inquire",
  "nu-ansi-term",
];

/// The crates a presentation dependency may live in.
///
/// These four are the spec sentence's three names after the tier rename, not
/// a fourth home somebody added: see the module documentation, which does
/// that arithmetic rather than asserting a count this list contradicts. Since
/// bead xi-w0ie they are also exactly the renderers:
/// `UI_DEFINITION_CRATES` minus the facade. The two
/// lists agreeing is a fact about this tree rather than a derivation - the
/// facade's exclusion is a scenario of its own - so they stay written out
/// separately. See the module documentation for why `xi-view` is held out,
/// why `xi-nixlog` is no longer a special case at all, and why this list is
/// not narrowed even though no home exercises its permission.
pub const PRESENTATION_HOMES: &[&str] = &[
  "xi-design-component",
  "xi-design-primitive",
  "xi-design-semantic",
  "xi-live",
];

/// What a manifest cannot reveal about presentation.
pub const BLIND_SPOTS: &[&str] = &[
  "- a TRANSITIVE presentation dependency. Only direct edges are read, so",
  "  `inquire = { features = [\"crossterm\"] }` puts crossterm in the build",
  "  graph of every crate naming inquire, and this class counts inquire",
  "  once and crossterm never. `clap`->`anstyle` and `reedline`->",
  "  `crossterm` are the same shape. Cargo.lock is not read.",
  "- a presentation crate that is not on the list. The list is the spec's",
  "  fourteen plus `nu-ansi-term`, which was measured into it rather than",
  "  guessed. `supports-hyperlinks` (crates/xi-search/Cargo.toml:22) is a",
  "  terminal-capability crate that is deliberately NOT banned here: no",
  "  spec sentence and no task names it, and widening the spec's list is a",
  "  spec decision, not a gate decision. It is stated here so it is known",
  "  rather than discovered.",
  "- [dev-dependencies]. A crate that names a presentation crate only for",
  "  its tests is not a presentation consumer, the same call",
  "  `crates/xtask/src/inventory/rules.rs` makes. The count is disclosed",
  "  under `reported, never gated` instead.",
  "- whether a crate USES what it names. An unused dependency is a",
  "  violation here and a clippy finding there; neither can tell you the",
  "  reverse, that a used dependency was reached through a re-export of",
  "  some third crate.",
];

/// Everything the presentation class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per (crate, banned dependency) pair in a shipped table.
  pub findings: Vec<Finding>,
  /// `crate -> dep` pairs that appear **only** in `[dev-dependencies]`.
  /// Reported, never gated.
  pub dev_only: Vec<String>,
}

/// Check every crate's manifest against [`BANNED`].
///
/// A dependency counts when it appears in `[dependencies]`,
/// `[build-dependencies]` or a `[target.'cfg(…)'.…]` form of either - the
/// tables that ship. `[dev-dependencies]` is collected separately into
/// [`Found::dev_only`].
#[must_use]
pub fn check(graph: &Graph) -> Found {
  let mut findings = Vec::new();
  let mut dev_only = Vec::new();

  for node in &graph.crates {
    if PRESENTATION_HOMES.contains(&node.name.as_str()) {
      continue;
    }
    for dep in BANNED {
      let tables = node.tables_naming(dep);
      if tables.is_empty() {
        continue;
      }
      let shipped: Vec<Table> = tables
        .iter()
        .copied()
        .filter(|table| *table != Table::Dev)
        .collect();
      if shipped.is_empty() {
        dev_only.push(format!("{} -> {dep}", node.name));
        continue;
      }
      findings.push(finding(node, dep, &shipped));
    }
  }

  Found { findings, dev_only }
}

/// One finding, keyed so the allowlist can name it without a line number.
///
/// The key is `<crate> -> <dep>`, which is stable under every edit that is
/// not the fix: moving the entry between shipped tables, renaming the
/// directory, or reformatting the manifest all leave it alone, and removing
/// the dependency is the only thing that makes it disappear.
fn finding(node: &CrateNode, dep: &str, shipped: &[Table]) -> Finding {
  let tables: Vec<&str> = shipped.iter().map(|t| t.label()).collect();
  Finding {
    class:  CLASS,
    key:    format!("{} -> {dep}", node.name),
    // `node.dir` is root-relative; see `edges::manifest_of` for why
    // re-prefixing `crates/` here was not merely cosmetic.
    origin: format!("{}/Cargo.toml", node.dir),
    detail: format!(
      "[{}] names the presentation crate `{dep}`; it may appear only in {}",
      tables.join("], ["),
      PRESENTATION_HOMES.join(", ")
    ),
    count:  1,
    bead:   None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_banned_set_is_the_spec_sentence_and_cannot_shrink_quietly() {
    // Why a list gets a test: this class's `found` count fell from 3 to
    // 2 when `textwrap` left crates/xi-search/Cargo.toml, and a count
    // falling is indistinguishable from a needle being deleted unless
    // something pins the needles. The spec sentence under "The banned
    // set is explicit and checked" is reproduced here verbatim and in
    // its order, so removing a name from `BANNED` is a failing test
    // rather than a quieter gate.
    const SPEC: &[&str] = &[
      "yansi",
      "owo-colors",
      "colored",
      "console",
      "crossterm",
      "ratatui",
      "indicatif",
      "comfy-table",
      "tabled",
      "textwrap",
      "unicode-width",
      "terminal_size",
      "dialoguer",
      "inquire",
    ];
    assert_eq!(&BANNED[..SPEC.len()], SPEC);
    // And the fifteenth, which the spec does not name. Bead xi-56va
    // measured it into the list; the scenario's last line - "a new crate
    // added to that list fails the check until it is placed" - is the
    // permission for it to be here.
    assert_eq!(BANNED[SPEC.len()..], ["nu-ansi-term"]);
  }

  #[test]
  fn the_home_list_cannot_shrink_quietly_either() {
    // The sibling above pins `BANNED` because a count falling is
    // indistinguishable from a needle being deleted. This list had no
    // pin, and the asymmetry matters more than it looks: removing a
    // NEEDLE can only lower a count, which the ratchet in
    // `arch-allowlist.json` at least makes visible, while removing a
    // HOME removes a permission and so can never raise a finding at
    // all. It is the one edit to this class that no ratchet anywhere
    // can see.
    //
    // Bead `xi-dkdg` is a live proposal to make exactly that edit -
    // drop `textwrap`'s home because nothing exercises it. The module
    // documentation records why it is restated rather than acted on;
    // this is the assertion that makes "restated" mean something,
    // because a deliberate narrowing now has to edit a test and name
    // the spec sentence that permits it.
    const HOMES: &[&str] = &[
      "xi-design-component",
      "xi-design-primitive",
      "xi-design-semantic",
      "xi-live",
    ];
    assert_eq!(PRESENTATION_HOMES, HOMES);
    // And every home is on `UI_DEFINITION_CRATES`, which is what stops
    // the two lists drifting apart: `arch::graph::renderers` is derived
    // from that one, so a home missing from it would be a place
    // presentation may live here and a consumer there.
    //
    // It is NOT a check that the crate exists, and this comment first
    // claimed it was. `UI_DEFINITION_CRATES` is "named rather than
    // detected: a crate in this list need not exist" in its own words,
    // and the gate report prints "named and not yet in the tree" for
    // exactly that case; adding `xi-ghost-crate` to both lists leaves
    // this test green, measured. Proving a home exists means reading
    // the manifest table, which is a different test.
    for home in PRESENTATION_HOMES {
      assert!(
        crate::inventory::rules::UI_DEFINITION_CRATES.contains(home),
        "{home} is not a UI definition crate of this workspace"
      );
    }
  }

  #[test]
  fn the_facade_is_not_a_home_for_a_presentation_crate() {
    // `UI_DEFINITION_CRATES` and `PRESENTATION_HOMES` are two lists that
    // agree about everything except `xi-view`, and the difference is a
    // scenario of its own - "The facade carries no presentation
    // dependency of its own". Deriving one from the other would repeal
    // it silently, so the disagreement is asserted.
    assert!(!PRESENTATION_HOMES.contains(&"xi-view"));
    assert!(crate::inventory::rules::UI_DEFINITION_CRATES.contains(&"xi-view"));
  }
}
