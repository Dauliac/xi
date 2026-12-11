//! The `Line` half of bead xi-unv7, which shipped with no cover at all.
//!
//! # Why this file exists, and how the gap was found
//!
//! `Value::List` and the repainted `Value::Count` landed with five
//! scenarios in `crates/xi-view/tests/bdd_value_list.rs`. Every one of
//! them renders through `Plain`, because that file lives in the FACADE
//! and the facade may not name a renderer - `xi-view` depending on
//! `xi-design-component` is the edge `cargo run -p xtask -- arch` fails
//! the build on ("the facade names no renderer", currently 0 findings).
//! So those scenarios could not have covered `Line` even in principle.
//!
//! That left the whole `Line` side unasserted, and it was not noticed
//! until an adversarial verifier PROVED it by mutation rather than by
//! reading. It set `LIST_RULE` to `" MUTANT "`, flipped the `List` ink
//! in `write_value` and `write_keyval` from `AtName` to `AtEmpty`, and
//! flipped the new `Count` ink from `AtTally` to `AtEmpty` - all four at
//! once - then ran the full workspace suite. Result: `3393 passed`, the
//! same two pre-existing failures, pass count unmoved. Four deliberate
//! defects in one function and nothing in the workspace objected.
//!
//! `bdd_corpus_surfaces.rs` was cited in a doc comment as the harness
//! that caught this drift. It does not: it renders only through
//! `Line::plain()`, which carries no colour, and asserts column
//! alignment. A claim that something is "caught rather than prevented"
//! has to name a harness that can actually see it.
//!
//! # What this file pins, chosen to be exactly the mutation set
//!
//! One scenario per mutation the verifier landed, so the next person to
//! change an ink or a separator here gets a red test naming the row
//! rather than a silent repaint. This is `design-system/component` and
//! not the facade, because only this crate may name both renderers.
//!
//! The inks are asserted as the ANSI bytes a terminal receives, not as
//! token names. A token name is what the source already says; the bytes
//! are what an operator gets, and the two have disagreed in this
//! effort before - a palette repaint was silently reverted while every
//! comment, a second copy of the value and two vendored snapshots all
//! still described the fix.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Pen, Surface, write_value};
use xi_design_semantic::{Capabilities, Environment};
use xi_view::{Block, KeyVal, Renderer, Report, Value, View, ViewName};

/// The package names `xi search` reports for one nixpkgs file.
///
/// A common stem and two suffixed siblings, deliberately: a separator
/// that lost a name would still read plausibly, so the scenarios below
/// assert every name rather than a substring of the run.
const PACKAGES: &[&str] = &["firefox", "firefox-esr", "firefox-devedition"];

/// One `KeyVal` row, drawn by `Line` on a surface with colour.
///
/// `tty("xterm-256color")` rather than `"dumb"`, which is the whole
/// point of this file: the sibling harness in this directory uses
/// `"dumb"` and therefore cannot see an ink at all. Three of the four
/// mutations this file exists to catch are ink changes.
///
/// The ground is declared because every ink this file pins is a
/// RECESSION level - `at-name` and `at-tally` - and a recession level
/// has no ground-independent index: an unknown ground leaves it to the
/// reader's own foreground and emits no sequence, so the runs below
/// would be absent for a reason that is not the mutation this file
/// hunts. `dark` is what `Surface::new` answered for every surface in
/// the workspace until the ground axis landed, so the literals below
/// are unchanged; the fixture now says out loud what it was assuming.
fn inked(key: &str, value: Value) -> String {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::KeyVal(KeyVal::new().with(key, value))),
  );
  let capabilities = Capabilities::detect(&Environment {
    xi_theme: Some("dark".to_owned()),
    ..Environment::tty("xterm-256color")
  });
  Line::on(Surface::new(capabilities)).render_to_string(&view)
}

/// The same row with no capability to colour it.
fn plain_bytes(key: &str, value: Value) -> String {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::KeyVal(KeyVal::new().with(key, value))),
  );
  let capabilities = Capabilities::detect(&Environment::tty("dumb"));
  Line::on(Surface::new(capabilities)).render_to_string(&view)
}

