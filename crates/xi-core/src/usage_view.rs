//! `--help` as a `help.usage`.
//!
//! The sixth consumer port. It reads a [`clap::Command`] and returns a
//! [`UsageBlock`]; clap stays the definition of the CLI, and stops being
//! the definition of how the CLI *looks*.
//!
//! # Why the short about, not the long one
//!
//! `render_long_help` prints `long_about`, which for a `#[derive(Parser)]`
//! command is the whole doc comment. `xi deploy --help` therefore opened
//! with two paragraphs, the second of which reads:
//!
//! ```text
//! `deploy-legacy` and `push` (xi-fxgx.5.2's other two deprecated verbs)
//! are removed from the CLI entirely (xi-fxgx.5.4, past the deprecation
//! window); ...
//! ```
//!
//! Those are bead IDs. They are notes to whoever maintains the enum, and
//! "internal spellings MUST NOT reach the screen" covers them exactly:
//! an operator reading `--help` cannot act on `xi-fxgx.5.4`. [`about`]
//! takes the short `about` - the doc comment's first paragraph, which is
//! the sentence written for a reader - and leaves the rest to `rustdoc`,
//! where it was always aimed.
//!
//! # Why the groups are clap's own headings
//!
//! `help_heading` is already how this CLI groups its flags ("Where",
//! "How", "What"), and clap already knows which heading each argument
//! carries. Re-deriving the grouping here would be a second answer to a
//! question that already has one. The label is stored unbracketed and
//! without its colon: the colon is punctuation the renderer adds at
//! Tier 0, not part of the name.

use core::fmt::Write as _;

use xi_view::{
  Elision,
  ElisionReason,
  Example,
  FlagEntry,
  FlagGroup,
  UsageBlock,
};

/// The flag that reveals the groups a short help withholds.
///
/// Named here rather than at the call site because the elision states
/// it: an inventory that hides something has to name the flag that
/// shows it, and the name and the behaviour have to come from one
/// place.
pub const REVEAL_FLAG: &str = "--help";

/// How many flag groups a short help shows before the rest become a
/// stated count.
///
/// On the module rather than in [`usage_of`]'s signature, for the same
/// reason `HealthCheck::FOLD_LIMIT` is on the component: every command's
/// help has to collapse at the same point, or `xi deploy -h` and
/// `xi build -h` become two behaviours.
pub const GROUP_LIMIT: usize = 3;

/// The groups a short help shows, and the count it withholds.
///
/// `-h` shows the first [`GROUP_LIMIT`] groups and states how many it
/// held back; `--help` shows everything. The *count* is never silently
/// dropped, which is the rule this shares with every other collapsing
/// surface in the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
  /// `-h`: the first few groups, with the rest counted.
  Short,
  /// `--help`: every group.
  Full,
}

/// The one-line synopsis, as clap renders it.
///
/// clap prefixes its own `Usage: ` label, and the renderer adds the
/// `usage: ` one. Keeping both produced `usage: Usage: xi deploy ...`.
/// The label belongs to whichever layer draws it, so the model carries
/// the synopsis alone.
fn synopsis(cmd: &mut clap::Command) -> String {
  let rendered = cmd.render_usage().to_string();
  let rendered = rendered.trim();
  rendered
    .strip_prefix("Usage:")
    .unwrap_or(rendered)
    .trim()
    .to_owned()
}

/// The sentence the command is for.
///
/// The short `about`, never `long_about`. See the module docs.
fn about(cmd: &clap::Command) -> String {
  cmd
    .get_about()
    .map(ToString::to_string)
    .unwrap_or_default()
    .trim()
    .to_owned()
}

/// The label a subcommand list carries when nothing has grouped it.
///
/// `Commands`, matching what clap called it, because that is the word
/// operators have been reading. The group leads the block: for the
/// twenty-six paths that do nothing but dispatch, the subcommand list
/// *is* the help, and the flags are a footnote.
///
/// It is also where an UNFILED command lands on a page that does group
/// its commands - see [`commands`].
pub const COMMANDS_LABEL: &str = "Commands";

