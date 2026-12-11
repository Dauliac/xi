//! Tasks 4.1, 4.2 and 4.7: the three layers, the four families, and the
//! one precise rule about durations and deltas.
//!
//! The compile-time half of task 4.1 lives in `compile_fail` doctests on
//! [`xi_design_semantic::Intention`] and [`xi_design_semantic::space`], because
//! a rule enforced by the type system can only be tested by something that
//! tries to break it and fails to build. What is here is everything that
//! *does* compile and still has to be true.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::collections::{BTreeMap, BTreeSet};

use xi_design_semantic::{
  Atom,
  ComponentToken,
  DurationMeasured,
  DurationPredicted,
  Gap,
  Gating,
  Indent,
  Intention,
  Level,
  Measure,
  Molecule,
  Scheme,
  VerticalSpace,
  molecules::{DeltaOver, DeltaUnder},
};

// ---------------------------------------------------------------------
// 4.1 Three layers, resolved in one direction only
// ---------------------------------------------------------------------

/// Scenario: a view cannot reach a primitive.
///
/// The chain is component to intention to primitive, and the third step
/// happens inside this crate. The observable form of that is: the only
/// thing a caller can hold is an `Ink`, and the only way to get one is
/// through an intention, and the only way to get an intention is through
/// a component token.
#[test]
fn the_chain_is_component_to_intention_to_primitive() {
  for token in ComponentToken::ALL {
    let intention = token.intention();
    for scheme in [Scheme::Dark, Scheme::Light] {
      let ink = intention.ink(scheme);
      // AND the primitive it landed on is a palette entry, which is the
      // only thing about the palette a caller can observe at all.
      assert!(
        ink.palette_name().starts_with("p-"),
        "{} resolved to something that is not a palette entry",
        token.class()
      );
    }
  }
}

/// Scenario: the level ladder and the crate ladder agree.
///
/// Three independent statements of the same rule now exist, and the point
/// of this test is that they are independent:
///
/// * `Level::below` says which level a level may name.
/// * `Level::owning_crate` says which crate a level lives in.
/// * each crate's manifest says which crates it may name.
///
/// If they drift, the design system has a layering it only claims to
/// have. So this walks the ladder and checks that every step either
/// stays inside one crate or crosses to a crate that step's owner is
/// actually allowed to name.
#[test]
fn every_level_sits_in_exactly_one_crate_and_the_steps_are_legal() {
  // GIVEN the three tiers and the one edge each may declare
  //
  // Hard-coded rather than parsed, deliberately: a test that read the
  // manifests would agree with them by construction and assert nothing.
  // This is the ladder as the DESIGN states it; the manifest tests in
  // `bdd_manifest_discipline.rs` are what hold the manifests to it, and
  // the two meeting is the check.
  let may_name = |owner: &str| -> &'static [&'static str] {
    match owner {
      "xi-design-primitive" => &[],
      "xi-design-semantic" => &["xi-design-primitive"],
      "xi-design-component" => &["xi-design-semantic"],
      other => panic!("{other} is not a design-system crate"),
    }
  };

  let ladder = [
    Level::View,
    Level::Component,
    Level::Molecule,
    Level::Atom,
    Level::Intention,
    Level::Primitive,
  ];

  // THEN a view belongs to no design-system crate, because it is the
  // consumer's, and every other level belongs to exactly one
  assert_eq!(
    Level::View.owning_crate(),
    None,
    "a view is the consumer's; no design-system crate owns one"
  );

  for level in ladder {
    let Some(below) = level.below() else {
      assert_eq!(
        level,
        Level::Primitive,
        "only the bottom of the ladder has nothing below it"
      );
      continue;
    };

    let (Some(owner), Some(owner_below)) =
      (level.owning_crate(), below.owning_crate())
    else {
      // The only level with no owner is `View`, and the step down from
      // it lands on `Component`, which a consumer reaches through the
      // facade rather than by naming a tier. Nothing to check here.
      assert_eq!(level, Level::View);
      continue;
    };

    // AND a step either stays inside one crate...
    if owner == owner_below {
      continue;
    }

    // ...or crosses to a crate the owner is permitted to name
    assert!(
      may_name(owner).contains(&owner_below),
      "{level:?} lives in `{owner}` and names {below:?} in `{owner_below}`, \
       which `{owner}` may not name. Either `Level::owning_crate` is wrong or \
       a manifest is."
    );
  }
}