/// Scenario: a list of names wears the name ink, not the prose ink.
///
/// GIVEN a `Value::List`, whose members are things a reader SCANS for
/// rather than sentences a reader reads
/// WHEN it is drawn on a surface that can colour
/// THEN the run is wrapped in the ink `at-name` resolves, and not the
/// recessive `at-prose` the value carried while it was still one joined
/// string
///
/// This is the mutation `AtName -> AtEmpty` in `write_value`. Before the
/// port the same bytes came through `Value::Text`, which takes
/// `at-prose`, so the visible change this port made to an operator is
/// precisely this ink - and it was the thing nothing asserted.
#[test]
fn a_list_wears_the_name_ink() {
  let drawn = inked("Packages", Value::list(PACKAGES));

  for name in PACKAGES {
    assert!(
      drawn.contains(name),
      "`{name}` left the row entirely:\n{drawn}"
    );
  }
  assert!(
    drawn.contains("\u{1b}["),
    "the surface was asked for colour and produced none, so this scenario \
     cannot see the ink it exists to pin:\n{drawn}"
  );

  let names = PACKAGES.join(", ");
  let inked_run = format!("\u{1b}[38;5;252m{names}\u{1b}[0m");
  assert!(
    drawn.contains(&inked_run),
    "the list is not wrapped in `at-name`'s ink. If `at-name` was \
     deliberately repainted, re-measure the pair it is separable from and \
     update this scenario; if the ARM changed, that is the regression this \
     file exists to catch:\n{drawn}"
  );
}

/// Scenario: the separator between two names belongs to the tier.
///
/// GIVEN that a consumer holding several names used to `.join(", ")`
/// them, which is a call site choosing a delimiter
/// WHEN the names arrive as a `Value::List`
/// THEN the component tier puts its own rule between them, spacing
/// included
///
/// This is the mutation `LIST_RULE = " MUTANT "`. The constant lives in
/// `primitives.rs` and a SECOND copy lives in
/// `crates/xi-view/src/renderers.rs` for `Plain`, which cannot reach
/// this crate. That duplicate is recorded at both sites and is NOT
/// caught by anything - including this file, which sees only `Line`.
/// Closing it means growing the cross-renderer harness beside this one.
#[test]
fn the_tier_owns_what_sits_between_two_names() {
  let drawn = plain_bytes("Packages", Value::list(PACKAGES));

  assert!(
    drawn.contains("firefox, firefox-esr"),
    "the rule between two names is not `, `:\n{drawn}"
  );
  assert!(
    !drawn.contains("firefox,firefox-esr"),
    "the spacing left the rule, which is the defect `Qualifier::RULE` \
     documents: a separator whose padding the caller decides is a separator \
     that aligns differently in two columns:\n{drawn}"
  );
}

/// Scenario: one name draws no separator at all.
///
/// GIVEN a single-element list
/// WHEN it is drawn
/// THEN no rule appears, because a rule goes BETWEEN things and there
/// is no between
///
/// Cheap, and it is the shape that catches a separator appended in a
/// loop rather than interposed - which is the defect `write_facts` had
/// and which a sibling bead fixed.
#[test]
fn a_single_name_draws_no_rule() {
  let drawn = plain_bytes("Packages", Value::list(["firefox"]));

  assert!(drawn.contains("firefox"), "the one name is gone:\n{drawn}");
  assert!(
    !drawn.contains(", "),
    "a rule was drawn beside a list of one:\n{drawn}"
  );
}

