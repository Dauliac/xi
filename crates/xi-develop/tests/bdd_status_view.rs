//! `xi develop status`, rendered with no terminal.
//!
//! Task 15.6 of `openspec/changes/xi-output-design-system/tasks.md`: "one
//! consumer ported end to end as the proof: it returns a view model, a
//! unit test renders it with `Plain` and asserts on the bytes with no
//! terminal, no environment variable and no global. Until one exists, the
//! boundary is a diagram."
//!
//! This file is that test. Everything it asserts on comes out of
//! [`xi_develop::status::view`], which is a pure function from a value to
//! a `View`; nothing in this file opens a socket, reads a variable, looks
//! at a git index or touches the process-wide cache queue.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{fs, path::PathBuf};

use xi_develop::{
  daemon::protocol::DaemonState,
  status::{Daemon, Eval, FlakeFacts, Observed, Running, Session, view},
};
use xi_view::{Outcome, Plain, Renderer as _};

/// The situation `tests/corpus/develop-status.ansi` captured: a flake
/// nobody has trusted, no daemon, no cached evaluation, seven watched
/// files and three pushes stuck in the queue.
fn as_captured() -> Observed {
  Observed::Flake(Box::new(FlakeFacts {
    root:          "/home/operator/src/xi".to_owned(),
    flake_id:      "b2a8fbd3bbd7fd0d".to_owned(),
    nested:        None,
    trusted:       false,
    session:       Session::Inactive,
    daemon:        Daemon::Stopped {
      next: "it will start when you enter the flake directory".to_owned(),
    },
    last_eval:     None,
    watched:       Some(7),
    queued_pushes: 3,
    last_error:    Vec::new(),
  }))
}

/// A flake in the healthy case: trusted, a daemon answering, an
/// evaluation behind the current environment.
fn settled() -> Observed {
  Observed::Flake(Box::new(FlakeFacts {
    root:          "/home/operator/src/xi".to_owned(),
    flake_id:      "b2a8fbd3bbd7fd0d".to_owned(),
    nested:        None,
    trusted:       true,
    session:       Session::Active {
      how: "sync".to_owned(),
    },
    daemon:        Daemon::Running(Running {
      state:       "ready".to_owned(),
      outcome:     Outcome::Ok,
      uptime_secs: 412,
      consumers:   2,
      target:      "default".to_owned(),
      packages:    64,
      pushing:     0,
    }),
    last_eval:     Some(Eval {
      age_secs:    185,
      duration_ms: 1_240,
      packages:    64,
      store_path:  Some("/nix/store/aaaa-devshell".to_owned()),
      env_file:    Some("/home/operator/.local/state/xi/env.sh".to_owned()),
      input_hash:  Some("deadbeef".to_owned()),
    }),
    watched:       Some(7),
    queued_pushes: 0,
    last_error:    Vec::new(),
  }))
}

/// Scenario: **A test renders without a terminal**, from
/// `openspec/changes/xi-output-design-system/specs/xi-output-architecture/spec.
/// md`:
///
/// > **GIVEN** any consumer's unit test
/// > **WHEN** it asserts on output
/// > **THEN** it constructs the view model and renders it with `Plain`,
/// > with no terminal, no environment variable and no global state
/// > involved
///
/// **This is the test that discharges that scenario.**
/// `crates/xi/tests/bdd_composition_root.rs` carries a test of the same
/// name from task 15.3, but it captures a `Sink` from
/// `cli_help::print_styled`: there is no view model in it and no `Plain`,
/// so it asserts the sink is injectable rather than that the facade is a
/// facade. Review flagged it as mis-named. The one below builds a
/// `xi_view::View` out of `xi-develop`'s own facts and renders it with
/// the reference renderer.
///
/// What makes the claim true rather than asserted: `view` takes a value
/// and returns a value. It cannot read `TERM`, `NO_COLOR` or `isatty`,
/// because it is handed everything it knows; and `Plain` "consults
/// nothing: not `isatty`, not `TERM`, not `NO_COLOR`, not a width".
#[test]
fn a_test_renders_without_a_terminal() {
  // GIVEN the facts one `xi develop status` invocation found out
  let observed = as_captured();

  // WHEN they are composed into the view model and rendered with Plain
  let bytes = Plain::new().render_to_string(&view(&observed));

  // THEN the bytes are exactly these, on any machine, with no terminal
  // attached and no variable set
  assert_eq!(
    bytes,
    "\
view: status.report
subject: flake /home/operator/src/xi
  flake id:   b2a8fbd3bbd7fd0d
  nested:     absent -- this flake sits under no ancestor flake
  trust:      untrusted (warn)
  session:    not active (warn)
  daemon:     not running; it will start when you enter the flake directory \
     (info)
  uptime:     absent -- the daemon is not running
  consumers:  absent -- the daemon is not running
  target:     absent -- the daemon is not running
  packages:   absent -- no cached evaluation yet
  cache push: absent -- the daemon is not running
  last eval:  absent -- no cached evaluation yet
  eval time:  absent -- no cached evaluation yet
  drv path:   absent -- no cached evaluation yet
  env file:   absent -- no cached evaluation yet
  eval cache: absent -- this evaluation was not keyed on a lock hash
  watched:    7 files (flake.nix + flake.lock)
  queue:      3 pending pushes (warn)
remedy: `xi develop trust` -- trust this flake so entering it activates the \
     devshell
remedy: `xi cache retry` -- flush the queued cache pushes
"
  );
}