/// Scenario: and no level claims two crates.
///
/// The inverse of the test above. A level that answered with two crates
/// would make "a shape sits at exactly one of six levels" false without
/// any single assertion above noticing.
#[test]
fn the_three_crates_partition_the_five_owned_levels() {
  let owned = [
    Level::Primitive,
    Level::Intention,
    Level::Atom,
    Level::Molecule,
    Level::Component,
  ];

  let mut by_crate: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
  for level in owned {
    let owner = level
      .owning_crate()
      .expect("every level but a view has an owner");
    by_crate
      .entry(owner)
      .or_default()
      .insert(format!("{level:?}"));
  }

  // THEN exactly three crates own levels, and together they own all five
  assert_eq!(
    by_crate.keys().copied().collect::<Vec<_>>(),
    vec![
      "xi-design-component",
      "xi-design-primitive",
      "xi-design-semantic",
    ],
    "the design system is three crates: {by_crate:?}"
  );
  assert_eq!(
    by_crate.values().map(BTreeSet::len).sum::<usize>(),
    owned.len(),
    "every owned level is claimed exactly once: {by_crate:?}"
  );
}

/// Scenario: every component token resolves exactly one intention.
///
/// "Exactly one" is the whole measured defect restated. A duration wore
/// seven inks because the question was asked 145 times instead of once.
#[test]
fn a_component_token_resolves_exactly_one_intention() {
  let mut seen: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
  for token in ComponentToken::ALL {
    seen
      .entry(token.class())
      .or_default()
      .insert(token.intention().ink(Scheme::Dark).palette_name());
  }
  for (class, intentions) in seen {
    assert_eq!(
      intentions.len(),
      1,
      "{class} resolves {intentions:?}, which is how a token layer starts \
       drifting"
    );
  }
}

/// Scenario: the reader can look up any class.
///
/// "A class absent from that table, or a table row naming no class, is a
/// failing check." Both directions are the same assertion here, because
/// the table *is* the enum: every row carries its example and its
/// reason, and a row with neither would be a checker's private note
/// rather than something a reader can use.
#[test]
fn every_row_states_what_it_is_and_why_that_intention() {
  for token in ComponentToken::ALL {
    assert!(!token.class().is_empty(), "{token:?} has no class");
    assert!(
      !token.example().is_empty(),
      "{} has no example, so a reader cannot recognise it",
      token.class()
    );
    assert!(
      token.rationale().len() > 40,
      "{} states no reason for its intention; \"because\" is the column that \
       stops the next call site re-deciding",
      token.class()
    );
  }
}

/// Scenario: the layer can be enumerated without being spoken.
///
/// A checker has to ask questions about the nine meanings; a renderer
/// must not be able to pick one. Both are served by handing out *text*:
/// [`xi_design_semantic::Intention::inventory`] answers "which meanings are
/// there, which are hues, what do they resolve" with rows that carry no
/// [`xi_design_semantic::Intention`] and no [`xi_design_semantic::Ink`], so
/// "find the warning row" ends at a palette name with nothing to hand a
/// renderer.
///
/// This is the scenario that stops the rule going back to prose. With a
/// public `ALL` and a public `name()`, enumerating *was* naming - one
/// `.find()` away - and the 166-violation failure mode the design
/// records was reachable again with no compile error and no test.
#[test]
fn the_intention_layer_is_enumerable_but_not_nameable() {
  let rows = Intention::inventory();

  // THEN the nine meanings are all there, in the document's order
  let names: Vec<&str> = rows.iter().map(|row| row.name()).collect();
  assert_eq!(names, vec![
    "danger",
    "warning",
    "success",
    "accent",
    "in-flight",
    "ink-1",
    "ink-2",
    "ink-3",
    "ink-4",
  ]);

  // AND five are hues and four are levels. Five since task 4.3: the
  // count was never the claim, the MEASUREMENT was. `help` and `info`
  // lost a hue each at a delta-E of 0.4, and `in-flight` earned one at
  // 11.8 dark and 10.6 light against its nearest neighbour under three
  // dichromacy simulations. Same bar, opposite answer.
  assert_eq!(rows.iter().filter(|row| row.is_hue()).count(), 5);
  assert_eq!(
    rows
      .iter()
      .filter_map(|row| row.recession())
      .collect::<Vec<_>>(),
    vec![1, 2, 3, 4]
  );

  // AND no two meanings resolve one palette entry under either scheme,
  // because two that did would be indistinguishable
  for scheme in [Scheme::Dark, Scheme::Light] {
    let entries: BTreeSet<&str> =
      rows.iter().map(|row| row.palette_name(scheme)).collect();
    assert_eq!(entries.len(), rows.len(), "{scheme:?}");
  }

  // AND a row is the end of the line: it answers in text, and the only
  // way to obtain an `Intention` is still to name a component token.
  // The `compile_fail` doctests on `Intention` hold the other half.
  let warning = rows
    .iter()
    .find(|row| row.name() == "warning")
    .expect("the layer declares a warning");
  assert_eq!(warning.palette_name(Scheme::Dark), "p-violet-d");
  assert!(warning.is_hue());
  assert_eq!(warning.recession(), None);

  // AND the entry warning vacated is the one `in-flight` now holds,
  // which is the whole of task 4.3 asserted as a palette name rather
  // than as prose. Checked as a PAIR, because asserting only that
  // warning left amber would pass if amber went nowhere at all.
  let live = rows
    .iter()
    .find(|row| row.name() == "in-flight")
    .expect("the layer declares an in-flight");
  assert_eq!(live.palette_name(Scheme::Dark), "p-amber-d");
  assert_eq!(live.palette_name(Scheme::Light), "p-amber-l");
  assert!(live.is_hue());
  assert_eq!(live.recession(), None);
}