/// Scenario: a count and its noun wear the tally ink.
///
/// GIVEN a `Value::Count`, which is a quantity beside the thing it
/// counts rather than a name
/// WHEN it is drawn on a surface that can colour
/// THEN it wears `at-tally`, which RECEDES
///
/// This is the mutation `AtTally -> AtEmpty`. The arm was
/// `pen.plain(&format!("{n} {unit}"))` before this port: the same bytes
/// with no ink at all, which on a dark theme is not "no ink" but the
/// loudest the terminal has, because `plain` is the operator's own
/// foreground.
///
/// KNOWN AND NOT ASSERTED HERE: there is no pluralisation, so a
/// single-path closure prints `1 paths`. The fix is not in this crate -
/// `Value::Count.unit` is a `String` fed from a `const PATHS: &str` in
/// `crates/xi-diff`, so `Unit`'s singular/plural pair is not on the
/// path at all. Recorded rather than silently asserted as correct.
#[test]
fn a_count_wears_the_receding_tally_ink() {
  let drawn = inked("Paths", Value::Count {
    n:    536,
    unit: "paths".to_owned(),
  });

  let inked_run = "\u{1b}[38;5;245m536 paths\u{1b}[0m";
  assert!(
    drawn.contains(inked_run),
    "the count is not wrapped in `at-tally`'s ink. It used to carry no ink at \
     all, which is the defect this arm was repainted to fix, so a bare `536 \
     paths` here is a regression rather than a simplification:\n{drawn}"
  );
}

/// Scenario: an empty list draws nothing rather than an empty rule.
///
/// GIVEN a list with no members, which is what a record with no
/// packages produces
/// WHEN it is drawn
/// THEN the row carries no rule and no stray punctuation
///
/// The failure this forbids is a `join` over an empty vector that still
/// emits its delimiter, or a row that draws `Packages: ` and leaves an
/// operator wondering what was elided.
#[test]
fn an_empty_list_draws_no_rule() {
  let drawn = plain_bytes("Packages", Value::list(Vec::<String>::new()));

  assert!(
    !drawn.contains(", "),
    "an empty list drew its separator:\n{drawn}"
  );
}

/// Scenario: `write_value`'s own list arm wears the name ink too.
///
/// GIVEN that `write_value` is PUBLIC API, re-exported at
/// `design-system/component/src/lib.rs:170`, so a caller outside this
/// crate may reach it with any `Value`
/// WHEN a `Value::List` is drawn through it directly
/// THEN it wears the same `at-name` ink the `KeyVal` path gives it
///
/// WHY THIS SCENARIO IS SEPARATE, and it is the finding rather than the
/// tidiness: the arm is UNREACHABLE through the only caller in the
/// workspace. `write_value` is called in exactly one place,
/// `write_keyval`'s `other =>` fallback, and `write_keyval` matches
/// `Value::List` itself one arm earlier - so a list inside a `KeyVal`
/// never falls through. Mutating this arm alone to `AtEmpty` left all
/// 155 tests in this crate green, which is how it was found.
///
/// So the two arms are one ink decision written twice, and only one of
/// them was on a path anything took. That is the same shape as bead
/// xi-xoz7, where the component tier's inventory renderer has no
/// production caller while the facade's draws every row an operator
/// sees: work whose value depends on a path nobody walks.
///
/// It is covered rather than deleted because deleting it is not free -
/// `write_value` matches `Value` wildcard-free on purpose, so removing
/// an arm means adding a wildcard and losing the property that a new
/// variant breaks the match. Reaching it directly is what a public
/// function deserves.
#[test]
fn write_value_draws_a_list_in_the_name_ink() {
  let mut text = String::new();
  {
    // The same declared ground as `inked`, for the same reason: this
    // scenario compares `write_value`'s arm against the `KeyVal` path's
    // ink, and both sides have to be asked the same question.
    let capabilities = Capabilities::detect(&Environment {
      xi_theme: Some("dark".to_owned()),
      ..Environment::tty("xterm-256color")
    });
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    write_value(&mut pen, &Value::list(PACKAGES)).expect("draws");
  }

  let names = PACKAGES.join(", ");
  assert_eq!(
    text,
    format!("\u{1b}[38;5;252m{names}\u{1b}[0m"),
    "`write_value`'s list arm does not match the `KeyVal` path's ink. The two \
     are one decision written twice; if one moved deliberately, move \
     both:\n{text}"
  );
}
