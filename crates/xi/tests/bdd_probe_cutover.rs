//! BDD: the six success criteria task 10.3 measures, re-run end to end.
//!
//! Task 2.8's `bdd_golden_state_surfaces.rs` calls the view functions
//! directly, which is what lets it run inside `nix flake check`. That
//! shape proves a view renders correctly and cannot prove the binary
//! reaches it: a surface can be ported perfectly and still be wired to
//! the wrong arm of a `match`. This file closes that gap from the other
//! end. It asserts over `corpus-cutover/`, the bytes
//! `lab/nix-error-dx/harness/cli_probe.sh` captured from
//! `target/debug/xi` after sections 2 and 10, so what is under test is
//! the invocation rather than the function.
//!
//! Six criteria, each a diff against whichever earlier corpus recorded
//! the defect, because `xi-output-state`'s own first requirement says a
//! prohibition without a measurement is a preference:
//!
//! | | acceptance case | recorded in |
//! | --- | --- | --- |
//! | SC-ODS-015 | no `crates/<name>/src/` path | `corpus/`, 7 of 7 |
//! | SC-ODS-016 | `xi vm list` with no VMs | `corpus-plain/` |
//! | SC-ODS-017 | `xi doctor`'s remedy | `corpus-plain/`, 7 times |
//! | SC-ODS-018 | `xi deploy -n`'s spellings | `corpus-plain/` |
//! | SC-ODS-019 | `xi help` against `xi --help` | `corpus/`, exit 2 |
//! | SC-ODS-022 | `xi deploy -n` on a refusal | `corpus-plain/`, exit 0 |
//!
//! Nothing here spawns a binary, evaluates a flake or needs a terminal.
//! Every capture is a committed file inside this crate's own `tests/`
//! tree, guarded by `the_corpus_lives_inside_the_crate`: `lab/` is
//! outside the nix build's source fileset, and a gate that can only run
//! in one dirty worktree is not a gate.

#![expect(
  clippy::expect_used,
  clippy::panic,
  reason = "A test reports by panicking; these are assertions, not production \
            control flow."
)]

use std::path::{Path, PathBuf};

use xi_deploy::{
  decision::RefuseReason,
  push::args::{PushBackend, PushMode},
  unified_args::{DeployMechanism, DeployScope},
};

// -- The three corpora --------------------------------------------------

/// `cli_probe.sh`'s twenty-one probes, in the order it runs them.
///
/// Spelled out rather than derived from `_summary.txt` so that a corpus
/// re-captured with a shortened probe list fails here instead of
/// quietly measuring less.
const PROBES: &[&str] = &[
  "doctor",
  "show",
  "lib",
  "test-list",
  "develop-status",
  "develop-list",
  "daemon-status",
  "vm-list",
  "vm-status",
  "cache-status",
  "cache-doctor",
  "auth-status",
  "os-info",
  "sources-status",
  "home-status",
  "agent-stage",
  "agent-validate",
  "deploy-plan",
  "help-word",
  "typo",
  "deploy-help",
];

/// The two halves `cli_probe.sh` does not run, captured beside it.
///
/// SC-ODS-019 is a statement about a *pair* in each case, and the probe
/// runs only one half of each: `xi help` but not `xi --help`, `xi deploy
/// --help` but not `xi help deploy`.
const EXTRAS: &[&str] = &["help-flag", "help-word-deploy"];

fn corpus_dir(name: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join(name)
}

fn read(dir: &str, file: &str) -> String {
  let path = corpus_dir(dir).join(file);
  std::fs::read_to_string(&path).unwrap_or_else(|err| {
    panic!(
      "the committed capture {} must stay in the tree - it is the baseline \
       these assertions are measured against ({err})",
      path.display()
    )
  })
}

/// Everything one invocation printed, both streams joined.
///
/// `cli_probe.sh`'s own leak detector reads `.err` only, which left its
/// largest surfaces unexamined: `deploy --help` alone is eighty-two
/// lines of stdout the probe never scanned. Every assertion below reads
/// both streams, so the gate is strictly wider than the probe that
/// produced the bytes.
fn invocation(dir: &str, name: &str) -> String {
  format!(
    "{}{}",
    read(dir, &format!("{name}.out")),
    read(dir, &format!("{name}.err"))
  )
}