/// One subcommand, as an entry.
///
/// `new`, not a literal. A subcommand carries none of the three
/// annotations an argument can: it reads no environment variable, it
/// has no default, and "required" is not a thing a verb is.
fn entry_of(sub: &clap::Command) -> FlagEntry {
  FlagEntry::new(
    sub.get_name(),
    sub
      .get_about()
      .map(ToString::to_string)
      .unwrap_or_default()
      .trim(),
  )
}

/// `cmd`'s subcommands, as one group per bounded context.
///
/// Empty for a leaf command, which then simply has no such group.
///
/// This exists because the first cut of this module carried only flags,
/// and `xi os --help` lost its `build` / `status` / `sources` listing
/// entirely - a group command whose whole job is dispatching, rendered
/// as though it had nothing to dispatch to. `UsageBlock`'s stated
/// earning property is that "it groups commands and flags"; half of
/// that is not the component.
///
/// # Why one function and not two
///
/// `grouping` is an ordered list of `(label, command names)`. Empty -
/// which is every subcommand page - yields one group under
/// [`COMMANDS_LABEL`] holding everything, which is exactly what this
/// did before the top-level page arrived. A non-empty table yields one
/// group per entry, in the table's order, with each group's members in
/// the table's order. The top-level page is therefore the same code
/// path as every other help page rather than a second one, which is the
/// whole point of taking it off `cli_help::splice_command_groups`.
///
/// # Nothing is dropped
///
/// A visible subcommand that no entry claims lands in a trailing
/// [`COMMANDS_LABEL`] group, so a command added to the enum and
/// forgotten in the table is VISIBLY unfiled rather than silently
/// absent. The spliced-text renderer this replaces had the worse
/// behaviour of the two: an unlisted command kept whatever heading
/// happened to precede it, so it was misfiled and looked filed.
fn commands(
  cmd: &clap::Command,
  grouping: &[(&str, &[&str])],
) -> Vec<FlagGroup> {
  let visible: Vec<&clap::Command> = cmd
    .get_subcommands()
    .filter(|sub| !sub.is_hide_set())
    .collect();

  let mut out: Vec<FlagGroup> = Vec::new();
  let mut filed: Vec<&str> = Vec::new();
  for (label, names) in grouping {
    let mut members: Vec<FlagEntry> = Vec::new();
    for name in *names {
      // A name in the table with no command behind it is table drift,
      // not an empty row: skipped here and failed by the xi-side test
      // that holds the table and the enum to each other.
      if let Some(sub) = visible.iter().find(|sub| sub.get_name() == *name) {
        filed.push(*name);
        members.push(entry_of(sub));
      }
    }
    if !members.is_empty() {
      out.push(FlagGroup {
        label: (*label).to_owned(),
        flags: xi_view::Listing::all(members),
      });
    }
  }

  let rest: Vec<FlagEntry> = visible
    .iter()
    .filter(|sub| !filed.contains(&sub.get_name()))
    .map(|sub| entry_of(sub))
    .collect();
  if !rest.is_empty() {
    out.push(FlagGroup {
      label: COMMANDS_LABEL.to_owned(),
      flags: xi_view::Listing::all(rest),
    });
  }
  out
}

/// Every flag of `cmd`, grouped by its clap `help_heading`.
///
/// Order is clap's own declaration order, and the ungrouped arguments
/// keep clap's own default heading rather than being invented a new one.
fn groups(cmd: &clap::Command) -> Vec<FlagGroup> {
  let mut out: Vec<FlagGroup> = Vec::new();
  let mut entries: Vec<(String, Vec<FlagEntry>)> = Vec::new();

  for arg in cmd.get_arguments() {
    if arg.is_hide_set() {
      continue;
    }
    let heading = arg
      .get_help_heading()
      .unwrap_or("Options")
      .trim_end_matches(':')
      .to_owned();
    // The three annotations, read from the three clap accessors that
    // `crates/xtask/src/man.rs:335-342` already reads and that this
    // function used to drop on the floor. `xi --help` stated none of
    // them while the man page spelled all three by hand as bracketed
    // roff: one fact, drawn two ways and omitted in a third.
    //
    // `reading_env` takes an iterator because an argument can be fed by
    // several variables in a stated order - `installable` has five,
    // resolved as a priority cascade - while `clap::Arg::env` holds one.
    // The cascade is still spelled by hand in
    // `crates/xi-core/src/installable/mod.rs`; this at least gives the
    // one clap knows about somewhere structural to live.
    let mut entry = FlagEntry::new(
      spelling(arg),
      arg
        .get_help()
        .map(ToString::to_string)
        .unwrap_or_default()
        .trim(),
    )
    .reading_env(arg.get_env().map(|v| v.to_string_lossy().into_owned()));
    if arg.is_required_set() {
      entry = entry.demanded();
    }
    let defaults: Vec<String> = arg
      .get_default_values()
      .iter()
      .map(|v| v.to_string_lossy().into_owned())
      .collect();
    if let Some(first) = defaults.first() {
      entry = entry.defaulting_to(first);
    }
    match entries.iter_mut().find(|(label, _)| *label == heading) {
      Some((_, flags)) => flags.push(entry),
      None => entries.push((heading, vec![entry])),
    }
  }

  for (label, flags) in entries {
    out.push(FlagGroup {
      label,
      flags: xi_view::Listing::all(flags),
    });
  }
  out
}

