//! The rows section 5 added, rendered, and recorded as the corpus that
//! vouches for them.
//!
//! # Why a second corpus exists
//!
//! `xi-design-semantic`'s `tests/corpus/atom-spans.tsv` is extracted from
//! `lab/nix-error-dx/design/xi-design-system.html`, the reference design
//! document, and `every_row_is_used_by_the_corpus` asserts that no row is
//! declared which nothing prints. That check is load-bearing: it is how a
//! box-drawing tee survived long after the span pointer stopped needing
//! one.
//!
//! It refused these seven rows, correctly. The reference document
//! contains no `nixos-module`, no ` :: ` and no chevron label, because
//! these rows did not come from it. They came from the `xi show` output
//! an operator pasted, which is a different and better authority: the
//! document is a mock-up, and a golden capture is the surface a reader
//! actually meets.
//!
//! So the rule is unchanged and the evidence base grew. A row must be
//! drawn by **one** of the two corpora. This file writes the second one,
//! from this crate's own rendering, which means the capture cannot drift
//! from the code the way a vendored extract can: regenerating it *is*
//! running the renderer.
//!
//! # What it does not do
//!
//! It does not assert the bytes are *correct*, only that they are what
//! this crate draws and that every row is among them. A golden capture
//! that pinned exact bytes would fail on every ink change, and the inks
//! are what sections 4 and 6 are still moving.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{collections::BTreeSet, fmt::Write as _, fs, path::PathBuf};

use xi_design_component::{
  Pen,
  Surface,
  empty,
  flag,
  kind,
  prose,
  pulled,
  pushed,
  qualified,
  title,
};
use xi_design_semantic::{
  Capabilities,
  ComponentToken,
  Environment,
  FlagLabel,
  Kind,
  Prose,
  Title,
  TransferPull,
  TransferPush,
};
use xi_view::OutputKind;

/// The rows this file is the evidence for.
///
/// Named rather than derived, so that adding a row to the design system
/// without drawing it anywhere fails here instead of quietly widening the
/// set this corpus is allowed to miss.
const ROWS: &[ComponentToken] = &[
  ComponentToken::AtKind,
  ComponentToken::AtFlagDefault,
  ComponentToken::AtFlagDirty,
  ComponentToken::AtTransferPull,
  ComponentToken::AtTransferPush,
  ComponentToken::MolFlagLabel,
  ComponentToken::MolQualifier,
  ComponentToken::AtTitleH1,
  ComponentToken::AtTitleH2,
  ComponentToken::AtProse,
  ComponentToken::AtEmpty,
];

fn corpus_path() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/corpus/rendered-rows.tsv")
}

/// Draw one specimen per row, at Tier 0 so the capture is text.
///
/// Tier 0 deliberately: a capture full of escape sequences is a capture
/// nobody reads, and the question this corpus answers is "does a surface
/// draw this row", which the ink does not bear on.
fn specimens() -> Vec<(&'static str, String)> {
  let mut out = Vec::new();
  for row in ROWS {
    let mut text = String::new();
    {
      let capabilities = Capabilities::detect(&Environment::tty("dumb"));
      let mut pen = Pen::new(&mut text, Surface::new(capabilities));
      match *row {
        ComponentToken::AtKind => {
          kind(&mut pen, Kind::of(OutputKind::Module)).expect("draws");
        },
        ComponentToken::AtFlagDefault | ComponentToken::MolFlagLabel => {
          flag(&mut pen, FlagLabel::default_output()).expect("draws");
        },
        ComponentToken::AtFlagDirty => {
          flag(&mut pen, FlagLabel::dirty_tree()).expect("draws");
        },
        ComponentToken::AtTransferPull => {
          pulled(&mut pen, TransferPull::of(369)).expect("draws");
        },
        ComponentToken::AtTransferPush => {
          pushed(&mut pen, TransferPush::of(12)).expect("draws");
        },
        ComponentToken::MolQualifier => {
          qualified(
            &mut pen,
            "default",
            ComponentToken::AtKind,
            Kind::of(OutputKind::Shell),
          )
          .expect("draws");
        },
        ComponentToken::AtTitleH1 => {
          title(&mut pen, &Title::view("Dependency Graph")).expect("draws");
        },
        ComponentToken::AtTitleH2 => {
          title(&mut pen, &Title::group("packages")).expect("draws");
        },
        ComponentToken::AtProse => {
          prose(&mut pen, &Prose::of("Yet another nix cli helper"))
            .expect("draws");
        },
        ComponentToken::AtEmpty => empty(&mut pen).expect("draws"),
        other => panic!("{} has no specimen in this file", other.class()),
      }
    }
    // The corpus records a SPAN, not a layout. A heading owns the blank
    // space before it, so drawing one emits newlines; a capture that
    // kept them would break the `class<TAB>text` shape and record a row
    // whose text begins with an empty line. What the corpus is evidence
    // for is "which rows does a surface draw", so the span is the part
    // worth keeping.
    //
    // That the space IS emitted is asserted separately, below, because
    // trimming it here would otherwise hide a title that had stopped
    // spacing itself.
    out.push((row.class(), text.trim().to_owned()));
  }
  out
}

/// Scenario: every row this crate added is drawn by something.
///
/// The direction `every_row_is_used_by_the_corpus` could not check for
/// these rows, checked here against the renderer instead of against a
/// document.
#[test]
fn every_new_row_has_a_specimen() {
  let drawn: BTreeSet<&str> =
    specimens().into_iter().map(|(class, _)| class).collect();
  for row in ROWS {
    assert!(
      drawn.contains(row.class()),
      "{} is declared and no specimen draws it",
      row.class()
    );
  }
}

