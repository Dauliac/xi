//! The failure model, one test per specification scenario where the
//! scenario is expressible at the model layer. Test names are the
//! scenario sentences.
//!
//! Task 8.1 of `xi-output-design-system`, bead `xi-l5pq.9.1`. The
//! requirements under test live in the `xi-output-diagnostics` delta:
//! "The cause is printed first", "A location shows both the path and the
//! store path", and the parts of "Log selection is semantic, not
//! positional" that are arithmetic rather than selection.
//!
//! One capture from the failure corpus is vendored beside this file, and
//! the tests that use it are *diffs*: they assert the capture still
//! exhibits the defect, then assert the model does not. A test that only
//! checked the new shape would be a preference with a test attached.
//!
//! Gated on the default-on `plain` feature for the reason
//! `bdd_view_models.rs` is: `--no-default-features` must still build.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf, time::Duration};

use xi_view::{
  BuildContext,
  ElisionReason,
  Failure,
  FailureKind,
  Frame,
  Layer,
  Listing,
  Location,
  LogSelection,
  Origin,
  OutputSegment,
  PathKind,
  Plain,
  Remedy,
  Renderer,
  Report,
  SourceLine,
  Span,
  StoreRewrite,
  Timing,
  VerbatimOutput,
  View,
  ViewName,
};

// ---------------------------------------------------------------------
// The corpus, and the guard that keeps it inside the crate
// ---------------------------------------------------------------------

/// The one nix capture these tests measure against.
const NIX_CAPTURE: &str = "nix-e07-throw.txt";

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

fn corpus(name: &str) -> String {
  let path = corpus_dir().join(name);
  fs::read_to_string(&path).unwrap_or_else(|e| {
    panic!("corpus capture {} is readable: {e}", path.display())
  })
}

#[test]
fn the_corpus_lives_inside_the_crate() {
  // `lab/` is untracked and outside the nix build's source fileset, so a
  // fixture read from there passes on the laptop that made it and aborts
  // inside `nix flake check` - the very build meant to run it.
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
  assert!(
    !corpus(NIX_CAPTURE).trim().is_empty(),
    "an empty capture proves nothing"
  );
}

// ---------------------------------------------------------------------
// Fixtures: the `e07-throw` capture, as the model would hold it
// ---------------------------------------------------------------------

/// The cause `e07-throw` reaches, verbatim, as its author wrote it.
const E07_CAUSE: &str = "unsupported URL scheme 'gopher': xi only speaks \
                         https, got it from sources.toml";

fn plain(view: &View) -> String {
  Plain::bare().render_to_string(view)
}

/// The site the capture points at: the operator's own file, with the
/// store copy it was evaluated from kept beside it, and the line that
/// raised the throw.
fn e07_site() -> Frame {
  // Through the rewrite rather than hand-built, so the openable path
  // and the store path cannot be written down as disagreeing.
  Frame::at(StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/cases/eval/e07-throw.\
     nix",
    11,
    Some(7),
  ))
  .showing(Listing::all(vec![SourceLine {
    number: 11,
    text:   "      throw \"unsupported URL scheme '${scheme}'\";".to_owned(),
  }]))
  .underlining(Span {
    line:    11,
    start:   6,
    width:   5,
    message: "raised here".to_owned(),
  })
}

/// A frame in a file the operator owns.
fn own_frame(path: &str, line: u32, text: &str) -> Frame {
  Frame::at(Location::on_disk(path, line, None)).showing(Listing::all(vec![
    SourceLine {
      number: line,
      text:   text.to_owned(),
    },
  ]))
}

/// A frame in somebody else's code: a flake input, or the store.
fn foreign_frame(kind: PathKind, path: &str, line: u32) -> Frame {
  let location = match kind {
    PathKind::Input { input } => Location::in_input(input, path, line, None),
    // No local tree answers for somebody else's store copy, so it stays
    // the store path and is not repeated beneath itself.
    PathKind::Store => StoreRewrite::fetched().locate(path, line, None),
    PathKind::Worktree | PathKind::Argv => {
      panic!("{path} is the operator's own, not foreign")
    },
  };
  Frame::at(location)
}

