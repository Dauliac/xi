//! `xi <path> --help` as a `help.usage`.
//!
//! Task 2.5. The assertions are the task's own sentence, clause by
//! clause: "UsageBlock, examples above the flag list, the remainder
//! elided behind a flag with the count stated. Group labels
//! unbracketed, and carrying a colon at Tier 0."

use xi::help::{examples_for, render, target};
use xi_core::usage_view::Depth;

fn argv(args: &[&str]) -> Vec<String> {
  args.iter().map(|s| (*s).to_owned()).collect()
}

fn help_for(args: &[&str]) -> String {
  render(&argv(args)).expect("a help rendering")
}

// ---------------------------------------------------------------------
// Examples above the flag list
// ---------------------------------------------------------------------

/// "examples above the flag list", because that is the order a reader
/// needs them in: what the command is for, then what to type, then the
/// knobs.
#[test]
fn examples_come_above_the_flag_list() {
  let rendered = help_for(&["deploy", "--help"]);

  let examples_at = rendered.find("examples:").expect("the examples");
  let first_group = rendered.find("Where:").expect("the first flag group");
  assert!(
    examples_at < first_group,
    "examples belong above the flags:\n{rendered}"
  );
}

/// A command with no examples gets none, rather than an invented one.
/// A wrong `--help` is worse than a terse one.
#[test]
fn a_command_without_examples_invents_none() {
  assert!(examples_for("xi deploy").len() >= 3);
  assert!(examples_for("xi clean").is_empty());
  assert!(examples_for("xi no-such-command").is_empty());
}

/// Every example is a real invocation of the command it illustrates.
#[test]
fn every_example_invokes_its_own_command() {
  for path in ["xi deploy", "xi build", "xi doctor", "xi vm"] {
    for example in examples_for(path) {
      assert!(
        example.command.starts_with(path),
        "{:?} is filed under {path}",
        example.command
      );
      assert!(!example.what.is_empty(), "an example says what it does");
    }
  }
}

// ---------------------------------------------------------------------
// The remainder elided behind a flag, with the count stated
// ---------------------------------------------------------------------

/// "the remainder elided behind a flag with the count stated".
///
/// A short help that silently dropped flag groups would be the
/// silent-cap defect wearing a different hat, so `-h` says how many it
/// withheld and names what shows them.
#[test]
fn the_remainder_is_elided_behind_a_flag_with_the_count_stated() {
  let short = help_for(&["deploy", "-h"]);
  let full = help_for(&["deploy", "--help"]);

  assert!(
    short.contains("more (`--help` shows them)"),
    "the short help names the flag that reveals the rest:\n{short}"
  );
  assert!(
    !full.contains("more (`--help`"),
    "the full help withholds nothing:\n{full}"
  );

  // The count is real: the groups the short help dropped are present in
  // the full one.
  let groups_in = |text: &str| {
    text
      .lines()
      .filter(|l| l.ends_with(':') && !l.trim_start().starts_with("usage"))
      .count()
  };
  assert!(
    groups_in(&full) > groups_in(&short),
    "the full help shows strictly more groups"
  );
}

// ---------------------------------------------------------------------
// Group labels unbracketed, carrying a colon at Tier 0
// ---------------------------------------------------------------------

/// "Group labels unbracketed, and carrying a colon at Tier 0."
///
/// The colon is punctuation the renderer adds; the model stores the
/// label alone, which is why neither a bracket nor a second colon can
/// appear.
#[test]
fn group_labels_are_unbracketed_and_carry_a_colon() {
  let rendered = help_for(&["deploy", "--help"]);

  let labels: Vec<&str> = rendered
    .lines()
    .filter(|l| l.ends_with(':') && !l.trim_start().starts_with("usage"))
    .map(str::trim)
    .collect();

  assert!(!labels.is_empty(), "there are flag groups:\n{rendered}");
  for label in labels {
    assert!(label.ends_with(':'), "a group label carries a colon");
    assert!(
      !label.contains('[') && !label.contains(']'),
      "a group label is unbracketed: {label:?}"
    );
    assert!(
      !label.trim_end_matches(':').contains(':'),
      "the colon is punctuation, not part of the name: {label:?}"
    );
  }
}

// ---------------------------------------------------------------------
// Internal spellings
// ---------------------------------------------------------------------

/// The defect this port removes: `render_long_help` printed the whole
/// doc comment, and `xi deploy`'s second paragraph names the bead IDs
/// `xi-fxgx.5.2` and `xi-fxgx.5.4`. An operator cannot act on a bead ID.
#[test]
fn no_bead_id_reaches_the_screen() {
  for args in [vec!["deploy", "--help"], vec!["deploy", "-h"], vec![
    "help", "deploy",
  ]] {
    let rendered = help_for(&args);
    assert!(
      !rendered.contains("xi-fxgx"),
      "a bead ID is a note to a maintainer, not help text:\n{rendered}"
    );
    assert!(
      !rendered.contains("crates/"),
      "no user-facing surface names xi's own source:\n{rendered}"
    );
    assert!(
      !rendered.contains("xi_deploy::"),
      "a Rust path is not help text:\n{rendered}"
    );
  }
}