/// One argument's spelling, including its value placeholder.
///
/// Assembled from clap's own short, long and value names rather than
/// from the rendered help text, so it cannot drift from what the parser
/// accepts.
fn spelling(arg: &clap::Arg) -> String {
  let mut parts: Vec<String> = Vec::new();
  if let Some(short) = arg.get_short() {
    parts.push(format!("-{short}"));
  }
  if let Some(long) = arg.get_long() {
    parts.push(format!("--{long}"));
  }
  if parts.is_empty() {
    parts.push(arg.get_id().as_str().to_owned());
  }
  let mut spelling = parts.join(", ");
  if arg.get_num_args().is_some_and(|n| n.takes_values())
    && let Some(name) = arg.get_value_names().and_then(<[_]>::first)
  {
    // `write!` rather than `push_str(&format!(..))`: one allocation.
    let _ = write!(spelling, " <{name}>");
  }
  spelling
}

/// Build the `help.usage` block for `cmd`, with its subcommands in one
/// ungrouped list.
///
/// `examples` are the caller's, because clap has nowhere to put a worked
/// example and inventing one from the flag list would be fabrication.
/// They are rendered above the flags, which is the order a reader needs
/// them in: what the command is for, then what to type, then the knobs.
#[must_use]
pub fn usage_of(
  cmd: &mut clap::Command,
  examples: Vec<Example>,
  depth: Depth,
) -> UsageBlock {
  usage_of_grouped(cmd, examples, depth, &[])
}

/// Build the `help.usage` block for `cmd`, with its subcommands filed
/// into the bounded contexts `grouping` names.
///
/// See [`commands`] for what `grouping` is and what happens to a command
/// it does not name. [`usage_of`] is this with an empty table.
///
/// This is what took the top-level page off
/// `cli_help::splice_command_groups`, which rendered clap's own help and
/// spliced `"  [{group}]"` lines into the `Commands:` block by matching
/// each line's leading token. Two things were wrong with that beyond the
/// bracketed literal: the heading was a hand-drawn h2 at a call site,
/// and the page was clap's bytes with xi's bytes cut into them - two
/// renderers on one page, which is the objection that deferred the diff
/// view.
#[must_use]
pub fn usage_of_grouped(
  cmd: &mut clap::Command,
  examples: Vec<Example>,
  depth: Depth,
  grouping: &[(&str, &[&str])],
) -> UsageBlock {
  let synopsis = synopsis(cmd);
  let about = about(cmd);
  // Commands first: a dispatching command's subcommand list is the
  // answer, and being first also keeps it out of the short help's
  // elision.
  let mut groups: Vec<FlagGroup> = commands(cmd, grouping)
    .into_iter()
    .chain(groups(cmd))
    .collect();

  let hidden = match depth {
    Depth::Full => None,
    Depth::Short => {
      let withheld = groups.len().saturating_sub(GROUP_LIMIT);
      groups.truncate(GROUP_LIMIT);
      Elision::of(withheld, ElisionReason::HiddenBehindFlag {
        flag: REVEAL_FLAG.to_owned(),
      })
    },
  };

  UsageBlock {
    synopsis,
    about,
    examples,
    groups,
    hidden,
  }
}