/// Scenario: the inventory is closed and small.
///
/// Twenty atoms and seven molecules, where it was eleven and five. The
/// numbers are a claim rather than a tally, so the growth needs its
/// reason recorded here and not only in a commit message.
///
/// `xi-output-tokens` sized the original on a rule: "a shape earns a row
/// only where it appears in more than one component, which is where
/// drift can occur". The five it explicitly declined were a derivation
/// name, a unit and a label, because "no pattern distinguishes
/// `openssl-3.4.1` from any other word and a checker that pretended
/// otherwise would recolour prose".
///
/// That reasoning is sound about a **checker** reading bytes and does
/// not reach a **type**. The seven added rows are all cases where the
/// value is known by the consumer and arrives in a typed field, so no
/// pattern has to recognise it: a kind, two flags, two transfer
/// directions, two molecules that wrap them, two heading levels, a
/// prose row and an absence. None is recovered from output.
///
/// The two heading rows are the clearest case. `xi-output-tokens` had
/// no row for a title at all, so `xi show`'s operation line and its
/// seven group names were inked by whoever drew them. They are two
/// rows rather than one with a level argument, because a level a
/// caller picks is a level six callers round six ways.
///
/// The row that was proposed and **withdrawn** is the evidence the rule
/// still bites: `mol-tally-cell`, a glyph beside a count, could not
/// resolve one intention because its glyph varies across ok, failed, in
/// flight and waiting. Every other molecule agrees with its own glyph;
/// that one could not, so it is a composition for the `Summary`
/// primitive rather than a row.
///
/// `at-tally` is NOT that row returning, and the difference is the
/// reason the withdrawal was right. `mol-tally-cell` was a MOLECULE: a
/// glyph beside a count, and its glyph varied across four outcomes, so
/// it had four intentions and the rule "a glyph and its ink always
/// agree" had nothing to agree on. `at-tally` is an atom with no glyph
/// at all - a count and its noun, `11 outputs` - and one intention for
/// every instance of it. A composition that could not pick an ink and a
/// value that has exactly one are different objects that happened to
/// share a word.
///
/// `at-shadow` is the twenty-fifth, and it earns its row on the rule
/// rather than on being needed: the shape appears in `xi list`, in `xi
/// doctor`'s profile finding and in the closing output of `xi install`,
/// which is three components and therefore three places the ink could
/// drift. What makes it a row and not a reuse of `at-flag-default` is
/// that the two resolve differently - an element answering to its names
/// is informational, an element that does not is the fact most likely to
/// explain a surprise - and that is the same reason `at-flag-dirty` is a
/// row beside `at-flag-default` rather than a second value inside it.
#[test]
fn the_inventory_is_twenty_five_atoms_and_seven_molecules() {
  let atoms = ComponentToken::ALL
    .iter()
    .filter(|t| t.level() == Level::Atom)
    .count();
  let molecules = ComponentToken::ALL
    .iter()
    .filter(|t| t.level() == Level::Molecule)
    .count();
  assert_eq!(atoms, 25, "the atom inventory is closed");
  assert_eq!(molecules, 7, "and so is the molecule inventory");
  assert_eq!(ComponentToken::ALL.len(), atoms + molecules);
}