/// Scenario: the healthy branch renders exactly these bytes too.
///
/// `as_captured()` is the empty case: every optional fact absent, no
/// daemon, no evaluation. It exercises none of `age`, `millis`,
/// `Value::Path`, `queue_value(0)`, `trust_value(true)` or
/// `session_value(Session::Active)`, so a mutation to any of the six
/// kept every assertion in this file green. This is the other half.
#[test]
fn a_settled_flake_renders_without_a_terminal() {
  let bytes = Plain::new().render_to_string(&view(&settled()));
  assert_eq!(
    bytes,
    "\
view: status.report
subject: flake /home/operator/src/xi
  flake id:   b2a8fbd3bbd7fd0d
  nested:     absent -- this flake sits under no ancestor flake
  trust:      trusted (ok)
  session:    active (sync) (ok)
  daemon:     ready (ok)
  uptime:     412 seconds
  consumers:  2 attached shells
  target:     default
  packages:   64 packages
  cache push: 0 paths
  last eval:  3m ago
  eval time:  1.2s
  drv path:   /nix/store/aaaa-devshell
  env file:   /home/operator/.local/state/xi/env.sh
  eval cache: deadbeef (lock mode)
  watched:    7 files (flake.nix + flake.lock)
  queue:      0 pending pushes
"
  );
}

/// Scenario: a sub-second evaluation is not `0.0s`.
///
/// The replaced code formatted the duration with `{:.1}`, which rounds.
/// Truncating instead prints a 50 ms evaluation as having taken no time
/// at all, which is the one case where the number is interesting.
#[test]
fn a_fast_evaluation_still_shows_a_duration() {
  for (ms, spelled) in [(50_u64, "0.1s"), (1_990, "2.0s"), (1_240, "1.2s")] {
    let Observed::Flake(mut facts) = settled() else {
      panic!("settled() is a flake");
    };
    if let Some(eval) = facts.last_eval.as_mut() {
      eval.duration_ms = ms;
    }
    let bytes = Plain::bare().render_to_string(&view(&Observed::Flake(facts)));
    assert!(
      row_named(&bytes, "eval time").ends_with(spelled),
      "{ms}ms should read as {spelled}: {:?}",
      row_named(&bytes, "eval time")
    );
  }
}

/// Scenario: a multi-line build failure arrives under one header.
///
/// The daemon's last error is a build log, one note per line. Without a
/// header a thirty-line nix failure reads as thirty unrelated findings
/// and nothing says where one error begins; the replaced code wrote
/// `Last error:` above its body for exactly that reason.
#[test]
fn a_multi_line_build_failure_is_one_grouped_finding() {
  let Observed::Flake(mut facts) = as_captured() else {
    panic!("as_captured() is a flake");
  };
  facts.last_error = vec![
    "error: builder for '/nix/store/xxx.drv' failed".to_owned(),
    "       last 2 log lines:".to_owned(),
    "       > cc: no such file".to_owned(),
  ];
  let bytes = Plain::bare().render_to_string(&view(&Observed::Flake(facts)));

  let findings: Vec<&str> = bytes
    .lines()
    .filter(|line| line.starts_with("fail:"))
    .collect();
  assert_eq!(
    findings.first(),
    Some(&"fail: the daemon's last build failed:"),
    "the body is led by one header: {bytes}"
  );
  assert_eq!(findings.len(), 4, "the header plus three lines: {bytes}");
  // Nothing was dropped or reflowed: every line survives verbatim.
  for line in ["failed", "last 2 log lines:", "> cc: no such file"] {
    assert!(bytes.contains(line), "`{line}` was lost: {bytes}");
  }
}