/// A summary table's rows as `(name, exit, leaks)`, skipping the header.
///
/// `_summary.txt` and `_extra.txt` share `cli_probe.sh`'s five-column
/// format, so one parser reads both.
fn rows(dir: &str, file: &str) -> Vec<(String, i32, bool)> {
  read(dir, file)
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

fn exit_code(dir: &str, file: &str, name: &str) -> i32 {
  rows(dir, file)
    .into_iter()
    .find(|(row, ..)| row == name)
    .unwrap_or_else(|| panic!("{file} has no row for {name}"))
    .1
}

/// The exit code `cli_probe.sh` recorded for one of its twenty-one.
fn probe_exit(dir: &str, name: &str) -> i32 {
  exit_code(dir, "_summary.txt", name)
}

// -- The guard ----------------------------------------------------------

/// Scenario: the corpus travels with the crate.
///
/// The guard behind every assertion below. `lab/` is untracked and
/// excluded from `nix/crane.nix`'s fileset, which builds from the git
/// tree, so a test reading a fixture from there passes on the machine
/// that captured it and aborts inside `nix flake check`. That has
/// happened three times in this change.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

  for dir in ["corpus", "corpus-plain", "corpus-cutover"] {
    let path = corpus_dir(dir);
    assert!(
      path.starts_with(&manifest),
      "the corpus must live inside the crate: {}",
      path.display()
    );
    assert!(
      !path.to_string_lossy().contains(".."),
      "the corpus path must not climb out of the crate: {}",
      path.display()
    );
    assert!(path.is_dir(), "{} is missing", path.display());
  }

  // AND the cutover corpus holds both streams of every invocation it
  // claims to have measured, so no assertion below can be vacuous.
  for name in PROBES.iter().chain(EXTRAS) {
    for ext in ["out", "err"] {
      let path = corpus_dir("corpus-cutover").join(format!("{name}.{ext}"));
      assert!(
        path.is_file(),
        "the capture for {name} must ship with the crate: {}",
        path.display()
      );
    }
  }
}

/// Scenario: the cutover measures the same invocations as its siblings.
///
/// The three corpora are a measurement only if they are measurements of
/// the same thing. A re-capture that dropped, renamed or reordered a
/// probe would otherwise read as an improvement.
#[test]
fn the_three_corpora_measure_the_same_invocations() {
  let names = |dir: &str| -> Vec<String> {
    rows(dir, "_summary.txt")
      .into_iter()
      .map(|(n, ..)| n)
      .collect()
  };

  let cutover = names("corpus-cutover");
  assert_eq!(
    cutover, PROBES,
    "cli_probe.sh runs these twenty-one, in order"
  );
  assert_eq!(
    cutover,
    names("corpus"),
    "the pre-fix corpus ran the same set"
  );
  assert_eq!(
    cutover,
    names("corpus-plain"),
    "and so did the post-demolition one"
  );

  let extras: Vec<String> = rows("corpus-cutover", "_extra.txt")
    .into_iter()
    .map(|(n, ..)| n)
    .collect();
  assert_eq!(extras, EXTRAS, "and the two halves the probe does not run");
}

// -- SC-ODS-015: a failure never names xi's own source ------------------

/// `cli_probe.sh`'s own detector, verbatim:
///
/// ```sh
/// if grep -qE 'crates[/][a-z-]+[/]src[/]' "$OUT/$name.err"; then
/// ```
///
/// Kept byte-for-byte identical to the probe, and to
/// `bdd_output_oneliners.rs`'s copy of it, so no two of the three can
/// disagree about what a leak is.
const LEAK_PATTERN: &str = r"crates[/][a-z-]+[/]src[/]";

/// The seven of seven failing invocations that leaked, pre-fix.
const LEAKED_PRE_FIX: &[&str] = &[
  "doctor",
  "develop-list",
  "vm-list",
  "vm-status",
  "auth-status",
  "os-info",
  "sources-status",
];