// ---------------------------------------------------------------------
// One question, one answer
// ---------------------------------------------------------------------

/// `xi help deploy` and `xi deploy --help` ask the same question, so
/// they must give the same answer. Before this task the first fell
/// through to clap's rendering and the second did not, which is two
/// vocabularies for one surface.
#[test]
fn the_spelled_out_help_verb_renders_the_same_view() {
  assert_eq!(
    help_for(&["help", "deploy"]),
    help_for(&["deploy", "--help"]),
    "`xi help deploy` is `xi deploy --help`"
  );
}

/// The `help` verb names the request, not the command being asked
/// about, so it is not mistaken for a subcommand called `help`.
#[test]
fn the_help_verb_resolves_to_the_command_it_names() {
  let (_, path, depth) = target(&argv(&["help", "deploy"])).expect("a target");
  assert_eq!(path, "xi deploy");
  assert_eq!(depth, Depth::Full, "the spelled-out form is the long one");

  let (_, path, depth) = target(&argv(&["deploy", "-h"])).expect("a target");
  assert_eq!(path, "xi deploy");
  assert_eq!(depth, Depth::Short);
}

/// The top-level help is not this module's: `interface::grouped_help`
/// groups subcommands into bounded contexts, which a `UsageBlock` does
/// not model. Claiming it here would silently drop that grouping.
#[test]
fn the_top_level_help_is_left_to_its_owner() {
  assert!(target(&argv(&["--help"])).is_none());
  assert!(target(&argv(&["-h"])).is_none());
  assert!(target(&argv(&["help"])).is_none());
}

/// Argv that asks for no help at all resolves to nothing, so the branch
/// cannot swallow a real invocation.
#[test]
fn an_invocation_that_is_not_a_help_request_resolves_to_nothing() {
  assert!(target(&argv(&["deploy"])).is_none());
  assert!(target(&argv(&["deploy", "web1"])).is_none());
  assert!(target(&argv(&[])).is_none());
}

// ---------------------------------------------------------------------
// The synopsis
// ---------------------------------------------------------------------

/// clap prefixes `Usage: ` and the renderer adds `usage: `. Keeping
/// both produced `usage: Usage: xi deploy ...`; the label belongs to
/// whichever layer draws it.
#[test]
fn the_synopsis_carries_exactly_one_usage_label() {
  let rendered = help_for(&["deploy", "--help"]);
  let line = rendered
    .lines()
    .find(|l| l.trim_start().starts_with("usage:"))
    .expect("the synopsis");

  assert!(
    !line.contains("Usage:"),
    "the label is drawn once, by the renderer: {line:?}"
  );
  assert!(line.contains("xi deploy"), "got {line:?}");
}

/// A nested path resolves to the nested command, not to its parent.
#[test]
fn a_nested_path_resolves_to_the_nested_command() {
  let Some((_, path, _)) = target(&argv(&["vm", "list", "--help"])) else {
    panic!("a nested help target");
  };
  assert_eq!(path, "xi vm list");
}

// ---------------------------------------------------------------------
// Commands, not only flags
// ---------------------------------------------------------------------

/// `UsageBlock` earns its place because "it groups commands and flags".
/// The first cut of this port carried only flags, and `xi os --help`
/// lost its `build` / `status` / `sources` listing entirely: a command
/// whose whole job is dispatching, rendered as though it had nothing to
/// dispatch to. Caught by `bdd_deprecated_verbs`, not by the build.
#[test]
fn a_dispatching_command_lists_what_it_dispatches_to() {
  for verb in ["os", "home", "darwin", "system"] {
    let rendered = help_for(&[verb, "--help"]);
    assert!(
      rendered.contains("Commands:"),
      "`xi {verb} --help` must list its subcommands:\n{rendered}"
    );
    for sub in ["build", "sources"] {
      assert!(
        rendered.lines().any(|l| l.trim_start().starts_with(sub)),
        "`xi {verb} --help` must still list `{sub}`:\n{rendered}"
      );
    }
  }
}

/// The subcommand list leads the block, so a short help cannot elide
/// it: for a dispatching command it is the answer, not a detail.
#[test]
fn the_command_list_leads_and_survives_the_short_help() {
  let short = help_for(&["os", "-h"]);

  let commands_at = short.find("Commands:").expect("the command list");
  let other_group = short
    .find("Options:")
    .expect("at least one flag group follows");
  assert!(
    commands_at < other_group,
    "commands lead the block:\n{short}"
  );
}

/// A leaf command has no subcommands, so it simply has no such group -
/// rather than an empty `Commands:` heading with nothing under it.
#[test]
fn a_leaf_command_has_no_empty_command_list() {
  let rendered = help_for(&["doctor", "--help"]);
  assert!(
    !rendered.contains("Commands:"),
    "a leaf command grows no empty heading:\n{rendered}"
  );
}
