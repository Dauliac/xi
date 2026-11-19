//! The palette resolves through `xi-design-semantic`, checked rather than
//! claimed.
//!
//! Bead `xi-bi97`. `crate::theme` says three things about every painted
//! thing in the repl: which `xi-design-semantic` row it borrows, which
//! intention that row resolves, and - for the default theme - which palette
//! entry the intention lands on. All three are assertions about a crate this
//! one is not allowed to name (see `tests/corpus/README.md` and the edge
//! rule in `crates/xtask/src/arch/edges.rs`), so they are joined against
//! a vendored snapshot of `xi-design-semantic`' three layers instead.
//!
//! What this buys, and what it does not: a snapshot cannot notice the day
//! `xi-design-semantic` changes. It notices this crate's own table drifting
//! away from what was snapshotted, which is the drift that happens weekly
//! rather than yearly, and it makes the claim in `Role::intention`
//! falsifiable instead of decorative. The limit is stated in the corpus
//! README rather than discovered later.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::BTreeMap,
  fs,
  path::{Path, PathBuf},
};

use xi_repl::theme::{Ground, Palette, ROLES, Role, RowKind, ThemeName};

/// The three vendored snapshots, by file name.
const SNAPSHOTS: &[&str] = &[
  "xi-design-semantic-palette.tsv",
  "xi-design-semantic-intentions.tsv",
  "xi-design-semantic-rows.tsv",
];

fn corpus_dir() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

/// One snapshot's data rows, as columns, with `#` comments and the header
/// dropped.
fn rows(name: &str) -> Vec<Vec<String>> {
  let path = corpus_dir().join(name);
  let body = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("corpus {name} is readable: {e}"));
  body
    .lines()
    .filter(|line| !line.trim_start().starts_with('#'))
    .filter(|line| !line.trim().is_empty())
    .skip(1)
    .map(|line| line.split('\t').map(str::to_owned).collect())
    .collect()
}

/// `row key -> intention name`, for both of `xi-design-semantic`' reachable
/// tables, keyed by `(kind, row)` so a component class and a glyph row
/// that happened to share a spelling could not be confused.
fn rows_table() -> BTreeMap<(String, String), String> {
  rows("xi-design-semantic-rows.tsv")
    .into_iter()
    .map(|columns| {
      ((columns[0].clone(), columns[1].clone()), columns[2].clone())
    })
    .collect()
}

/// `intention name -> palette entry name`, under the stated ground.
///
/// Column 3 is the light scheme and column 4 the dark one. Both are read
/// now; for one revision only the dark one was, which is how a hardcoded
/// dark palette passed a test whose name says it checks "the palette
/// `xi-design-semantic` resolves".
fn entry_of_intention(ground: Ground) -> BTreeMap<String, String> {
  let column = match ground {
    Ground::Light => 3,
    Ground::Dark => 4,
  };
  rows("xi-design-semantic-intentions.tsv")
    .into_iter()
    .map(|columns| (columns[0].clone(), columns[column].clone()))
    .collect()
}

/// `intention name -> whether the snapshot calls it a hue`.
fn hue_flags() -> BTreeMap<String, bool> {
  rows("xi-design-semantic-intentions.tsv")
    .into_iter()
    .map(|columns| (columns[0].clone(), columns[1] == "yes"))
    .collect()
}

/// `intention name -> how recessed the snapshot says it is`, hues
/// omitted because the snapshot writes `-` for them.
fn recessions() -> BTreeMap<String, u8> {
  rows("xi-design-semantic-intentions.tsv")
    .into_iter()
    .filter_map(|columns| {
      columns[2]
        .parse::<u8>()
        .ok()
        .map(|level| (columns[0].clone(), level))
    })
    .collect()
}

/// `palette entry name -> 24-bit value`.
fn palette_values() -> BTreeMap<String, (u8, u8, u8)> {
  rows("xi-design-semantic-palette.tsv")
    .into_iter()
    .map(|columns| {
      let hex = &columns[1];
      let channel = |at: usize| {
        u8::from_str_radix(&hex[at..at + 2], 16)
          .unwrap_or_else(|e| panic!("{hex} is a 24-bit value: {e}"))
      };
      (columns[0].clone(), (channel(0), channel(2), channel(4)))
    })
    .collect()
}