fn leak_detector() -> regex::Regex {
  regex::Regex::new(LEAK_PATTERN).expect("the probe's leak regex compiles")
}

/// Scenario: the probe counts the leak mechanically.
///
/// SC-ODS-015 at the invocation, against the seven of seven the
/// pre-fix corpus recorded. The negative control comes first: reading
/// the detector's verdict back off the pre-fix bytes proves the regex
/// still fires on exactly the output the fix removes, so the zero below
/// cannot be reached by softening the pattern.
#[test]
fn zero_invocations_print_a_path_into_xis_own_crates() {
  let detector = leak_detector();

  // GIVEN the pre-fix corpus, as a negative control
  let leaked: Vec<&str> = PROBES
    .iter()
    .filter(|name| detector.is_match(&read("corpus", &format!("{name}.err"))))
    .copied()
    .collect();
  assert_eq!(
    leaked, LEAKED_PRE_FIX,
    "the detector must still fire on the pre-fix bytes, or the assertion \
     below proves nothing"
  );

  // WHEN the same detector is re-run over the cutover capture, across
  // both streams rather than the probe's stderr alone
  let still_leaking: Vec<&str> = PROBES
    .iter()
    .chain(EXTRAS)
    .filter(|name| detector.is_match(&invocation("corpus-cutover", name)))
    .copied()
    .collect();

  // THEN zero of them print a path into xi's own crates
  assert!(
    still_leaking.is_empty(),
    "SC-ODS-015: zero invocations may print a `crates/<name>/src/` path, \
     found {still_leaking:?}"
  );

  // AND the probe's own tally agrees, so the capture and the summary
  // cannot drift apart
  let recorded: Vec<String> = rows("corpus-cutover", "_summary.txt")
    .into_iter()
    .filter(|&(_, _, leaks)| leaks)
    .map(|(name, ..)| name)
    .collect();
  assert!(
    recorded.is_empty(),
    "cli_probe.sh's own tally must read zero too, found {recorded:?}"
  );
}

/// Scenario: the leak detector is one pattern, not two.
///
/// `bdd_output_oneliners.rs` holds the same regex and the same seven
/// names, because section 0 measured the same defect over the same
/// corpus. Two copies of a detector are two detectors: soften one and
/// the other keeps passing, which is precisely the false green this
/// pattern is supposed to catch. The probe script itself is the third
/// copy, and it lives in `lab/`, outside the tree a test can read.
///
/// So the copies are compared here, lexically, the same way
/// `bdd_output_oneliners.rs` scans the workspace for color-eyre's
/// configuration vocabulary. Editing either file alone fails this.
#[test]
fn the_leak_detector_is_one_pattern_not_two() {
  let sibling = {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("tests/bdd_output_oneliners.rs");
    std::fs::read_to_string(&path)
      .unwrap_or_else(|err| panic!("{} is readable ({err})", path.display()))
  };

  // GIVEN the sibling's copy of the probe's regex
  let theirs = sibling
    .lines()
    .find_map(|line| {
      line
        .strip_prefix("const LEAK_PATTERN: &str = r\"")
        .and_then(|rest| rest.strip_suffix("\";"))
    })
    .expect(
      "bdd_output_oneliners.rs declares LEAK_PATTERN as a raw string literal \
       on one line; if that changed, this comparison must be updated rather \
       than deleted",
    );

  // THEN it is byte-identical to this file's
  assert_eq!(
    theirs, LEAK_PATTERN,
    "two copies of cli_probe.sh's leak regex must stay identical, or one of \
     them can be softened without the other noticing"
  );

  // AND so is its copy of the seven invocations that leaked pre-fix
  let their_probes: Vec<String> = sibling
    .split_once("const LEAKING_PROBES: &[&str] = &[")
    .and_then(|(_, rest)| rest.split_once("];"))
    .map(|(body, _)| {
      body
        .split('"')
        .skip(1)
        .step_by(2)
        .map(ToOwned::to_owned)
        .collect()
    })
    .expect("bdd_output_oneliners.rs declares LEAKING_PROBES");
  assert_eq!(
    their_probes, LEAKED_PRE_FIX,
    "and so must the baseline each measures against"
  );
}

