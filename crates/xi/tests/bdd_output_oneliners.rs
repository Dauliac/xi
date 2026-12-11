//! BDD: the two one-line output fixes from
//! `openspec/changes/xi-output-design-system/tasks.md` section 0, whose
//! acceptance criteria are SC-ODS-015 (no invocation prints a path into
//! xi's own crates) and SC-ODS-019 (`xi help` works and agrees with
//! `xi --help`).
//!
//! Both assertions are built from `tests/corpus/`, the twenty-one
//! read-only invocations `lab/nix-error-dx/harness/cli_probe.sh`
//! captured with ANSI preserved, committed inside this crate so they
//! travel with a fresh clone and with the nix build's per-member source
//! fileset. The corpus is what makes these regressions rather than
//! opinions: the leak detector here is `cli_probe.sh`'s own regex,
//! verbatim, and the committed `.err` captures are the pre-fix bytes it
//! was measured against (seven of seven failing invocations leaked).
//!
//! Two layers are in play, deliberately:
//!
//! * the corpus layer pins the baseline, so deleting or neutering the fixture
//!   fails the suite instead of silently making it vacuous;
//! * the hook layer pins the fix, by rendering a `color_eyre` report through
//!   the process-global hook `logging::setup_logging` installs and asserting
//!   the rendered bytes carry neither a `Location:` header nor a
//!   `crates/<name>/src/` path.
//!
//! A real `xi doctor` cannot be driven from here (it shells out to nix),
//! which is why the fix is asserted at the hook rather than at the
//! binary; `harness/cli_probe.sh` remains the end-to-end gate.

#![expect(
  clippy::expect_used,
  clippy::panic,
  reason = "A test reports by panicking; these are assertions, not production \
            control flow."
)]

use std::{
  path::{Path, PathBuf},
  sync::Once,
};

use clap::CommandFactory;

// -- Fixtures -----------------------------------------------------------

/// `harness/cli_probe.sh`'s own detector, verbatim:
///
/// ```sh
/// if grep -qE 'crates[/][a-z-]+[/]src[/]' "$OUT/$name.err"; then
/// ```
///
/// Kept byte-for-byte identical to the probe so this assertion and the
/// SC-ODS-015 gate can never disagree about what a leak is.
const LEAK_PATTERN: &str = r"crates[/][a-z-]+[/]src[/]";

/// The header color-eyre prints above the leaked path. Suppressing the
/// section is the fix; the path is only its payload.
const LOCATION_HEADER: &str = "Location:";

/// The seven of seven failing invocations that leaked, pre-fix.
const LEAKING_PROBES: &[&str] = &[
  "doctor",
  "develop-list",
  "vm-list",
  "vm-status",
  "auth-status",
  "os-info",
  "sources-status",
];

fn leak_detector() -> regex::Regex {
  regex::Regex::new(LEAK_PATTERN).expect("probe's leak regex compiles")
}

/// `crates/xi/tests/corpus`, the committed probe corpus.
///
/// Inside the crate's own `tests/` tree rather than in `lab/`: `lab/` is
/// a scratch directory, outside the nix build's source fileset and
/// outside the repository's tracked sources, so an assertion reading
/// from there could only pass in one dirty worktree. See
/// `corpus/README.md`.
fn cli_corpus() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn read_capture(name: &str) -> String {
  let path = cli_corpus().join(name);
  std::fs::read_to_string(&path).unwrap_or_else(|err| {
    panic!(
      "the committed probe capture {} must stay in the tree - it is the \
       baseline these assertions are measured against ({err})",
      path.display()
    )
  })
}

/// `_summary.txt`'s rows as `(name, exit, leaks)`, skipping the header.
fn summary_rows() -> Vec<(String, i32, bool)> {
  read_capture("_summary.txt")
    .lines()
    .skip(1)
    .filter(|line| !line.trim().is_empty())
    .map(|line| {
      let cols: Vec<&str> = line.split_whitespace().collect();
      assert_eq!(
        cols.len(),
        5,
        "cli_probe.sh writes five columns per row, got: {line}"
      );
      let exit = cols[1].parse().expect("exit column is an integer");
      (cols[0].to_owned(), exit, cols[4] == "yes")
    })
    .collect()
}

