//! Entering a session: the recap, and the honest degraded path.
//!
//! Task 11.1 of `openspec/changes/xi-output-design-system/tasks.md`,
//! bead `xi-l5pq.12.1`. The requirements are in the `xi-output-debug`
//! delta:
//!
//! > The session recaps the failure before the first prompt
//! > A degraded session says what it cannot do
//!
//! Test names are the scenario sentences, verbatim.
//!
//! # The fixture is built, not read
//!
//! The measured case behind the recap is `b07-long-log`: 2 002 lines
//! whose only real error is at line 1 961, seventeen lines outside the
//! last-25 window nix keeps. `xi-view` vendors that capture and measures
//! the window against it. What this crate needs is the *geometry*, not
//! the bytes, so the log here is built with the same geometry rather
//! than copied: a second copy of 2 002 lines would be a second thing to
//! keep in step, and `lab/` is outside the nix build's fileset, so a
//! test that read the original from there would pass here and abort
//! inside `nix flake check`.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::num::NonZeroUsize;

use xi_debug::{Cursor, DebugConfig, Entry, Fidelity, Recap, Session};
use xi_view::{
  Absence,
  Applicability,
  ElisionReason,
  Failure,
  Layer,
  OutputSegment,
  PathRef,
  Plain,
  Remedy,
  Renderer,
  Value,
  VerbatimOutput,
  View,
  ViewName,
};

/// How many lines the fixture log has, and where its one real error is.
///
/// `b07-long-log`'s geometry: the cause sits seventeen lines outside the
/// twenty-five nix would keep.
const LINES: usize = 2002;
const CAUSE_AT: usize = 1961;
const NIX_TAIL: usize = 25;
const CAUSE: &str =
  "src/link.c:118:7: error: undefined reference to `xi_session_open'";

/// The derivation the session is over.
fn derivation() -> PathRef {
  PathRef::store("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-b07-long-log.drv")
}

/// A long builder log whose only failing line is far from the end.
fn log() -> Vec<String> {
  (1..=LINES)
    .map(|n| {
      if n == CAUSE_AT {
        CAUSE.to_owned()
      } else {
        format!("[{n}/{LINES}] CC   src/module_{n}.o")
      }
    })
    .collect()
}

fn cause() -> Failure {
  Failure::rejected(Layer::Build, "builder for b07-long-log exited 1")
}

fn session(fidelity: Fidelity) -> Session {
  Session::over(
    Cursor::on(derivation()),
    cause(),
    log(),
    fidelity,
    DebugConfig::default(),
  )
}

/// The numbers of every line a recap reproduces.
fn shown_numbers(output: &VerbatimOutput) -> Vec<u32> {
  output
    .segments()
    .iter()
    .flat_map(|segment| {
      match segment {
        OutputSegment::Kept(lines) => {
          lines.iter().map(|line| line.number).collect::<Vec<_>>()
        },
        OutputSegment::Gap(_) => Vec::new(),
      }
    })
    .collect()
}

fn rendered(view: &View) -> String {
  Plain::new().render_to_string(view)
}

// ---------------------------------------------------------------------
// The fixture still carries the defect it was built for
// ---------------------------------------------------------------------

#[test]
fn the_fixture_keeps_the_geometry_it_was_built_for() {
  let lines = log();
  assert_eq!(lines.len(), LINES);

  let found: Vec<usize> = lines
    .iter()
    .enumerate()
    .filter(|(_, text)| text.contains("undefined reference"))
    .map(|(index, _)| index + 1)
    .collect();
  assert_eq!(found, vec![CAUSE_AT], "the fixture has exactly one cause");

  // AND nix's own window would miss it, by seventeen lines.
  let first_kept = LINES - NIX_TAIL + 1;
  assert!(CAUSE_AT < first_kept);
  assert_eq!(first_kept - CAUSE_AT, 17);
}

// ---------------------------------------------------------------------
// Requirement: the session recaps the failure before the first prompt
// ---------------------------------------------------------------------

