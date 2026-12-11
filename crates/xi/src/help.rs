//! `xi <path> --help` as a `help.usage`.
//!
//! The xi-side half of task 2.5. `xi_core::usage_view` turns a
//! [`clap::Command`] into a [`UsageBlock`]; this decides *which* command
//! was asked about, what depth was asked for, and which worked examples
//! to put above its flags.
//!
//! # Why the path comes from argv, not from clap's error
//!
//! `ErrorKind::DisplayHelp` carries the already-rendered help text, not
//! the path that produced it. Rather than parse the path back out of
//! prose, [`target`] walks argv against the command tree - the same
//! walk clap just did - and stops at the deepest subcommand that
//! matches. That also yields the full `xi deploy` bin name the usage
//! line needs, which a cloned-out subcommand does not carry.
//!
//! # Why `-h` and `--help` differ
//!
//! `-h` is the glance and `--help` is the reference. `-h` shows the
//! first few flag groups and *states how many it held back*, naming
//! `--help` as the flag that shows them. A short help that silently
//! dropped two thirds of the flags would be the silent-cap defect
//! wearing a different hat.

use xi_core::usage_view::{Depth, usage_of};
use xi_view::{
  Block,
  Example,
  Renderer as _,
  Report,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

/// Worked examples for a command path, if it has any.
///
/// Keyed on the full path so `xi deploy` and `xi develop` cannot share
/// one by accident. A command with no entry gets no examples rather
/// than an invented one: an example assembled from the flag list would
/// be a guess presented as documentation, and a wrong `--help` is worse
/// than a terse one.
#[must_use]
pub fn examples_for(path: &str) -> Vec<Example> {
  let pairs: &[(&str, &str)] = match path {
    "xi deploy" => {
      &[
        ("xi deploy -n", "show what would happen, without doing it"),
        ("xi deploy", "activate this host from its adopted sources"),
        ("xi deploy web1 web2", "roll out to two named fleet targets"),
      ]
    },
    "xi build" => {
      &[
        ("xi build", "build this flake's default package"),
        ("xi build .#xi", "build one named output"),
      ]
    },
    "xi doctor" => {
      &[(
        "xi doctor",
        "check this flake's health, worst finding first",
      )]
    },
    "xi vm" => {
      &[
        ("xi vm list", "list the VMs this flake declares"),
        ("xi vm start web1", "start one of them"),
      ]
    },
    _ => &[],
  };
  pairs
    .iter()
    .map(|(command, what)| {
      Example {
        command: (*command).to_owned(),
        what:    (*what).to_owned(),
      }
    })
    .collect()
}

/// The command `--help` was asked about, its full path, and how much of
/// it to show.
///
/// `None` when argv asks for no help at all, or asks for the top-level
/// help, which `interface::grouped_help` owns because it groups
/// subcommands into bounded contexts and this does not.
#[must_use]
pub fn target(argv: &[String]) -> Option<(clap::Command, String, Depth)> {
  use clap::CommandFactory;

  // `xi help <path>` is a help request too, and the same one. Before
  // this, `xi help deploy` fell through to clap's own rendering while
  // `xi deploy --help` got this view: one question, two answers, with
  // the bead IDs still in the first. `help` reads as `--help` because
  // it is the spelled-out form, not an abbreviation of `-h`.
  let spelled_out = argv.first().is_some_and(|a| a == "help");
  let depth = if spelled_out || argv.iter().any(|a| a == "--help") {
    Depth::Full
  } else if argv.iter().any(|a| a == "-h") {
    Depth::Short
  } else {
    return None;
  };

  let mut root = crate::interface::Main::command();
  // `Command::command()` augments args and subcommands but never runs
  // clap's build pass, so without this a cloned-out subcommand has not
  // inherited the parent's settings. Same reason `missing_subcommand_help`
  // forces it.
  root.build();

  let mut path = vec![root.get_name().to_owned()];
  let mut current = root;
  // Skip the `help` verb itself: it names the request, not the command
  // being asked about.
  let tokens = argv.iter().skip(usize::from(spelled_out));
  for token in tokens.filter(|a| !a.starts_with('-')) {
    let Some(sub) = current.find_subcommand(token.as_str()) else {
      break;
    };
    let sub = sub.clone();
    path.push(token.clone());
    current = sub;
  }

  if path.len() == 1 {
    return None;
  }
  let path = path.join(" ");
  current.set_bin_name(&path);
  Some((current, path, depth))
}

/// The `help.usage` view for `argv`, or `None` if it asks for something
/// this does not own.
///
/// Separate from [`render`] so a test can draw it on a surface it chose
/// rather than on whichever one this process happens to have: `render`
/// measures the real terminal, which is right in production and is not
/// something an assertion should depend on.
#[must_use]
pub fn view(argv: &[String]) -> Option<View> {
  let (mut cmd, path, depth) = target(argv)?;
  let usage = usage_of(&mut cmd, examples_for(&path), depth);
  Some(View::report(
    ViewName::HelpUsage,
    Report::new()
      .about(Subject::new(SubjectKind::Command, path))
      .with(Block::Usage(usage)),
  ))
}

/// Render the `help.usage` view for `argv`, or `None` if it asks for
/// something this does not own.
///
/// Through [`crate::live::renderer`] and not `Plain`. The page this used
/// to print opened `subject: command xi deploy` and ran every
/// description off the right edge, because `Plain` is the conformance
/// renderer - zero dependencies, byte-identical for fixed input, which
/// is what the golden tests and `Envelope` want - and this is an
/// operator's terminal, which the composition root has already measured.
/// Bead `xi-dqc4` names that exact case. The root page
/// ([`crate::interface::grouped_help`]) draws through the same renderer,
/// so the two help pages cannot drift into two looks again.
#[must_use]
pub fn render(argv: &[String]) -> Option<String> {
  Some(crate::live::renderer().render_to_string(&view(argv)?))
}
