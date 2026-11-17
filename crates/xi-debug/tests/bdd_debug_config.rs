//! The `[debug]` table, and what it refuses.
//!
//! Task 11.5 of `openspec/changes/xi-output-design-system/tasks.md`,
//! bead `xi-l5pq.12.5`. The requirement is in the `xi-output-debug`
//! delta:
//!
//! > The session's behaviour MUST be configurable from `.xi.toml`,
//! > following the existing rule that every flag has a config key and
//! > every key has a flag.
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # The flag half of the rule
//!
//! There is no `xi debug` subcommand in this change. Section 11 of
//! `tasks.md` has five tasks and none of them wires one, so the keys are
//! declared here and the flags arrive with the command that would carry
//! them. The pairing is asserted in the one direction that is currently
//! true: every key is spelled the way a flag would be derived from it,
//! so the day the command lands there is nothing to rename.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{collections::BTreeSet, num::NonZeroUsize, path::Path};

use xi_debug::{
  DEBUG_KEYS,
  DEBUG_TABLE_KEYS,
  DebugConfig,
  PathMode,
  written_order,
};

fn file() -> &'static Path {
  Path::new(".xi.toml")
}

fn load(raw: &str) -> DebugConfig {
  DebugConfig::from_toml_str(file(), raw).expect("the table loads")
}

fn refuse(raw: &str) -> xi_debug::ConfigError {
  DebugConfig::from_toml_str(file(), raw).expect_err("the table is refused")
}

// ---------------------------------------------------------------------
// Scenario: scalars precede sub-tables
// ---------------------------------------------------------------------

#[test]
fn scalars_precede_sub_tables() {
  // The hazard first, measured rather than asserted. TOML does not
  // report a scalar written below a sub-table header as an error. It
  // reads it as a key of the sub-table, silently, and both the writer
  // and the reader are working correctly while doing it.
  let hazard = "\
[debug]
recap-lines = 12

[debug.secrets]
token = \"x\"
min-reference-chars = 9
";
  let doc = hazard
    .parse::<toml_edit::DocumentMut>()
    .expect("the hazard is valid TOML");
  let debug = doc["debug"].as_table().expect("[debug] is a table");
  assert!(
    debug.get("min-reference-chars").is_none(),
    "the scalar did not land where it looks like it did"
  );
  assert!(
    debug["secrets"]["min-reference-chars"].is_integer(),
    "the scalar landed in the sub-table, which is the hazard"
  );

  // GIVEN the debug configuration table
  // WHEN it is written
  // THEN scalar keys appear before any sub-table. By construction:
  // `written_order` is the scalars chained to the sub-tables, so every
  // scalar's position is below every sub-table's and there is no
  // ordering for a writer to get wrong.
  //
  // This loop is vacuous today, because `DEBUG_TABLE_KEYS` is empty,
  // and saying so is the honest half: what carries the scenario right
  // now is the hazard above and the "no sub-table is written at all"
  // assertion below. The loop is what starts failing the day a
  // sub-table is added in the wrong place.
  let order = written_order();
  for scalar in DEBUG_KEYS {
    for table in DEBUG_TABLE_KEYS {
      let scalar_at = order.iter().position(|k| k == scalar);
      let table_at = order.iter().position(|k| k == table);
      assert!(
        scalar_at < table_at,
        "`{scalar}` is written after the sub-table `{table}`"
      );
    }
  }

  // AND the two lists are disjoint, because a key that is in both is a
  // key whose position the rule cannot decide.
  let scalars: BTreeSet<&&str> = DEBUG_KEYS.iter().collect();
  let tables: BTreeSet<&&str> = DEBUG_TABLE_KEYS.iter().collect();
  assert!(scalars.is_disjoint(&tables));
  assert_eq!(order.len(), DEBUG_KEYS.len() + DEBUG_TABLE_KEYS.len());

  // AND the document xi writes has no sub-table at all today, so no
  // scalar in it can land in one. This is the assertion with teeth: it
  // fails the day a sub-table is written without being registered.
  let written = DebugConfig::default().to_toml();
  assert!(written.contains("[debug]"), "{written}");
  assert!(!written.contains("[debug."), "{written}");
  for scalar in DEBUG_KEYS {
    assert!(written.contains(scalar), "`{scalar}` is not written");
  }
}

#[test]
fn what_is_written_is_what_is_read_back() {
  // The control for the writer: a `to_toml` that emitted nothing, or
  // emitted keys nobody accepts, would satisfy the ordering test above.
  let config = DebugConfig {
    path_mode:           PathMode::Build,
    min_reference_chars: NonZeroUsize::new(11).unwrap(),
    recap_lines:         NonZeroUsize::new(3).unwrap(),
  };
  assert_eq!(load(&config.to_toml()), config);
  assert_eq!(
    load(&DebugConfig::default().to_toml()),
    DebugConfig::default()
  );
}

// ---------------------------------------------------------------------
// Scenario: a mode with a plausible third value is not a boolean
// ---------------------------------------------------------------------

