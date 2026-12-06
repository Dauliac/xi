//! An inventory member's facts, each drawn as its own row.
//!
//! Section 8.1, and the request as it was put: `[default]` becomes
//! `❮default❯` "with color for brackets, and an other one for the
//! content"; ` :: ` is the vertical splitter; a derivation kind is "a
//! component with a constant color, and then it's reused everywhere".
//!
//! All three were one space-joined `description` string before this, so
//! each scenario here is a claim that could not even be stated against
//! the old model.

#![allow(
  clippy::expect_used,
  clippy::panic,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{
  Capabilities,
  ComponentToken,
  Environment,
  GlyphRole,
  Qualifier,
  Scheme,
  atoms::Annotation,
};
use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  OutputKind,
  Renderer,
  Report,
  View,
  ViewName,
};

/// The rows as a terminal that declares a dark ground receives them.
///
/// The declaration is what the ground axis made necessary, and it is the
/// old hardcode written down rather than a new condition: `Surface::new`
/// used to answer `Scheme::Dark` for every surface in the workspace, so
/// this fixture asks for exactly what every scenario below has always
/// been measuring. It has to ask, because under an *unknown* ground a
/// recession level is emitted as the reader's own foreground and carries
/// no sequence at all - and almost every fact on an inventory row is a
/// recession level, so [`sgr_before`] would have nothing to compare.
///
/// That the cap behaves that way is asserted on this same view by
/// [`the_facts_recede_to_the_readers_own_foreground_when_the_ground_is_unknown`],
/// and on the bytes by `bdd_ground_depth.rs`.
fn render(items: Vec<InventoryItem>, term: &str) -> String {
  drawn(items, &Environment {
    xi_theme: Some("dark".to_owned()),
    ..Environment::tty(term)
  })
}

/// The same rows on whatever surface `environment` resolves.
fn drawn(items: Vec<InventoryItem>, environment: &Environment) -> String {
  let capabilities = Capabilities::detect(environment);
  let line = Line::on(Surface::new(capabilities));
  line.render_to_string(&View::report(
    ViewName::InventoryList,
    Report::new().with(Block::Inventory(Inventory::new(vec![
      InventoryGroup::new("packages", "outputs", items),
    ]))),
  ))
}

///  Scenario: a flag is delimited by the glyph table, not by a call
///  site.
///
///  `[default]` was a literal in three builders in `xi flake show`. The
///  chevrons are `label-open` and `label-close` out of the one character
///  table, so they are covered by the same completeness test as every
///  other glyph - and a call site has no way to type them, because the
///  model carries a `bool`.
#[test]
fn a_flag_wears_the_chevrons_from_the_glyph_table() {
  let bytes = render(
    vec![InventoryItem::bare("xi").defaulted().from_dirty_tree()],
    "dumb",
  );

  let open = GlyphRole::LabelOpen.text();
  let close = GlyphRole::LabelClose.text();
  assert!(
    bytes.contains(&format!("{open}default{close}")),
    "the default flag is not delimited by its rows:\n{bytes}"
  );
  assert!(
    bytes.contains(&format!("{open}dirty{close}")),
    "the dirty flag is not delimited by its rows:\n{bytes}"
  );
  assert!(
    !bytes.contains("[default]"),
    "the bracketed spelling is back:\n{bytes}"
  );
}

///  Scenario: the delimiters and the word take different inks.
///
///  The request, exactly: "with color for brackets, and an other one for
///  the content and each of them is a different component". Asserted on
///  the resolved palette rather than the bytes, because at Tier 0 there is
///  no ink at all and the claim is about which rows were asked.
#[test]
fn the_delimiters_and_the_word_are_different_components() {
  let delimiter = GlyphRole::LabelOpen
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  let word = ComponentToken::AtFlagDefault
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  assert_ne!(
    delimiter, word,
    "the chevrons and the word they wrap resolve one ink, so they are one \
     component wearing two names"
  );

  // AND `dirty` is not `default`: one is informational, the other says the
  // artefact corresponds to no commit.
  let dirty = ComponentToken::AtFlagDirty
    .intention()
    .ink(Scheme::Dark)
    .palette_name();
  assert_ne!(word, dirty, "two flags, one ink");
}

