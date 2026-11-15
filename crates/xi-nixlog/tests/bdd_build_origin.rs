//! Task 3.3: a build's machine is read from `fields[1]`, never inferred,
//! and is exposed as an [`Origin`] rather than as a boolean.
//!
//! # Reusing `xi_view::Origin`
//!
//! The specification asks for "an `Origin`, never a boolean".
//! `xi-view`'s `semantics.rs` already defines exactly that enum -
//! `Local` and `Remote(String)` - with the same justification written on
//! it: "an origin is never a boolean: 'local' and 'on `builder-1`' are
//! two values of one column, not the presence and absence of a flag".
//! Defining a second one here would give the workspace two vocabularies
//! for one fact and would make every renderer convert between them, so
//! this crate depends on `xi-view` and reuses it.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{ActivityDetail, ActivityKind, Session};
use xi_view::Origin;

/// Scenario: a local build reports an empty machine.
///
/// The specification's own scenario, measured across the failure corpus:
/// all 10 build starts carry `""` in `fields[1]`, and all 10 resolve to
/// [`Origin::Local`].
#[test]
fn a_local_build_reports_an_empty_machine() {
  // GIVEN every build-start activity in the corpus
  let mut builds = 0_usize;
  let mut local = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for node in session.graph().builds() {
      builds += 1;

      // WHEN `fields[1]` is read
      let raw = node.start.fields.text(1);
      let detail = node
        .start
        .detail
        .as_build()
        .expect("a build start carries build detail");

      // THEN the field is the empty string and the origin is local
      assert_eq!(raw, Some(""), "{capture}: a corpus build is not delegated");
      assert_eq!(detail.origin, Origin::Local);
      local += 1;
    }
  }
  assert_eq!(builds, 10, "the corpus builds ten derivations");
  assert_eq!(local, 10, "all ten ran here");
}

/// Scenario: a remote build names its machine.
///
/// The corpus has no delegated build to measure, so the fact is asserted
/// against the stream shape instead: the same event with `builder-01` in
/// `fields[1]` yields `Remote("builder-01")`, carrying the name through.
#[test]
fn a_remote_build_names_its_machine() {
  // GIVEN a build-start activity whose `fields[1]` is `builder-01`
  let capture = concat!(
    r#"@nix {"action":"start","fields":["/nix/store/x.drv","builder-01",1,1],"#,
    r#""id":9,"level":3,"parent":0,"text":"building","type":105}"#,
    "\n"
  );

  // WHEN the origin is read
  let session = Session::read(capture);
  let build = session.graph().builds().next().expect("one build");
  let detail = build.start.detail.as_build().expect("build detail");

  // THEN it names the machine, verbatim
  assert_eq!(detail.origin, Origin::Remote("builder-01".to_owned()));
  assert_eq!(detail.derivation, "/nix/store/x.drv");
  assert_eq!(detail.round, Some(1));
  assert_eq!(detail.rounds, Some(1));

  // AND the attribution a log line gets carries that origin too, so a
  // renderer never has to re-derive it from the invocation's flags
  let attribution = session.graph().attribution(build.id());
  assert_eq!(
    attribution.origin,
    Some(&Origin::Remote("builder-01".to_owned()))
  );
}

/// Scenario: the origin has no boolean spelling anywhere.
///
/// The structural half. There is no `is_local`, no `is_remote`, no
/// `remote: bool` field on [`xi_nixlog::BuildDetail`]: the only way to
/// ask the question is to match on the [`Origin`], which forces the
/// caller to have an answer for the machine's name.
#[test]
fn the_model_offers_no_boolean_spelling_of_an_origin() {
  // GIVEN this crate's sources
  let sources = source_files();

  // THEN no field or method spells an origin as a flag
  for (path, text) in &sources {
    for (number, line) in code_lines(text) {
      for banned in [
        "is_local",
        "is_remote",
        "remote: bool",
        "local: bool",
        "is_delegated",
      ] {
        assert!(
          !line.contains(banned),
          "{}:{number} spells an origin as a boolean: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: an origin is never derived from the invocation.
///
/// "and is never derived from the presence of a `--builders` flag". The
/// model never reads the command line at all, and this asserts it: no
/// source here names the flag, an environment variable or the process's
/// arguments.
#[test]
fn the_model_never_reads_the_invocation_to_decide_an_origin() {
  for (path, text) in source_files() {
    for (number, line) in code_lines(&text) {
      for banned in ["--builders", "std::env::args", "env::var", "args()"] {
        assert!(
          !line.contains(banned),
          "{}:{number} reads the invocation: {line}",
          path.display()
        );
      }
    }
  }
}

/// Scenario: an absent field is not a local build.
///
/// A build start with no `fields` at all is not "local": it is a start
/// whose detail did not decode. The model says [`ActivityDetail::Untyped`]
/// rather than inventing an origin.
#[test]
fn a_build_start_with_no_fields_has_no_origin_to_report() {
  // GIVEN a build start with no fields
  // A raw string in `concat!`, because `format_strings = true` will
  // happily split an escaped `\"` pair across a line break and emit
  // Rust that does not parse.
  let capture = concat!(
    r#"@nix {"action":"start","id":9,"parent":0,"text":"","type":105}"#,
    "\n",
  );

  // WHEN it is parsed
  let session = Session::read(capture);
  let build = session.graph().builds().next().expect("one build");

  // THEN it is still a build, and it carries no fabricated origin
  assert_eq!(build.kind(), ActivityKind::Build);
  assert_eq!(build.start.detail, ActivityDetail::Untyped);
  assert_eq!(session.graph().attribution(build.id()).origin, None);
}

/// Every `.rs` file under this crate's `src/`.
fn source_files() -> Vec<(std::path::PathBuf, String)> {
  let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
  let mut out = Vec::new();
  let mut stack = vec![dir];
  while let Some(path) = stack.pop() {
    for entry in std::fs::read_dir(&path).expect("src is readable").flatten() {
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|ext| ext == "rs") {
        let text =
          std::fs::read_to_string(&path).expect("a source is readable");
        out.push((path, text));
      }
    }
  }
  assert!(!out.is_empty(), "the crate has sources");
  out
}

/// Lines that are code rather than prose; the documentation deliberately
/// names what it forbids.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
  text.lines().enumerate().filter_map(|(index, line)| {
    let trimmed = line.trim_start();
    (!trimmed.starts_with("//") && !trimmed.is_empty())
      .then_some((index + 1, line))
  })
}
