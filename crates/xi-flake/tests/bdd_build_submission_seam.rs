//! BDD: the aggregate build submits one assembled argv, and a test can
//! read it without a Nix.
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

use std::sync::Mutex;

use color_eyre::Result;
use nix_command::NixCommand;
use xi_core::sink::Sink;
use xi_flake::{build_all_for_flake_ref, submit::Submit};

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
    suppress: &dyn Fn(&str) -> bool,
  ) -> Result<()> {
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
    Ok(())
  }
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
  build_all_for_flake_ref(
    REMOTE,
    &[],
    extra,
    dry,
    &Sink::capture(),
    recorder,
    cache.path(),
  )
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