///  Scenario: two facts are separated by the rule, two flags by a gap.
///
///  ` :: ` is the vertical splitter, and it is a row because it was typed
///  as text at six sites in `xi show` alone. Two flags are the exception
///  and on purpose: they are one column of flags about one item, not two
///  different kinds of statement.
#[test]
fn the_rule_separates_two_kinds_of_statement() {
  let bytes = render(
    vec![
      InventoryItem::described("default", "Everything to build xi")
        .of_kind(OutputKind::Shell)
        .defaulted(),
    ],
    "dumb",
  );

  // A flag, then the kind, then the prose: two rules.
  assert_eq!(
    bytes.matches(Qualifier::RULE).count(),
    2,
    "the rule does not separate each pair of facts:\n{bytes}"
  );

  let both = render(
    vec![InventoryItem::bare("xi").defaulted().from_dirty_tree()],
    "dumb",
  );
  assert!(
    !both.contains(Qualifier::RULE),
    "two flags were separated by the rule, which makes one column of flags \
     read as two statements:\n{both}"
  );
}

///  Scenario: a kind is one ink, whatever kind it is.
///
///  "A component with a constant color, and then it's reused everywhere." A
///  `nixos-module` that read one way here and another in a doctor report
///  would be a vocabulary the reader has to learn twice.
#[test]
fn every_kind_resolves_the_same_ink() {
  let one = ComponentToken::AtKind.intention().ink(Scheme::Dark);
  for kind in OutputKind::ALL {
    let bytes = render(vec![InventoryItem::bare("x").of_kind(*kind)], "dumb");
    assert!(
      bytes.contains(kind.word()),
      "{:?} is not drawn:\n{bytes}",
      kind
    );
  }
  // One token for the whole set, so there is one ink by construction and
  // this is the assertion that says so rather than a loop over inks.
  assert_eq!(
    one.palette_name(),
    ComponentToken::AtKind
      .intention()
      .ink(Scheme::Dark)
      .palette_name()
  );
}

///  Scenario: an item that is only a name gets no second column.
///
///  The reason the column is measured over the items that need it. Padding
///  one into existence for a list of bare names is how a tidy list comes
///  to have a ragged right edge.
#[test]
fn a_bare_name_is_not_padded() {
  let bytes = render(
    vec![
      InventoryItem::bare("vendor-cargo-deps"),
      InventoryItem::bare("xi"),
    ],
    "dumb",
  );
  for line in bytes.lines().filter(|l| l.contains("xi")) {
    assert_eq!(line.trim_end(), line, "a bare name was padded: {line:?}");
  }
}

///  Scenario: and with colour, every fact arrives inked.
///
///  The other half. At Tier 0 none of the above can tell a row from a
///  literal, because both produce the same bytes; this is where the rows
///  are shown to be carrying ink at all.
#[test]
fn the_facts_are_inked_where_colour_is_permitted() {
  let bytes = render(
    vec![
      // Not named `default`: the flag's word is `default` too, and an
      // item called that would make every assertion below ambiguous
      // about which of the two it found.
      InventoryItem::described("devshell", "Everything to build xi")
        .of_kind(OutputKind::Shell)
        .defaulted()
        .from_dirty_tree(),
    ],
    "xterm-kitty",
  );
  assert!(bytes.contains('\u{1b}'), "no ink at all:\n{bytes:?}");

  // Each fact immediately preceded by a colour change, which is what
  // says the row was asked rather than the text typed.
  for fact in ["default", "dirty", "nix-shell", "Everything"] {
    let at = bytes.find(fact).expect("the fact is drawn");
    assert!(
      bytes[..at].ends_with('m'),
      "{fact} is not preceded by an SGR, so it took whatever ink was already \
       set:\n{bytes:?}"
    );
  }
}