/// `e07-throw` as a [`Failure`]: the cause, its site, and the one frame
/// of trail that led there.
///
/// The trail is `flake.nix`, not the throw's own line: the throw's line
/// is the site, and repeating it in the trail would print one place
/// twice.
fn e07_failure() -> Failure {
  Failure::new(Layer::Evaluation, FailureKind::Thrown, E07_CAUSE)
    .at(e07_site())
    .tracing(
      vec![own_frame(
        "flake.nix",
        4,
        "packages.default = import ./cases;",
      )],
      "--show-trace",
    )
}

// ---------------------------------------------------------------------
// Requirement: the cause is printed first
// ---------------------------------------------------------------------

#[test]
fn the_cause_precedes_the_context() {
  // GIVEN the corpus capture, which is what nix prints today
  let captured = corpus(NIX_CAPTURE);
  let lines: Vec<&str> = captured.lines().collect();

  // THEN the defect is still in it: the cause is the last line, and
  // every line before it is trace.
  let last = lines.last().expect("the capture has lines");
  assert!(
    last.contains(E07_CAUSE),
    "the capture must still end on its cause: {last}"
  );
  let preceding = lines.len() - 1;
  assert!(
    preceding >= 7,
    "the capture must still bury its cause: {preceding} lines precede it"
  );
  assert!(
    !lines[0].contains(E07_CAUSE),
    "the capture must not already lead with its cause"
  );

  // WHEN the same failure is rendered from the model
  let rendered = plain(&View::failure(e07_failure()));
  let lines: Vec<&str> = rendered.lines().collect();

  // THEN the cause is the first line, and the context follows it.
  assert!(
    lines[0].contains(E07_CAUSE),
    "the cause must be the first line, got: {}",
    lines[0]
  );
  let site = lines
    .iter()
    .position(|line| line.starts_with("  --> "))
    .expect("the site is rendered");
  assert!(site > 0, "the site must follow the cause, not precede it");
}

#[test]
fn one_place_is_named_once() {
  // The site is a frame and the location is derived from it, so the
  // position the headline points at and the source printed under it are
  // the same value rather than two that can drift. Two fields naming one
  // place get printed twice, which is the defect that put the error text
  // on the screen three times, pointed at locations instead.
  let failure = e07_failure();
  let site = failure.site().expect("a site");
  assert_eq!(failure.location(), Some(site.location()));

  let rendered = plain(&View::failure(failure));
  assert_eq!(
    rendered.matches("cases/eval/e07-throw.nix:11:7").count(),
    1,
    "the site must be drawn once:\n{rendered}"
  );
  assert_eq!(
    rendered.matches("--> ").count(),
    2,
    "one gutter for the site, one for the single trail frame:\n{rendered}"
  );
}

#[test]
fn a_failure_names_its_cause_once() {
  // SC-ODS-002. The error reached the screen three times today: once
  // streamed, once in nix's own `last N log lines` block, once more
  // inside nom's box. The model holds the cause in one field, and this
  // is the assertion that one field stays one line.
  let rendered = plain(&View::failure(e07_failure()));
  assert_eq!(
    rendered.matches(E07_CAUSE).count(),
    1,
    "the cause must appear exactly once:\n{rendered}"
  );
}

#[test]
fn foreign_frames_are_counted_not_printed() {
  // GIVEN a failure with frames in the operator's code and frames in
  // nixpkgs
  let failure = Failure::new(
    Layer::Modules,
    FailureKind::Rejected,
    "The option `services.nope.enable' does not exist",
  )
  .tracing(
    vec![
      own_frame("hosts/kvm/default.nix", 12, "services.nope.enable = true;"),
      foreign_frame(
        PathKind::Store,
        "/nix/store/abc-source/lib/modules.nix",
        401,
      ),
      foreign_frame(
        PathKind::Input {
          input: "nixpkgs".to_owned(),
        },
        "lib/customisation.nix",
        416,
      ),
      own_frame("flake.nix", 4, "nixosConfigurations.kvm = ..."),
      foreign_frame(PathKind::Store, "/nix/store/abc-source/lib/types.nix", 50),
    ],
    "--show-trace",
  );

  // THEN the operator's frames are shown
  let frames = failure.frames();
  assert_eq!(frames.shown().len(), 2);
  assert!(frames.shown().iter().all(|frame| !frame.is_foreign()));

  // AND the foreign ones are counted
  let elision = frames.elided().expect("three frames were folded");
  assert_eq!(elision.omitted(), 3);
  assert_eq!(frames.total(), 5);

  // AND the means of expanding them is stated
  assert_eq!(elision.reason(), &ElisionReason::HiddenBehindFlag {
    flag: "--show-trace".to_owned(),
  });

  // AND none of the foreign paths reaches the rendering, while the count
  // and the flag both do.
  let rendered = plain(&View::failure(failure));
  assert!(!rendered.contains("modules.nix"), "{rendered}");
  assert!(!rendered.contains("customisation.nix"), "{rendered}");
  assert!(!rendered.contains("types.nix"), "{rendered}");
  assert!(rendered.contains("hosts/kvm/default.nix"), "{rendered}");
  assert!(
    rendered.contains('3'),
    "the count must be stated: {rendered}"
  );
  assert!(rendered.contains("--show-trace"), "{rendered}");
}