/// Install xi's real error hook exactly once for this test binary.
///
/// `setup_logging` installs a *process-global* color-eyre hook and a
/// global tracing subscriber; a second install errors. The `Once` keeps
/// the assertion strong - it runs against the real configured hook, not
/// a locally rebuilt one - without needing a test binary per test.
fn install_xi_hooks() {
  static HOOKS: Once = Once::new();
  HOOKS.call_once(|| {
    // A capture sink: this test asserts on the eyre hook's rendering,
    // not on the panic hook's stderr line.
    xi::logging::setup_logging(
      clap_verbosity_flag::Verbosity::new(0, 0),
      &xi_core::sink::Sink::capture(),
    )
    .expect("setup_logging installs xi's error hook");
  });
}

/// Render an error the way `xi`'s `main` does: `{:?}` on a
/// `color_eyre::Report`, which dispatches to the installed hook.
fn render_through_xi_hook(message: &'static str) -> String {
  install_xi_hooks();
  let report: color_eyre::Report = color_eyre::eyre::eyre!(message);
  format!("{report:?}")
}

fn strip_ansi(text: &str) -> String {
  anstream::adapter::strip_str(text).to_string()
}

// -- Requirement: a user-facing failure never names xi's own source -----
// SC-ODS-015, from specs/xi-output-state/spec.md.

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every assertion below. The captures are read from
/// this crate's own `tests/` tree, which is what `cargo test` on a fresh
/// clone and the nix build's per-member source fileset both carry.
/// Without this the suite could go green on bytes that exist in one
/// worktree only.
#[test]
fn the_corpus_lives_inside_the_crate() {
  // GIVEN the directory every capture is read from
  let dir = cli_corpus();

  // THEN it is under this crate, and climbs out of it nowhere
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {}",
    dir.display()
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {}",
    dir.display()
  );

  // AND every row of `_summary.txt` has its stderr capture beside it
  for (name, ..) in summary_rows() {
    let path = dir.join(format!("{name}.err"));
    assert!(
      path.is_file(),
      "the capture for {name} must ship with the crate: {}",
      path.display()
    );
  }
}

/// Scenario: the probe counts the leak mechanically.
///
/// The negative control. Reading the detector's verdict back off the
/// committed pre-fix bytes proves the regex still fires on exactly the
/// output the fix removes, so "zero leaks" below cannot be reached by
/// deleting the fixture or by softening the pattern.
#[test]
fn the_probe_counts_the_leak_mechanically() {
  // GIVEN the twenty-one read-only invocations cli_probe.sh captured
  let rows = summary_rows();
  assert_eq!(rows.len(), 21, "the corpus is twenty-one invocations");

  // WHEN the detector is re-run over the captured stderr
  let detector = leak_detector();
  let leaking: Vec<&str> = rows
    .iter()
    .filter(|(name, _, recorded_leak)| {
      let captured = read_capture(&format!("{name}.err"));
      let detected = detector.is_match(&captured);
      assert_eq!(
        detected, *recorded_leak,
        "the detector and _summary.txt must agree about {name}.err"
      );
      detected
    })
    .map(|(name, ..)| name.as_str())
    .collect();

  // THEN at the time of writing seven of seven failing invocations do
  assert_eq!(
    leaking, LEAKING_PROBES,
    "the pre-fix baseline is seven leaking invocations"
  );
  let failing = rows.iter().filter(|(_, exit, _)| *exit != 0).count();
  assert_eq!(
    leaking.len(),
    failing - 2,
    "seven of the nine non-zero exits leak; the other two (help-word, typo) \
     are clap usage errors, which never carried a location section"
  );
}

/// Scenario: the leaked bytes are a `Location:` section, not an accident.
///
/// Pins *what* the fix removes, so the absence asserted below has a
/// named shape rather than being a bare negative.
#[test]
fn the_pre_fix_capture_is_a_location_section() {
  // GIVEN the capture of `xi doctor`, the archetypal leak
  let plain = strip_ansi(&read_capture("doctor.err"));

  // WHEN it is read
  // THEN it carries the header and the path the operator cannot act on
  assert!(
    plain.contains(LOCATION_HEADER),
    "doctor.err is the pre-fix baseline and must still carry the `Location:` \
     header: {plain}"
  );
  assert!(
    plain.contains("crates/xi-flake/src/doctor.rs"),
    "doctor.err must still carry the leaked crate path: {plain}"
  );
  // AND the failure the operator can act on is the one line it displaced
  assert!(
    plain.contains("1 health check(s) failed"),
    "doctor.err must still carry the actual failure: {plain}"
  );
}