/// Scenario: the cutover capture is still monochrome.
///
/// Section 14 took the ink out of these surfaces on purpose: `Plain` is
/// the renderer specified first, so plain text is the baseline the
/// later renderers are measured against. `corpus-plain/`'s README
/// records the drop from eleven ANSI-carrying captures to zero, and
/// nothing asserted it. A settled surface that grew colour back would
/// otherwise be invisible here, and SC-ODS-014 wants the `Plain`
/// renderer byte-identical across runs.
#[test]
fn the_settled_surfaces_print_no_escape_bytes() {
  // GIVEN the pre-fix corpus, as a negative control
  let coloured = PROBES
    .iter()
    .filter(|name| read("corpus", &format!("{name}.err")).contains('\x1b'))
    .count();
  assert_eq!(
    coloured, 11,
    "the pre-fix corpus is supposed to carry eleven ANSI-coloured captures"
  );

  // WHEN every cutover capture is scanned
  // THEN none of them carries an escape byte
  for name in PROBES.iter().chain(EXTRAS) {
    let text = invocation("corpus-cutover", name);
    assert!(
      !text.contains('\x1b'),
      "{name} printed an escape byte; these surfaces are monochrome until a \
       renderer section says otherwise"
    );
  }
}

// -- SC-ODS-016: absence is an empty result, not a failure --------------

/// The invocations that still answer "this does not exist" with a
/// non-zero exit, which is what SC-ODS-016 forbids.
///
/// The list is exact, and that is deliberate: fixing either one fails
/// this assertion, which is how the fix gets noticed. A silent cap is
/// forbidden everywhere in this design, and an exception list that can
/// grow without comment is one.
///
/// * `vm-status` (bd:xi-skg2) - `xi vm status --all` is a question, but section
///   2 routed it through `declared_or_bail` in `xi-vm/src/vm.rs`, the arm
///   `start`, `stop` and `connect` share. For an action, "there is nothing to
///   act on" at exit 1 is right; for a status query the same flake is an empty
///   result at exit 0, which is what its sibling `xi vm list` now answers from
///   the very same manifest.
/// * `develop-list` (bd:xi-b676) - "No cached devshell" at exit 1. Host state
///   rather than flake content decides this one, which is why the same
///   invocation exits 0 with forty-five rows in `corpus-plain/`.
const ABSENCE_STILL_A_FAILURE: &[&str] = &["develop-list", "vm-status"];

/// Scenario: no VMs declared is an empty inventory.
///
/// SC-ODS-016's acceptance case, as a diff. `xi vm list` in a VM-less
/// flake exited 1 with nix's `does not provide attribute` error naming
/// the internal `xi-vm-manifest` output, in both earlier corpora.
#[test]
fn an_absent_inventory_is_an_answer_at_exit_zero() {
  // GIVEN both earlier captures of this invocation, as negative controls
  for dir in ["corpus", "corpus-plain"] {
    let before = read(dir, "vm-list.err");
    assert!(
      before.contains("does not provide attribute")
        && before.contains("xi-vm-manifest"),
      "{dir}/vm-list.err is a baseline and must still fail with nix's \
       attribute error: {before}"
    );
    assert_eq!(
      probe_exit(dir, "vm-list"),
      1,
      "and must still have exited 1"
    );
  }

  // WHEN the same invocation runs against the ported surface
  let after = invocation("corpus-cutover", "vm-list");

  // THEN it exits 0
  assert_eq!(
    probe_exit("corpus-cutover", "vm-list"),
    0,
    "SC-ODS-016: absence is an answer, and an answer exits 0: {after}"
  );
  // AND prints an empty inventory stating that this flake declares none
  assert!(
    after.contains("vms (0 VMs)"),
    "the inventory is present and counted, not omitted: {after}"
  );
  assert!(
    after.contains("this flake declares no VMs"),
    "and says which absence this is: {after}"
  );
  // AND says it in xi's vocabulary rather than nix's
  assert!(
    !after.contains("does not provide attribute")
      && !after.contains("xi-vm-manifest"),
    "an internal output the operator never asked for must not reach the \
     screen: {after}"
  );
}

