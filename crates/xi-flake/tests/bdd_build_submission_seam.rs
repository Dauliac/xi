//! BDD: the build path submits one assembled argv, and a test can read
//! it without a Nix.
//!
//! Bead `xi-v9n9.3.1`, task 2.1 of `xi-single-build-backend`. The task
//! says "the seam, first", and this file is what makes that claim
//! falsifiable: a trait nothing drives from a fixture is ceremony, not a
//! seam.
//!
//! # What was previously untestable here, measured
//!
//! Before this file, `xi-flake` had six integration test files and every
//! one of them was a view or predicate test. Nothing asserted a single
//! byte of argv on any build path, because every path ended in a
//! `NixCommand` constructed in place and handed straight to a spawn.
//! That is the recorded cause of `xi-b7fv`: a dispatch arm went
//! unreachable and no test could have noticed, since noticing required a
//! real store.
//!
//! The scenarios below need no store, no flake, no network and no `nix`
//! on `PATH`. They reach that by passing a **remote** flake ref:
//! `resolve_local_flake_dir` returns `None` for anything that is not a
//! path, so `ensure_flake_locked` returns early and
//! `verify_flake_lock_in_sync` is skipped by the `is_some` guard. The
//! only process the function would otherwise start is the submission,
//! and the submission is now the port.
//!
//! # Why the assertions are on argv rather than on behaviour
//!
//! argv is the whole of what this function decides. Everything after it
//! belongs to Nix, which `[BB-003]` says xi does not reimplement: "Nix
//! schedules the work; xi decides only what to submit". So the complete
//! statement of what this code does is the list of strings it hands
//! over, and these scenarios pin it.
//!
//! These scenarios were written one commit before task 1.2 swapped
//! `github:srid/devour-flake` for xi's own mirror, and **not one of them
//! had to change**. That is the evidence that they assert the argv
//! contract rather than the implementation: the attribute, the input
//! name and the `flake/` namespacing are devour-flake's mechanism, which
//! the mirror reproduces, and only the thing being aimed moved. The one
//! scenario added for 1.2 is the one that pins what moved.
//!
//! # Why `xi check` is in this file and not its own
//!
//! Bead `xi-524r` put the check path through the same port, so the same
//! `Recorder` answers the same questions about it with no second fixture.
//! A separate file would have had to copy `Recorder` and
//! `CountingMonitor` wholesale to assert a different verb through one
//! seam, and a duplicated fixture is a fixture that drifts.

use std::sync::Mutex;

use color_eyre::Result;
use nix_command::NixCommand;
use xi_core::sink::Sink;
use xi_flake::{args::CheckArgs, build_all_for_flake_ref, submit::Submit};

/// A flake ref that is not a path, so every lock step before the
/// submission returns early and this file starts no process at all.
const REMOTE: &str = "github:owner/repo";

/// Records the submission instead of running it.
#[derive(Default)]
struct Recorder {
  /// argv of every submission, with `argv[0]` dropped: that entry is
  /// `XI_NIX_BIN` or a `PATH` lookup, so asserting it would make the
  /// scenario depend on the machine it runs on.
  argv:    Mutex<Vec<Vec<String>>>,
  /// Whether the predicate the call site passed matches the read-only
  /// lock warning. A closure cannot be compared, but what it answers
  /// can, and that is the property the call site is choosing.
  filters: Mutex<Vec<bool>>,
  /// The same question for the noise `nix flake check` emits about
  /// incompatible systems. Recorded separately because the two call
  /// sites must answer it differently: checking has suppressed that
  /// warning since long before the port existed, and a check submission
  /// that carried the build's `|_| false` would regress it in silence.
  noise:   Mutex<Vec<bool>>,
  /// Whether a live region reached the submission.
  ///
  /// Recorded per submission because the answer is a property of the
  /// CALL SITE rather than of the trait: `--all` hands the composition
  /// root's monitor through, `--recursive` deliberately hands none, and
  /// before task 2.5 the `--all` arm dropped it on the floor.
  watched: Mutex<Vec<bool>>,
}

