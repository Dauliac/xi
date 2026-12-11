//! Tasks 4.6 and 4.8: the inventory as types, checked against the
//! corpus.
//!
//! Task 4.8 asks for "a test over the corpus that no rendered atom wears
//! an ink chosen at its call site, which is `audit_taxonomy.py` applied
//! to output rather than to the document". The corpus is
//! `tests/corpus/atom-spans.tsv`: 261 subcomponent occurrences extracted
//! from the reference design, each as the class it was marked with and
//! the text it printed.
//!
//! The question that file answers is narrow and worth stating precisely.
//! It is **not** "is every duration grey". It is: *was the ink decided
//! once, at the row, or 261 times, wherever the data happened to be?*
//! Before the subcomponent layer existed the answer was the second one,
//! and the measurement is in the change's own numbers - a measured
//! duration in **7** inks across 145 occurrences, a store path in **3**
//! across 28, one of them brighter than the openable path beside it, a
//! git rev in **5** across 10, three of which claimed a clean tree by
//! wearing the success intention.
//!
//! So each occurrence here carries a class and nothing else, and the
//! class resolves through [`ComponentToken`] to exactly one intention. An
//! occurrence that had chosen for itself would show up as a second class
//! token on the span, and a class nobody declared would show up as a
//! lookup that failed.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::PathBuf,
};

use xi_design_semantic::{
  ComponentToken,
  GlyphRole,
  Level,
  Molecule,
  OriginAtom,
  Part,
  PathAtom,
  Rev,
  Scheme,
  molecules::ElidedCount,
};
use xi_view::{ElisionReason, Origin, PathRef, Unit};

/// The captures this file reads.
const CAPTURES: &[&str] = &["atom-spans.tsv"];

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn corpus(name: &str) -> String {
  fs::read_to_string(corpus_dir().join(name))
    .unwrap_or_else(|e| panic!("corpus capture {name} is readable: {e}"))
}

/// One marked occurrence: the class it carried and the text it printed.
struct Occurrence {
  class: String,
  text:  String,
}

fn occurrences() -> Vec<Occurrence> {
  corpus("atom-spans.tsv")
    .lines()
    .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
    .map(|line| {
      let (class, text) = line.split_once('\t').unwrap_or_else(|| {
        panic!("every corpus line is `class<TAB>text`, found: {line}")
      });
      Occurrence {
        class: class.to_owned(),
        text:  text.to_owned(),
      }
    })
    .collect()
}

/// Scenario: the corpus lives inside the crate.
///
/// `lab/` is untracked and outside the nix build's source fileset, so a
/// test reading a fixture from there passes on one laptop and aborts
/// inside the build meant to run it. That has already happened twice in
/// this change, which is why this guard is a scenario and not a comment.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory the fixtures read from
  let dir = corpus_dir();

  // THEN it is under this crate, not under `lab/` or any sibling
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );

  // AND every capture a fixture names is present and non-empty
  for name in CAPTURES {
    assert!(
      !corpus(name).trim().is_empty(),
      "corpus capture {name} is empty; an empty capture proves nothing"
    );
  }

  // AND no fixture reads a capture that is not in that list
  let source = fs::read_to_string(manifest.join("tests/bdd_corpus_atoms.rs"))
    .expect("this test file is readable");
  for line in source.lines() {
    if let Some((_, rest)) = line.split_once("corpus(\"") {
      let name = rest.split('"').next().unwrap_or_default();
      assert!(
        CAPTURES.contains(&name),
        "{name} is read by a fixture but not listed in CAPTURES, so nothing \
         checks that it ships with the crate"
      );
    }
  }
}

/// Scenario: the corpus is the size it claims to be.
///
/// A fixture that silently lost half its rows would make every scenario
/// below pass more easily, which is the one failure mode a corpus test
/// cannot detect from the inside.
#[test]
fn the_corpus_is_two_hundred_and_sixty_one_occurrences() {
  assert_eq!(occurrences().len(), 261);
}

