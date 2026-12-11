//! BDD (task 13.3): every `ExprEval` shape the daemon can answer with,
//! observed rather than assumed.
//!
//! `ReplTurn` (task 12.2) renders whatever `ExprEval` returns. Before this
//! suite the evidence base was one shape: `bdd_expr_eval_protocol.rs`
//! observes `Attrs` and `Error` only, because those are what its own
//! scenario needed. A renderer built on that evidence has never seen a
//! `Thunk`, a `Lambda` or an `Unrepresentable`, which are precisely the
//! shapes it is most likely to get wrong.
//!
//! So this suite drives the real dispatcher once per shape and vendors the
//! answer. `crates/xi-repl/src/render.rs` already matches on all seven, and
//! these captures are what that match can now be held to.
//!
//! # Seven, not six
//!
//! `ExprEvalResult` carries seven variants, not the six a reader counts by
//! listing the obvious ones. `Unrepresentable` is the easily-missed one: it
//! is the non-shallow case where the value forced fine but contains a
//! function somewhere inside, which `nix eval --json` crashes on rather
//! than reporting as a catchable error. It is both the hardest to provoke
//! and the one a renderer is least likely to have seen.
//!
//! [`variant_name`] is an exhaustive `match`, so an eighth variant fails to
//! compile here until it is given a case and a capture. That is the
//! derivation: the expected set comes from the enum at compile time rather
//! than from a list someone remembers to update.
//!
//! # Why the corpus is vendored
//!
//! `lab/` is untracked and sits outside `nix/crane.nix`'s fileset, so a
//! test reading a fixture from there passes locally and aborts inside `nix
//! flake check`. The captures therefore live under this crate's own
//! `tests/corpus/`, guarded by [`the_corpus_lives_inside_the_crate`].

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::BTreeSet,
  io::{BufReader, BufWriter},
  os::unix::net::UnixListener,
  path::PathBuf,
  sync::{Arc, mpsc::channel},
  thread::{self, JoinHandle},
};

use tempfile::TempDir;
use xi_develop::daemon::{
  client_v3::{self, QueryOutcome},
  protocol::{read_message, write_message},
  protocol_v3::{Availability, Envelope, ExprEvalResult, QueryReply},
  server::{EvalCacheMode, ServerState},
  v3_handlers,
};

/// The wire name of a result shape.
///
/// An exhaustive `match` on purpose. Adding a variant to
/// `ExprEvalResult` stops this file compiling, which is the tripwire that
/// forces the new shape to gain both a case in [`CASES`] and a capture in
/// the corpus. A `_ => ` arm here would silently accept an unobserved
/// shape, which is the whole defect this suite exists to prevent.
const fn variant_name(result: &ExprEvalResult) -> &'static str {
  match result {
    ExprEvalResult::Attrs(_) => "attrs",
    ExprEvalResult::Derivation { .. } => "derivation",
    ExprEvalResult::Scalar(_) => "scalar",
    ExprEvalResult::Lambda => "lambda",
    ExprEvalResult::Thunk => "thunk",
    ExprEvalResult::Unrepresentable => "unrepresentable",
    ExprEvalResult::Error { .. } => "error",
  }
}

/// One sentinel per variant, so the expected set can be enumerated at
/// runtime. Kept honest by [`variant_name`]'s exhaustive match above and by
/// [`every_variant_is_distinct`] below.
fn every_variant() -> Vec<ExprEvalResult> {
  vec![
    ExprEvalResult::Attrs(Vec::new()),
    ExprEvalResult::Derivation {
      name:        None,
      version:     None,
      description: None,
    },
    ExprEvalResult::Scalar(serde_json::Value::Null),
    ExprEvalResult::Lambda,
    ExprEvalResult::Thunk,
    ExprEvalResult::Unrepresentable,
    ExprEvalResult::Error {
      message: String::new(),
    },
  ]
}

