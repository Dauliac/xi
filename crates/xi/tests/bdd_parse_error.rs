//! A clap parse error as `report.failure · usage`.
//!
//! Task 2.6: "route clap's parse errors through the existing Headline,
//! Frame, DidYouMean and Remedies, with the span covering the offending
//! argv token. Exit code stays 2."

use xi::parse_error::{VARIANT, exit_code, view};
use xi_view::{Plain, Renderer as _, ViewName};

/// The error `xi <args>` produces, with the argv that produced it.
fn parse_failure(args: &[&str]) -> (clap::Error, Vec<String>) {
  let argv: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
  let err = <xi::interface::Main as clap::Parser>::try_parse_from(
    core::iter::once("xi".to_owned()).chain(argv.iter().cloned()),
  )
  .expect_err("these arguments must not parse");
  (err, argv)
}

fn render(args: &[&str]) -> String {
  let (err, argv) = parse_failure(args);
  let view = view(&err, &argv).expect("a parse-error view");
  Plain::bare().render_to_string(&view)
}

/// The line of the rendering that carries the span's underline.
fn underline(rendered: &str) -> &str {
  rendered
    .lines()
    .find(|l| l.contains('^'))
    .unwrap_or_else(|| panic!("a span underline:\n{rendered}"))
}

// ---------------------------------------------------------------------
// A variant, not an eighteenth view
// ---------------------------------------------------------------------

/// Scenario: A variant is not a view.
///
/// "it takes that view's name with a variant suffix, as
/// `report.failure · usage` does for a parse error, whose only
/// difference is that the frame spans argv rather than a file."
#[test]
fn a_parse_error_is_a_variant_of_report_failure() {
  let (err, argv) = parse_failure(&["buidl"]);
  let view = view(&err, &argv).expect("a view");

  assert_eq!(view.name, ViewName::ReportFailure);
  assert_eq!(view.variant.as_deref(), Some(VARIANT));
  assert!(view.is_failure(), "a parse error is a failure");
}

// ---------------------------------------------------------------------
// The span covers the offending argv token
// ---------------------------------------------------------------------

/// "with the span covering the offending argv token".
#[test]
fn the_span_covers_the_offending_argv_token() {
  let rendered = render(&["buidl"]);
  let line = underline(rendered.as_str());

  // `xi buidl` - the carets sit under `buidl`, which starts at column 4
  // of the rendered argv line and is five characters wide.
  let start = line.find('^').expect("a caret");
  let width = line.chars().filter(|c| *c == '^').count();
  assert_eq!(start, "     1 | xi ".len(), "got {line:?}");
  assert_eq!(width, "buidl".len(), "got {line:?}");
}

/// The offending token is found by its position on the line, not by its
/// index in argv: once the line is joined, an index is not an offset.
#[test]
fn the_span_follows_the_token_not_its_index() {
  let rendered = render(&["build", "--no-such-flag"]);
  let line = underline(rendered.as_str());

  let width = line.chars().filter(|c| *c == '^').count();
  assert_eq!(width, "--no-such-flag".len(), "got {line:?}");
  assert!(
    line.find('^').expect("a caret") > "     1 | xi build".len(),
    "the underline is under the flag, not the subcommand: {line:?}"
  );
}

/// The frame spans argv, which is what makes this the `· usage`
/// variant rather than `report.failure` proper.
#[test]
fn the_frame_spans_argv_rather_than_a_file() {
  let rendered = render(&["buidl"]);
  assert!(
    rendered.contains("argv:xi buidl"),
    "the frame names argv as its location:\n{rendered}"
  );
  assert!(
    !rendered.contains("crates/"),
    "no user-facing surface names xi's own source:\n{rendered}"
  );
}

// ---------------------------------------------------------------------
// The did-you-mean, as a remedy
// ---------------------------------------------------------------------

/// A misspelled subcommand suggests the command that was meant, and the
/// other positionals ride along so the remedy is runnable as printed.
#[test]
fn a_misspelled_subcommand_suggests_a_runnable_command() {
  assert!(render(&["buidl"]).contains("`xi build`"));
  assert!(render(&["buidl", ".#xi"]).contains("`xi build .#xi`"));
}