/// Scenario: no rendered atom wears an ink chosen at its call site.
///
/// This is task 4.8. Each occurrence carries exactly one class token and
/// no second one: an ink chosen where the data happened to be would have
/// been written as an additional class on the same span, which is
/// precisely how the 166 violations were found in the first place.
#[test]
fn no_occurrence_carries_a_second_class() {
  for occurrence in occurrences() {
    assert!(
      !occurrence.class.contains(char::is_whitespace),
      "`{}` carries more than one class, so something was decided at the call \
       site: {}",
      occurrence.class,
      occurrence.text
    );
    assert!(
      occurrence.class.starts_with("at-")
        || occurrence.class.starts_with("mol-"),
      "`{}` is not a subcomponent class",
      occurrence.class
    );
  }
}

/// Scenario: every class a surface uses has a row.
///
/// The first of the inventory's two completeness directions. A class
/// that resolves nothing is a value that reached a terminal with nobody
/// having decided how it looks.
#[test]
fn every_class_in_the_corpus_resolves_a_row() {
  let mut unknown = BTreeSet::new();
  for occurrence in occurrences() {
    if ComponentToken::from_class(&occurrence.class).is_none() {
      unknown.insert(occurrence.class);
    }
  }
  assert!(
    unknown.is_empty(),
    "these classes are printed and declared nowhere: {unknown:?}"
  );
}

/// # Two corpora, one rule
///
/// This file's corpus is extracted from
/// `lab/nix-error-dx/design/xi-design-system.html`, the reference design
/// document. Seven rows are **not** in it, and that is a fact about the
/// document rather than a gap in the rows: a kind, two flags, two
/// transfer directions and two molecules came from the `xi show` output
/// an operator pasted, which the document predates.
///
/// Extending the document to mention shapes the code does not yet draw
/// would be the drift the document exists to prevent, pointed the other
/// way. So the evidence base grew instead: `xi-design-component`'s
/// `tests/corpus/rendered-rows.tsv` is generated by the renderer itself,
/// which is a stronger authority than a mock-up and cannot go stale,
/// because regenerating it *is* running the renderer.
///
/// The rule is unchanged. A row must be drawn by one of the two.
///
/// Three of the names below are vouched for by a different file in that
/// crate - `tests/bdd_inventory_facts.rs` - and the distinction matters
/// enough to state. `bdd_rendered_rows.rs` draws a specimen per row by
/// calling one composition function, which proves the row can be drawn;
/// `at-name`, `at-version` and `at-tally` have no such function, because
/// the inventory inks them where it places them. Their evidence is
/// therefore the whole inventory surface, rendered, with each class
/// asserted to carry its own ink - which is stronger evidence and not
/// weaker, since it is the real call site rather than a specimen of one.
const DRAWN_BY_THE_RENDERER: &[&str] = &[
  "at-kind",
  // The size row. Evidence: `design-system/component/tests/bdd_size.rs`,
  // scenario `a_size_is_inked_through_its_own_row`, which renders a
  // `Value::Size` through `Line` and reads the escape back. The
  // reference document predates the row, which is the only reason it is
  // here rather than in the corpus.
  "at-size",
  // Bead xi-hxja. Evidence: `bdd_inventory_facts.rs`, scenarios
  // `the_name_and_its_version_are_separate_rows` and
  // `the_group_header_is_a_heading_and_a_tally`.
  "at-name",
  "at-version",
  "at-tally",
  "at-flag-default",
  "at-flag-dirty",
  // The shadow row. Evidence:
  // `design-system/component/tests/bdd_shadow_row.rs`, scenario
  // `a_shadow_is_inked_through_its_own_row`, which renders a
  // `Value::Shadow` through `Line` and reads the escape back, and
  // `a_shadow_is_never_spelled_as_a_number`, which asserts the rendered
  // run carries no digits. The reference document predates the row, which
  // is the only reason it is here rather than in the corpus.
  "at-shadow",
  "at-transfer-pull",
  "at-transfer-push",
  "mol-flag-label",
  "mol-qualifier",
  "at-title-h1",
  "at-title-h2",
  "at-prose",
  "at-empty",
];