#[test]
fn a_frame_in_the_working_tree_is_not_foreign() {
  // The fold's whole meaning rests on this classification, so it is
  // asserted in both directions rather than inferred from one.
  assert!(!own_frame("flake.nix", 1, "{ }").is_foreign());
  assert!(
    !Frame::at(Location::in_argv("xi buidl", None))
      .underlining(Span {
        line:    1,
        start:   3,
        width:   5,
        message: "not a command".to_owned(),
      })
      .is_foreign(),
    "the command line is the operator's own"
  );
  assert!(foreign_frame(PathKind::Store, "/nix/store/x", 1).is_foreign());
  assert!(
    foreign_frame(
      PathKind::Input {
        input: "nixpkgs".to_owned(),
      },
      "lib/modules.nix",
      1,
    )
    .is_foreign()
  );
}

// ---------------------------------------------------------------------
// Requirement: a location shows both the path and the store path
// ---------------------------------------------------------------------

#[test]
fn omission_is_not_deferrable_to_a_verbosity_flag() {
  // GIVEN a build failure
  let failure = Failure::new(
    Layer::Build,
    FailureKind::Rejected,
    "builder for b01-exit-one failed with exit code 1",
  )
  .building(
    BuildContext::new(
      "/nix/store/7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-b01-exit-one.drv",
      Origin::Local,
    )
    .in_phase("build")
    .after(Timing::Measured(Duration::from_millis(1200))),
  );

  // WHEN the derivation path is considered for omission
  // THEN there is nowhere to consider it from: the field is private and
  // not optional, and the one constructor demands it. The rendering
  // carries it with no flag passed to anything.
  let rendered = plain(&View::failure(failure));
  assert!(
    rendered.contains("7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-b01-exit-one.drv"),
    "the derivation must be printed unconditionally:\n{rendered}"
  );
}

#[test]
fn a_derivation_is_a_store_path_or_it_is_not_a_derivation() {
  // The constructor takes text and builds the `PathRef` itself, so a
  // working-tree path cannot be passed off as a derivation.
  let context = BuildContext::new("/nix/store/x-y.drv", Origin::Local);
  assert_eq!(context.derivation().kind(), &PathKind::Store);
  assert_eq!(context.derivation().path(), "/nix/store/x-y.drv");
}

#[test]
fn a_build_reports_an_origin_rather_than_the_absence_of_a_flag() {
  // `Origin` is never a boolean: "local" and "on builder-01" are two
  // values of one column.
  let remote = BuildContext::new(
    "/nix/store/x-y.drv",
    Origin::Remote("builder-01".to_owned()),
  );
  assert_eq!(remote.origin(), &Origin::Remote("builder-01".to_owned()));

  let failure = Failure::new(Layer::Build, FailureKind::Rejected, "it failed")
    .building(remote);
  assert!(plain(&View::failure(failure)).contains("@builder-01"));
}

