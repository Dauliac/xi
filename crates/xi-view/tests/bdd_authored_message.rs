//! "An author's message is framed, never reworded", one test per
//! specification scenario. Test names are the scenario sentences.
//!
//! Task 8.7 of `xi-output-design-system`, bead `xi-l5pq.9.7`. The
//! requirement under test lives in the `xi-output-diagnostics` delta and
//! has two scenarios: a thrown message is verbatim, and a defect in the
//! raising code is distinguished - the second being the only case that
//! earns a "report this" remedy.
//!
//! Two nix captures are vendored beside this file, and the tests that
//! use them are *diffs*: they assert the capture still exhibits the
//! defect, then assert the model does not. `e07-throw` and `e08-abort`
//! are the same shape on nix's wire and opposite answers to "whose
//! fault", which is the whole of what this requirement separates.
//!
//! Gated on the default-on `plain` feature for the reason
//! `bdd_failure_model.rs` is: `--no-default-features` must still build.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

use xi_view::{
  Applicability,
  Authored,
  Failure,
  FailureKind,
  Frame,
  Layer,
  Listing,
  Plain,
  Remedy,
  Renderer,
  SourceLine,
  Span,
  StoreRewrite,
  View,
};

// ---------------------------------------------------------------------
// The corpus, and the guard that keeps it inside the crate
// ---------------------------------------------------------------------

/// The catchable raise: a message, and the code declining.
const THROW_CAPTURE: &str = "nix-e07-throw.txt";
/// The uncatchable one: the same shape, and the code already wrong.
const ABORT_CAPTURE: &str = "nix-e08-abort.txt";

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
  for capture in [THROW_CAPTURE, ABORT_CAPTURE] {
    assert!(
      !corpus(capture).trim().is_empty(),
      "an empty capture proves nothing: {capture}"
    );
  }
}

// ---------------------------------------------------------------------
// Fixtures: the two captures, as the model would hold them
// ---------------------------------------------------------------------

/// The flake root the two cases were evaluated from, so the store copy
/// can be rewritten back to a file an operator can open.
const ROOT: &str = "/home/op/nix-error-dx";

/// The store entry both captures were evaluated from.
const STORE: &str = "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source";

/// `e07-throw`'s cause, verbatim, as its author wrote it.
const THROWN: &str = "unsupported URL scheme 'gopher': xi only speaks https, \
                      got it from sources.toml";

/// `e08-abort`'s cause, verbatim, as its author wrote it - which is
/// *not* what nix's last line says. Nix wraps it in a sentence of its
/// own and a pair of quotes.
const ABORTED: &str =
  "internal invariant violated: generation index went backwards (42 -> 41)";

/// Nix's framing around the abort message, which is the rewording this
/// requirement refuses.
const FRAMING: &str = "evaluation aborted with the following error message:";

fn plain(view: &View) -> String {
  Plain::bare().render_to_string(view)
}

/// `e07-throw`'s raise site: the `throw` call, at line 11 of the case.
fn throw_site() -> Frame {
  Frame::at(StoreRewrite::local_tree(ROOT).locate(
    &format!("{STORE}/cases/eval/e07-throw.nix"),
    11,
    Some(7),
  ))
  .showing(Listing::all(vec![SourceLine {
    number: 11,
    text:   "      throw \"unsupported URL scheme '${scheme}': xi only speaks \
             https, got it from sources.toml\";"
      .to_owned(),
  }]))
  .underlining(Span {
    line:    11,
    start:   6,
    width:   5,
    message: "raised here".to_owned(),
  })
}

/// `e08-abort`'s raise site: the `abort` call, at line 5 of the case.
fn abort_site() -> Frame {
  Frame::at(StoreRewrite::local_tree(ROOT).locate(
    &format!("{STORE}/cases/eval/e08-abort.nix"),
    5,
    Some(1),
  ))
  .showing(Listing::all(vec![SourceLine {
    number: 5,
    text:   "abort \"internal invariant violated: generation index went \
             backwards (42 -> 41)\""
      .to_owned(),
  }]))
  .underlining(Span {
    line:    5,
    start:   0,
    width:   5,
    message: "raised here".to_owned(),
  })
}