/// Scenario: and every row is a class a surface uses.
///
/// The other direction, and the one that is easy to skip. "A table row
/// naming no class is a failing check": a row nothing prints is an ink
/// decision kept alive by nobody, and it is how `┬` survived long after
/// the span pointer stopped needing a tee.
#[test]
fn every_row_is_used_by_the_corpus() {
  let used: BTreeSet<String> =
    occurrences().into_iter().map(|o| o.class).collect();
  let mut orphaned = Vec::new();
  for token in ComponentToken::ALL {
    if !used.contains(token.class())
      && !DRAWN_BY_THE_RENDERER.contains(&token.class())
    {
      orphaned.push(token.class());
    }
  }
  assert!(
    orphaned.is_empty(),
    "these rows are declared and nothing prints them: {orphaned:?}"
  );
}

/// Scenario: and the second corpus is not a loophole.
///
/// [`DRAWN_BY_THE_RENDERER`] is the one place a row can be absent from
/// the reference document without failing the check above, so it has to
/// be impossible to park a row there and forget it. Two guards:
///
/// * every name on the list is a real row, so a typo cannot excuse a row that
///   does not exist, and
/// * no name on the list is ALSO in the document's corpus, so a row that
///   graduates into the reference document must leave the list.
///
/// The second is what the deleted `AWAITING_A_ROW` constant lacked: that
/// list could be left open indefinitely, and the lesson from deleting it
/// is that an escape hatch needs a condition that closes it.
#[test]
fn the_renderer_corpus_cannot_shelter_a_row_that_does_not_need_it() {
  let in_document: BTreeSet<String> =
    occurrences().into_iter().map(|o| o.class).collect();

  for class in DRAWN_BY_THE_RENDERER {
    assert!(
      ComponentToken::from_class(class).is_some(),
      "{class} is on the renderer list and is not a row at all"
    );
    assert!(
      !in_document.contains(*class),
      "{class} is in the reference document's corpus now; take it off the \
       renderer list so the document governs it again"
    );
  }
}

/// Scenario: the ink was decided once, at the row.
///
/// The measured defect, restated as an assertion. Every occurrence of a
/// class resolves through the same row to the same intention, so the
/// distinct-ink count per atom is 1 by construction - which is the point:
/// it used to be 7, and it was 7 because the question was asked 145
/// times.
#[test]
fn each_class_resolves_exactly_one_intention_across_the_whole_corpus() {
  let mut inks: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
  let mut counts: BTreeMap<String, usize> = BTreeMap::new();
  for occurrence in occurrences() {
    let token = ComponentToken::from_class(&occurrence.class)
      .expect("every corpus class resolves a row");
    inks
      .entry(occurrence.class.clone())
      .or_default()
      .insert(token.intention().ink(Scheme::Dark).palette_name());
    *counts.entry(occurrence.class).or_default() += 1;
  }
  for (class, intentions) in &inks {
    assert_eq!(
      intentions.len(),
      1,
      "{class} wears {} different inks across {} occurrences",
      intentions.len(),
      counts[class]
    );
  }

  // And the two the change measured, by name, so a future reader can see
  // the before alongside the after.
  assert_eq!(
    counts["at-dur"], 108,
    "a measured duration, formerly 7 inks"
  );
  assert_eq!(
    counts["at-path-store"], 26,
    "a store path, formerly 3 inks, one brighter than the openable path"
  );
  assert_eq!(counts["at-rev"], 4, "a git rev, formerly 5 inks");
}