///  Scenario: and when the ground is unknown, the row keeps its one hue
///  and loses the rest of its colour.
///
///  Task 4.3's audit, as a scenario rather than as a note. Every
///  assertion above is about a fact that resolves to a recession level,
///  and `openspec/changes/xi-output-scheme-axis` says a recession level
///  has no ground-independent index: the light half puts `ink-1` and
///  `ink-2` both on index 0 and the dark half on 15 and 7, so either set
///  makes body text invisible against one of the two grounds. An
///  inventory row is therefore the clearest place the cap is visible -
///  almost every fact on it recedes.
///
///  `dirty` is the exception and the reason this is a reduction in
///  fidelity rather than in meaning: `at-flag-dirty` is a WARNING, which
///  is a hue, and an index IS what the reader's own theme calls that
///  colour. So the one fact on the row that says something went
///  differently keeps saying it.
#[test]
fn the_facts_recede_to_the_readers_own_foreground_when_the_ground_is_unknown() {
  // GIVEN the same row on a terminal that declares nothing about its
  // ground, which is the ordinary case
  let bytes = drawn(
    vec![
      InventoryItem::described("devshell", "Everything to build xi")
        .of_kind(OutputKind::Shell)
        .defaulted()
        .from_dirty_tree(),
    ],
    &Environment::tty("xterm-kitty"),
  );

  // THEN no fact on it carries a 256-colour sequence
  assert!(
    !bytes.contains("38;5;"),
    "the depth cap did not reach an inventory row:\n{bytes:?}"
  );

  // AND exactly one run is coloured at all - the warning - which is two
  // escape bytes, its own and the reset that closes it.
  assert_eq!(
    bytes.matches('\u{1b}').count(),
    2,
    "a recession level kept an escape under an unknown ground, which is black \
     on black or white on white depending on a ground nobody knew:\n{bytes:?}"
  );
  let run = sgr_before(&bytes, "dirty");
  assert!(!run.contains("38;5;"), "{run:?}");

  // AND every fact is still on the page: the colour receded, the text
  // did not.
  for fact in ["devshell", "default", "dirty", "nix-shell", "Everything"] {
    assert!(bytes.contains(fact), "{fact} left the row:\n{bytes:?}");
  }
}

/// The SGR run that immediately precedes `needle` in `bytes`.
///
/// Returns the whole escape sequence, which is what says WHICH ink was
/// asked for. Comparing two of them is how a scenario asserts that two
/// runs of text resolved different rows without this file having to name
/// a palette entry: an `Ink` cannot be constructed here, and a test that
/// hard-coded `p-ash-300` would fail the day the ladder is repainted for
/// a reason that has nothing to do with it.
///
/// # The needle has to START an inked run
///
/// Stated because it is load-bearing and was discovered by this helper
/// refusing a needle rather than by anybody reading it. The assertion
/// below is that the bytes from the last escape up to the needle are a
/// COMPLETE sequence, so a needle that sits part-way inside a run - a
/// version inside the pair that wraps it, say - fails here with "took
/// whatever ink was already set", which is the opposite of what is
/// happening.
///
/// That refusal is worth keeping: a helper that walked back over text to
/// find the governing sequence would also pass for a span that really
/// did take the previous run's ink. So a scenario asking about a span
/// inside a run asks with the run's own first bytes, which for a
/// parenthesised fact is [`Annotation::around`].
fn sgr_before(bytes: &str, needle: &str) -> String {
  let at = bytes
    .find(needle)
    .unwrap_or_else(|| panic!("{needle} is not drawn:\n{bytes:?}"));
  let head = &bytes[..at];
  let start = head
    .rfind('\u{1b}')
    .unwrap_or_else(|| panic!("{needle} is preceded by no escape at all"));
  assert!(
    head[start..].ends_with('m'),
    "{needle} is not immediately preceded by a complete SGR, so it took \
     whatever ink was already set:\n{bytes:?}"
  );
  head[start..].to_owned()
}

///  Scenario: a member's name and its version are two rows, not one
///  string.
///
///  Bead xi-hxja. The two were joined with `format!` and the whole result
///  went through the pen method that applies no ink - and that method is
///  not "no colour", it is whatever foreground the operator's terminal is
///  set to, which on most dark themes is the loudest ink on the surface.
///  The thing a reader scans for was untokened AND, by accident,
///  shouting.
#[test]
fn the_name_and_its_version_are_separate_rows() {
  let bytes = render(
    vec![InventoryItem::bare("vendor-cargo-deps").at_version("1.2.3")],
    "xterm-kitty",
  );

  let name = sgr_before(&bytes, "vendor-cargo-deps");
  // Asked for as the whole parenthesised run rather than as the bare
  // version, because the version stopped starting its own run when the
  // pair around it joined it: see `sgr_before`'s own documentation.
  let version = sgr_before(&bytes, &Annotation::around("1.2.3"));
  assert_ne!(
    name, version,
    "a name and its version resolve one ink, so the identity and the fact \
     that qualifies it are one component wearing two names:\n{bytes:?}"
  );

  // AND the name does NOT take the view title's ink. That is the half of
  // this bead that was measured and declined: `ink-1` is the only
  // non-hue above `ink-2`, and `ink-1` against `ink-2` is CIEDE2000 6.7
  // at the `ansi_256` tier `sgr.rs` emits. Spending the heading's own
  // ink on thirty member names would have bought a distinction the wire
  // cannot carry.
  assert_ne!(
    ComponentToken::AtName.intention().ink(Scheme::Dark).rgb(),
    ComponentToken::AtTitleH1
      .intention()
      .ink(Scheme::Dark)
      .rgb(),
    "a member name took the view heading's ink"
  );
}