/// Scenario: absence answered as a failure is named, not absorbed.
///
/// The residue of SC-ODS-016 at the invocation. The acceptance case
/// above passes; two of its siblings do not, and this pins exactly
/// which two so the gap is a recorded measurement rather than a quiet
/// one. See `ABSENCE_STILL_A_FAILURE` for why each is still failing.
#[test]
fn the_invocations_still_answering_absence_with_a_failure_are_named() {
  // GIVEN every invocation whose capture reports a thing does not exist
  let reports_absence = |name: &str| {
    let text = invocation("corpus-cutover", name);
    text.contains("declares no VMs") || text.contains("No cached devshell")
  };

  // WHEN those that exit non-zero are collected
  let failing: Vec<&str> = PROBES
    .iter()
    .filter(|name| {
      reports_absence(name) && probe_exit("corpus-cutover", name) != 0
    })
    .copied()
    .collect();

  // THEN they are exactly the two this change has not reached yet
  assert_eq!(
    failing, ABSENCE_STILL_A_FAILURE,
    "SC-ODS-016's residue is a fixed, named list. A new entry is a \
     regression; a missing one is a fix that must be recorded here."
  );

  // AND each of them still says what is absent in xi's own vocabulary,
  // which is the half of the port that did land
  for name in failing {
    let text = invocation("corpus-cutover", name);
    assert!(
      !text.contains("does not provide attribute"),
      "{name} must not forward nix's vocabulary even while exiting non-zero: \
       {text}"
    );
  }
}

// -- SC-ODS-017: a remedy belongs to the finding, not to the row --------

/// Scenario: seven stale inputs produce one remedy.
///
/// SC-ODS-017's acceptance case, as a diff. `xi doctor` on the xi flake
/// printed ``xi update`` once per stale input.
#[test]
fn a_remedy_is_printed_once_where_it_was_printed_seven_times() {
  // GIVEN the post-demolition capture, as a negative control
  let before = read("corpus-plain", "doctor.out");
  assert_eq!(
    before.matches("xi update").count(),
    7,
    "the baseline is supposed to repeat the remedy seven times: {before}"
  );

  // WHEN the same invocation runs against the ported surface
  let after = invocation("corpus-cutover", "doctor");

  // THEN the remedy appears exactly once
  assert_eq!(
    after.matches("xi update").count(),
    1,
    "SC-ODS-017: one finding, one remedy: {after}"
  );
  // AND the instances it folded are counted rather than dropped
  assert!(
    after.contains("... 2 more (folded under this finding)"),
    "a silent cap is forbidden everywhere in this design: {after}"
  );
  // AND the finding the remedy belongs to is still there
  assert!(
    after.contains("warn input-freshness"),
    "folding the instances must not fold the finding: {after}"
  );
}

/// Scenario: no remedy string appears twice in one invocation.
///
/// The general form, over every capture rather than the acceptance
/// case. `xi buidl` offers two remedies and is the control for the
/// obvious wrong reading of this rule: distinct remedies in one report
/// are fine, a repeated one is not.
#[test]
fn no_remedy_string_appears_twice_in_one_invocation() {
  let remedies = |text: &str| -> Vec<String> {
    text
      .lines()
      .map(str::trim)
      .filter(|line| line.starts_with("remedy:"))
      .map(ToOwned::to_owned)
      .collect()
  };

  let mut seen_any = false;
  for name in PROBES.iter().chain(EXTRAS) {
    let lines = remedies(&invocation("corpus-cutover", name));
    seen_any |= !lines.is_empty();

    let mut unique = lines.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(
      unique.len(),
      lines.len(),
      "SC-ODS-017: {name} prints a remedy more than once: {lines:?}"
    );
  }
  assert!(
    seen_any,
    "no capture carries a `remedy:` line at all, so this assertion is \
     measuring nothing"
  );

  // AND two *different* remedies in one report are not the defect
  assert_eq!(
    remedies(&invocation("corpus-cutover", "typo")).len(),
    2,
    "`xi buidl` offers both the near-miss and the index; the rule is about \
     repetition, not count"
  );
}