/// Scenario: an identity is inked by what the operator can do with it.
///
/// Over every occurrence rather than over the rows, because the claim is
/// about what a reader sees: on a failure screen the openable path is the
/// thing they are meant to act on, and the store path beneath it must not
/// compete.
#[test]
fn across_the_corpus_no_store_path_outshines_an_openable_one() {
  let store = ComponentToken::AtPathStore.intention();
  let work = ComponentToken::AtPathWork.intention();
  let input = ComponentToken::AtPathInput.intention();

  assert_eq!(store.recession(), Some(4), "the most recessed ink there is");
  for openable in [work, input] {
    assert!(
      openable.is_hue(),
      "a path the operator can open takes the accent intention"
    );
  }

  // And the resolution is not accidentally equal once it reaches ink.
  for scheme in [Scheme::Dark, Scheme::Light] {
    assert_ne!(
      store.ink(scheme).palette_name(),
      work.ink(scheme).palette_name()
    );
  }
}

/// Scenario: a value is a field, or it is part of a sentence.
///
/// The same store path takes its atom's intention after a column gap and
/// takes none inside a runnable command line, "because inside running
/// text the enclosing construct owns the ink". Without the distinction
/// the rule recolours the word "local" in prose and the `--local` flag,
/// which is how a shape-gated rule starts lying.
#[test]
fn the_same_path_resolves_differently_as_a_field_and_as_an_argument() {
  let path = "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/x.nix";

  let as_field = PathAtom::of(&PathRef::store(path));
  let as_argument = PathAtom::of(&PathRef::argv(path));

  assert_eq!(as_field.token(), Some(ComponentToken::AtPathStore));
  assert_eq!(as_argument.token(), None);
}

/// Scenario: every corpus occurrence round-trips through its atom type.
///
/// The link between the document's classes and this crate's types. A
/// class is only worth having if the type that claims it accepts the
/// values the class is actually used for, and the shape assertions below
/// are the gated half of the inventory: `at-origin-local` is deliberately
/// absent from them, because `local` is an ordinary English word and no
/// pattern distinguishes it.
#[test]
fn the_gated_atoms_accept_what_the_corpus_prints() {
  for occurrence in occurrences() {
    let (class, text) = (occurrence.class.as_str(), occurrence.text.as_str());
    match class {
      "at-rev" => {
        Rev::new(text).unwrap_or_else(|e| panic!("{text}: {e}"));
      },
      "at-dur-pred" => {
        assert!(
          text.starts_with('~'),
          "a prediction is spelled with the tilde that carries the \
           distinction: {text}"
        );
      },
      "at-dur" => {
        assert!(
          !text.starts_with('~'),
          "a measurement is bare, so it cannot be read as a prediction: {text}"
        );
      },
      "at-path-work" => {
        assert!(
          text.starts_with("./"),
          "the explicit ./ is a claim that it is relative to where the \
           operator is standing: {text}"
        );
      },
      "at-path-input" => {
        assert!(
          text.contains(':') && !text.starts_with("./"),
          "a path inside an input is prefixed by the input and never by ./, \
           which would claim it is the local tree: {text}"
        );
      },
      "at-path-store" => {
        assert!(
          text.starts_with("/nix/store/"),
          "a store path is a store path: {text}"
        );
      },
      "at-origin-remote" => {
        assert!(
          text.starts_with('@'),
          "a remote origin names the machine: {text}"
        );
      },
      "at-origin-local" => assert_eq!(text, "local"),
      "at-installable" => {
        assert!(
          text.starts_with(".#") || text.contains('#'),
          "an installable is what the operator would type to ask again: {text}"
        );
      },
      "at-remote" => {
        assert!(
          text.contains("://") || text.contains('+'),
          "a remote is named as a URI: {text}"
        );
      },
      "at-rate" => {
        assert!(text.contains('/'), "a rate is per something: {text}");
      },
      _ => {},
    }
  }
}