#[test]
fn a_location_with_no_store_identity_is_not_given_one() {
  // The failure model adds no field through which a store path could be
  // invented for a span of argv.
  let failure =
    Failure::new(Layer::Cli, FailureKind::Rejected, "there is no `xi buidl`")
      .at(Frame::at(Location::in_argv("xi buidl", Some(4))).showing(
        Listing::all(vec![SourceLine {
          number: 1,
          text:   "xi buidl".to_owned(),
        }]),
      ));
  assert!(failure.location().expect("a location").store().is_none());
  // And the derived location is the site's, not a second copy of it.
  assert_eq!(failure.location(), failure.site().map(Frame::location));
  assert!(!plain(&View::failure(failure)).contains("/nix/store/"));
}

// ---------------------------------------------------------------------
// Requirement: log selection is semantic, not positional
// ---------------------------------------------------------------------

#[test]
fn a_window_states_every_line_it_dropped() {
  // `b07-long-log`'s shape: 2 002 lines whose only real error is at
  // 1 961, seventeen lines outside the last-25 window nix keeps. The
  // selection is task 8.5's and is measured against the real capture in
  // `bdd_log_selection.rs`; what is under test here is the arithmetic.
  let lines: Vec<String> = (1..=2002)
    .map(|n| {
      if n == 1961 {
        "error: ld returned 1 exit status".to_owned()
      } else {
        format!("[{n}/2000] CC   src/module_{n}.o")
      }
    })
    .collect();
  let output = LogSelection::failures().window("build", lines);

  // One match, and `LogSelection::CONTEXT` lines either side of it.
  assert_eq!(output.shown(), 1 + 2 * LogSelection::CONTEXT);
  assert_eq!(output.shown() + output.elided(), output.total());
  assert_eq!(output.total(), 2002);

  // The gaps sit around the match rather than after it, which is what
  // makes a window legible as a window.
  match output.segments() {
    [
      OutputSegment::Gap(before),
      OutputSegment::Kept(lines),
      OutputSegment::Gap(after),
    ] => {
      assert_eq!(before.omitted(), 1958);
      assert_eq!(lines.len(), 5);
      assert_eq!(lines[2].number, 1961);
      assert_eq!(after.omitted(), 39);
      assert_eq!(before.reason(), &ElisionReason::Unmatched);
    },
    other => panic!("expected gap, run, gap; got {other:?}"),
  }
}

#[test]
fn an_unbroken_window_states_no_gap() {
  let output = VerbatimOutput::whole("build", vec![
    "compiling".to_owned(),
    "linking".to_owned(),
  ]);
  assert_eq!(output.elided(), 0);
  assert_eq!(output.total(), 2);
  assert!(matches!(output.segments(), [OutputSegment::Kept(lines)]
    if lines.len() == 2));

  // Whole output numbers itself from one, so a caller cannot claim the
  // whole of something and hand over a window of it.
  let OutputSegment::Kept(lines) = &output.segments()[0] else {
    panic!("expected kept lines");
  };
  assert_eq!(lines[0].number, 1);
  assert_eq!(lines[1].number, 2);
}

#[test]
fn a_window_cannot_be_a_window_onto_fewer_lines_than_it_shows() {
  // The total is not a number a caller passes alongside the lines; it is
  // counted off the lines handed over. A window claiming to show more
  // lines than the output had is therefore not arithmetic that can be
  // reached, whichever lines the selection picks.
  let lines: Vec<String> = (1..=40)
    .map(|n| {
      if n == 40 {
        "error: line forty".to_owned()
      } else {
        format!("line {n}")
      }
    })
    .collect();
  let output = LogSelection::failures().window("build", lines);
  assert_eq!(output.total(), 40);
  assert_eq!(output.shown() + output.elided(), 40);
}

#[test]
fn the_output_is_reproduced_rather_than_summarised() {
  let text = "  \tmake: *** [Makefile:7: all] Error 1";
  let output = VerbatimOutput::whole("build", vec![text.to_owned()]);
  let OutputSegment::Kept(lines) = &output.segments()[0] else {
    panic!("expected kept lines");
  };
  assert_eq!(lines[0].text, text, "verbatim means verbatim");
}

// ---------------------------------------------------------------------
// The model's own invariants
// ---------------------------------------------------------------------

#[test]
fn a_failure_cannot_exit_zero() {
  // A refusal spelled as a success is the prohibition `Verdict` exists
  // for; a failure view answers the same way, with no field that could
  // disagree.
  let view = View::failure(Failure::new(
    Layer::Xi,
    FailureKind::Defect,
    "generation index went backwards",
  ));
  assert!(view.is_failure());

  // Even with nothing attached to it at all.
  assert!(
    View::failure(Failure::new(Layer::Cache, FailureKind::Rejected, "x"))
      .is_failure()
  );
}