// -- SC-ODS-018: a printed value is a value the operator could type -----

/// Every variant spelling the proposal names, built from the types
/// themselves rather than typed out.
///
/// Derived from `Debug` so that renaming a variant moves the ban with
/// it: a hand-written list would go quietly inert the moment
/// `SystemManager` became something else.
fn rust_spellings() -> Vec<String> {
  let mut out: Vec<String> = Vec::new();
  for scope in [DeployScope::System, DeployScope::User, DeployScope::All] {
    out.push(format!("{scope:?}"));
  }
  for mechanism in [
    DeployMechanism::Nixos,
    DeployMechanism::Darwin,
    DeployMechanism::SystemManager,
  ] {
    out.push(format!("{mechanism:?}"));
  }
  for mode in [PushMode::Closure, PushMode::Sources, PushMode::TargetPull] {
    out.push(format!("{mode:?}"));
  }
  for backend in [
    PushBackend::Auto,
    PushBackend::DeployRs,
    PushBackend::Colmena,
    PushBackend::Builtin,
  ] {
    out.push(format!("{backend:?}"));
  }
  out.push(format!("{:?}", RefuseReason::NotAdopted));
  out
}

/// The flag spelling clap accepts for a value, which is the spelling
/// SC-ODS-018 says the operator must read back.
fn flag_spelling<T: clap::ValueEnum>(value: &T) -> String {
  value
    .to_possible_value()
    .expect("every variant of these enums is selectable by flag")
    .get_name()
    .to_owned()
}

/// Scenario: a resolved plan uses flag spellings.
///
/// SC-ODS-018's acceptance case, as a diff. `xi deploy -n` answered
/// `scope: System`, `mechanism: SystemManager`, `destination: refuse
/// (NotAdopted)` and `build strategy: Closure`.
#[test]
fn a_resolved_plan_is_spelled_the_way_its_flags_are() {
  // GIVEN the post-demolition capture, as a negative control
  let before = read("corpus-plain", "deploy-plan.out");
  for spelling in ["System", "SystemManager", "NotAdopted", "Closure"] {
    assert!(
      before.contains(spelling),
      "the baseline is supposed to print the Rust spelling {spelling}: \
       {before}"
    );
  }

  // WHEN the same invocation runs against the ported surface
  let after = invocation("corpus-cutover", "deploy-plan");

  // THEN no Rust spelling of any of these choices survives
  for spelling in rust_spellings() {
    assert!(
      !after.contains(&spelling),
      "SC-ODS-018: `{spelling}` is a Rust variant rendered through Debug, not \
       a value the operator could type: {after}"
    );
  }

  // AND each resolved value reads exactly as the flag that selects it
  for expected in [
    flag_spelling(&DeployScope::System),
    flag_spelling(&DeployMechanism::SystemManager),
    flag_spelling(&PushBackend::Auto),
    flag_spelling(&PushMode::Closure),
  ] {
    assert!(
      after.contains(&expected),
      "SC-ODS-018: the plan must read `{expected}`, matching the flag that \
       selects it: {after}"
    );
  }
  // AND the refusal is a sentence rather than a reason's variant name
  assert!(
    after.contains("this scope has adopted no config remote"),
    "a refusal is stated in words: {after}"
  );
}