/// Scenario: a molecule owns the order of its atoms.
///
/// `⏸ 24 deps remain` is a glyph, a count, a unit and a label in one
/// order. The order is a constant on the type, so a call site that wanted
/// `24 deps remain ⏸` has nothing to say it with - and that is the
/// difference between a molecule and four adjacent things that each wore
/// whatever ink was nearest.
#[test]
fn a_molecule_s_parts_are_a_constant_and_not_a_parameter() {
  let model = xi_view::Elision::of(19, ElisionReason::Capped { limit: 5 })
    .expect("19 items were omitted");
  let molecule = ElidedCount::of(&model, Unit::Derivations);

  assert_eq!(molecule.omitted(), 19);
  assert_eq!(molecule.token(), ComponentToken::MolElision);
  assert_eq!(molecule.parts(), ElidedCount::PARTS);
  assert_eq!(molecule.token().level(), Level::Molecule);

  // AND the reason crossed the boundary with it. The facade spends a
  // whole non-optional field making a reason-less omission
  // unrepresentable; dropping it here would end that guarantee at the
  // one type a renderer actually holds, and "capped at 5", "all
  // pending" and "`--all` shows them" would all render identically.
  assert_eq!(molecule.reason(), &ElisionReason::Capped { limit: 5 });
  assert_eq!(molecule.reason().describe(), "capped at 5");
  let folded = xi_view::Elision::of(19, ElisionReason::FoldedUnderFinding)
    .expect("19 items were omitted");
  assert_ne!(
    ElidedCount::of(&folded, Unit::Derivations),
    molecule,
    "two omissions of the same size for different reasons are not the same \
     note"
  );

  // AND `PARTS` still has no slot for it, because the reference
  // design's row for `mol-elision` is glyph, count, unit, label: the
  // reason belongs to the sentence the component writes around the
  // molecule, and `reason()` is what that component consults.
  assert_eq!(ElidedCount::PARTS, &[
    Part::Glyph(GlyphRole::ColumnElision),
    Part::Count,
    Part::Unit,
    Part::Label,
  ]);

  // AND the glyph it leads with is the COLUMN elision, which is the
  // one the design prints for a dropped-rows note. `xi-core`'s
  // `elision` row is the in-line truncation, and binding this molecule
  // to it would join cleanly in both directions and still render the
  // wrong character.
  assert_ne!(GlyphRole::ColumnElision.row(), GlyphRole::Elision.row());
  // And they print different characters. `is_governed` stood here,
  // asserting the column elision had no row at all; task 3.3 gave it
  // one, so the claim worth making is the stronger one the row makes
  // possible: two meanings, two characters.
  assert_ne!(GlyphRole::ColumnElision.text(), GlyphRole::Elision.text());
}

/// Scenario: elision is a molecule, which is why the primitives are six.
///
/// "It owns no alignment, no wrapping and no tier fallback, so it is a
/// molecule, and the layout primitives are `Frame`, `Tree`,
/// `StatusList`, `Bar`, `KeyVal` and `Summary`."
#[test]
fn elision_owns_no_layout_so_it_sits_below_the_primitives() {
  assert_eq!(ComponentToken::MolElision.level(), Level::Molecule);
  assert_eq!(
    Level::Molecule.below(),
    Some(Level::Atom),
    "a molecule names atoms and nothing above them"
  );
  assert!(
    Level::Molecule < Level::Component,
    "a layout primitive is a component; elision is not one"
  );
}