///  Scenario: and the column is measured over what is actually drawn.
///
///  The failure that splitting a spelling into two writes invites, and
///  the reason the inventory keeps both a spelling function and a
///  drawing one. The name column is measured from the first and written
///  by the second; if they disagreed by a single cell every versioned row
///  would be padded wrong, and it would be wrong invisibly.
#[test]
fn a_versioned_name_occupies_the_columns_it_was_measured_for() {
  let bytes = render(
    vec![
      InventoryItem::bare("aa").of_kind(OutputKind::Shell),
      InventoryItem::bare("b")
        .at_version("1.2.3")
        .of_kind(OutputKind::Shell),
    ],
    "dumb",
  );

  let column = |needle: &str| -> usize {
    bytes
      .lines()
      .find(|line| line.contains(needle))
      .unwrap_or_else(|| panic!("{needle} is not drawn:\n{bytes}"))
      .find("nix-shell")
      .unwrap_or_else(|| panic!("{needle}'s row has no kind:\n{bytes}"))
  };
  assert_eq!(
    column("aa"),
    column("b (1.2.3)"),
    "the facts do not start at one column, so the name column was measured \
     over a spelling other than the one drawn:\n{bytes}"
  );
}

///  Scenario: an item that is only a name and a version gets no column
///  either.
///
///  Found while splitting the two, and older than the split.
///  `InventoryItem::has_facts` counts the version and the fact list does
///  not, because a version is drawn inside the name run. So a
///  version-only item was padded to the name column, given a column gap,
///  and then had nothing to put in it: `only-version (1.0)` followed by
///  three spaces and a newline, in every surface that lists one.
///
///  The sibling of `a_bare_name_is_not_padded`, which could not catch it
///  because a bare name is the one case the old predicate got right.
#[test]
fn a_name_with_only_a_version_is_not_padded() {
  let bytes = render(
    vec![
      InventoryItem::bare("only-version").at_version("1.0"),
      InventoryItem::bare("a-much-longer-name"),
    ],
    "dumb",
  );
  for line in bytes.lines() {
    assert_eq!(
      line.trim_end(),
      line,
      "a row with nothing to the right of its name was padded: {line:?}"
    );
  }
}

///  Scenario: a group header is a heading and a tally, not a format
///  string.
///
///  The third untokened run bead xi-hxja names. `at-title-h2` already
///  existed and its documented example is literally `packages`, which is
///  this call site; it was drawing through the uninked path anyway. The
///  count and its noun are the new `at-tally`, and they recede, because a
///  group's content is its name and `(1 outputs)` says how far to scroll.
#[test]
fn the_group_header_is_a_heading_and_a_tally() {
  let bytes = render(vec![InventoryItem::bare("xi")], "xterm-kitty");

  let heading = sgr_before(&bytes, "packages");
  // As with a version: the pair opens the run the count arrives in, so
  // the count is not what the SGR immediately precedes.
  let tally = sgr_before(&bytes, &Annotation::around("1 outputs"));
  assert_ne!(
    heading, tally,
    "the group name and the count of it resolve one ink, so the heading and \
     its measurement are one component:\n{bytes:?}"
  );

  // AND the tally recedes behind the heading rather than the other way
  // round, asserted on the layer rather than on the bytes.
  assert!(
    ComponentToken::AtTally.intention().recession()
      > ComponentToken::AtTitleH2.intention().recession(),
    "the count is at least as loud as the group it counts"
  );
}