/// Scenario: no output anywhere contains a Rust type or variant name.
///
/// The open-ended half of SC-ODS-018, over all twenty-three captures
/// rather than the acceptance case. The detector is multi-hump
/// `CamelCase`, which is the shape every type and variant name in this
/// workspace has and which no English word printed by these surfaces
/// does. `NixOS` is deliberately outside it: a trailing initialism is a
/// proper noun, not a Rust spelling.
///
/// The allowlist is empty and is meant to stay that way. A surface that
/// genuinely needs such a word (`GitHub`, say) adds it here with a
/// reason, which is the review step the ban exists to force.
#[test]
fn no_capture_contains_a_camel_case_identifier() {
  const ALLOWED: &[&str] = &[];
  let detector = regex::Regex::new(r"\b[A-Z][a-z]+(?:[A-Z][a-z]+)+\b")
    .expect("the identifier detector compiles");

  // GIVEN the post-demolition capture, as a negative control
  let before = read("corpus-plain", "deploy-plan.out");
  assert_eq!(
    detector
      .find_iter(&before)
      .map(|m| m.as_str())
      .collect::<Vec<_>>(),
    vec!["SystemManager", "NotAdopted"],
    "the detector must still find the baseline's variant names, or the \
     assertion below proves nothing"
  );

  // WHEN every cutover capture is scanned
  for name in PROBES.iter().chain(EXTRAS) {
    let text = invocation("corpus-cutover", name);
    let found: Vec<&str> = detector
      .find_iter(&text)
      .map(|m| m.as_str())
      .filter(|token| !ALLOWED.contains(token))
      .collect();

    // THEN none of them carries one
    assert!(
      found.is_empty(),
      "SC-ODS-018: {name} prints what reads as a Rust identifier: \
       {found:?}\n{text}"
    );
  }
}

// -- SC-ODS-019: `xi help` works and agrees with `xi --help` ------------

/// Scenario: the word and the flag print the same page.
///
/// SC-ODS-019's acceptance case, as a diff. `xi help` exited 2 with
/// `unrecognized subcommand 'help'` and suggested `repl`.
#[test]
fn the_word_and_the_flag_print_the_same_page() {
  // GIVEN the pre-fix capture, as a negative control
  let before = read("corpus", "help-word.err");
  assert!(
    before.contains("unrecognized subcommand 'help'")
      && before.contains("'repl'"),
    "the baseline is supposed to reject the word and suggest repl: {before}"
  );
  assert_eq!(probe_exit("corpus", "help-word"), 2, "and to have exited 2");

  // WHEN both halves run
  let word = read("corpus-cutover", "help-word.out");
  let flag = read("corpus-cutover", "help-flag.out");

  // THEN both exit 0
  assert_eq!(
    probe_exit("corpus-cutover", "help-word"),
    0,
    "SC-ODS-019: `xi help` exits 0"
  );
  assert_eq!(
    exit_code("corpus-cutover", "_extra.txt", "help-flag"),
    0,
    "SC-ODS-019: `xi --help` exits 0"
  );
  // AND print the same page, byte for byte
  assert_eq!(
    word, flag,
    "SC-ODS-019: `xi help` and `xi --help` print the same page"
  );
  // AND it is the usage page rather than a one-line error
  assert!(word.contains("Usage: xi"), "the page carries usage: {word}");
  assert!(
    word.lines().count() > 20,
    "and is the whole page, not a stub: {word}"
  );
  // AND neither half printed anything on stderr
  for half in ["help-word", "help-flag"] {
    let stderr = read("corpus-cutover", &format!("{half}.err"));
    assert!(stderr.is_empty(), "{half} wrote to stderr: {stderr}");
  }
}

/// Scenario: a subcommand's help is reachable both ways.
#[test]
fn a_subcommands_help_is_reachable_both_ways() {
  // GIVEN `xi help deploy` and `xi deploy --help`
  let word = read("corpus-cutover", "help-word-deploy.out");
  let flag = read("corpus-cutover", "deploy-help.out");

  // THEN both exit 0
  assert_eq!(
    exit_code("corpus-cutover", "_extra.txt", "help-word-deploy"),
    0,
    "SC-ODS-019: `xi help deploy` exits 0"
  );
  assert_eq!(
    probe_exit("corpus-cutover", "deploy-help"),
    0,
    "SC-ODS-019: `xi deploy --help` exits 0"
  );
  // AND print the same page
  assert_eq!(
    word, flag,
    "SC-ODS-019: `xi help deploy` matches `xi deploy --help`"
  );
  // AND it resolved to deploy rather than falling back to the root page
  assert!(
    word.contains("subject: command xi deploy")
      && word.contains("usage: xi deploy"),
    "the page is deploy's: {word}"
  );
}