/// Scenario: **Labels share one column**, from
/// `specs/xi-output-state/spec.md`.
///
/// > **THEN** every value begins in the same column
/// > **AND** today `xi develop status` aligns five of its six labels,
/// > with `last eval:` one column out
#[test]
fn every_value_begins_in_the_same_column() {
  for observed in [as_captured(), settled()] {
    // GIVEN a status report with labels of differing lengths
    // WHEN it is rendered
    let bytes = Plain::bare().render_to_string(&view(&observed));

    // THEN every value begins in the same column
    let columns: Vec<usize> = bytes
      .lines()
      .filter(|line| line.starts_with("  "))
      .map(value_column)
      .collect();
    assert!(columns.len() >= 16, "every label is a row: {columns:?}");
    let first = columns[0];
    assert!(
      columns.iter().all(|c| *c == first),
      "values start in {} different columns: {columns:?}",
      columns
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
    );
  }
}

/// Scenario: **A missing optional fact is rendered absent**, from
/// `specs/xi-output-state/spec.md`.
///
/// > **THEN** the sources row is present and marked absent, rather than
/// > the row being omitted
///
/// `xi develop status`'s version of "the sources row" is every fact a
/// daemon or a cached evaluation would have supplied. The old code
/// omitted each of them, which left a reader unable to tell "there is no
/// derivation output" from "this build of xi does not report one".
#[test]
fn a_missing_optional_fact_is_rendered_absent() {
  // GIVEN a flake with no daemon and no cached evaluation
  let bytes = Plain::bare().render_to_string(&view(&as_captured()));

  // THEN each row is present and says why it has no value
  for (label, because) in [
    ("uptime", "the daemon is not running"),
    ("target", "the daemon is not running"),
    ("cache push", "the daemon is not running"),
    ("last eval", "no cached evaluation yet"),
    ("drv path", "no cached evaluation yet"),
    ("env file", "no cached evaluation yet"),
  ] {
    let row = row_named(&bytes, label);
    assert!(
      row.contains(&format!("absent -- {because}")),
      "`{label}` should state its absence, got: {row}"
    );
  }
}

/// Scenario: **A remedy belongs to the finding, not to the row**.
///
/// Two findings here - untrusted, and a non-empty queue - so two
/// remedies, each exactly once, below the record rather than glued onto
/// the end of the row that implied them.
#[test]
fn each_remedy_is_printed_once_below_the_record() {
  let bytes = Plain::bare().render_to_string(&view(&as_captured()));

  assert_eq!(bytes.matches("remedy: `xi develop trust`").count(), 1);
  assert_eq!(bytes.matches("remedy: `xi cache retry`").count(), 1);

  // Below the record: the first remedy line comes after the last row.
  let last_row = bytes.rfind("  queue:").unwrap();
  let first_remedy = bytes.find("remedy:").unwrap();
  assert!(first_remedy > last_row, "remedies are not below the record");

  // And the rows themselves carry no command, because a remedy is not a
  // value: the capture this replaces ended `queue:` with "run xi cache
  // retry to flush".
  assert!(!row_named(&bytes, "queue").contains("xi cache"));
  assert!(!row_named(&bytes, "trust").contains("xi develop trust"));
}

/// Scenario: **A printed value is a value the operator could type.**
///
/// The daemon's state reaches the screen through the catalog in
/// `daemon::state_meta`, lowercased, so `BuildFailed` is printed as
/// `build failed` and never as a Rust variant name.
#[test]
fn a_daemon_state_is_spelled_for_an_operator_not_for_a_compiler() {
  for (state, word, outcome) in [
    (DaemonState::Ready, "ready", Outcome::Ok),
    (
      DaemonState::BuildFailed {
        error:       "boom".to_owned(),
        retry_count: 1,
      },
      "build failed",
      Outcome::Fail,
    ),
    (
      DaemonState::WatcherDegraded,
      "watcher degraded",
      Outcome::Warn,
    ),
    (DaemonState::SelfHealing, "self-healing", Outcome::Info),
  ] {
    assert_eq!(Running::describe(&state), (word.to_owned(), outcome));
  }
}