#[test]
fn a_failure_is_filed_under_report_failure_and_nothing_else() {
  let view = View::failure(Failure::new(
    Layer::Flake,
    FailureKind::Rejected,
    "flake does not provide attribute",
  ));
  assert_eq!(view.name, ViewName::ReportFailure);
  assert_eq!(view.name.as_str(), "report.failure");
  assert!(view.variant.is_none());

  // The variant mechanism still works, because `report.failure · usage`
  // is a variant of this view rather than an eighteenth one.
  let usage = View::failure(Failure::new(
    Layer::Cli,
    FailureKind::Rejected,
    "there is no `xi buidl` command",
  ))
  .as_variant("usage");
  assert_eq!(usage.name, ViewName::ReportFailure);
  assert_eq!(
    Plain::new().render_to_string(&usage).lines().next(),
    Some("view: report.failure (usage)")
  );
}

#[test]
fn a_defect_in_the_raising_code_is_distinguished() {
  // `e07-throw` and `e08-abort` are the same shape on the wire. The
  // model separates them, which is what lets a later task give only the
  // second a "report this" remedy. Both messages are a person's.
  assert!(!FailureKind::Thrown.is_defect());
  assert!(FailureKind::Aborted.is_defect());
  assert!(FailureKind::Thrown.is_authored());
  assert!(FailureKind::Aborted.is_authored());
  assert!(!FailureKind::Rejected.is_authored());
  assert!(FailureKind::Defect.is_defect());

  let thrown = Failure::new(Layer::Evaluation, FailureKind::Thrown, E07_CAUSE);
  let aborted = Failure::new(
    Layer::Evaluation,
    FailureKind::Aborted,
    "internal invariant violated: generation index went backwards (42 -> 41)",
  );
  assert_ne!(thrown.kind(), aborted.kind());
  assert_eq!(thrown.layer(), aborted.layer());
}

#[test]
fn an_authored_message_reaches_the_model_unchanged() {
  // The capture's own sentence, byte for byte. Rewording it overrides
  // the one person who knew what went wrong.
  let failure = e07_failure();
  assert_eq!(failure.summary(), E07_CAUSE);
  assert!(corpus(NIX_CAPTURE).contains(E07_CAUSE));
}

#[test]
fn every_layer_and_kind_has_its_own_word() {
  let mut words: Vec<&str> = Layer::ALL.iter().map(|l| l.word()).collect();
  assert_eq!(words.len(), 9);
  words.sort_unstable();
  let unique = {
    let mut w = words.clone();
    w.dedup();
    w
  };
  assert_eq!(words, unique, "layer words must be unique");

  let mut words: Vec<&str> =
    FailureKind::ALL.iter().map(|k| k.word()).collect();
  assert_eq!(words.len(), 4);
  words.sort_unstable();
  let unique = {
    let mut w = words.clone();
    w.dedup();
    w
  };
  assert_eq!(words, unique, "kind words must be unique");
}

#[test]
fn a_remedy_belongs_to_the_failure_and_is_printed_once() {
  // `Remedies::push` deduplicates by command, and the failure holds the
  // same `Remedies` every other surface does rather than a second kind
  // of list.
  let failure =
    Failure::new(Layer::Flake, FailureKind::Rejected, "input is stale")
      .remedying(Remedy::always("xi update", "refresh the inputs"))
      .remedying(Remedy::always("xi update", "refresh them again"));
  assert_eq!(failure.remedies().entries().len(), 1);
  assert_eq!(
    plain(&View::failure(failure)).matches("xi update").count(),
    1
  );
}

#[test]
fn a_failure_body_is_not_a_report_body() {
  // The two are distinguishable from the outside, which is what lets a
  // renderer give the cause a different position in each.
  let failure = View::failure(e07_failure());
  let report = View::report(ViewName::StatusReport, Report::new());
  assert!(matches!(failure.body, xi_view::Body::Failure(_)));
  assert!(matches!(report.body, xi_view::Body::Report(_)));
}