/// Scenario: the two help pages do not yet share a vocabulary.
///
/// Not a criterion, a recorded gap. SC-ODS-019 asks only that each pair
/// agree with itself, and both pairs do. They do not agree with *each
/// other*: a subcommand's page is section 2.5's `help.usage` view and
/// opens `subject: command xi deploy` / `usage: …`, while the root page
/// is still `interface::grouped_help()` wrapping clap's own rendering
/// and opens `Usage: xi …`. The proposal's own complaint about the
/// parse error - that clap's default rendering "shares no vocabulary
/// with any other xi surface" - is still true of the root page.
///
/// Pinned rather than asserted away, so that porting the root page
/// fails here and the record gets updated instead of the split going
/// quiet. Filed as bd:xi-g4q7.
#[test]
fn the_root_help_page_is_not_ported_yet() {
  let root = read("corpus-cutover", "help-word.out");
  let subcommand = read("corpus-cutover", "help-word-deploy.out");

  assert!(
    subcommand.starts_with("subject: command xi deploy"),
    "a subcommand's page is the ported `help.usage` view: {subcommand}"
  );
  assert!(
    root.contains("Usage: xi [OPTIONS] <COMMAND>")
      && !root.contains("subject: command xi"),
    "the root page is still clap's rendering, and this assertion is the \
     record of that: {root}"
  );
}

/// Scenario: a near-miss suggestion is plausible.
///
/// The control for the obvious wrong way to satisfy SC-ODS-019:
/// re-enabling the `help` subcommand must leave a genuine typo a usage
/// error with a did-you-mean, not route it to the help page.
#[test]
fn a_typo_stays_a_usage_error() {
  // GIVEN the pre-fix capture, as a baseline
  let before = read("corpus", "typo.err");
  assert!(
    before.contains("a similar subcommand exists: 'build'"),
    "the baseline is the did-you-mean that must not regress: {before}"
  );

  // WHEN the same invocation runs
  let after = invocation("corpus-cutover", "typo");

  // THEN it is still a usage error
  assert_eq!(
    probe_exit("corpus-cutover", "typo"),
    2,
    "a usage error stays exit 2: {after}"
  );
  // AND still names the offending token and a command meant instead
  assert!(
    after.contains("buidl"),
    "the offending token is still named: {after}"
  );
  assert!(
    after.contains("xi build"),
    "and the did-you-mean still suggests build: {after}"
  );
}

// -- SC-ODS-022: a dry run exits non-zero when the plan refuses ---------

/// Scenario: a dry run exits non-zero when the real run would refuse.
///
/// SC-ODS-022, as a diff. `xi deploy -n` exited 0 while describing a run
/// that would refuse, in both earlier corpora.
#[test]
fn a_dry_run_exits_non_zero_when_the_plan_refuses() {
  // GIVEN the post-demolition capture, as a negative control
  let before = read("corpus-plain", "deploy-plan.out");
  assert!(
    before.contains("refuse"),
    "the baseline is supposed to describe a refusal: {before}"
  );
  assert_eq!(
    probe_exit("corpus-plain", "deploy-plan"),
    0,
    "and to have exited 0 while doing it"
  );

  // WHEN the same invocation runs against the ported surface
  let after = invocation("corpus-cutover", "deploy-plan");
  assert!(
    after.contains("would refuse"),
    "the cutover capture must still be a refusal, or this proves nothing: \
     {after}"
  );

  // THEN it exits non-zero
  assert_ne!(
    probe_exit("corpus-cutover", "deploy-plan"),
    0,
    "SC-ODS-022: a plan that cannot run is not a successful outcome: {after}"
  );

  // AND the verdict and its reason are the first line, because the rest
  // is moot
  let first = read("corpus-cutover", "deploy-plan.out")
    .lines()
    .next()
    .expect("the plan printed something")
    .trim()
    .to_owned();
  assert!(
    first.starts_with("verdict: would refuse:"),
    "the refusal leads: {first}"
  );
  assert!(
    first.contains("adopted no config remote"),
    "and carries its reason: {first}"
  );
}