/// Scenario: the facade's meaning resolves without being redefined.
///
/// `xi-view` already carries `Origin`, `PathRef`, `PathKind`, `Timing`
/// and `Elision`. None of them is redefined here: an atom is built
/// **from** one, and all it adds is the one thing the facade must never
/// carry. This scenario is the proof that the division holds in both
/// directions - every variant of the facade's types reaches a decision
/// here, and none of them had to be forked to do it.
#[test]
fn every_facade_variant_reaches_a_decision_here() {
  assert_eq!(
    OriginAtom::of(&Origin::Local).token(),
    ComponentToken::AtOriginLocal
  );
  assert_eq!(
    OriginAtom::of(&Origin::Remote("builder-01".to_owned())).token(),
    ComponentToken::AtOriginRemote
  );

  let kinds = [
    (
      PathRef::worktree("lib/modules.nix"),
      Some(ComponentToken::AtPathWork),
    ),
    (
      PathRef::input("nixpkgs", "lib/modules.nix"),
      Some(ComponentToken::AtPathInput),
    ),
    (
      PathRef::store("lib/modules.nix"),
      Some(ComponentToken::AtPathStore),
    ),
    (PathRef::argv("lib/modules.nix"), None),
  ];
  for (reference, expected) in kinds {
    assert_eq!(PathAtom::of(&reference).token(), expected);
  }
}

// ---------------------------------------------------------------------
// Task 8.3: the prefix the document prints is the prefix xi prints
// ---------------------------------------------------------------------

/// Scenario: every path the document prints round-trips through the
/// speller that prints xi's own.
///
/// `the_gated_atoms_accept_what_the_corpus_prints` already holds the
/// two prefix rules against the reference document: an `at-path-work`
/// span starts with `./`, an `at-path-input` span is prefixed by its
/// input and never by `./`. It held them against the *document* only,
/// so the document could pass while the renderer spelled
/// `nixpkgs:lib/modules.nix` - which is what it did.
///
/// This closes the loop: the facade's `PathRef::spelled` is handed the
/// value behind each corpus span and must return the span.
#[test]
fn the_speller_reproduces_every_path_the_document_prints() {
  let mut seen = 0_usize;
  for occurrence in occurrences() {
    let (class, text) = (occurrence.class.as_str(), occurrence.text.as_str());
    let rebuilt = match class {
      "at-path-work" => PathRef::worktree(text),
      "at-path-input" => {
        let (input, path) = text
          .split_once(':')
          .unwrap_or_else(|| panic!("an input span names its input: {text}"));
        PathRef::input(input, path)
      },
      "at-path-store" => PathRef::store(text),
      _ => continue,
    };
    seen += 1;
    assert_eq!(
      rebuilt.spelled(),
      text,
      "{class} is spelled one way by the document and another by xi"
    );
  }
  // The corpus is the measurement, so an empty one would pass vacuously.
  assert!(seen > 30, "only {seen} path spans found in the corpus");
}

/// Scenario: the token's own example is what the speller prints.
///
/// `example()` is the row a reader looks a token up by, which makes it
/// a second statement of the prefix rule. It said
/// `nixpkgs:/lib/modules.nix` while the renderers said
/// `nixpkgs:lib/modules.nix`, and nothing compared the two.
#[test]
fn the_documented_example_is_what_the_speller_prints() {
  assert_eq!(
    ComponentToken::AtPathWork.example(),
    PathRef::worktree("modules/base.nix").spelled()
  );
  assert_eq!(
    ComponentToken::AtPathInput.example(),
    PathRef::input("nixpkgs", "lib/modules.nix").spelled()
  );
  assert_eq!(
    ComponentToken::AtPathStore.example(),
    PathRef::store("/nix/store/0rw4gdh428ad-source/modules/base.nix").spelled()
  );
}