impl Recorder {
  fn only_submission(&self) -> Vec<String> {
    let argv = self.argv.lock().unwrap();
    assert_eq!(argv.len(), 1, "expected exactly one submission");
    argv[0].clone()
  }
}

impl Submit for Recorder {
  fn submit(
    &self,
    cmd: &NixCommand,
    _sink: &Sink,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()> {
    self.watched.lock().unwrap().push(monitor.is_some());
    let argv: Vec<String> = cmd
      .argv()
      .into_iter()
      .skip(1)
      .map(|a| a.to_string_lossy().into_owned())
      .collect();
    self.argv.lock().unwrap().push(argv);
    self.filters.lock().unwrap().push(suppress(
      "warning: not writing modified lock file of flake \
       'path:/nix/store/aaaa-source'",
    ));
    self.noise.lock().unwrap().push(suppress(
      "warning: The check omitted these incompatible systems: aarch64-darwin",
    ));
    Ok(())
  }
}

/// A live region that does nothing but exist.
///
/// These scenarios assert that a monitor *reaches* the submission, not
/// what it draws: what it draws depends on a real stream, and
/// `crates/xi-nixlog/tests/bdd_keep_going_attribution.rs` already proves
/// that half against two committed recordings. Splitting them keeps this
/// file free of nix and that one free of argv.
#[derive(Default)]
struct CountingMonitor;

impl xi_core::nixlog::Monitor for CountingMonitor {
  fn line(&mut self, _text: &str) {}

  fn graph(&mut self, _graph: xi_view::DependencyGraph) {}