/// Scenario: a missing system profile says what is missing.
///
/// Asserted at the hook rather than at `xi os info`, which shells out to
/// nix: what SC-ODS-015 turns on is whether the configured reporter
/// emits a location section at all.
///
/// Note what each half of the assertion can and cannot prove.
/// `color_eyre` records `Location::caller()` at the `eyre!` site, and
/// that site is in *this* file, so the path the pre-fix hook would print
/// here is `crates/xi/tests/...`, which the probe's regex (`src/`, not
/// `tests/`) does not match. The leak regex is therefore the *shape*
/// assertion; what is load-bearing against the fix is the absence of the
/// `Location:` section, which is the section carrying the path on the
/// real `crates/<name>/src/` call sites. The negative control below
/// re-runs the same detector over the pre-fix bytes of the same failure,
/// so neither half can go green by being inert.
///
/// Since task 14.7 the paragraph above describes the *pre-fix* mechanism
/// only: xi no longer installs color-eyre's reporter, and the reporter it
/// does install never records `Location::caller()` at all. The assertions
/// below are unchanged and still the gate - what changed underneath them
/// is that the section is now absent rather than suppressed.
#[test]
fn a_rendered_failure_names_no_xi_source() {
  let detector = leak_detector();

  // GIVEN the pre-fix capture of this very failure, as a negative control
  let pre_fix = strip_ansi(&read_capture("doctor.err"));
  assert!(
    detector.is_match(&pre_fix),
    "the detector must fire on the pre-fix bytes, or the assertion below \
     proves nothing: {pre_fix}"
  );
  assert!(
    pre_fix.contains(LOCATION_HEADER),
    "the pre-fix bytes must carry the section the fix removes: {pre_fix}"
  );

  // AND xi's real, installed error reporter
  // WHEN the same handled failure is rendered through it
  let plain = strip_ansi(&render_through_xi_hook("1 health check(s) failed"));

  // THEN the message survives
  assert!(
    plain.contains("1 health check(s) failed"),
    "suppressing the location section must not suppress the failure itself: \
     {plain}"
  );
  // AND no `crates/<name>/src/` path reaches the operator
  assert!(
    !detector.is_match(&plain),
    "SC-ODS-015: a rendered failure must not name xi's own source: {plain}"
  );
  // AND the header that introduced it is gone with it
  assert!(
    !plain.contains(LOCATION_HEADER),
    "SC-ODS-015: the `Location:` section must be suppressed, not merely \
     emptied: {plain}"
  );
  // AND no path at all is printed where the pre-fix bytes printed one
  assert!(
    !plain.contains("crates/"),
    "SC-ODS-015: the location section is gone, so no source path of any kind \
     reaches the operator: {plain}"
  );
}

/// color-eyre's reporter-configuration vocabulary.
///
/// Every one of these names is a way to reach the hook builder, and the
/// hook builder is the only way to reach the footer. `blank()`, `new()`
/// and `default()` all start with the location section *on* (color-eyre
/// 0.6.5, `src/config.rs`), so a builder in this crate can only ever be a
/// builder carrying the suppression as an argument - which is the thing
/// task 14.7 removes.
///
/// The scan below is lexical and covers comments on purpose: a commented
/// out `HookBuilder` is a suggestion to put one back.
const BANNED_REPORTER_CONFIG: &[&str] = &[
  "HookBuilder",
  "display_location_section",
  "display_env_section",
  "panic_section",
  "color_eyre::config",
  "color_eyre::install",
];