fn thrown_failure() -> Failure {
  Failure::raised(Layer::Evaluation, Authored::thrown(THROWN), throw_site())
}

fn aborted_failure() -> Failure {
  Failure::raised(Layer::Evaluation, Authored::aborted(ABORTED), abort_site())
}

/// The remedies whose applicability is a condition rather than a
/// mechanical edit, which is what a "report this" is.
fn report_remedies(failure: &Failure) -> Vec<Remedy> {
  failure
    .remedies()
    .entries()
    .iter()
    .filter(|remedy| remedy.command.starts_with("git blame"))
    .cloned()
    .collect()
}

// ---------------------------------------------------------------------
// Scenario: A thrown message is verbatim
// ---------------------------------------------------------------------

#[test]
fn a_thrown_message_is_verbatim() {
  // GIVEN a failure raised by the flake's own code with a written
  // message. The capture carries it, so the test is measuring a real
  // sentence rather than one it invented.
  let captured = corpus(THROW_CAPTURE);
  assert!(
    captured.contains(THROWN),
    "the capture must carry the author's sentence, or this proves nothing"
  );

  // AND the defect the model removes: nix leaves that sentence on the
  // last line, under the trace.
  let lines: Vec<&str> = captured.trim_end().lines().collect();
  assert!(
    lines.last().is_some_and(|last| last.contains(THROWN)),
    "nix still prints the cause last"
  );

  // WHEN it is rendered
  let failure = thrown_failure();
  let bytes = plain(&View::failure(failure.clone()));

  // THEN the message is the headline unchanged. Byte for byte: a
  // headline that merely contains the message is one that could also
  // contain a rewording of it.
  assert_eq!(failure.summary(), THROWN);
  assert_eq!(
    bytes.lines().next(),
    Some(format!("fail: {THROWN}").as_str()),
    "the author's sentence is the first line, unchanged"
  );

  // AND it is printed once. A headline plus a reworded echo further
  // down is the same defect with an extra step.
  assert_eq!(bytes.matches(THROWN).count(), 1);
}

#[test]
fn the_message_survives_every_builder_the_model_offers() {
  // The summary is written once, at construction, and nothing else on
  // the type can reach it: there is no setter, and every builder below
  // adds a fact beside the cause rather than over it.
  let decorated = thrown_failure()
    .tracing(vec![], "--show-trace")
    .remedying(Remedy::always("xi update", "refresh the inputs"));
  assert_eq!(decorated.summary(), THROWN);
}

// ---------------------------------------------------------------------
// Scenario: A defect in the raising code is distinguished
// ---------------------------------------------------------------------

#[test]
fn a_defect_in_the_raising_code_is_distinguished() {
  // GIVEN an uncatchable abort rather than a catchable throw.
  let captured = corpus(ABORT_CAPTURE);

  // The defect, twice over. Nix reworded the author: the message it
  // prints is its own sentence wrapped around theirs.
  assert!(
    captured.contains(FRAMING),
    "the capture must still carry nix's framing"
  );
  assert!(
    !captured.contains(&format!("error: {ABORTED}")),
    "nix does not print the author's sentence as the error"
  );
  // And nothing in it says whose fault this is, or what to do about it.
  // The two captures are the same shape: a trace, a source excerpt, an
  // `error:` line.
  for word in ["defect", "bug", "report"] {
    assert!(
      !captured.contains(word),
      "nix's abort output says nothing about {word}"
    );
  }

  // WHEN it is rendered
  let aborted = aborted_failure();
  let bytes = plain(&View::failure(aborted.clone()));

  // THEN it is marked as a defect in the code that raised it ...
  assert_eq!(aborted.kind(), FailureKind::Aborted);
  assert!(aborted.kind().is_defect());
  assert!(aborted.kind().is_authored());
  assert!(bytes.contains("(aborted)"), "the sort is printed: {bytes}");
  assert!(
    bytes.contains("a defect in the raising code"),
    "whose defect it is, in words: {bytes}"
  );

  // ... with the author's sentence as the headline, nix's framing gone.
  assert_eq!(aborted.summary(), ABORTED);
  assert!(!aborted.summary().contains(FRAMING));
  assert_eq!(
    bytes.lines().next(),
    Some(format!("fail: {ABORTED}").as_str())
  );

  // ... and only that case gets a "report this" remedy.
  let reports = report_remedies(&aborted);
  assert_eq!(reports.len(), 1, "the abort earns exactly one: {reports:?}");
  let report = &reports[0];
  assert_eq!(
    report.command,
    "git blame -L 5,5 -- ./cases/eval/e08-abort.nix"
  );
  assert!(
    matches!(report.applicability, Applicability::When(_)),
    "reporting needs judgement xi is not making: {report:?}"
  );
  assert!(report.apply_command().is_none(), "xi never runs it unasked");
  assert!(bytes.contains(&report.command), "it is printed: {bytes}");

  // The throw is the same shape and the opposite answer: the code
  // declined an input, which is the code working.
  let thrown = thrown_failure();
  assert!(!thrown.kind().is_defect());
  assert!(thrown.kind().is_authored());
  assert!(
    report_remedies(&thrown).is_empty(),
    "a throw earns no report: {:?}",
    thrown.remedies()
  );
  assert!(thrown.remedies().is_empty());
}