  fn finish(&mut self, _failed: bool) {}
}

/// The index of `needle` in `argv`, failing with the whole argv rather
/// than with `None`, because a missing flag is read far faster beside
/// what was actually submitted.
fn index_of(argv: &[String], needle: &str) -> usize {
  argv
    .iter()
    .position(|a| a == needle)
    .unwrap_or_else(|| panic!("{needle} missing from argv: {argv:?}"))
}

fn build_all(extra: &[String], dry: bool, recorder: &Recorder) -> Result<()> {
  // A tempdir rather than the real XDG cache: `Mirror::prepare` writes
  // when no packaged mirror is set, and a scenario that writes into the
  // developer's own cache would be the one piece of ambient state left
  // in a file whose whole claim is that it has none.
  let cache = tempfile::tempdir()?;
  build_all_for_flake_ref(REMOTE, &[], extra, dry, xi_flake::submit::Run {
    sink:       &Sink::capture(),
    submit:     recorder,
    cache_root: cache.path(),
    monitor:    None,
  })
}

/// The submission aims the wrapper flake at the target with
/// `--override-input`, which is the whole mechanism: the wrapper's
/// `packages.default` depends on every output of its input named `flake`.
#[test]
fn the_aggregate_is_aimed_at_the_target_with_override_input() {
  let recorder = Recorder::default();
  build_all(&[], false, &recorder).unwrap();
  let argv = recorder.only_submission();

  assert_eq!(argv.first().map(String::as_str), Some("build"));

  let installable = &argv[1];
  assert!(
    installable.ends_with("#default"),
    "the aggregate attribute is `default`, got {installable}"
  );

  let at = index_of(&argv, "--override-input");
  assert_eq!(
    argv[at + 1],
    "flake",
    "the wrapper's input is named `flake`; see flake-mirror's argv contract"
  );
  assert_eq!(argv[at + 2], REMOTE);

  // The aggregate wants nothing in the working directory: it is building
  // every output of someone else's flake, not producing a `result` link.
  assert!(argv.contains(&"--no-link".to_owned()), "argv: {argv:?}");
}

/// Nothing in the submission is fetched from the network.
///
/// Task 1.2 of the change, and the reason it is a scenario rather than a
/// reading of the diff: `--offline` is documented in
/// `docs/guides/develop/ci.md` and could not work, because the first
/// thing this path did was build
/// `github:srid/devour-flake/<pinned rev>#default`. A pin invisible to
/// `flake.lock` is also a pin `nix flake metadata` cannot report and no
/// update tooling touches.
///
/// The assertion is on the scheme rather than on the string, so
/// re-pinning a different third-party flake fails here too.
#[test]
fn the_submission_fetches_nothing_the_flake_did_not_ask_for() {
  let recorder = Recorder::default();
  build_all(&[], false, &recorder).unwrap();
  let argv = recorder.only_submission();

  let installable = &argv[1];
  assert!(
    installable.starts_with("path:"),
    "the mirror is a local path, got {installable}"
  );
  // The target is still allowed to be remote: that is the user's flake,
  // and fetching it is what they asked for. Only argv[1], the thing xi
  // supplies, is pinned to a local path here.
  assert!(
    !argv[1..2].iter().any(|a| a.contains("devour-flake")),
    "argv: {argv:?}"
  );
}

/// `--override-input` in the user's own extra args addresses the TARGET
/// flake, not the wrapper, so it has to be re-rooted under `flake/`.
/// Getting this wrong silently overrides nothing, which is the failure
/// mode worth a scenario.
#[test]
fn a_users_override_input_is_rerooted_under_the_wrapper() {
  let extra: Vec<String> = ["--override-input", "nixpkgs", "github:nixos/x"]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();

  let recorder = Recorder::default();
  build_all(&extra, false, &recorder).unwrap();
  let argv = recorder.only_submission();

  assert!(
    argv.contains(&"flake/nixpkgs".to_owned()),
    "the user's input name must be re-rooted under the wrapper: {argv:?}"
  );
  assert!(
    !argv.contains(&"nixpkgs".to_owned()),
    "the un-rerooted name would address the wrapper's own inputs: {argv:?}"
  );
  // The wrapper's own aim survives the rewrite: two `--override-input`
  // pairs, and only one of them was rewritten.
  assert_eq!(
    argv.iter().filter(|a| *a == "--override-input").count(),
    2,
    "argv: {argv:?}"
  );
  assert!(argv.contains(&REMOTE.to_owned()), "argv: {argv:?}");
}

/// `--dry-run` is present when asked for and absent otherwise. Stated as
/// one scenario because the absence is the half that rots: a flag that
/// is always passed still passes a test that only checks the `true` case.
#[test]
fn dry_run_is_passed_only_when_asked_for() {
  let dry = Recorder::default();
  build_all(&[], true, &dry).unwrap();
  assert!(
    dry.only_submission().contains(&"--dry-run".to_owned()),
    "a dry build must not realise anything"
  );

  let wet = Recorder::default();
  build_all(&[], false, &wet).unwrap();
  assert!(
    !wet.only_submission().contains(&"--dry-run".to_owned()),
    "a normal build must actually build"
  );
}

/// The aggregate always asks nix to keep going past a failure.
///
/// Task 2.4, and on this path it is a requirement rather than a
/// preference. `[BB-005]`'s first scenario ends "AND one failure does
/// not abort the remaining work", so an aggregate that stopped at the
/// first broken leaf would fail the capability: the operator asked to
/// build everything and would learn about one failure per run.
///
/// Before this, `--keep-going` arrived only if the operator passed `-k`
/// or set `XI_KEEP_GOING`, so the default run was the one that could not
/// satisfy the requirement.
#[test]
fn the_aggregate_keeps_going_past_a_failure_without_being_asked() {
  let recorder = Recorder::default();
  build_all(&[], false, &recorder).unwrap();

  assert!(
    recorder
      .only_submission()
      .contains(&"--keep-going".to_owned()),
    "a run that stops at the first failure cannot report the rest"
  );
}

/// And it asks exactly once, however the operator spelled it.
///
/// The half that rots. Adding the flag unconditionally is one line and
/// passes the scenario above; it also emits `--keep-going --keep-going`
/// for everyone who already passes `-k`, which nix tolerates and a
/// reader does not. Both spellings are checked because the short one
/// reaches the same argv through a different door: `-k` becomes
/// `--keep-going` in the typed passthrough, but `-- -k` arrives verbatim
/// in the extra args.
#[test]
fn keep_going_is_asked_for_exactly_once_however_it_was_spelled() {
  for already in [vec!["--keep-going".to_owned()], vec!["-k".to_owned()]] {
    let recorder = Recorder::default();
    build_all(&already, false, &recorder).unwrap();
    let argv = recorder.only_submission();

    let asked = argv
      .iter()
      .filter(|arg| *arg == "--keep-going" || *arg == "-k")
      .count();
    assert_eq!(
      asked, 1,
      "spelled {already:?}, got {asked} in argv: {argv:?}"
    );
  }
}

/// A live region offered to the build reaches the submission.
///
/// Task 2.5, and the defect it closes was silent. `BuildArgs::run_live`
/// takes `monitor: Option<&mut dyn Monitor>` and its `--all` arm read
/// `return self.run_build_all(sink)`: the monitor was accepted at the
/// door and dropped one line later, so `xi build --all` opened a live
/// region and then built with no way to feed it. Nothing failed. The
/// region was simply empty.
///
/// The cause was two public functions that each threw away half of what
/// `xi-core`'s private `drive` already accepted: `run_live` passed
/// `|_| false` for the predicate, `run_filtered` passed an appending
/// target instead of a monitor. The aggregate build needs both, because
/// it is the one invocation whose wrapper flake is read-only (so it must
/// suppress the lock warning) and the one building every output (so it
/// has the most to draw). It had to choose, and it chose the filter.
///
/// Asserted through the port rather than by reading the source: the
/// fixture records whether a monitor arrived, which is the only thing
/// the call site can get wrong.
#[test]
fn a_live_region_offered_to_the_build_reaches_the_submission() {
  // GIVEN a composition root that opened a region
  let mut region = CountingMonitor::default();
  let recorder = Recorder::default();
  let cache = tempfile::tempdir().expect("tempdir");

  // WHEN the aggregate is built
  build_all_for_flake_ref(REMOTE, &[], &[], false, xi_flake::submit::Run {
    sink:       &Sink::capture(),
    submit:     &recorder,
    cache_root: cache.path(),
    monitor:    Some(&mut region),
  })
  .unwrap();

  // THEN the submission was given it, rather than being handed None
  assert_eq!(
    recorder.watched.lock().unwrap().as_slice(),
    [true],
    "the monitor must survive the trip from the root to the submission"
  );
}

/// And the absence is a real absence, not an artefact of the fixture.
///
/// The half that rots: a recorder that pushed `true` unconditionally
/// would pass the scenario above while proving nothing.
#[test]
fn a_build_with_no_region_passes_none_rather_than_inventing_one() {
  let recorder = Recorder::default();
  build_all(&[], false, &recorder).unwrap();

  assert_eq!(recorder.watched.lock().unwrap().as_slice(), [false]);
}

/// The call site keeps choosing the suppression, and chooses the one
/// that matches the read-only lock warning.
///
/// This is the scenario the port exists for rather than a restatement of
/// `bdd_lock_warning_filter.rs`: that file asserts the predicate answers
/// correctly, this one asserts the aggregate submission is the call site
/// that passes it. Before the seam, nothing could observe which
/// predicate reached the spawn.
#[test]
fn the_aggregate_submission_asks_for_the_lock_warning_filter() {
  let recorder = Recorder::default();
  build_all(&[], false, &recorder).unwrap();

  let filters = recorder.filters.lock().unwrap();
  assert_eq!(filters.as_slice(), [true]);
}

/// Every spelling of `xi check` hands the live region to its submission.
///
/// Bead `xi-524r`. `CheckArgs::run` has THREE submitting sites, not the
/// two its doc comment's four bullets suggest: the bare verb and a flake
/// ref with no attribute both reach `nix flake check`, and only
/// `ref#attr` reaches `nix build`. Threading a monitor into some of them
/// would make the region depend on how the operator spelled the target -
/// a defect that fails silently, exactly as `xi build --all` did before
/// task 2.5, because an unfed region is an empty region rather than an
/// error.
///
/// Four spellings for three sites, because `xi check unit` - a bare
/// attribute name, which is the spelling this bead's own reproduction
/// used - reaches the `nix build` site by a route no other entry takes:
/// `is_flake_ref` rejects it, so it is rewritten to the local flake's
/// `.#checks.<system>.unit`. Nothing else here exercises
/// `(".".to_string(), Some(target))`, and measured by mutating that arm
/// to `(target, None)`, nothing else notices: the three entries this
/// scenario shipped with all stayed green while `xi check unit`
/// submitted `nix flake check unit` and silently gained the
/// incompatible-systems suppression that only a real check may have.
///
/// The predicate is asserted beside the monitor because the two travel
/// together through one call now. The check sites must keep suppressing
/// the incompatible-systems warning, and the two `nix build` spellings
/// must NOT: those are plain builds of the author's own flake, and a
/// filter reachable from them would hide warnings they wanted to read.
///
/// No store, no flake, no network. Two targets are remote refs so
/// `resolve_local_flake_dir` returns `None` and the lock steps return
/// early; the bare verb and the bare name both resolve `.`, which is
/// this package's own directory and holds no `flake.nix`, so
/// `ensure_flake_locked` returns before it can spawn anything.
#[test]
fn every_spelling_of_check_hands_the_region_to_its_submission() {
  for (target, verb, suppresses_noise) in [
    (None, "flake", true),
    (Some(REMOTE.to_owned()), "flake", true),
    (Some(format!("{REMOTE}#unit")), "build", false),
    (Some("unit".to_owned()), "build", false),
  ] {
    // GIVEN a composition root that opened a region
    let mut region = CountingMonitor::default();
    let recorder = Recorder::default();

    // WHEN the check is run, however it was spelled
    CheckArgs {
      target:      target.clone(),
      passthrough: xi_flake::args::NixPassthroughArgs::default(),
      extra_args:  Vec::new(),
    }
    .run(&Sink::capture(), &recorder, Some(&mut region))
    .unwrap();

    // THEN the submission was given it, and it is the command this
    // spelling is supposed to submit
    assert_eq!(
      recorder.watched.lock().unwrap().as_slice(),
      [true],
      "`xi check {target:?}` dropped the region on the floor"
    );
    assert_eq!(
      recorder.only_submission().first().map(String::as_str),
      Some(verb),
      "`xi check {target:?}` submitted the wrong nix command"
    );
    assert_eq!(
      recorder.noise.lock().unwrap().as_slice(),
      [suppresses_noise],
      "`xi check {target:?}` passed the wrong suppression"
    );
  }
}

/// And a check with no region passes `None` rather than inventing one.
///
/// The half that rots: the scenario above passes against a `run` that
/// ignores its parameter and conjures a monitor of its own.
#[test]
fn a_check_with_no_region_passes_none_rather_than_inventing_one() {
  let recorder = Recorder::default();

  CheckArgs {
    target:      Some(REMOTE.to_owned()),
    passthrough: xi_flake::args::NixPassthroughArgs::default(),
    extra_args:  Vec::new(),
  }
  .run(&Sink::capture(), &recorder, None)
  .unwrap();

  assert_eq!(recorder.watched.lock().unwrap().as_slice(), [false]);
}
