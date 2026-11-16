//! A clap parse error as `report.failure · usage`.
//!
//! The seventh consumer port, and a *variant* rather than an eighteenth
//! view: "a surface that differs from an existing view only in what its
//! components are pointed at takes that view's name with a variant
//! suffix, as `report.failure · usage` does for a parse error, whose
//! only difference is that the frame spans argv rather than a file".
//!
//! So this reuses what `report.failure` already has - the headline note,
//! the [`Frame`] with its [`Span`], the did-you-mean remedy and
//! [`Remedies`](xi_view::Remedies) - and points the frame at the command
//! line. Nothing new is modelled.
//!
//! # The span covers the offending token
//!
//! argv is rendered as one line, so the frame is a one-line file whose
//! span starts at the offending token's character offset within it.
//! That is the whole of what "the span covering the offending argv
//! token" asks for, and it is why the offset is computed from the
//! rendered line rather than from the token's index: a token's *index*
//! is not where it appears once the line is joined.
//!
//! # The exit code stays 2
//!
//! A parse error is a parse error however it is drawn. Task 2.6 says so
//! explicitly, and [`exit_code`] reads clap's own rather than inventing
//! one, so the two cannot diverge.

use clap::error::{ContextKind, ContextValue, ErrorKind};
use xi_view::{
  Block,
  Frame,
  Listing,
  Location,
  Note,
  Outcome,
  PathRef,
  Remedy,
  Report,
  SourceLine,
  Span,
  View,
  ViewName,
};

/// The variant suffix this surface carries.
pub const VARIANT: &str = "usage";

/// What clap objected to, and what it suggested instead.
struct Objection {
  /// The headline, in the operator's words.
  headline:   String,
  /// The argv token it is about, when clap named one.
  token:      Option<String>,
  /// What clap suggested instead, when it had a suggestion.
  suggestion: Option<Suggestion>,
  /// What the span says under the token.
  under:      String,
}

/// What kind of thing clap suggested.
///
/// Modelled rather than sniffed from a leading dash. The first cut
/// guessed, and so turned a suggested *value* into a command: a bad
/// `--scope` got `remedy: xi system nonsense`, which is not a command
/// and does not run. A remedy that is wrong is worse than no remedy,
/// because it is the one line an operator will paste without reading.
enum Suggestion {
  /// A subcommand name.
  Command(String),
  /// A flag, already spelled with its dashes.
  Flag(String),
  /// A value, and the flag it belongs to.
  Value {
    /// The flag, as the operator spells it.
    flag:  String,
    /// A value it accepts.
    value: String,
  },
}

impl Suggestion {
  /// The remedy: what to type, and what typing it achieves.
  fn remedy(&self, argv: &[String]) -> Remedy {
    match self {
      Self::Command(name) => {
        Remedy::always(
          command_with(argv, name),
          "run the command that was probably meant",
        )
      },
      Self::Flag(flag) => Remedy::always(flag.clone(), "use this flag instead"),
      Self::Value { flag, value } => {
        Remedy::always(
          format!("{flag} {value}"),
          "pass a value the flag accepts",
        )
      },
    }
  }
}

/// A flag's spelling without its value placeholder.
///
/// clap names the argument as `--scope <SCOPE>`; the operator types
/// `--scope`.
fn flag_spelling(arg: &str) -> String {
  arg.split_whitespace().next().unwrap_or(arg).to_owned()
}

/// Read clap's error context into an [`Objection`].
///
/// Returns `None` for the kinds this does not own - `DisplayHelp`,
/// `DisplayVersion` and the rest - so they keep reaching clap's own
/// handling rather than being swallowed by a branch that cannot render
/// them.
fn objection(err: &clap::Error, argv: &[String]) -> Option<Objection> {
  match err.kind() {
    ErrorKind::InvalidSubcommand => {
      let token = context_string(err, ContextKind::InvalidSubcommand)?;
      Some(Objection {
        // The *path*, not the leaf. clap names only the token it could
        // not resolve, so `xi os switch` produced "there is no
        // `xi switch` command" - a sentence about a command the
        // operator never typed.
        headline:   format!(
          "there is no `{}` command",
          command_path(argv, &token)
        ),
        under:      "not a command".to_owned(),
        token:      Some(token),
        suggestion: context_string(err, ContextKind::SuggestedSubcommand)
          .map(Suggestion::Command),
      })
    },
    ErrorKind::UnknownArgument => {
      let token = context_string(err, ContextKind::InvalidArg)?;
      Some(Objection {
        headline:   format!("`{token}` is not a flag this command takes"),
        under:      "not a flag here".to_owned(),
        token:      Some(token),
        suggestion: context_string(err, ContextKind::SuggestedArg)
          .map(Suggestion::Flag),
      })
    },
    ErrorKind::InvalidValue => {
      let token = context_string(err, ContextKind::InvalidValue);
      let arg = context_string(err, ContextKind::InvalidArg)
        .unwrap_or_else(|| "this flag".to_owned());
      let flag = flag_spelling(&arg);
      Some(Objection {
        headline: token.as_ref().map_or_else(
          || format!("`{arg}` was given a value it does not accept"),
          |value| format!("`{value}` is not a value `{arg}` accepts"),
        ),
        under: "not an accepted value".to_owned(),
        token,
        // A suggested value belongs to its flag. `ValidValue` is the
        // accepted set, so the first of them is a value that works.
        suggestion: context_string(err, ContextKind::ValidValue)
          .map(|value| Suggestion::Value { flag, value }),
      })
    },
    _ => None,
  }
}