#[test]
fn the_recap_precedes_the_prompt() {
  // GIVEN a session entered after a failure
  let session = session(Fidelity::Gone);
  let budget = DebugConfig::default().recap_lines.get();

  // WHEN it starts
  let entry: Entry = session.enter();

  // THEN the failing log lines are printed first: the recap is the
  // first of the entry's views, and it is the failure rather than the
  // session's own record.
  assert_eq!(entry.views()[0], entry.recap());
  assert_eq!(entry.recap().name, ViewName::ReportFailure);
  assert_eq!(entry.views()[1], entry.state());
  assert_eq!(entry.state().name, ViewName::SessionDebug);

  let recap = entry.prompt().session().recap();
  let output = recap.output().expect("the recap reproduces the log");

  // AND the line that says what went wrong is among them, which is the
  // half a positional window gets wrong.
  assert!(
    shown_numbers(output).contains(&u32::try_from(CAUSE_AT).unwrap()),
    "the cause is not in the recap: {:?}",
    shown_numbers(output)
  );
  assert!(rendered(entry.recap()).contains(CAUSE));

  // AND it is bounded by the configured line count.
  assert!(
    recap.shown() <= budget,
    "the recap reproduced {} lines against a budget of {budget}",
    recap.shown()
  );
  assert_eq!(recap.total(), LINES);
  assert_eq!(recap.shown() + recap.cut(), recap.total());

  // AND the full log is one command away, named with the derivation so
  // it can be run rather than reconstructed.
  let remedies = recap.failure().remedies();
  let full = remedies
    .entries()
    .iter()
    .find(|remedy| remedy.what == Recap::WHOLE_LOG)
    .expect("the recap offers the whole log");
  assert_eq!(full.command, format!("nix log {}", derivation().spelled()));
  assert!(rendered(entry.recap()).contains(&full.command));

  // AND the prompt is reachable only through the entry that carried the
  // recap. There is no constructor; `src/session.rs` holds that as a
  // `compile_fail`, and this is the reachable half of the same claim.
  let prompt = entry.into_prompt();
  assert_eq!(prompt.session().derivation(), &derivation());
}

#[test]
fn the_budget_is_the_configured_one_and_not_a_constant() {
  // The positive control for "bounded by a *configured* line count": a
  // recap that ignored the config would pass the assertion above by
  // accident, because the default happens to bound this log. Two
  // different budgets must produce two different recaps.
  let small = NonZeroUsize::new(1).unwrap();
  let large = NonZeroUsize::new(5).unwrap();

  let tight = Recap::of(cause(), &derivation(), log(), small);
  let loose = Recap::of(cause(), &derivation(), log(), large);

  assert_eq!(tight.shown(), 1);
  assert_eq!(loose.shown(), 5);
  assert_ne!(tight, loose);

  // AND the one line a budget of one buys is the cause, not a context
  // line and not the last line of the log.
  let output = tight.output().expect("a recap reproduces something");
  assert_eq!(shown_numbers(output), vec![
    u32::try_from(CAUSE_AT).unwrap()
  ]);
}

#[test]
fn a_recap_that_cut_nothing_offers_no_way_back() {
  // The other positive control: the `nix log` remedy is earned by an
  // omission, not printed unconditionally. `xi doctor` printing one
  // remedy seven times is the measured cost of the other behaviour.
  let short = vec!["error: nope".to_owned()];
  let recap =
    Recap::of(cause(), &derivation(), short, DebugConfig::RECAP_LINES);

  assert_eq!(recap.cut(), 0);
  assert!(
    !recap
      .failure()
      .remedies()
      .entries()
      .iter()
      .any(|remedy| remedy.what == Recap::WHOLE_LOG),
    "nothing was cut, so there is nothing to go back for"
  );
}

#[test]
fn what_the_recap_cut_is_counted_and_blamed_on_the_budget() {
  // GIVEN a log with far more failing lines than the budget allows, so
  // that the budget is what ends the window
  let noisy: Vec<String> = (1..=100)
    .map(|n| format!("error: step {n} failed"))
    .collect();
  let budget = DebugConfig::default().recap_lines;
  let recap = Recap::of(cause(), &derivation(), noisy, budget);
  let output = recap.output().expect("a recap reproduces something");

  // THEN the trailing gap names the cap. Reporting the dropped lines as
  // "did not match" would be the model lying about why they are gone:
  // every one of them matched.
  assert_eq!(recap.shown(), budget.get());
  let tail = match output.segments().last() {
    Some(OutputSegment::Gap(elision)) => elision,
    other => panic!("expected a trailing gap; got {other:?}"),
  };
  assert_eq!(tail.reason(), &ElisionReason::Capped {
    limit: budget.get(),
  });
  assert!(rendered(&recap.view()).contains("capped at"));
}

#[test]
fn a_recap_the_budget_did_not_shorten_does_not_blame_the_budget() {
  // The control for the test above. The measured log has one failing
  // line, so its whole window is five lines and the budget of twelve
  // never bites; a trailing gap that said "capped at 12" there would be
  // the model blaming a budget that did nothing. The lines past the
  // window are missing because they did not match, and that is what it
  // has to say.
  let recap = Recap::of(
    cause(),
    &derivation(),
    log(),
    DebugConfig::default().recap_lines,
  );
  let output = recap.output().expect("a recap reproduces something");

  assert_eq!(recap.shown(), 5, "one match and two lines either side");
  assert!(recap.cut() > 0, "the rest of the log is counted");
  for segment in output.segments() {
    if let OutputSegment::Gap(elision) = segment {
      assert_eq!(elision.reason(), &ElisionReason::Unmatched);
    }
  }
}