/// Scenario: a shape with no shape is declared, not gated.
///
/// "The inventory states which atoms are gated and which are declared, so
/// the limit of the gate is documented rather than discovered."
///
/// Two rows now, and they are the same answer reached from opposite
/// ends. `at-origin-local` is one word that happens to be ordinary
/// English, so a pattern would recolour `--local` and the word "local"
/// in prose. `at-name` is an OPEN set with no shape at all - "no pattern
/// distinguishes `openssl-3.4.1` from any other word", which is the
/// sentence the inventory used to give for why a name was not a row.
/// The sentence survived; what changed is which question it answers.
///
/// `at-shadow` is the third, added by task 5.8 of `xi-package-verbs`,
/// and it is the case the doc comment below predicted. It draws a name,
/// so the `at-name` argument covers it unchanged; what it adds is that
/// the knowledge is a RELATION rather than a value - "this element does
/// not answer to this name" - which no amount of looking at the bytes
/// could recover even if names had a shape.
#[test]
fn the_limit_of_the_gate_is_documented() {
  let declared: Vec<_> = ComponentToken::ALL
    .iter()
    .filter(|t| t.gating() == Gating::Declared)
    .map(|t| t.class())
    .collect();
  assert_eq!(
    declared,
    // In `ALL` order, which is the order the reference document lists
    // the rows in, not alphabetical.
    vec!["at-origin-local", "at-name", "at-shadow"],
    "a declared row is one no pattern can find; if a fourth is added it has \
     to say so here rather than be found later"
  );
}

/// Scenario: an identity is inked by what the operator can do with it.
#[test]
fn a_store_path_never_competes_with_the_path_above_it() {
  let store = ComponentToken::AtPathStore.intention();
  let work = ComponentToken::AtPathWork.intention();
  let installable = ComponentToken::AtInstallable.intention();

  // The first two take the accent intention, because they are what the
  // operator acts on and retypes.
  assert!(work.is_hue() && work == installable);
  // And the store path takes the most recessed ink there is.
  assert_eq!(store.recession(), Some(4));
  assert!(
    !store.is_hue(),
    "ground truth is not a verdict and must not wear one"
  );
}

// ---------------------------------------------------------------------
// 4.2 Four families, with distinct types
// ---------------------------------------------------------------------

/// Scenario: the right edge does not move with nesting.
#[test]
fn the_wrap_limit_subtracts_the_indent() {
  let measure = Measure::PROSE;
  for indent in [Indent::NONE, Indent::ENTRY, Indent::EVIDENCE] {
    assert_eq!(
      u32::from(measure.wrap_limit(indent)) + u32::from(indent.get()),
      u32::from(measure.get()),
      "the limit is M - I, so the right edge lands on one column at any depth"
    );
  }
}

/// Scenario: indent, gap and block are distinct even at equal values.
///
/// The compile-time half is a `compile_fail` doctest on
/// [`xi_design_semantic::space`]. This half states the thing that makes the
/// rule worth having: the values coincide *today*, which is exactly when a
/// single shared type looks harmless and stops being correct silently.
#[test]
fn equal_values_do_not_make_one_family() {
  assert_eq!(Indent::ENTRY.get(), Gap::FACT.get());
  assert_ne!(Gap::FACT.get(), Gap::COLUMN.get());
  // And `VerticalSpace` is not even the same unit: lines, not cells.
  assert_eq!(VerticalSpace::SECTION.get(), 1);
}

/// Scenario: the live measure is one value per surface.
#[test]
fn each_surface_has_one_measure() {
  let measures = [
    Measure::LIVE,
    Measure::FALLBACK,
    Measure::PROSE,
    Measure::FRAME,
  ];
  let distinct: BTreeSet<u16> = measures.iter().map(|m| m.get()).collect();
  assert_eq!(
    distinct.len(),
    measures.len(),
    "two surfaces sharing a measure is one surface"
  );
  assert_eq!(
    Measure::LIVE.get(),
    63,
    "the live measure is MEASURED, not chosen: it is the widest row the live \
     components actually produce"
  );
}

// ---------------------------------------------------------------------
// 4.7 One distinction, one channel - and the one place that differs
// ---------------------------------------------------------------------