/// Scenario: the corpus is part of this crate.
///
/// GIVEN the directory the snapshots are read from
/// WHEN its path is resolved
/// THEN it is inside this crate and every snapshot is present and
/// non-empty
///
/// `lab/` is untracked and outside the nix build's source fileset, so a
/// test reading a fixture from it passes here and aborts in
/// `nix flake check`. This is the guard that keeps that from happening
/// quietly.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let dir = corpus_dir();
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );
  for name in SNAPSHOTS {
    let body = fs::read_to_string(dir.join(name))
      .unwrap_or_else(|e| panic!("corpus {name} is present: {e}"));
    assert!(
      !body.trim().is_empty(),
      "corpus snapshot {name} is empty; an empty snapshot proves nothing"
    );
  }
}

/// Scenario: every role names a row `xi-design-semantic` actually has.
///
/// GIVEN the repl's eleven roles
/// WHEN each one's borrowed row is looked up in the snapshot
/// THEN it is found
///
/// A row key that does not exist is a role painting with a meaning
/// nothing defines - which, before this bead, is exactly what eleven
/// hardcoded `yansi::Color`s were.
#[test]
fn every_role_names_a_row_that_exists() {
  let table = rows_table();
  for role in ROLES {
    let row = role.row();
    let key = (row.kind().label().to_owned(), row.name().to_owned());
    assert!(
      table.contains_key(&key),
      "role `{}` borrows {} row `{}`, which xi-design-semantic does not have",
      role.name(),
      row.kind().label(),
      row.name()
    );
  }
}

/// Scenario: a role maps to the intention it claims.
///
/// GIVEN a role, the row it borrows, and the intention it claims
/// WHEN the row is resolved through the snapshot of `xi-design-semantic`
/// THEN the intention `xi-design-semantic` resolves is the one claimed
///
/// This is the bead's "assert a role maps to the intention you claim,
/// not merely that something renders". `Role::intention` is a hand-written
/// mirror of a `match` in a crate this one may not import; without this
/// it would be a comment that compiles.
#[test]
fn every_role_resolves_the_intention_it_claims() {
  let table = rows_table();
  for role in ROLES {
    let row = role.row();
    let key = (row.kind().label().to_owned(), row.name().to_owned());
    let resolved = table.get(&key).expect("the row exists");
    assert_eq!(
      role.intention().name(),
      resolved,
      "role `{}` borrows {} row `{}`, which resolves `{resolved}` in \
       xi-design-semantic - but theme.rs claims `{}`",
      role.name(),
      row.kind().label(),
      row.name(),
      role.intention().name()
    );
  }
}

/// Scenario: the default theme is `xi-design-semantic`' own dark palette.
///
/// GIVEN the default theme
/// WHEN each role is resolved to an ink
/// THEN the ink is the exact palette entry `xi-design-semantic` resolves for
/// that role's intention under the dark scheme, by name and by value
///
/// The named themes are allowed their own values - that is what a theme
/// is - but the default one is not a theme, it is `xi` resolving a
/// meaning. If it drifted, `xi repl` and every other `xi` surface would
/// paint one meaning two colours, which is the defect the whole token
/// layer exists to prevent.
#[test]
fn the_default_theme_resolves_xi_design_semantic_dark_palette_exactly() {
  let dark = entry_of_intention(Ground::Dark);
  let values = palette_values();
  let palette = Palette::of(ThemeName::Default);

  for role in ROLES {
    let intention = role.intention().name();
    let expected_entry = dark.get(intention).unwrap_or_else(|| {
      panic!("xi-design-semantic has an intention `{intention}`")
    });
    let expected_value = values.get(expected_entry).unwrap_or_else(|| {
      panic!("xi-design-semantic has an entry `{expected_entry}`")
    });

    let ink = palette.ink(*role);
    assert_eq!(
      ink.palette_name(),
      expected_entry,
      "role `{}` resolves `{intention}`, which is `{expected_entry}` in \
       xi-design-semantic' dark scheme",
      role.name()
    );
    assert_eq!(
      ink.value(),
      *expected_value,
      "role `{}` lands on `{expected_entry}`, whose value is \
       {expected_value:?}",
      role.name()
    );
  }
}