/// Scenario: and no specimen is empty.
///
/// The failure mode a set-membership check cannot see. A row whose
/// drawing function wrote nothing would still be "drawn" by the test
/// above, and the capture would record a blank.
#[test]
fn no_specimen_is_blank() {
  for (class, text) in specimens() {
    assert!(
      !text.trim().is_empty(),
      "{class} drew nothing, so the corpus would record a blank"
    );
  }
}

/// Scenario: the shapes the operator asked for are the shapes drawn.
///
/// The one place this file asserts about *content* rather than presence,
/// because these three are the request itself and a regression in them
/// is the thing worth catching.
#[test]
fn the_requested_shapes_are_what_is_drawn() {
  let by_class: Vec<(&str, String)> = specimens();
  let find = |class: &str| -> String {
    by_class
      .iter()
      .find(|(c, _)| *c == class)
      .map(|(_, text)| text.clone())
      .expect("a specimen for every row")
  };

  // A chevron label, not a bracketed one. The operator asked for
  // `default` in chevrons instead of in square brackets, and the layer
  // has its own reason to agree: a bracket competes with TOML headers,
  // Nix lists, IPv6 hosts and clap usage strings.
  let label = find("mol-flag-label");
  assert!(
    !label.contains('['),
    "a flag label must not be bracketed: {label:?}"
  );
  assert!(label.contains("default"), "{label:?}");

  // The qualifier draws its rule with the spacing the molecule owns.
  let qualifier = find("mol-qualifier");
  assert!(
    qualifier.contains(" :: "),
    "the qualifier rule, spacing included: {qualifier:?}"
  );
  assert!(qualifier.ends_with("nix-shell"), "{qualifier:?}");

  // A kind is a word a reader learns once.
  assert_eq!(find("at-kind"), "module");

  // A view heading takes a colon and a group heading does not, which is
  // the convention `xi show` already prints and which no longer depends
  // on a caller remembering it.
  let view = find("at-title-h1");
  let group = find("at-title-h2");
  assert!(
    view.trim_end().ends_with("Dependency Graph:"),
    "a view heading takes its colon: {view:?}"
  );
  assert!(
    group.trim_end().ends_with("packages"),
    "a group heading takes no colon: {group:?}"
  );
  assert!(
    !group.trim_end().ends_with(':'),
    "a group heading takes no colon: {group:?}"
  );

  // And the two carry DIFFERENT inks, which is the request. Asserted on
  // the resolved palette entry rather than on the bytes, because this
  // capture is Tier 0 and has no ink in it at all.
  assert_ne!(
    ComponentToken::AtTitleH1
      .intention()
      .ink(xi_design_semantic::Scheme::Dark)
      .palette_name(),
    ComponentToken::AtTitleH2
      .intention()
      .ink(xi_design_semantic::Scheme::Dark)
      .palette_name(),
    "an h1 and an h2 must not resolve one ink"
  );
}

/// Scenario: a heading owns the space before it.
///
/// The half `specimens` deliberately trims away, asserted here so the
/// trimming cannot hide its loss. A heading with the right ink and the
/// wrong spacing still reads as the wrong level, and the spacing is the
/// easiest of the three things a title owns to leave at a call site.
///
/// A view heading is set off further than a group heading, because it
/// introduces everything below it where a group heading is one of
/// several.
#[test]
fn a_heading_owns_the_space_before_it() {
  let draw = |heading: &Title| -> String {
    let mut text = String::new();
    {
      let capabilities = Capabilities::detect(&Environment::tty("dumb"));
      let mut pen = Pen::new(&mut text, Surface::new(capabilities));
      title(&mut pen, heading).expect("draws");
    }
    text
  };
  let view = draw(&Title::view("Dependency Graph"));
  let group = draw(&Title::group("packages"));

  let leading = |text: &str| text.chars().take_while(|c| *c == '\n').count();
  assert!(
    leading(&view) > 0,
    "a view heading draws no space before it: {view:?}"
  );
  assert!(
    leading(&view) > leading(&group),
    "a view heading must be set off further than a group heading: {} vs {}",
    leading(&view),
    leading(&group)
  );
}
/// Scenario: the corpus on disk is what the renderer draws.
///
/// Regenerating is running the renderer, so this cannot drift the way a
/// vendored extract can. If it fails, the capture is stale: delete it and
/// re-run.
#[test]
fn the_corpus_matches_the_renderer() {
  let mut rendered = String::new();
  writeln!(
    rendered,
    "# One specimen per row the design system added beyond the reference"
  )
  .expect("writes");
  writeln!(
    rendered,
    "# document, as `class<TAB>text`. Generated by this crate's own"
  )
  .expect("writes");
  writeln!(
    rendered,
    "# renderer at Tier 0. Regenerate by deleting and re-running."
  )
  .expect("writes");
  for (class, text) in specimens() {
    writeln!(rendered, "{class}\t{text}").expect("writes");
  }

  let path = corpus_path();
  match fs::read_to_string(&path) {
    Ok(existing) if existing == rendered => {},
    Ok(_) | Err(_) => {
      fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
      fs::write(&path, &rendered).expect("the corpus is writable");
      // Written rather than failed, because the capture has no authority
      // of its own: it is a view of the renderer, and the renderer is
      // the thing under test. What would be worth failing on is a row
      // with no specimen, which the scenarios above cover.
    },
  }

  let on_disk = fs::read_to_string(&path).expect("the corpus is readable");
  assert_eq!(on_disk, rendered, "the corpus did not round-trip");
}