/// Scenario: one distinction is carried on one channel.
#[test]
fn a_prediction_resolves_the_same_intention_as_a_measurement() {
  // GIVEN a measured duration and a predicted one
  let measured = DurationMeasured::of(core::time::Duration::from_secs(64));
  let predicted = DurationPredicted::of(core::time::Duration::from_secs(130));

  // WHEN both are rendered
  let (left, right) = (measured.token(), predicted.token());

  // THEN they resolve the SAME intention, because the `~` already
  // carries the distinction and encoding it a second time in ink would
  // break when either channel is stripped.
  assert_eq!(left.intention(), right.intention());
  assert_eq!(dark_of(left.intention()), dark_of_row("ink-3"));

  // AND they are still two rows, because a reader meeting `~2m10s` has
  // to be able to look the spelling up.
  assert_ne!(left, right);
  assert_eq!(left.class(), "at-dur");
  assert_eq!(right.class(), "at-dur-pred");
}

/// Scenario: a delta's two directions are two subcomponents.
#[test]
fn a_delta_s_two_directions_resolve_different_intentions() {
  // GIVEN a timing delta slower than usual and one faster
  let over = DeltaOver::TOKEN;
  let under = DeltaUnder::TOKEN;

  // THEN they resolve different intentions, warning and success, because
  // the difference between them is meaning rather than drift.
  assert_ne!(over.intention(), under.intention());
  assert_eq!(dark_of(over.intention()), dark_of_row("warning"));
  assert_eq!(dark_of(under.intention()), dark_of_row("success"));
  assert!(over.intention().is_hue() && under.intention().is_hue());
}

/// Scenario: and the two rules are not in tension.
///
/// Stated as one test because getting one half right and the other wrong
/// is the likely failure, and a reader of this file should be able to see
/// both sentences next to each other. The rule is: a second channel is
/// redundant when the spelling already carries the distinction, and it is
/// *information* when the distinction is meaning the spelling does not
/// carry.
#[test]
fn the_rule_is_about_whether_the_spelling_already_says_it() {
  let duration_pair_shares_ink =
    DurationMeasured::TOKEN.intention() == DurationPredicted::TOKEN.intention();
  let delta_pair_shares_ink =
    DeltaOver::TOKEN.intention() == DeltaUnder::TOKEN.intention();
  assert!(duration_pair_shares_ink, "the `~` already says it");
  assert!(
    !delta_pair_shares_ink,
    "nothing else says slower from faster"
  );
}

/// Scenario: moving markup between layers changes no rendered character.
///
/// The Rust form of "the layer a colour is chosen at is invisible to a
/// terminal": resolving through the full chain and resolving the
/// intention directly must agree, so a later refactor that moves a
/// decision between layers cannot change a byte.
#[test]
fn resolving_through_the_chain_agrees_with_resolving_directly() {
  for token in ComponentToken::ALL {
    // WHEN the chain is walked: token -> intention -> ink, under both
    // schemes
    let light = token.intention().ink(Scheme::Light).palette_name();
    let dark = token.intention().ink(Scheme::Dark).palette_name();

    // THEN it lands on exactly one row of the intention layer, and the
    // same row under both schemes. One row and not "at least one"
    // because two rows resolving one pair of entries would make the two
    // meanings indistinguishable; zero rows would mean a token resolved
    // a colour the layer does not declare.
    let matched: Vec<&str> = Intention::inventory()
      .iter()
      .filter(|row| {
        row.palette_name(Scheme::Light) == light
          && row.palette_name(Scheme::Dark) == dark
      })
      .map(|row| row.name())
      .collect();
    assert_eq!(
      matched.len(),
      1,
      "{} resolves {light}/{dark}, which the layer declares {} times: \
       {matched:?}",
      token.class(),
      matched.len()
    );
  }
}

/// The palette entry an intention resolves under the dark scheme.
///
/// A test may hold an `Intention` - it got one by naming a token, which
/// is the supported direction - but it cannot name one, so an assertion
/// about *which* meaning a token took is written against the layer's
/// own inventory rather than against a string the crate hands out.
const fn dark_of(intention: Intention) -> &'static str {
  intention.ink(Scheme::Dark).palette_name()
}

/// The palette entry the layer records for one named row.
fn dark_of_row(name: &str) -> &'static str {
  Intention::inventory()
    .iter()
    .find(|row| row.name() == name)
    .map(|row| row.palette_name(Scheme::Dark))
    .expect("the layer declares that row")
}