/// Scenario: an atom carries the facade's spelling, not a reassembled one.
///
/// The leak this closes: `PathInput` exposes `input()` beside `path()`,
/// so a caller holding an atom can write `format!("{}:{}", ..)` and get
/// `nixpkgs:lib/modules.nix` - the input prefix without the `/` that
/// roots the path at the input. The same shape as `xi-design-component`
/// re-exporting the bar-cell glyphs so a caller could draw a fabricated fill by
/// hand.
#[test]
fn an_atom_spells_a_path_the_way_the_facade_does() {
  for reference in [
    PathRef::worktree("modules/base.nix"),
    PathRef::input("nixpkgs", "lib/modules.nix"),
    PathRef::store("/nix/store/0rw4-source/modules/base.nix"),
  ] {
    assert_eq!(
      PathAtom::of(&reference).spelled().as_deref(),
      Some(reference.spelled().as_str()),
      "an atom must not have a spelling of its own"
    );
  }

  // AND argv has none to offer: the atom keeps no text for it, because
  // the enclosing command line is already printing it.
  assert_eq!(PathAtom::of(&PathRef::argv("xi buidl")).spelled(), None);
}

/// Scenario: and the rows added after the corpus obey the same rule.
///
/// Task 5.7. The scenario above reads the reference document's corpus,
/// so it can only speak for the sixteen classes that corpus contains.
/// Twelve rows were added after it: a kind, two flags, two transfer
/// directions, two heading levels, prose, an absence, and two molecules.
/// None appears in that file, by the same accident of history that made
/// a second corpus necessary.
///
/// The rule they have to obey is identical, and for these rows it is
/// stronger than a corpus could show: a row resolves exactly one
/// intention BY CONSTRUCTION, because `intention()` is a wildcard-free
/// match and a row cannot exist without an arm. So this asserts the
/// property the corpus asserts statistically, over the whole inventory,
/// and it would catch the one thing the construction cannot - a row
/// resolving an intention that is not a real palette entry.
#[test]
fn every_row_in_the_inventory_resolves_one_real_entry() {
  for token in ComponentToken::ALL {
    let mut entries = BTreeSet::new();
    for scheme in [Scheme::Dark, Scheme::Light] {
      let name = token.intention().ink(scheme).palette_name();
      assert!(
        name.starts_with("p-"),
        "{} resolves {name}, which is not a palette entry",
        token.class()
      );
      entries.insert(name);
    }
    // Two schemes, two entries, never one: a row that resolved the
    // same colour on a light and a dark ground would be unreadable on
    // one of them, and the palette is built as two ladders precisely
    // so that cannot happen by omission.
    assert_eq!(
      entries.len(),
      2,
      "{} resolves one entry across both schemes: {entries:?}",
      token.class()
    );
  }
}