/// Every `.rs` file under `crates/*/src`, as `(path, contents)`.
///
/// Workspace-wide, not crate-wide, because `xi` is not the only binary
/// this repository ships. `xi-sources-daemon` is a systemd unit, and a
/// scan scoped to `crates/xi/src` could never see that it installed
/// color-eyre's own reporter - which is exactly what it did, through task
/// 14.7 and past the gate, because the gate counts manifests and this
/// test read one crate.
fn workspace_sources() -> Vec<(PathBuf, String)> {
  let crates_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/crates/<name>")
    .join("crates");

  let mut out = Vec::new();
  let entries = std::fs::read_dir(&crates_dir).unwrap_or_else(|err| {
    panic!("{} is readable ({err})", crates_dir.display())
  });
  for entry in entries {
    let src = entry
      .expect("a readable directory entry")
      .path()
      .join("src");
    if src.is_dir() {
      walk_rust(&src, &mut out);
    }
  }

  assert!(
    out.len() > 100,
    "the workspace has far more than 100 source files; a scan that found {} \
     is scanning the wrong tree and proves nothing",
    out.len()
  );
  out
}

/// Collect every `.rs` file under `dir`, recursively.
fn walk_rust(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
  let entries = std::fs::read_dir(dir)
    .unwrap_or_else(|err| panic!("{} is readable ({err})", dir.display()));
  for entry in entries {
    let path = entry.expect("a readable directory entry").path();
    if path.is_dir() {
      walk_rust(&path, out);
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("{} is readable ({err})", path.display()));
      out.push((path, text));
    }
  }
}

/// Scenario: the reporter has no knob left to turn the footer back on.
///
/// Task 14.7, and the half of it that is not deletion. Task 0.1 set the
/// footer's *value* to off; a value is one keystroke from being on again,
/// so this asserts the absence of the thing that holds the value.
///
/// `color-eyre` stays the error type - its presence in sixteen manifests
/// is correct and unchanged - but no file in this crate may name its
/// configuration surface. Reintroducing the footer the old way now means
/// typing one of these names, and typing one of these names fails here.
///
/// This is the structural half. The behavioural half is
/// `a_rendered_failure_names_no_xi_source` above, which renders through
/// the really-installed reporter and asserts no `Location:` section comes
/// out however it was produced; and
/// `the_installed_reporter_can_hold_no_opinion` below, which asserts the
/// installed handler is xi's own and is stateless.
#[test]
fn the_reporter_has_no_configuration_to_flip() {
  // GIVEN every Rust source file in every crate of the workspace
  let sources = workspace_sources();

  // WHEN each is scanned for color-eyre's configuration vocabulary
  // THEN none of it appears anywhere
  for (path, text) in &sources {
    for banned in BANNED_REPORTER_CONFIG {
      assert!(
        !text.contains(banned),
        "task 14.7: `{banned}` is color-eyre's reporter configuration, and \
         configuring the reporter is how the `crates/<name>/src/` footer \
         reached seven of seven failing invocations. Found in {}. The \
         reporter is `xi_core::failure::FailureReport`, which has no such \
         knob - add to it rather than reaching for the builder.",
        path.display()
      );
    }
  }

  // AND the reporter is installed exactly once in the whole workspace,
  // with no argument. Two binaries, one reporter: both call the same
  // function, so neither can drift into installing a different one.
  let installs: Vec<&PathBuf> = sources
    .iter()
    .filter(|(_, text)| text.contains("eyre::set_hook"))
    .map(|(path, _)| path)
    .collect();
  assert_eq!(
    installs.len(),
    1,
    "the error reporter is installed at exactly one site, as section 15's \
     composition root requires; found {installs:?}"
  );
  assert!(
    installs[0].ends_with("xi-core/src/failure.rs"),
    "the one installation site is the crate both binaries share, found {:?}",
    installs[0]
  );
}