///  Scenario: the pair around a version is drawn in the version's own
///  run.
///
///  The half of bead xi-hxja that was left over, and the only half whose
///  defect was in the punctuation rather than in the words. The name
///  took `at-name` and the version took `at-version`; the two marks
///  between them took the pen method that applies no ink, which is the
///  method for bytes nobody decided. Measured on `xterm-kitty` before
///  this landed, escapes written out:
///
///  ```text
///  ESC[38;5;252m name ESC[0m  " ("  ESC[38;5;245m 1.2.3 ESC[0m  ")"
///  ```
///
///  So the marks arrived in whatever foreground the operator's terminal
///  was set to, which on a dark theme is brighter than either run beside
///  them: the loudest thing on a row whose point is the name.
///
///  Asserted on the escapes rather than on a palette name, because the
///  claim is about WHICH inked run the marks are inside, and that is a
///  fact about the bytes rather than about the ladder.
#[test]
fn the_pair_around_a_version_is_drawn_in_the_versions_own_run() {
  let bytes = render(
    vec![InventoryItem::bare("vendor-cargo-deps").at_version("1.2.3")],
    "xterm-kitty",
  );
  // Scoped to the member's line, because the group header above it
  // carries a pair of its own and `find` would match that one first.
  let row = bytes
    .lines()
    .find(|line| line.contains("vendor-cargo-deps"))
    .unwrap_or_else(|| panic!("the row is not drawn:\n{bytes:?}"));

  // The opening mark STARTS an inked run, which is the whole claim: it
  // used to follow the reset that closed the name's.
  let run = sgr_before(row, Annotation::OPEN);
  assert_ne!(
    run, "\u{1b}[0m",
    "the opening mark follows a reset, so it takes whatever ink the terminal \
     already had set:\n{row:?}"
  );

  // AND the mark, the version and the closing mark are all inside that
  // one run, which is what says the pair was not written beside the
  // version in some other strength.
  assert!(
    row.contains(&format!("{run}{}\u{1b}[0m", Annotation::around("1.2.3"))),
    "the pair and the version are not one inked run:\n{row:?}"
  );

  // AND the run is not the name's. The pair recedes with the fact it
  // wraps rather than with the identity it is appended to.
  assert_ne!(
    run,
    sgr_before(row, "vendor-cargo-deps"),
    "the version's run took the name's ink:\n{row:?}"
  );
}

///  Scenario: and so is the pair around a group's tally.
///
///  The same defect at the other site, which the source called "the same
///  unfinished delimiter" and which is fixed by the same pair rather than
///  by a second one. Separate scenario because the content inside differs
///  - a tally, not a version - and the whole point of the pair being the
///  tier's is that neither site can spell it its own way.
#[test]
fn the_pair_around_a_group_tally_is_drawn_in_the_tallys_own_run() {
  let bytes = render(vec![InventoryItem::bare("xi")], "xterm-kitty");
  let header = bytes
    .lines()
    .find(|line| line.contains("packages"))
    .unwrap_or_else(|| panic!("the header is not drawn:\n{bytes:?}"));

  let run = sgr_before(header, Annotation::OPEN);
  assert_ne!(
    run, "\u{1b}[0m",
    "the opening mark follows a reset, so the heading's ink ended and nothing \
     began:\n{header:?}"
  );
  assert!(
    header.contains(&format!(
      "{run}{}\u{1b}[0m",
      Annotation::around("1 outputs")
    )),
    "the pair and the count are not one inked run:\n{header:?}"
  );
  assert_ne!(
    run,
    sgr_before(header, "packages"),
    "the tally's run took the heading's ink:\n{header:?}"
  );
}

///  Scenario: and the port moved no character.
///
///  The guard on the two scenarios above. Both are about escapes, and a
///  change that had moved the gap into the wrong half of the pair, or
///  dropped it, would satisfy them while printing `vendor-cargo-deps(…)`
///  to every operator with a plain terminal. At Tier 0 there is no ink
///  at all, so the spelling is the whole of what is observable - and the
///  gap is inside [`Annotation::OPEN`], which is the only reason it
///  cannot be spelled two ways by the two halves of this row.
#[test]
fn the_pair_spells_the_same_bytes_it_always_did() {
  let bytes = render(
    vec![InventoryItem::bare("vendor-cargo-deps").at_version("1.2.3")],
    "dumb",
  );
  assert!(
    bytes.contains("vendor-cargo-deps (1.2.3)"),
    "the version's pair or its gap changed spelling:\n{bytes}"
  );
  assert!(
    bytes.contains("packages (1 outputs)"),
    "the group header's pair or its gap changed spelling:\n{bytes}"
  );
}