/// Scenario: two rows share an ink only on purpose.
///
/// The per-row check above cannot see this. Rows sharing an ink is
/// legitimate and sometimes right - `at-kind` and `at-title-h2` share
/// one because a group name IS the identity of what follows it - but
/// sharing by accident means two meanings a reader cannot tell apart on
/// the colour channel, and nothing would say so.
///
/// So every shared ink is declared, with the reason, and a new sharer
/// fails until somebody writes down why. The first draft of this test
/// tried to pair each row with its glyph and assert the two channels
/// never collide; that could not be written, because a glyph belongs to
/// a molecule's `PARTS` and `ComponentToken` has no access to them. A
/// test that cannot reach what it claims to check is worse than none,
/// so this checks the thing it can see.
#[test]
fn every_shared_ink_is_declared_with_its_reason() {
  // Each entry: the palette name, and the rows that may share it.
  // Sorted, so the assertion message reads the same every run.
  let declared: BTreeMap<&str, Vec<&str>> = BTreeMap::from([
    // A fact about the run, and the structure that frames one. Both
    // recede so the content wins.
    //
    // `at-version` and `at-tally` joined them in bead xi-hxja for the
    // same sentence read one word further: a version and a count are
    // facts ABOUT an identity, and a fact at the identity's own
    // strength competes with it. That is `at-prose`'s argument applied
    // to two shorter runs of text.
    //
    // `at-size` joined on the first half of that sentence rather than
    // the second: a size IS a fact about the run, so it needs no
    // further reading. The decision worth recording is the one it did
    // NOT take - an intention of its own, which section 2 of
    // `openspec/changes/xi-package-verbs` asked for. It was declined on
    // meaning: a size beside a kernel version on one inventory row must
    // not claim to matter more than it does. No fifth recession level
    // was proposed and none was measured, so there is no separation
    // figure here to cite; `just measure-hues` is the tool that would
    // have to produce one first. See `ComponentToken::AtSize`.
    ("p-ash-500", vec![
      "at-dur",
      "at-dur-pred",
      "at-origin-local",
      "at-prose",
      "at-rate",
      "at-rev",
      "at-size",
      "at-tally",
      "at-version",
      "mol-flag-label",
      "mol-qualifier",
    ]),
    // What the operator acts on, retypes or must notice, plus the two
    // transfer counts, which sit here because they are drawn beside
    // the transfer glyphs and a glyph must agree with its ink.
    ("p-cyan-d", vec![
      "at-installable",
      "at-origin-remote",
      "at-path-input",
      "at-path-work",
      "at-transfer-pull",
      "at-transfer-push",
      "mol-inflight",
    ]),
    // Identity: which thing, not how it is going.
    //
    // `at-name` is the member this group was already describing before
    // it existed: `at-remote`'s own rationale reads "identity ink, the
    // same as a derivation name", which decided a name's intention and
    // then gave it nowhere to live. Bead xi-hxja gave it the row.
    //
    // It joins rather than taking the louder rung, and the measurement
    // is why: `ink-1` is the only non-hue above `ink-2`, and the pair
    // measures CIEDE2000 6.7 dark / 9.3 light at the `ansi_256` tier
    // `sgr.rs` emits (11.4 / 10.0 at 24-bit, which is not what an
    // operator receives). Three of the four rows here - a name, its
    // kind and its default flag - are drawn on ONE inventory row, and
    // what holds them apart is the measured name column, the column
    // gap and `mol-qualifier`, none of which is the colour channel.
    ("p-ash-300", vec![
      "at-flag-default",
      "at-kind",
      "at-name",
      "at-remote",
      "at-title-h2",
    ]),
    // Ground truth and absence, both deliberately recessed.
    ("p-ash-700", vec![
      "at-empty",
      "at-path-store",
      "mol-elision",
      "mol-remain",
    ]),
    // Slower than usual, and a dirty tree. Each is the fact most
    // likely to explain a surprise in its own surface.
    //
    // `at-shadow` joined in task 5.8 of `xi-package-verbs`, on that same
    // sentence and against a third surprise: a name that does not resolve
    // to the thing the operator most recently installed. The three are
    // answers to "why is this not what I expected" in three surfaces -
    // a timing, an artefact and a `PATH` - so sharing one ink is the
    // group's definition rather than a collision in it. No new hue was
    // proposed, so there is no separation figure to cite; `just
    // measure-hues` is the tool that would have to produce one first.
    //
    // What did NOT join is the positive side of the same fact.
    // `at-flag-default` stays on the identity ink three groups up,
    // because an element answering to its own names is unremarkable and
    // a list of twelve of them would be twelve warnings.
    ("p-violet-d", vec![
      "at-flag-dirty",
      "at-shadow",
      "mol-delta-over",
    ]),
  ]);

  let mut actual: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
  for token in ComponentToken::ALL {
    actual
      .entry(token.intention().ink(Scheme::Dark).palette_name())
      .or_default()
      .push(token.class());
  }
  for rows in actual.values_mut() {
    rows.sort_unstable();
  }

  for (entry, rows) in &actual {
    if rows.len() == 1 {
      continue;
    }
    let expected = declared.get(entry).unwrap_or_else(|| {
      panic!(
        "{} rows share {entry} and nothing declares why: {rows:?}",
        rows.len()
      )
    });
    assert_eq!(
      rows, expected,
      "the rows sharing {entry} changed; if that is deliberate, say why in \
       the declaration above"
    );
  }
}