/// Scenario: the installed reporter can hold no opinion.
///
/// The structural scan above can be satisfied by a handler that grows its
/// own `Location:` section. This closes that door from the other side: the
/// handler xi installs is a zero-sized type, so there is no field for a
/// formatting decision to live in, and it is genuinely the one the process
/// is using rather than color-eyre's or eyre's own - both of which print a
/// location section, which is why this change replaces the reporter
/// instead of simply not installing one.
#[test]
fn the_installed_reporter_can_hold_no_opinion() {
  use std::any::Any;

  // GIVEN xi's real, installed error reporter
  install_xi_hooks();

  // WHEN a report is constructed and its handler inspected
  let report: color_eyre::Report = color_eyre::eyre::eyre!("a failure");
  let handler: &dyn Any = report.handler();

  // THEN it is xi's own, not a configurable one from a dependency
  assert!(
    handler
      .downcast_ref::<xi::logging::FailureReport>()
      .is_some(),
    "the installed handler must be xi's `FailureReport`; eyre's own default \
     handler prints a `Location:` section of its own, so `not installing a \
     reporter` is not the fix"
  );

  // AND it carries no state, so there is no formatting flag to carry
  assert_eq!(
    size_of::<xi::logging::FailureReport>(),
    0,
    "a reporter with no fields has no formatting decision to store; a \
     `display_location_section: bool` would show up here"
  );

  // AND the message still survives the stripping
  let plain = strip_ansi(&format!("{report:?}"));
  assert_eq!(
    plain.trim(),
    "a failure",
    "the reporter prints the failure and nothing else: {plain}"
  );
}

/// Scenario: a cause chain survives the stripping.
///
/// The footer is removed; the information an operator can act on is not.
/// Without this, `the reporter prints nothing extra` could be satisfied by
/// a reporter that prints nothing at all.
#[test]
fn a_cause_chain_still_reaches_the_operator() {
  // GIVEN a failure with a cause, rendered through the installed reporter
  install_xi_hooks();
  let report: color_eyre::Report =
    color_eyre::eyre::eyre!("the inner reason").wrap_err("the outer failure");

  // WHEN it is rendered
  let plain = strip_ansi(&format!("{report:?}"));

  // THEN both levels reach the operator, headed as causes
  assert!(
    plain.contains("the outer failure"),
    "the failure itself: {plain}"
  );
  assert!(
    plain.contains("Caused by:"),
    "the chain is labelled: {plain}"
  );
  assert!(
    plain.contains("the inner reason"),
    "the cause survives: {plain}"
  );
  // AND nothing about xi's own source does
  assert!(
    !plain.contains(LOCATION_HEADER) && !plain.contains("crates/"),
    "SC-ODS-015 holds for a chained failure too: {plain}"
  );
}

// -- Requirement: `xi help` works and is the same as `xi --help` --------
// SC-ODS-019, from specs/xi-output-reference/spec.md.

/// Drive the real command tree, the same one `main` parses with.
fn xi_command() -> clap::Command {
  <xi::interface::Main as CommandFactory>::command()
}

fn parse_outcome(args: &[&str]) -> clap::Error {
  xi_command().try_get_matches_from(args).map_or_else(
    |err| err,
    |_| panic!("`{}` is not expected to parse into matches", args.join(" ")),
  )
}

/// Scenario: the word and the flag agree.
#[test]
fn the_word_and_the_flag_agree() {
  // GIVEN `xi help` and `xi --help`
  // WHEN both run
  let word = parse_outcome(&["xi", "help"]);
  let flag = parse_outcome(&["xi", "--help"]);

  // THEN both take the help path rather than failing to parse
  for (label, err) in [("xi help", &word), ("xi --help", &flag)] {
    assert_eq!(
      err.kind(),
      clap::error::ErrorKind::DisplayHelp,
      "`{label}` must display help, not fail: {}",
      err.render()
    );
    assert_eq!(err.exit_code(), 0, "`{label}` must exit 0");
  }
  // AND specifically not the two failure kinds it used to take
  assert_ne!(
    word.kind(),
    clap::error::ErrorKind::InvalidSubcommand,
    "`xi help` must no longer be an unrecognized subcommand"
  );
  assert_ne!(
    word.kind(),
    clap::error::ErrorKind::UnknownArgument,
    "`xi help` must no longer be an unknown argument"
  );

  // AND both print the same page
  let page = strip_ansi(&word.render().to_string());
  assert_eq!(
    page,
    strip_ansi(&flag.render().to_string()),
    "SC-ODS-019: `xi help` and `xi --help` print the same page"
  );
  // AND it is the usage block, not a one-line error
  assert!(page.contains("Usage: xi"), "the page carries usage: {page}");
  assert!(
    page.contains("Commands:"),
    "the page lists commands: {page}"
  );

  // AND today's capture is what this replaces: exit 2, suggesting `repl`
  let pre_fix = read_capture("help-word.err");
  assert!(
    pre_fix.contains("unrecognized subcommand 'help'")
      && pre_fix.contains("'repl'"),
    "help-word.err is the pre-fix baseline, and must stay in the tree as the \
     output this scenario replaces: {pre_fix}"
  );
}