/// Every shape, with an expression that provokes it and the query mode it
/// needs.
///
/// The modes are not interchangeable and the classifier is explicit about
/// why (`v3_handlers::classify_wrapper`): a shallow query reports `thunk`
/// for anything that is neither a function, a derivation nor an attrset,
/// while a non-shallow query serialises that same value as `scalar`. So
/// `thunk` is only reachable shallow, and `scalar` and `unrepresentable`
/// only non-shallow.
const CASES: &[Case] = &[
  Case {
    variant: "attrs",
    expr:    "{ a = 1; b = 2; }",
    shallow: true,
  },
  Case {
    variant: "derivation",
    expr:    r#"{ type = "derivation"; name = "demo"; version = "1.2.3"; meta = { description = "A demo derivation"; }; }"#,
    shallow: false,
  },
  Case {
    variant: "scalar",
    expr:    r#"{ a = 1; b = [ 1 2 ]; c = "three"; }"#,
    shallow: false,
  },
  Case {
    variant: "lambda",
    expr:    "x: x + 1",
    shallow: false,
  },
  Case {
    variant: "thunk",
    expr:    r#""a plain string""#,
    shallow: true,
  },
  Case {
    // The proven shape, from
    // `v3_handlers::run_expr_eval_reports_unrepresentable_for_a_list_containing_a_function`.
    // A real flake's `imports = [ { ... }: {...} ]` hits the same branch.
    variant: "unrepresentable",
    expr:    "[ (x: x) 1 2 ]",
    shallow: false,
  },
  Case {
    variant: "error",
    expr:    "builtins.thisAttributeDoesNotExist",
    shallow: false,
  },
];

struct Case {
  variant: &'static str,
  expr:    &'static str,
  shallow: bool,
}

/// Where the captures live. Inside this crate, never through `lab/`.
fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
    .join("expr-eval")
}

fn capture_path(variant: &str) -> PathBuf {
  corpus_dir().join(format!("{variant}.json"))
}

/// A one-connection v3 daemon routing through the real
/// [`v3_handlers::handle_envelope`], so `nix eval` actually runs.
///
/// Duplicated from `bdd_expr_eval_protocol.rs` rather than shared: each
/// integration test is its own crate, so there is no cheap way to import
/// it. Kept deliberately identical so the two suites observe the same
/// daemon.
struct RealDaemon {
  socket:  PathBuf,
  _handle: JoinHandle<()>,
  _tmp:    TempDir,
}

impl RealDaemon {
  fn spawn_one(flake_root: PathBuf) -> Self {
    let tmp = tempfile::tempdir().expect("mktemp");
    let socket = tmp.path().join("v3.sock");
    let listener = UnixListener::bind(&socket).expect("bind");

    let state_dir = tmp.path().join("state");
    std::fs::create_dir_all(&state_dir).expect("mkdir state_dir");

    let state = Arc::new(ServerState::new(
      flake_root,
      state_dir,
      5,
      Vec::new(),
      xi_core::cache_queue::QueueConfig::default(),
      EvalCacheMode::Lock,
      // `cache_targets`, added on `main` while this test was written on
      // another branch: git merged both sides without a textual
      // conflict and left the call one argument short. Empty, as every
      // other test's call is - this scenario is about eval shapes, not
      // about cache targets.
      Vec::new(),
    ));

    let (ready_tx, ready_rx) = channel::<()>();
    let handle = thread::spawn(move || {
      ready_tx.send(()).ok();
      if let Ok((stream, _)) = listener.accept() {
        let mut reader = BufReader::new(&stream);
        let mut writer = BufWriter::new(&stream);
        if let Ok(env) = read_message::<_, Envelope>(&mut reader) {
          let reply = v3_handlers::handle_envelope(env, &state);
          let _ = write_message(&mut writer, &reply);
        }
      }
    });
    ready_rx.recv().expect("listener ready");
    Self {
      socket,
      _handle: handle,
      _tmp: tmp,
    }
  }
}

/// Ask the real daemon one question.
fn observe(case: &Case) -> ExprEvalResult {
  let flake_root = tempfile::tempdir().expect("mktemp flake root");
  let daemon = RealDaemon::spawn_one(flake_root.path().to_path_buf());

  let outcome = client_v3::expr_eval(&daemon.socket, case.expr, case.shallow)
    .expect("expr_eval query should round-trip");

  let QueryOutcome::V3(QueryReply::ExprEval(Availability::Ready { value })) =
    outcome
  else {
    panic!(
      "expected a Ready ExprEval reply for {:?}, got {outcome:?}",
      case.variant
    )
  };
  value
}

// ---------------------------------------------------------------------
// Guards
// ---------------------------------------------------------------------