#[test]
fn only_the_abort_earns_a_report_remedy() {
  // Across every kind, not just the two the scenario names. `Rejected`
  // has no author to report to, and `Defect` is xi's own bug, which is
  // reported through xi's panic surface rather than twice.
  let earns: Vec<FailureKind> = FailureKind::ALL
    .into_iter()
    .filter(|kind| {
      let failure = match kind {
        FailureKind::Thrown => thrown_failure(),
        FailureKind::Aborted => aborted_failure(),
        FailureKind::Rejected => {
          Failure::rejected(Layer::Build, "exit code 1").at(abort_site())
        },
        FailureKind::Defect => {
          Failure::defect(Layer::Xi, "index went backwards").at(abort_site())
        },
      };
      assert_eq!(failure.kind(), *kind);
      !report_remedies(&failure).is_empty()
    })
    .collect();
  assert_eq!(earns, vec![FailureKind::Aborted]);
}

#[test]
fn the_report_remedy_names_the_line_the_failure_points_at() {
  // Derived on the way out rather than stored, so it cannot name a line
  // the frame beneath it no longer shows. Re-siting the failure moves
  // the remedy with it, and leaves no stale one behind.
  let resited = aborted_failure().at(throw_site());
  let reports = report_remedies(&resited);
  assert_eq!(reports.len(), 1, "no stale remedy survives: {reports:?}");
  assert_eq!(
    reports[0].command,
    "git blame -L 11,11 -- ./cases/eval/e07-throw.nix"
  );
}

#[test]
fn the_report_remedy_is_deduplicated_like_every_other() {
  // It joins the same `Remedies` the caller's own advice is in, so the
  // "no remedy string appears more than once" rule covers it without a
  // second mechanism.
  let failure = aborted_failure().remedying(Remedy::when(
    "git blame -L 5,5 -- ./cases/eval/e08-abort.nix",
    "a caller spelling the same command",
    "it should not be printed twice",
  ));
  let bytes = plain(&View::failure(failure.clone()));
  assert_eq!(failure.remedies().entries().len(), 1);
  assert_eq!(bytes.matches("git blame").count(), 1);
}

#[test]
fn an_authored_value_carries_the_kind_the_failure_will_wear() {
  // One vocabulary: `Authored` answers in `FailureKind`, rather than in
  // a second enum spelling throw-and-abort in different words.
  let thrown = Authored::thrown(THROWN);
  let aborted = Authored::aborted(ABORTED);
  assert_eq!(thrown.kind(), FailureKind::Thrown);
  assert_eq!(aborted.kind(), FailureKind::Aborted);
  assert_eq!(thrown.message(), THROWN);
  assert_eq!(aborted.message(), ABORTED);
  assert!(!thrown.is_defect());
  assert!(aborted.is_defect());

  assert_eq!(
    Failure::raised(Layer::Evaluation, thrown, throw_site()).kind(),
    FailureKind::Thrown
  );
  assert_eq!(
    Failure::raised(Layer::Modules, aborted, abort_site()).kind(),
    FailureKind::Aborted
  );
}