/// Scenario: a subcommand's help is reachable both ways.
#[test]
fn a_subcommands_help_is_reachable_both_ways() {
  // GIVEN `xi help build` and `xi build --help`
  // WHEN both run
  let word = parse_outcome(&["xi", "help", "build"]);
  let flag = parse_outcome(&["xi", "build", "--help"]);

  // THEN both display help
  assert_eq!(
    word.kind(),
    clap::error::ErrorKind::DisplayHelp,
    "`xi help build` must display build's help: {}",
    word.render()
  );
  assert_eq!(flag.kind(), clap::error::ErrorKind::DisplayHelp);

  // AND both name build, identically
  let word_page = strip_ansi(&word.render().to_string());
  let flag_page = strip_ansi(&flag.render().to_string());
  assert!(
    word_page.contains("Usage: xi build"),
    "`xi help build` must resolve to build: {word_page}"
  );
  assert_eq!(
    word_page, flag_page,
    "SC-ODS-019: `xi help build` matches `xi build --help`"
  );
}

/// Scenario: a near-miss suggestion is plausible.
///
/// `typo.err` is the baseline the fix must not regress: re-enabling the
/// `help` subcommand must leave clap's did-you-mean intact, and must
/// leave a genuine typo a usage error.
#[test]
fn a_near_miss_suggestion_is_plausible() {
  // GIVEN an unrecognised subcommand
  let err = parse_outcome(&["xi", "buidl"]);

  // WHEN a suggestion is offered
  let page = strip_ansi(&err.render().to_string());

  // THEN it still fails as a usage error with exit code 2
  assert_eq!(err.kind(), clap::error::ErrorKind::InvalidSubcommand);
  assert_eq!(err.exit_code(), 2, "a usage error stays exit 2: {page}");
  // AND it still suggests a command the operator could have meant
  assert!(
    page.contains("unrecognized subcommand 'buidl'"),
    "the offending token is still named: {page}"
  );
  assert!(
    page.contains("'build'"),
    "the did-you-mean must still suggest build: {page}"
  );

  // AND the pre-fix capture agrees about what must not regress
  let baseline = read_capture("typo.err");
  assert!(
    baseline.contains("a similar subcommand exists: 'build'"),
    "typo.err is the did-you-mean baseline: {baseline}"
  );
}

// -- The top-level `help.usage` page (tasks 2.5 and 8.3) ----------------

/// The page `xi help` and `xi --help` print.
///
/// `main` intercepts a top-level `DisplayHelp` and prints
/// `interface::grouped_help()` rather than `err.render()`, so this - not
/// clap's flat list - is what an operator sees.
///
/// Task 8.3 turned that page from clap's own rendering with
/// `"  [{group}]"` lines spliced into its `Commands:` block into the
/// same `help.usage` view a subcommand's `--help` is, with the six
/// bounded contexts as the flag groups of one `UsageBlock`. The snapshot
/// below is that page and no longer a pre-redesign baseline.
///
/// Rendered through `Line::plain` rather than through
/// `interface::grouped_help`, which is the production path. The two draw
/// the same view; the difference is that `grouped_help` draws it on the
/// surface this PROCESS has, and that is two environment reads a golden
/// file must not depend on - `Capabilities::detect` allows colour
/// whenever `TERM` is not dumb (piped or not), and the width comes from
/// `winsize(stderr)`, which is the 80-column fallback under a test
/// runner and the real terminal under `cargo test --nocapture`. Tier 0
/// at the fallback width is what the page looks like with nothing to
/// vary.
#[test]
fn the_top_level_help_usage_page() {
  use xi_view::Renderer as _;

  let page = xi_design_component::Line::plain().render_to_string(
    &xi::interface::help_view(xi_core::usage_view::Depth::Full),
  );

  insta::with_settings!({
    description => "The page `xi help` and `xi --help` print: the \
                    `help.usage` view, with the six bounded contexts as \
                    the flag groups of one `UsageBlock` (task 8.3).",
  }, {
    insta::assert_snapshot!("baseline_help_usage_top_level", page);
  });
}