/// A report for a directory outside any flake is still a record.
#[test]
fn a_directory_outside_a_flake_states_what_was_looked_for() {
  let bytes = Plain::bare().render_to_string(&view(&Observed::NoFlake));
  assert_eq!(
    bytes,
    "  flake: absent -- no flake.nix in this directory or any parent\nwarn: \
     not in a flake directory, so there is no devshell to report on\n"
  );
}

/// The defect this port removes, read off the committed capture.
///
/// Five of the capture's six labels put their value in column 12 and
/// `last eval:` puts its own in column 13, because each line was a
/// hand-padded `format_args!`. A `KeyVal` computes the column from its
/// own rows, so the shape that produced this is no longer expressible.
///
/// # What this capture is and is not
///
/// It is a verbatim copy of `lab/nix-error-dx`'s `develop-status.out`,
/// vendored through `crates/xi-view/tests/corpus/`. It is **not** a
/// capture of the `status()` this task deleted: that function printed
/// `session:  ✓ active (sync)` only inside a devshell and had no
/// `not active` spelling at all, so its `session:` row is not one HEAD
/// could emit. The defect it demonstrates is reproducible from the
/// deleted code regardless - `"  last eval: "` against `"  flake id: "`
/// is one column of hand-typed padding - which is why the scenario
/// stands and why this test is named for the capture rather than for
/// the code.
#[test]
fn the_captured_record_aligns_five_of_six_labels() {
  // GIVEN the capture, ANSI intact
  let captured = fs::read_to_string(corpus().join("develop-status.ansi"))
    .expect("the capture is vendored into this crate");

  // WHEN the escapes are stripped and the labelled rows are measured
  let plain = strip_ansi(&captured);
  let columns: Vec<(String, usize)> = plain
    .lines()
    .filter(|line| line.starts_with("  ") && line.contains(':'))
    .map(|line| (label_of(line), value_column(line)))
    .collect();

  // THEN there are six labels in two columns, not six in one
  assert_eq!(columns.len(), 6, "six labelled rows: {columns:?}");
  let aligned = columns.iter().filter(|(_, c)| *c == 12).count();
  assert_eq!(aligned, 5, "five of six align: {columns:?}");
  assert_eq!(
    columns
      .iter()
      .find(|(_, c)| *c != 12)
      .map(|(label, c)| (label.as_str(), *c)),
    Some(("last eval", 13)),
    "`last eval:` is the one column out: {columns:?}"
  );
}

/// The corpus is inside this crate, so `nix flake check` can read it.
///
/// `lab/` is untracked and excluded from `nix/crane.nix`'s fileset, which
/// builds from the git tree: a test reading a fixture from there passes
/// locally and aborts in the flake check. This asserts the path this file
/// reads begins at `CARGO_MANIFEST_DIR` and never climbs out of it.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let corpus = corpus();
  assert!(
    corpus.starts_with(&manifest_dir),
    "{} is outside {}",
    corpus.display(),
    manifest_dir.display()
  );
  assert!(
    !corpus.to_string_lossy().contains(".."),
    "{} climbs out of the crate",
    corpus.display()
  );
  assert!(corpus.join("develop-status.ansi").is_file());
}

fn corpus() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

/// Where the value of a `key: value` row begins, in characters.
fn value_column(line: &str) -> usize {
  let colon = line.find(':').expect("a labelled row has a colon");
  line[colon + 1..]
    .char_indices()
    .find(|(_, c)| !c.is_whitespace())
    .map_or_else(|| line.chars().count(), |(i, _)| colon + 1 + i)
}

/// The label of a `key: value` row.
fn label_of(line: &str) -> String {
  let colon = line.find(':').expect("a labelled row has a colon");
  line[..colon].trim().to_owned()
}

/// A row by its label.
fn row_named<'a>(bytes: &'a str, label: &str) -> &'a str {
  bytes
    .lines()
    .find(|line| line.trim_start().starts_with(&format!("{label}:")))
    .unwrap_or_else(|| panic!("no `{label}` row in:\n{bytes}"))
}

/// Drop CSI sequences, so a captured line can be measured.
fn strip_ansi(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut chars = text.chars();
  while let Some(c) = chars.next() {
    if c != '\u{1b}' {
      out.push(c);
      continue;
    }
    for escaped in chars.by_ref() {
      if escaped.is_ascii_alphabetic() {
        break;
      }
    }
  }
  out
}