#[test]
fn a_mode_with_a_plausible_third_value_is_not_a_boolean() {
  // GIVEN the path mode setting
  // WHEN it is typed
  // THEN it is a string rather than a boolean.
  for mode in PathMode::ALL {
    let raw = format!("[debug]\npath-mode = \"{}\"\n", mode.key());
    assert_eq!(load(&raw).path_mode, mode);
  }

  // A boolean is refused rather than read as "augment, yes", which is
  // what makes the typing a rule instead of a preference.
  let refused = refuse("[debug]\npath-mode = true\n");
  assert_eq!(refused.key, "path-mode");
  assert_eq!(refused.line, 2);
  assert!(refused.message.contains("must be a string"), "{refused}");
  assert!(refused.message.contains("boolean"), "{refused}");

  // AND a name no mode answers to is refused too, listing the ones that
  // would have worked: a third mode is plausible, so an operator who
  // guessed at one deserves the set rather than a shrug.
  let refused = refuse("[debug]\npath-mode = \"both\"\n");
  assert_eq!(refused.key, "path-mode");
  for mode in PathMode::ALL {
    assert!(refused.message.contains(mode.key()), "{refused}");
  }

  // AND the control, twice over. The mode is a string because it is a
  // name, not because every key is a string: a count typed as one is
  // refused.
  let refused = refuse("[debug]\nrecap-lines = \"12\"\n");
  assert_eq!(refused.key, "recap-lines");
  assert!(refused.message.contains("must be an integer"), "{refused}");

  // And a boolean is a value TOML can carry here, so the refusal above
  // is the reader's decision rather than the parser's.
  assert!(
    "[debug]\npath-mode = true\n"
      .parse::<toml_edit::DocumentMut>()
      .is_ok()
  );
}

#[test]
fn a_mode_has_more_than_two_values_available_to_it() {
  // The shape argument, stated where it can fail. A boolean has exactly
  // two inhabitants and no room; the point of a name is that the third
  // costs one line here rather than a replaced key in every file that
  // set it.
  assert!(PathMode::ALL.len() >= 2);
  let names: BTreeSet<&str> = PathMode::ALL.iter().map(|m| m.key()).collect();
  assert_eq!(names.len(), PathMode::ALL.len(), "two modes share a name");
  for name in names {
    assert!(name != "true" && name != "false", "`{name}` is a boolean");
  }
}

// ---------------------------------------------------------------------
// Scenario: an unknown key is an error
// ---------------------------------------------------------------------

#[test]
fn an_unknown_key_is_an_error() {
  // GIVEN a configuration containing a misspelled key
  let raw = "\
[debug]
path-mode = \"build\"
recap_lines = 12
";

  // WHEN it is loaded
  let refused = refuse(raw);

  // THEN loading fails naming the key, rather than silently ignoring
  // it. The key is a field, so it is named whatever a renderer does
  // with the message around it.
  assert_eq!(refused.key, "recap_lines");
  assert_eq!(refused.line, 3, "the line is the key's, not the table's");
  assert!(refused.message.contains("recap_lines"), "{refused}");
  assert!(refused.message.contains("[debug]"), "{refused}");

  // AND the misspelling is close enough to be the realistic one: the
  // snake_case spelling of a kebab-case key. A reader that accepted
  // both would make the two spellings two keys.
  assert!(DEBUG_KEYS.contains(&"recap-lines"));
  assert!(!DEBUG_KEYS.contains(&"recap_lines"));

  // AND a sub-table nobody declared is refused the same way, because
  // `DEBUG_TABLE_KEYS` is empty and the check reads both lists.
  let refused = refuse("[debug]\n[debug.secrets]\ntoken = \"x\"\n");
  assert_eq!(refused.key, "secrets");
}

#[test]
fn a_declared_key_is_not_an_error_and_a_missing_table_is_not_either() {
  // The positive control. A reader that rejected everything would
  // satisfy the test above, and would make the table unusable.
  assert_eq!(
    load("[debug]\nrecap-lines = 12\n").recap_lines,
    NonZeroUsize::new(12).unwrap()
  );
  for key in DEBUG_KEYS {
    let raw = match *key {
      "path-mode" => "[debug]\npath-mode = \"build\"\n".to_owned(),
      other => format!("[debug]\n{other} = 9\n"),
    };
    DebugConfig::from_toml_str(file(), &raw)
      .unwrap_or_else(|e| panic!("`{key}` was refused: {e}"));
  }

  // A document with no `[debug]` table yields the defaults, so a
  // `.xi.toml` that predates this capability keeps working.
  assert_eq!(load(""), DebugConfig::default());
  assert_eq!(
    load("[sources]\nbranch = \"main\"\n"),
    DebugConfig::default()
  );

  // And a partial table keeps the defaults for what it did not set.
  let partial = load("[debug]\nrecap-lines = 4\n");
  assert_eq!(partial.recap_lines, NonZeroUsize::new(4).unwrap());
  assert_eq!(
    partial.min_reference_chars,
    DebugConfig::MIN_REFERENCE_CHARS
  );
  assert_eq!(partial.path_mode, PathMode::default());
}

#[test]
fn a_count_of_zero_is_refused_rather_than_rounded_up() {
  // The keys are `NonZeroUsize` in the model, so the reader has to
  // decide what a `0` in the file means. It means an error: a recap
  // budget of zero is a prompt with no context above it, and a minimum
  // prefix of zero accepts the empty prefix, which matches everything.
  for key in ["recap-lines", "min-reference-chars"] {
    for value in ["0", "-1"] {
      let refused = refuse(&format!("[debug]\n{key} = {value}\n"));
      assert_eq!(refused.key, key);
      assert!(refused.message.contains("greater than zero"), "{refused}");
    }
  }
}

// ---------------------------------------------------------------------
// Every key is spelled the way a flag would be
// ---------------------------------------------------------------------

#[test]
fn every_key_is_spelled_the_way_its_flag_would_be() {
  // The half of "every flag has a key and every key has a flag" that
  // can be true before the command exists. A key in snake_case would
  // have to be renamed the day a flag is derived from it, and renaming
  // a configuration key breaks every file that set it.
  for key in written_order() {
    assert!(!key.contains('_'), "`{key}` is not kebab-case");
    assert_eq!(key.to_ascii_lowercase(), key, "`{key}` is not lowercase");
    assert!(!key.starts_with('-') && !key.ends_with('-'), "`{key}`");
    assert!(
      key.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
      "`{key}` holds something a flag cannot"
    );
  }
}
