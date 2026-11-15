//! Single source of truth for clap `--help` styling and for printing
//! manually-assembled (non-clap-native) help text.
//!
//! Any help text that is hand-assembled outside clap's own renderer
//! (e.g. a grouped command listing spliced together from clap's rendered
//! help) must go through the same styling definition and the same stream,
//! or it drifts from - and looks inconsistent with - clap's native
//! rendering. This module exists so there is exactly one place that
//! happens.
//!
//! # 14.2: the styling definition is now the empty one
//!
//! [`styles`] used to give clap bold headers and bold-yellow literals.
//! Task 14.2 takes every styling decision outside the UI definition away,
//! so it returns [`Styles::plain`] and the help renders monochrome. The
//! function stays, and stays the single definition, because that is what
//! makes the colour decision re-landable at one site once the capability
//! cascade in `xi-tokens` exists to make it.
//!
//! Two consequences, stated rather than discovered:
//!
//! * [`grouped_help`] renders clap's help as plain text instead of through
//!   `StyledStr::ansi`, so there are no escapes to strip and no auto-detecting
//!   stream in the path.
//! * [`print_styled`] writes through [`crate::sink`], like every other
//!   operator-facing line in this crate.

use clap::builder::Styles;

use crate::sink::{Sink, Stream};

/// The [`Styles`] applied to every xi `clap::Command` tree.
///
/// Plain: no header style, no literal style, no ink anywhere. See this
/// module's own documentation for why the function outlived its contents.
#[must_use]
pub const fn styles() -> Styles {
  Styles::plain()
}

/// Print `text` to stdout.
///
/// Monochrome, and through the one sink. `text` is plain already -
/// [`grouped_help`] produces plain text and [`styles`] is plain - so
/// there is nothing to detect and nothing to strip.
pub fn print_styled(text: &str) {
  print_styled_to(text, &Sink::stdio());
}

/// [`print_styled`], with the sink supplied.
///
/// The injectable half: a test asserts on the bytes with no terminal.
pub fn print_styled_to(text: &str, sink: &Sink) {
  sink.fragment(Stream::Out, text);
}

/// Render `cmd`'s long help with its `Commands:` section grouped into
/// bounded contexts, instead of the flat list clap renders by default.
///
/// clap has no native concept of subcommand groups (only a single
/// app-wide `subcommand_help_heading`), so this renders clap's own long
/// help and splices group headings into the `Commands:` block by matching
/// each line's leading command name against `groups`. `groups` is an
/// ordered list of `(heading, command_names)`; a heading is inserted right
/// before the first line whose leading token matches that group's
/// first-listed command name.
///
/// Rendered plain rather than through [`clap::builder::StyledStr::ansi`]:
/// output is monochrome for the duration of task 14.2, and rendering plain
/// is what makes that true even for a `Command` that never got this
/// module's [`styles`] applied to it. It also removes the escape-stripping
/// the leading-token match used to need.
#[must_use]
pub fn grouped_help(
  cmd: &mut clap::Command,
  groups: &[(&str, &[&str])],
) -> String {
  let rendered = cmd.render_long_help().to_string();
  splice_command_groups(&rendered, groups)
}

fn splice_command_groups(help: &str, groups: &[(&str, &[&str])]) -> String {
  use std::fmt::Write as _;

  let Some(commands_start) = help.find("Commands:") else {
    return help.to_owned();
  };
  let section_start = commands_start + "Commands:".len();
  let Some(options_rel) = help[section_start..].find("Options:") else {
    return help.to_owned();
  };
  let options_start = section_start + options_rel;

  let mut heading_before: std::collections::HashMap<&str, &str> =
    std::collections::HashMap::new();
  for (group, names) in groups {
    if let Some(&first) = names.first() {
      heading_before.insert(first, group);
    }
  }

  let mut body = String::new();
  for line in help[section_start..options_start].lines() {
    // The base help is rendered plain, so the leading token is already
    // the command name: there are no SGR codes around it to strip.
    if line.trim().is_empty() {
      continue;
    }
    let name = line.split_whitespace().next().unwrap_or("");
    if let Some(group) = heading_before.get(name) {
      if !body.is_empty() {
        body.push('\n');
      }
      let _ = writeln!(body, "  [{group}]");
    }
    body.push_str("  ");
    body.push_str(line);
    body.push('\n');
  }

  format!(
    "{}Commands:\n\n{body}\n{}",
    &help[..commands_start],
    &help[options_start..]
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  /// 14.2's assertion, inverted from what it used to be: the styling
  /// definition now decides nothing.
  #[test]
  fn styles_are_plain() {
    use clap::builder::styling::Style;

    let s = styles();
    // Compared against the empty style rather than probed effect by
    // effect: "plain" is the whole of it, not an absence of three
    // particular decisions.
    assert_eq!(*s.get_header(), Style::new());
    assert_eq!(*s.get_literal(), Style::new());
    assert_eq!(*s.get_placeholder(), Style::new());
    assert_eq!(*s.get_usage(), Style::new());
  }

  #[test]
  fn grouped_help_carries_no_escape() {
    let mut cmd = clap::Command::new("fakeapp")
      .styles(styles())
      .subcommand(clap::Command::new("alpha").about("First command"));
    let groups: &[(&str, &[&str])] = &[("My Group", &["alpha"])];

    let rendered = grouped_help(&mut cmd, groups);

    assert!(
      !rendered.contains('\u{1b}'),
      "help went monochrome in 14.2, but an escape survived: {rendered:?}"
    );
  }

  #[test]
  fn print_styled_writes_the_text_to_stdout_and_nothing_to_stderr() {
    let sink = Sink::capture();
    print_styled_to("grouped help\n", &sink);

    assert_eq!(sink.captured(Stream::Out), "grouped help\n");
    assert!(sink.captured(Stream::Err).is_empty());
  }

  #[test]
  fn grouped_help_inserts_heading_and_keeps_both_commands() {
    let mut cmd = clap::Command::new("fakeapp")
      .subcommand(clap::Command::new("alpha").about("First command"))
      .subcommand(clap::Command::new("beta").about("Second command"));

    let groups: &[(&str, &[&str])] = &[("My Group", &["alpha", "beta"])];

    let rendered = grouped_help(&mut cmd, groups);

    assert!(rendered.contains("[My Group]"));
    assert!(rendered.contains("alpha"));
    assert!(rendered.contains("beta"));
  }

  #[test]
  fn grouped_help_falls_back_when_no_commands_section() {
    let mut cmd = clap::Command::new("fakeapp");
    let groups: &[(&str, &[&str])] = &[("Group", &["alpha"])];

    let rendered = grouped_help(&mut cmd, groups);

    // No subcommands means no "Commands:" section; the renderer must
    // return the base help unchanged rather than panicking or
    // corrupting it.
    assert!(!rendered.contains("[Group]"));
  }
}