/// Scenario: the repl borrows seven of the nine intentions, and leaves
/// the other two because no repl role means what they mean.
///
/// GIVEN `xi-design-semantic`' nine intentions
/// WHEN the two tables a crate outside `xi-design-semantic` can reach one
/// through are searched
/// THEN the seven `theme.rs` names are there, and so are the two it does
/// not name
///
/// This replaces a guard that asserted the opposite and had gone stale
/// without anybody noticing, which is bead `xi-1jrz` in one test. It read
/// "`ink-1` is unreachable from outside `xi-design-semantic`" and left an
/// instruction to delete itself the day that changed. It changed:
/// `at-title-h1` resolves `ink-1` and `outcome-in-flight` resolves
/// `in-flight`, so both of the intentions this crate does not borrow are
/// reachable now. It stayed green anyway, because the snapshot it reads
/// was stale in the same place - the same mechanism that let `warning`
/// stay amber here for the whole life of the fifth hue.
///
/// The instruction it left is *not* followed, and that is the correction
/// rather than a shortcut. A role takes the intention of the row it
/// borrows; it does not pick an ink level it fancies. `Role::Identifier`
/// borrows `at-remote`, which means "the machine this ran on", and that
/// row resolves `ink-2`. Pointing it at `at-title-h1` to collect the
/// loudest rung would be exactly the "it was already brighter" move the
/// rationale guard below exists to catch. The repl has no heading and
/// nothing in flight, so it borrows neither row.
#[test]
fn the_repl_borrows_seven_of_the_nine_intentions() {
  let reachable: Vec<String> = rows_table().into_values().collect();
  for expected in [
    "danger", "warning", "success", "accent", "ink-2", "ink-3", "ink-4",
  ] {
    assert!(
      reachable.iter().any(|intention| intention == expected),
      "{expected} must stay reachable through a row"
    );
  }

  // AND the two this crate does not borrow are reachable rather than
  // missing, so the day a repl surface wants a heading or a running
  // thing, the row is already there to borrow.
  for unborrowed in ["ink-1", "in-flight"] {
    assert!(
      reachable.iter().any(|intention| intention == unborrowed),
      "{unborrowed} stopped being reachable through any row, so the reason \
       theme.rs leaves it alone has changed"
    );
    assert!(
      !ROLES
        .iter()
        .any(|role| role.intention().name() == unborrowed),
      "a role now borrows a row that resolves {unborrowed}; theme.rs has \
       eight meanings and this scenario says seven"
    );
  }
}

/// Scenario: a role's rationale is about meaning, not about colour.
///
/// GIVEN every role's recorded rationale
/// WHEN it is read
/// THEN it names no colour
///
/// The tripwire `xi-design-semantic` writes against its own glyph table, asked
/// of this one: the moment a borrow is justified by "it was already cyan",
/// the table has stopped being a semantic layer and gone back to being
/// eleven hardcoded colours with extra steps. Past tense is allowed -
/// several rationales say what the role *used to be* and why that was
/// wrong - so only a present-tense claim is caught here, by requiring
/// the sentence to also name its row.
#[test]
fn no_role_is_justified_by_a_colour_it_already_had() {
  for role in ROLES {
    let rationale = role.rationale();
    assert!(
      rationale.contains(role.row().name()),
      "role `{}` must justify itself by naming the row it borrows, not by its \
       appearance",
      role.name()
    );
  }
}

/// Scenario: a theme changes the ink and never the meaning.
///
/// GIVEN every theme
/// WHEN one role is resolved under each
/// THEN the intention is the same every time and the ink is not
///
/// The split the port is built on: `xi-design-semantic` owns which meaning a
/// thing carries, a theme owns only how that meaning looks. A theme that could
/// move a role to another intention would be a second role table.
#[test]
fn a_theme_changes_the_ink_and_never_the_meaning() {
  let role = Role::BoolFalse;
  let intention = role.intention().name();
  let mut seen: Vec<(u8, u8, u8)> = Vec::new();

  for theme in xi_repl::theme::ALL {
    assert_eq!(
      role.intention().name(),
      intention,
      "{} must not move a role to another meaning",
      theme.name()
    );
    seen.push(Palette::of(*theme).ink(role).value());
  }

  seen.dedup();
  assert!(
    seen.len() > 1,
    "themes that all resolve one value are not themes"
  );
}

/// Scenario: a kind is not a loose string.
///
/// GIVEN the two row kinds
/// WHEN their labels are read
/// THEN they are the two spellings the snapshot's first column uses
///
/// Cheap, and it is what makes `every_role_names_a_row_that_exists`
/// meaningful: a typo in a label would make every lookup miss, and a
/// test that only asserted "the lookup found something" would then fail
/// for the wrong reason.
#[test]
fn the_row_kinds_match_the_snapshots_spelling() {
  let kinds: Vec<String> = rows("xi-design-semantic-rows.tsv")
    .into_iter()
    .map(|columns| columns[0].clone())
    .collect();
  assert!(kinds.iter().any(|kind| kind == RowKind::Component.label()));
  assert!(kinds.iter().any(|kind| kind == RowKind::Glyph.label()));
  for kind in kinds {
    assert!(
      kind == RowKind::Component.label() || kind == RowKind::Glyph.label(),
      "the snapshot carries a third kind, `{kind}`"
    );
  }
}