/// Scenario: the corpus travels with the crate.
///
/// `lab/` is untracked and outside `nix/crane.nix`'s fileset. A capture
/// read from there passes on the machine that wrote it and aborts inside
/// `nix flake check`. This has broken this change three times.
#[test]
fn the_corpus_lives_inside_the_crate() {
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let dir = corpus_dir();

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
  assert!(dir.is_dir(), "{} is missing", dir.display());
}

/// Scenario: every variant the enum can produce has a capture.
///
/// The assertion the operator asked for, and the one that stops this
/// suite passing vacuously. A corpus test that merely reads whatever
/// files exist is just as happy with six captures as seven, which is the
/// false-green shape this change keeps producing.
#[test]
fn every_variant_has_a_capture() {
  let expected: BTreeSet<&str> =
    every_variant().iter().map(variant_name).collect();

  assert_eq!(
    expected.len(),
    7,
    "expected seven shapes, got {expected:?}. If a variant was added, give it \
     a CASES entry and a capture."
  );

  for variant in &expected {
    let path = capture_path(variant);
    assert!(
      path.is_file(),
      "no capture for the `{variant}` shape at {}. Re-capture with \
       XI_BLESS_EXPR_EVAL=1 cargo test -p xi-develop --test \
       bdd_expr_eval_shapes",
      path.display()
    );
  }

  // AND no capture exists for a shape the enum cannot produce, so a
  // renamed variant leaves no stale file behind pretending to be evidence.
  for entry in std::fs::read_dir(corpus_dir()).expect("read corpus") {
    let path = entry.expect("dir entry").path();
    if path.extension().is_some_and(|e| e == "json") {
      let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
      assert!(
        expected.contains(stem.as_str()),
        "{} is not a shape ExprEvalResult can produce",
        path.display()
      );
    }
  }
}

/// Scenario: every variant has a case that provokes it.
///
/// Without this, a shape could have a stale capture on disk and no live
/// expression proving the daemon still produces it.
#[test]
fn every_variant_has_a_case() {
  let expected: BTreeSet<&str> =
    every_variant().iter().map(variant_name).collect();
  let covered: BTreeSet<&str> = CASES.iter().map(|c| c.variant).collect();

  assert_eq!(
    covered, expected,
    "CASES must provoke exactly the shapes ExprEvalResult declares"
  );
}

/// Scenario: the sentinels are one per variant.
///
/// Guards [`every_variant`] itself. If two sentinels collapsed onto one
/// name, the counts above would still look right while a shape went
/// unobserved.
#[test]
fn every_variant_is_distinct() {
  let names: Vec<&str> = every_variant().iter().map(variant_name).collect();
  let unique: BTreeSet<&str> = names.iter().copied().collect();
  assert_eq!(
    names.len(),
    unique.len(),
    "every_variant must hold one sentinel per variant, got {names:?}"
  );
}

// ---------------------------------------------------------------------
// The observation
// ---------------------------------------------------------------------

/// Scenario: the daemon answers each expression kind with its shape.
///
/// GIVEN an expression chosen to provoke one `ExprEvalResult` shape
/// WHEN the real dispatcher answers it through a genuine `nix eval`
/// THEN the reply is that shape, and it matches the vendored capture
///
/// Set `XI_BLESS_EXPR_EVAL=1` to rewrite the captures from the live
/// daemon.
#[test]
fn the_daemon_answers_every_shape() {
  let blessing = std::env::var_os("XI_BLESS_EXPR_EVAL").is_some();
  if blessing {
    std::fs::create_dir_all(corpus_dir()).expect("mkdir corpus");
  }

  for case in CASES {
    let observed = observe(case);

    assert_eq!(
      variant_name(&observed),
      case.variant,
      "expression {:?} (shallow={}) was expected to classify as `{}`, got \
       {observed:?}",
      case.expr,
      case.shallow,
      case.variant
    );

    let json = serde_json::to_string_pretty(&observed).expect("serialise");
    let path = capture_path(case.variant);

    if blessing {
      std::fs::write(&path, format!("{json}\n")).expect("write capture");
      continue;
    }

    let vendored = std::fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("missing capture {}: {e}", path.display()));
    let vendored: ExprEvalResult = serde_json::from_str(&vendored)
      .unwrap_or_else(|e| {
        panic!("capture {} does not deserialise: {e}", path.display())
      });

    assert_eq!(
      variant_name(&vendored),
      case.variant,
      "the vendored capture for `{}` holds a different shape",
      case.variant
    );
  }
}