/// A suggested *flag* is a flag, not a command.
#[test]
fn a_suggested_flag_is_offered_as_a_flag() {
  let rendered = render(&["build", "--no-such-flag"]);
  assert!(
    rendered.contains("use this flag instead"),
    "a flag is not run:\n{rendered}"
  );
  assert!(
    !rendered.contains("xi --no-"),
    "a flag must not be spelled as a command:\n{rendered}"
  );
}

/// A suggested *value* belongs to its flag.
///
/// The regression this pins: the first cut sniffed a leading dash to
/// tell a command from a flag, so a bad `--scope` produced
/// `remedy: xi system nonsense` - not a command, and it does not run.
/// A wrong remedy is worse than none, because it is the one line an
/// operator pastes without reading.
#[test]
fn a_suggested_value_is_offered_with_its_flag() {
  let rendered = render(&["deploy", "--scope", "nonsense"]);

  assert!(
    rendered.contains("`--scope system`"),
    "the value is offered with the flag it belongs to:\n{rendered}"
  );
  assert!(
    !rendered.contains("xi system"),
    "a value must not be spelled as a command:\n{rendered}"
  );
  assert!(
    rendered.contains("pass a value the flag accepts"),
    "and it says what passing it achieves:\n{rendered}"
  );
}

/// Every parse error names `xi help`, which is the remedy task 2.6
/// depends on 0.2 for: before that, `xi help` exited 2.
#[test]
fn every_parse_error_offers_xi_help() {
  for args in [vec!["buidl"], vec!["build", "--no-such-flag"], vec![
    "deploy", "--scope", "nonsense",
  ]] {
    let rendered = render(&args);
    assert_eq!(
      rendered.matches("`xi help`").count(),
      1,
      "printed once, like every remedy:\n{rendered}"
    );
  }
}

// ---------------------------------------------------------------------
// The exit code
// ---------------------------------------------------------------------

/// "Exit code stays 2." Read off clap's own error rather than chosen
/// here, so the two cannot diverge.
#[test]
fn the_exit_code_stays_two() {
  for args in [vec!["buidl"], vec!["build", "--no-such-flag"], vec![
    "deploy", "--scope", "nonsense",
  ]] {
    let (err, _) = parse_failure(&args);
    assert_eq!(exit_code(&err), 2, "for {args:?}");
  }
}

// ---------------------------------------------------------------------
// What this does not own
// ---------------------------------------------------------------------

/// `--help` is not a parse failure, and must keep reaching the help
/// path rather than being swallowed by a branch that would draw it as
/// an error.
#[test]
fn a_help_request_is_not_a_parse_error() {
  let (err, argv) = parse_failure(&["deploy", "--help"]);
  assert!(
    view(&err, &argv).is_none(),
    "`--help` belongs to the help path, not to this one"
  );
}

/// A kind this does not model returns `None` so clap keeps handling
/// it, rather than being rendered by a branch with nothing to say
/// about it.
///
/// `--version` is the clearest case: `try_parse` reports it as an
/// error, but it is a request that succeeded, not a usage mistake, and
/// drawing it with a failure headline and a frame would be a lie.
#[test]
fn a_kind_this_does_not_model_falls_through_to_clap() {
  let (err, argv) = parse_failure(&["--version"]);
  assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
  assert!(
    view(&err, &argv).is_none(),
    "a version request is not a parse error"
  );
}

/// The headline is a note at failure severity, so stripping colour
/// loses nothing: the word `fail` is there in text.
#[test]
fn the_headline_carries_its_severity_as_a_word() {
  let rendered = render(&["buidl"]);
  assert!(
    rendered.lines().any(|l| l.starts_with("fail: ")),
    "the severity survives a pipe:\n{rendered}"
  );
}

/// The headline names the command path as typed, not clap's leaf
/// token.
///
/// `xi os switch` produced "there is no `xi switch` command": a
/// sentence about a command the operator never typed, and a different
/// one from the command that actually failed. clap's
/// `InvalidSubcommand` context carries only the token it could not
/// resolve, so the path has to come from argv.
#[test]
fn the_headline_names_the_path_as_typed() {
  let rendered = render(&["os", "switch"]);
  assert!(
    rendered.contains("there is no `xi os switch` command"),
    "the headline names the whole path:\n{rendered}"
  );
  assert!(
    !rendered.contains("there is no `xi switch` command"),
    "and not just the leaf:\n{rendered}"
  );
}