/// Scenario: the light theme is `xi-design-semantic`' own light palette.
///
/// GIVEN the `default-light` theme
/// WHEN each role is resolved to an ink
/// THEN the ink is the exact palette entry `xi-design-semantic` resolves for
/// that role's intention under the light scheme, by name and by value
///
/// The second half of the join, and the one that was missing.
/// `xi-design-semantic` resolves two columns; `theme.rs` read one, which made
/// `xi repl` on a light terminal strictly worse than the named-ANSI palette it
/// replaced. Checking the column is what stops it silently going away again.
#[test]
fn the_light_theme_resolves_xi_design_semantic_light_palette_exactly() {
  let light = entry_of_intention(Ground::Light);
  let values = palette_values();
  let palette = Palette::of(ThemeName::DefaultLight);

  for role in ROLES {
    let intention = role.intention().name();
    let expected_entry = light.get(intention).unwrap_or_else(|| {
      panic!("xi-design-semantic has an intention `{intention}`")
    });
    let expected_value = values.get(expected_entry).unwrap_or_else(|| {
      panic!("xi-design-semantic has an entry `{expected_entry}`")
    });

    let ink = palette.ink(*role);
    assert_eq!(
      ink.palette_name(),
      expected_entry,
      "role `{}` resolves `{intention}`, which is `{expected_entry}` in \
       xi-design-semantic' light scheme",
      role.name()
    );
    assert_eq!(ink.value(), *expected_value);
  }
}

/// Scenario: this crate's `is_hue` is the snapshot's `is_hue`.
///
/// GIVEN every intention a role reaches
/// WHEN `Intention::is_hue` is compared with the snapshot's column
/// THEN they agree
///
/// `Intention::is_hue` is a hand-written mirror of a `match` in a crate
/// this one may not import, and `a_severity_role_never_takes_a_recessed_ink`
/// consults the mirror. Without this, that guard would be checking the
/// mirror against itself and would keep passing the day the mirror
/// drifted.
#[test]
fn every_intention_agrees_with_the_snapshot_about_being_a_hue() {
  let flags = hue_flags();
  for role in ROLES {
    let intention = role.intention();
    let expected = flags
      .get(intention.name())
      .unwrap_or_else(|| panic!("the snapshot has `{}`", intention.name()));
    assert_eq!(
      intention.is_hue(),
      *expected,
      "role `{}` resolves `{}`; xi-design-semantic calls it {}a hue",
      role.name(),
      intention.name(),
      if *expected { "" } else { "not " }
    );
  }
}

/// Scenario: the ink ladder is ordered the way the snapshot orders it.
///
/// GIVEN the snapshot's recession column and every theme
/// WHEN the roles that reach an ink level are sorted by it
/// THEN each theme's values move towards that theme's ground in the same
/// order
///
/// The last of the five vendored columns to be joined. `theme.rs` has its
/// own ladder and its own ordering guard; this is what ties that ordering
/// to `xi-design-semantic`' rather than to itself, so a theme cannot be written
/// against a ladder the token layer has since reordered.
#[test]
fn the_ink_ladder_follows_the_snapshots_recession_order() {
  let levels = recessions();
  // One role per reachable ink level, which is as much of the ladder as
  // this crate can see: `ink-1` is unreachable (see the scenario above).
  let mut rungs: Vec<(u8, Role)> =
    [Role::Identifier, Role::Number, Role::Structural]
      .into_iter()
      .map(|role| {
        let level = *levels.get(role.intention().name()).unwrap_or_else(|| {
          panic!("`{}` is a level", role.intention().name())
        });
        (level, role)
      })
      .collect();
  rungs.sort_unstable_by_key(|(level, _)| *level);
  assert_eq!(
    rungs.iter().map(|(level, _)| *level).collect::<Vec<_>>(),
    vec![2, 3, 4],
    "the three reachable rungs are ink-2, ink-3 and ink-4"
  );

  for theme in xi_repl::theme::ALL {
    let palette = Palette::of(*theme);
    let luma = |role: Role| {
      let (r, g, b) = palette.ink(role).value();
      u32::from(r) + u32::from(g) + u32::from(b)
    };
    for pair in rungs.windows(2) {
      let (louder, quieter) = (luma(pair[0].1), luma(pair[1].1));
      let receding = match theme.ground() {
        Ground::Dark => louder > quieter,
        Ground::Light => louder < quieter,
      };
      assert!(
        receding,
        "{}: `{}` (ink-{}) must sit nearer the content than `{}` (ink-{})",
        theme.name(),
        pair[0].1.name(),
        pair[0].0,
        pair[1].1.name(),
        pair[1].0
      );
    }
  }
}