/// One `String` out of clap's error context.
///
/// clap stores a context value as a string, a number or a list; only
/// the string and the first element of a list are meaningful here.
fn context_string(err: &clap::Error, kind: ContextKind) -> Option<String> {
  err.get(kind).and_then(|value| {
    match value {
      ContextValue::String(s) => Some(s.clone()),
      ContextValue::Strings(v) => v.first().cloned(),
      _ => None,
    }
  })
}

/// The command line, as one line of "source".
fn line_of(argv: &[String]) -> String {
  core::iter::once("xi".to_owned())
    .chain(argv.iter().cloned())
    .collect::<Vec<_>>()
    .join(" ")
}

/// Where `token` starts in `line`, in characters.
///
/// Matched as a whole word so a token that is also a substring of an
/// earlier one cannot steal the underline: in `xi build build`, the
/// second `build` is a different token at a different offset.
fn offset_of(line: &str, token: &str) -> Option<usize> {
  let mut at = 0_usize;
  for word in line.split(' ') {
    if word == token {
      return Some(at);
    }
    at += word.chars().count() + 1;
  }
  None
}

/// Build the `report.failure · usage` view for `err`, or `None` when
/// this is not a parse error it owns.
#[must_use]
pub fn view(err: &clap::Error, argv: &[String]) -> Option<View> {
  let objection = objection(err, argv)?;
  let line = line_of(argv);

  // The frame points at argv. The span is attached only when the token
  // is actually on the line: clap can name an argument that never
  // appeared (a missing required one), and an underline under nothing
  // would be a frame pointing at the wrong thing.
  let span = objection.token.as_ref().and_then(|token| {
    offset_of(&line, token).map(|start| {
      Span {
        line: 1,
        start,
        width: token.chars().count(),
        message: objection.under.clone(),
      }
    })
  });

  let frame = Frame {
    location: Location {
      path:   PathRef::argv(line.clone()),
      line:   1,
      column: span
        .as_ref()
        .map(|s| u32::try_from(s.start).unwrap_or(0) + 1),
      store:  None,
    },
    lines: Listing::all(vec![SourceLine {
      number: 1,
      text:   line,
    }]),
    span,
    notes: Vec::new(),
  };

  let mut report = Report::new()
    .with(Block::Frame(frame))
    .noting(Note::new(Outcome::Fail, objection.headline));

  // The did-you-mean, as a remedy rather than as a sentence: it is a
  // thing to type.
  if let Some(suggestion) = &objection.suggestion {
    report = report.remedying(suggestion.remedy(argv));
  }

  // Depends on task 0.2: this names `xi help`, which only became a
  // working invocation when clap's `help` subcommand was re-enabled.
  report = report.remedying(Remedy::always(
    "xi help",
    "list every command xi understands",
  ));

  Some(View::report(ViewName::ReportFailure, report).as_variant(VARIANT))
}

/// The command path as typed, up to and including `token`.
///
/// `xi os switch` rather than `xi switch`: the headline has to name
/// the thing the operator actually typed, or it describes a different
/// command than the one that failed.
fn command_path(argv: &[String], token: &str) -> String {
  let mut path = vec!["xi"];
  for arg in argv.iter().filter(|a| !a.starts_with('-')) {
    path.push(arg.as_str());
    if arg == token {
      break;
    }
  }
  path.join(" ")
}

/// A suggested subcommand, spelled as the command the operator meant.
///
/// The suggestion replaces the token it corrects, and the other
/// positionals ride along, so `xi buidl .#xi` suggests
/// `xi build .#xi` rather than a bare `xi build`.
fn command_with(argv: &[String], suggestion: &str) -> String {
  let rest: Vec<&str> = argv
    .iter()
    .skip(1)
    .map(String::as_str)
    .filter(|a| !a.starts_with('-'))
    .collect();
  if rest.is_empty() {
    format!("xi {suggestion}")
  } else {
    format!("xi {suggestion} {}", rest.join(" "))
  }
}

/// clap's own exit code for `err`.
///
/// Read rather than chosen: a parse error is a parse error however it
/// is drawn, and task 2.6 keeps it at 2.
#[must_use]
pub fn exit_code(err: &clap::Error) -> i32 {
  err.exit_code()
}