// ---------------------------------------------------------------------
// Requirement: a degraded session says what it cannot do
// ---------------------------------------------------------------------

#[test]
fn no_kept_tree_is_named_as_such() {
  // GIVEN a failure that ran without failed-tree retention
  let fidelity = Fidelity::Gone;
  assert!(fidelity.is_degraded());
  assert_eq!(fidelity.tree(), None);

  // WHEN the session starts
  let entry = session(fidelity).enter();
  let page = rendered(entry.state());

  // THEN it states that the working tree is gone. The row is present
  // and carries the absence rather than being dropped: a dropped row
  // and an unsupported one read the same to anybody who does not know
  // the schema.
  assert_eq!(
    Fidelity::Gone.value(),
    Value::Absent(Absence::new(Fidelity::GONE_BECAUSE))
  );
  assert!(page.contains("tree:"), "the row is missing:\n{page}");
  assert!(page.contains(Fidelity::GONE_BECAUSE), "{page}");
  assert!(page.contains(Fidelity::GONE_LIMITATION), "{page}");

  // AND the remedies offered are the ones that change that for next
  // time: every one of them is conditional, so none of them claims to
  // apply to the session the operator is in.
  let remedies = Fidelity::Gone.remedies();
  assert!(!remedies.is_empty(), "a degraded session advises something");
  for remedy in remedies.entries() {
    assert!(
      matches!(remedy.applicability, Applicability::When(_)),
      "`{}` is offered as if it applied now",
      remedy.command
    );
    assert_eq!(
      remedy.apply_command(),
      None,
      "`{}` is reachable by an executor",
      remedy.command
    );
    assert!(page.contains(&remedy.command), "{page}");
  }
}

#[test]
fn a_kept_tree_is_named_too_and_advises_nothing() {
  // The positive control for the test above. Every assertion there is
  // about an absence, and an absence is also what a broken check
  // reports: a `value()` that always answered `Absent`, a `remedies()`
  // that always answered the same set, and a renderer that printed
  // neither would pass it. This fixture must fail all three.
  let tree = PathRef::worktree("/tmp/nix-build-b07-long-log.drv-0");
  let fidelity = Fidelity::Kept(tree.clone());

  assert!(!fidelity.is_degraded());
  assert_eq!(fidelity.tree(), Some(&tree));
  assert_eq!(fidelity.value(), Value::Path(tree.clone()));
  assert_eq!(fidelity.limitation(), None);
  assert!(fidelity.remedies().is_empty());

  let page = rendered(session(fidelity).enter().state());
  assert!(page.contains(&tree.spelled()), "{page}");
  assert!(!page.contains(Fidelity::GONE_BECAUSE), "{page}");
  assert!(!page.contains(Fidelity::GONE_LIMITATION), "{page}");
  assert!(!page.contains(Fidelity::RETENTION), "{page}");
}

#[test]
fn retention_must_be_set_before_the_failure() {
  // GIVEN an operator who wants full fidelity
  let remedies = Fidelity::Gone.remedies();
  let remedy = remedies
    .entries()
    .first()
    .expect("a degraded session advises something");

  // WHEN the remedy is printed
  let page = rendered(session(Fidelity::Gone).enter().state());

  // THEN it states that retention must be enabled before a build
  // fails. The word is in the condition, which is the field a renderer
  // is obliged to print beside the command.
  let Applicability::When(condition) = &remedy.applicability else {
    panic!("the retention remedy is not conditional: {remedy:?}");
  };
  assert!(
    condition.contains("before the failure"),
    "the condition does not say when: {condition}"
  );
  assert!(
    page.contains(condition),
    "the condition is not printed:\n{page}"
  );

  // AND it cannot be applied retroactively: xi has no command it could
  // run on the operator's behalf that would change this session, and
  // the model gives an executor no way to ask for one.
  assert_eq!(remedy.apply_command(), None);
  assert!(remedies.machine_applicable().next().is_none());

  // The positive control for both. `apply_command` answering `None` is
  // also what a broken `apply_command` answers, so a remedy that *is*
  // machine-applicable has to come out the other way in the same test.
  let applicable = Remedy::machine("xi update", "refresh the inputs");
  assert_eq!(applicable.apply_command(), Some("xi update"));
  let mut mixed = Fidelity::Gone.remedies();
  mixed.push(applicable);
  assert_eq!(mixed.machine_applicable().count(), 1);
}