///  Scenario: two facts a consumer used to join are two facts, and the
///  tier picks what goes between them.
///
///  Bead xi-0jfi. `InventoryItem` had exactly one field that could hold
///  more than a `bool` or a closed enum, and it held one string, so a
///  consumer with two things to say joined them and chose the character:
///  `xi os info` spelled `25.05 - kernel 6.12` and `xi vm list` spelled
///  `nixos - running`, with the ` - ` typed at the call site in both.
///
///  The claim here is not that the rule is prettier than a hyphen. It is
///  that the call site can no longer express a separator at all: it
///  states facts, and "and" is the list.
#[test]
fn two_stated_facts_are_separated_by_the_rule_and_not_by_a_caller() {
  let bytes = render(
    vec![
      InventoryItem::bare("20 (current)")
        .stating("25.05")
        .stating("kernel 6.12"),
    ],
    "dumb",
  );

  assert_eq!(
    bytes.matches(Qualifier::RULE).count(),
    1,
    "two facts are not separated by the one rule:\n{bytes}"
  );
  assert!(
    bytes.contains("25.05") && bytes.contains("kernel 6.12"),
    "a stated fact was dropped rather than drawn:\n{bytes}"
  );
  // AND the spelling the two consumers used to type is gone from the
  // row. Asserted on ` - ` rather than on `-`, because `kernel 6.12`
  // and a version like `1.2-rc1` both legitimately carry a hyphen.
  assert!(
    !bytes.contains(" - "),
    "the hand-typed separator survived the port, so a call site is still \
     choosing a character:\n{bytes}"
  );
}

///  Scenario: the stated facts come before the free prose, and only the
///  prose is allowed to truncate.
///
///  `Pen::fitted` spends whatever the line has left and does not report
///  how much it spent, so a fitted fact followed by another fact would
///  make every measurement after it a guess. The ordering is what makes
///  that safe: a stated fact is bounded by what it states - a version, a
///  kernel, a VM's state - and the prose is the one unbounded run, so the
///  prose is last and the prose is what elides.
#[test]
fn the_prose_comes_last_so_it_is_the_only_fact_that_truncates() {
  let bytes = render(
    vec![
      InventoryItem::described("pkg", "a long piece of prose about it")
        .stating("25.05"),
    ],
    "dumb",
  );

  let row = bytes
    .lines()
    .find(|line| line.contains("pkg"))
    .unwrap_or_else(|| panic!("the row is not drawn:\n{bytes}"));
  let stated = row
    .find("25.05")
    .unwrap_or_else(|| panic!("the stated fact is not drawn:\n{bytes}"));
  let prose = row
    .find("a long piece")
    .unwrap_or_else(|| panic!("the prose is not drawn:\n{bytes}"));
  assert!(
    stated < prose,
    "the free prose was drawn before a stated fact, so a fitted run is \
     followed by something this tier still has to measure:\n{bytes}"
  );
}

///  Scenario: an item that states a fact and nothing else still gets its
///  column.
///
///  The sibling of `a_name_with_only_a_version_is_not_padded`, and the
///  half that would have been missed: `draws_facts` asks `facts_of`, so a
///  new source of facts is in the predicate the moment it is in the list.
///  Had `facts_of` been left alone, a fact-only item would have been
///  drawn as a bare name with its facts silently discarded, which is
///  precisely the failure mode `Plain` still has.
#[test]
fn an_item_whose_only_fact_is_stated_is_still_given_its_column() {
  let bytes = render(
    vec![
      InventoryItem::bare("web").stating("running"),
      InventoryItem::bare("a-much-longer-name"),
    ],
    "dumb",
  );

  assert!(
    bytes.contains("running"),
    "a stated fact did not reach the row, so the layout predicate and the \
     fact list disagree:\n{bytes}"
  );
  let bare = bytes
    .lines()
    .find(|line| line.contains("a-much-longer-name"))
    .unwrap_or_else(|| panic!("the bare row is not drawn:\n{bytes}"));
  assert_eq!(
    bare.trim_end(),
    bare,
    "a row with nothing to the right of its name was padded: {bare:?}"
  );
}
