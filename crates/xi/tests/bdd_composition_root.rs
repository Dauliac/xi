//! The composition root, enforced rather than described.
//!
//! Task 15.3 and 15.4 of `openspec/changes/xi-output-design-system/tasks.md`,
//! capability `xi-output-architecture`, requirement "Composition happens
//! once, at the binary's root". Two of that requirement's three scenarios
//! are discharged here in full, named after them:
//!
//! * `one_construction_site`
//! * `a_library_crate_holds_no_global_renderer`
//!
//! The third, "A test renders without a terminal", is discharged in two
//! halves and only one of them is here. Its THEN clause is "it constructs
//! the view model and renders it with `Plain`, with no terminal, no
//! environment variable and no global state involved". The
//! renders-with-`Plain` half lives in
//! `crates/xi-view/tests/bdd_corpus_fixtures.rs`, which renders view
//! models through `Plain::new().render_to_string(view)` against committed
//! fixtures. `a_test_renders_without_a_terminal` below holds the other
//! half - that the surfaces 15.3 collapsed stay capturable without a
//! terminal - over a surface that still emits bytes rather than a view
//! model. The two halves meet over one surface when task 15.6 ports a
//! consumer end to end; until then no single test is the scenario, and
//! saying otherwise would cost 15.6 its tripwire.
//!
//! # Why these live here and not in the `xtask` architecture gate
//!
//! `crates/xtask/src/arch/` holds the dependency-edge gate from bead
//! xi-blbk, and bead xi-npvf (task 15.5) owns extending it with the
//! *stream-write* class: `println!`/`eprintln!`/`io::stdout()` outside the
//! composition root. That is a different class from the one checked here.
//! This file checks **renderer construction** - who calls `Sink::stdio()` -
//! and **presentation globals**, both of which are properties of the crate
//! that *is* the composition root. They run in `cargo test -p xi`, next to
//! the `main()` they constrain. If 15.5 decides a `Class::RendererConstruction`
//! belongs beside `Class::StreamWrite` in the arch gate, lifting these two
//! scans there and deleting this file is a clean move; they deliberately do
//! not claim the stream-write class, so there is nothing to duplicate today.
//!
//! # What the scans read, and what they cannot see
//!
//! Both scans read `crates/*/src/**/*.rs` as text. They do not read
//! `crates/*/tests/`: an integration test is test code by definition, and
//! `Sink::capture()`/`Sink::stdio()` there is the property 15.4 exists to
//! protect, not a violation of it. They also do not try to parse
//! `#[cfg(test)]` module boundaries inside `src/` - brace counting over
//! Rust source with format strings in it is a guess, and a gate that
//! guesses is worse than one with a stated limit. The rule that replaces
//! the parse: **a unit test inside `src/` that wants output constructs a
//! `Sink::capture()`, not a `Sink::stdio()`**, because a unit test that
//! genuinely needs the process's real streams is an integration test and
//! belongs in `tests/`.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  fs,
  path::{Path, PathBuf},
};

/// The workspace root, from this crate's manifest directory.
fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("crates/xi has a workspace root two levels up")
    .to_path_buf()
}

/// Every `.rs` file under `crates/*/src`, as (workspace-relative path,
/// contents), sorted so a failure message is stable.
fn workspace_sources() -> Vec<(String, String)> {
  let root = workspace_root();
  let mut out = Vec::new();
  let crates = fs::read_dir(root.join("crates")).expect("crates/ is readable");
  for entry in crates {
    let src = entry.expect("a readable crates/ entry").path().join("src");
    if src.is_dir() {
      collect_rs(&src, &root, &mut out);
    }
  }
  out.sort_by(|a, b| a.0.cmp(&b.0));
  out
}

fn collect_rs(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
  for entry in fs::read_dir(dir).expect("a readable source directory") {
    let path = entry.expect("a readable directory entry").path();
    if path.is_dir() {
      collect_rs(&path, root, out);
    } else if path.extension().is_some_and(|e| e == "rs") {
      let rel = path
        .strip_prefix(root)
        .expect("every scanned file is under the workspace root")
        .to_string_lossy()
        .replace('\\', "/");
      out.push((rel, fs::read_to_string(&path).expect("readable source")));
    }
  }
}

/// `Sink::stdio`'s own definition, doc examples and unit tests.
///
/// Not skipped wholesale: [`one_construction_site`] checks it against
/// [`SINK_DEFINITION_CONSTRUCTIONS`], the named list of the constructions
/// it is allowed to contain. A `pub fn process_sink() -> Sink {
/// Self::stdio() }` added here would be a second composition root like
/// any other, and a file the scan skips is a file nobody checks.
const SINK_DEFINITION: &str = "crates/xi-core/src/sink.rs";

/// The one site allowed to construct the process's sink.
/// The binaries whose entry points may construct the production sink.
///
/// THE RULING bead xi-rs49 waited on, made explicit: a composition root
/// is a BINARY's entry point, one per binary. The property this guard
/// protects is that no LIBRARY crate constructs a stdio sink - a
/// library that does cannot be captured in a test - and that property
/// is indifferent to how many binaries the workspace ships. What it is
/// NOT is permission for a second construction inside one binary: each
/// root below must construct exactly once.
const COMPOSITION_ROOTS: &[&str] = &[
  "crates/xi/src/lib.rs",
  "crates/xi-sources-daemon/src/main.rs",
];

/// Every spelling that hands back a sink aimed at the process's streams.
///
/// `Sink::stdio()` is the obvious one, and for a while it was the only one
/// this scan matched. `Sink::default()` is the one a future author reaches
/// by accident: `Sink` implements `Default` *deliberately*, so that a
/// `#[derive(Default)]` on a struct holding a sink yields the production
/// target instead of a capture that swallows output. That makes `Default`
/// a fully working second constructor, and a scan matching one spelling
/// out of two would wave through a `run()` -> `run(&Sink::default())`
/// delegate pair regrowing in any crate.
///
/// `Sink::new()` has never existed. It is listed so that adding one does
/// not silently open a third door.
///
/// Stated limit: a type-annotated `Default::default()` is caught only in
/// its `let x: Sink = ...` spelling, and construction through an alias
/// (`type S = Sink; S::default()`) is not caught at all. Both are
/// conspicuous in review in a way a bare `Sink::default()` is not.
const CONSTRUCTOR_SPELLINGS: &[&str] = &[
  "Sink::stdio()",
  "Sink::default()",
  "Sink::new()",
  "Sink>::default()",
  ": Sink = Default::default()",
];

/// The spellings reachable only from inside [`SINK_DEFINITION`], where the
/// type can be named `Self`.
const SELF_SPELLINGS: &[&str] = &["Self::stdio()", "Self::default()"];

/// What [`SINK_DEFINITION`] is allowed to construct, as the trimmed text
/// of each line, compared as a multiset.
///
/// Line numbers churn on every edit; the shape of the line does not. A new
/// construction inside `sink.rs` adds a third element and fails, and
/// deleting either of these two fails as well, so the list cannot rot into
/// something nobody has looked at.
const SINK_DEFINITION_CONSTRUCTIONS: &[&str] = &[
  // `impl Default for Sink`: the production target, so a
  // `#[derive(Default)]` elsewhere cannot swallow output.
  "Self::stdio()",
  // Its own `#[cfg(test)]` unit test, asserting that a stdio sink reads
  // back empty.
  "let sink = Sink::stdio();",
];

/// Non-comment lines of `text` constructing a stdio sink, as
/// `(line number, trimmed text)`.
///
/// `extra` carries the spellings that are only valid in the file being
/// scanned, which is how `Self::stdio()` is checked inside `sink.rs` and
/// nowhere else.
/// Whether `line` calls `spelling` on the `Sink` type ITSELF.
///
/// A plain `contains` matched any type whose name merely ENDS in
/// `Sink`, which is how this gate first reported three violations in
/// `crates/nix-build-log/src/run.rs`: its test double is a `SpySink`
/// implementing a different trait entirely, and `SpySink::default()`
/// ends with `Sink::default()`. Found when that crate arrived in a
/// merge, which is the only reason the over-match ever surfaced - no
/// type in the tree had been named that way before.
///
/// So the character before the match must not be one an identifier can
/// continue with. The same boundary check `xi` needs against `maxims`.
fn names_the_constructor(line: &str, spelling: &str) -> bool {
  line.match_indices(spelling).any(|(at, _)| {
    !line[..at]
      .chars()
      .next_back()
      .is_some_and(|c| c.is_alphanumeric() || c == '_')
  })
}

fn constructions(text: &str, extra: &[&str]) -> Vec<(usize, String)> {
  text
    .lines()
    .enumerate()
    // A comment naming the constructor is prose, not a call.
    .filter(|(_, line)| !line.trim_start().starts_with("//"))
    .filter(|(_, line)| {
      CONSTRUCTOR_SPELLINGS
        .iter()
        .chain(extra.iter())
        .any(|spelling| names_the_constructor(line, spelling))
    })
    .map(|(n, line)| (n + 1, line.trim().to_owned()))
    .collect()
}

/// Scenario: One construction site.
///
/// GIVEN the workspace
/// WHEN renderer construction is searched for
/// THEN it occurs once, in the binary's entry point
///
/// This is the regression that stops task 14.4's delegate pairs
/// (`run` + `run_to(&Sink::stdio())`, 36 of them) growing back. Each one
/// was a legitimate intermediate step - it let 14.4 land without touching
/// a caller - and each one was also a second composition root.
#[test]
fn one_construction_site() {
  let mut found: Vec<String> = Vec::new();
  let mut inside_definition: Vec<String> = Vec::new();

  for (path, text) in workspace_sources() {
    if path == SINK_DEFINITION {
      inside_definition = constructions(&text, SELF_SPELLINGS)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
      continue;
    }
    for (n, _) in constructions(&text, &[]) {
      found.push(format!("{path}:{n}"));
    }
  }

  assert_eq!(
    found.len(),
    COMPOSITION_ROOTS.len(),
    "a stdio sink must be constructed exactly once per binary entry point \
     ({COMPOSITION_ROOTS:?}), nowhere else; found {}: {found:#?}\n\nThe \
     spellings that count are {CONSTRUCTOR_SPELLINGS:?} - `Sink::default()` \
     builds the same production target as `Sink::stdio()` and is a \
     composition root just the same.\n\nIf you are porting a surface, give it \
     a `sink: &Sink` parameter and thread it from the binary's entry point, \
     which already holds the process's one sink. If you need output in a unit \
     test inside `src/`, construct a `Sink::capture()` instead.",
    found.len()
  );
  for root in COMPOSITION_ROOTS {
    assert_eq!(
      found.iter().filter(|site| site.starts_with(root)).count(),
      1,
      "{root} must construct its sink exactly once; sites: {found:#?}"
    );
  }

  let mut allowed: Vec<String> = SINK_DEFINITION_CONSTRUCTIONS
    .iter()
    .map(|&line| line.to_owned())
    .collect();
  allowed.sort();
  inside_definition.sort();

  assert_eq!(
    inside_definition, allowed,
    "{SINK_DEFINITION} may construct a stdio sink only where \
     `SINK_DEFINITION_CONSTRUCTIONS` says it does.\n\nAn extra line here is a \
     composition root hiding in the one file the outer scan does not count - \
     a `pub fn process_sink() -> Sink` is still a second root. A missing line \
     means the construction moved or went away: update the list in the same \
     change."
  );
}

/// A global in a library crate that the scan below is allowed to find.
struct Exemption {
  /// Workspace-relative path of the file declaring it.
  path:   &'static str,
  /// The global's name, as declared.
  symbol: &'static str,
  /// The bead that removes it. An exemption with no bead is a bug.
  bead:   &'static str,
  /// Why it is still here, in one sentence.
  why:    &'static str,
}

/// The deferrals, visible in code rather than only in a tracker.
const EXEMPTIONS: &[Exemption] = &[Exemption {
  path:   "crates/xi-search/src/render/common.rs",
  symbol: "HYPERLINKS_SUPPORTED",
  bead:   "task 4.3 (the capability cascade, xi-design-semantic)",
  why:    "A `OnceLock<bool>` caching `supports_hyperlinks()`: not a palette, \
           but the same shape of mistake - a terminal capability decided \
           inside a library instead of received from the root. It cannot be \
           threaded yet, because the thing that would carry the decision is \
           the capability cascade, and the cascade does not exist. Its own \
           doc comment already says it stays until the cascade owns the \
           decision.",
}];

/// Type and symbol names that make a global a presentation decision.
///
/// Matched against both the declared name and the declared type, because
/// the two offenders this was written against were each caught by only
/// one of them: `xi-repl`'s `CURRENT: OnceLock<Palette>` by its type, and
/// `HYPERLINKS_SUPPORTED: OnceLock<bool>` by its name. The first of those
/// is gone (bead xi-bi97 made the repl's palette a threaded value), and
/// both halves of the match stay: dropping the type half the day its only
/// subject goes away is how a gate stops catching the next one.
///
/// The second block is the renderers the capability names by hand -
/// `Line`, `Tui`, `Json`, `Plain` - plus `View` and `Report`. Fitting the
/// vocabulary to the two globals that happen to exist today would catch
/// exactly those two: the first global a later section introduces is most
/// likely to hold a concrete renderer under its own name, which is the
/// class a list of style words misses. `Plain` is already a public type in
/// `xi-view`.
///
/// Deliberately CamelCase-only for those six. The screaming-case forms
/// collide with names that are not presentation at all: `LINE` is a
/// substring of `RELAYED_LINES` in `xi-remote`, and a `JSON_*` config
/// constant is a plausible future neighbour. A gate that cries wolf gets
/// an exemption written for it, which is how a gate dies.
const PRESENTATION_VOCABULARY: &[&str] = &[
  "Palette",
  "PALETTE",
  "Renderer",
  "RENDERER",
  "Theme",
  "THEME",
  "Style",
  "STYLE",
  "Styles",
  "Colour",
  "COLOUR",
  "Color",
  "COLOR",
  "Glyph",
  "GLYPH",
  "Paint",
  "PAINT",
  "Hyperlink",
  "HYPERLINK",
  "Sink",
  "SINK",
  "Plain",
  "PLAIN",
  "Line",
  "Json",
  "Tui",
  "TUI",
  "View",
  "Report",
];

/// Scenario: A library crate holds no global renderer.
///
/// GIVEN any library crate
/// WHEN it is inspected for a global, a `once_cell`, a `lazy_static` or a
///      thread-local holding a renderer or a style
/// THEN there are none, because a global renderer is the composition root
///      smuggled into a library and it makes the boundary untestable
///
/// Asserted as set equality against [`EXEMPTIONS`], not as "no new ones":
/// a removed exemption fails too, so the table cannot rot into a list of
/// things nobody has looked at since.
#[test]
fn a_library_crate_holds_no_global_renderer() {
  let mut found: Vec<(String, String)> = Vec::new();

  for (path, text) in workspace_sources() {
    for line in text.lines() {
      let trimmed = line.trim_start();
      let is_declaration = trimmed.starts_with("static ")
        || trimmed.starts_with("pub static ")
        || trimmed.starts_with("pub(crate) static ")
        || trimmed.starts_with("pub(super) static ")
        || trimmed.starts_with("thread_local!")
        || trimmed.starts_with("lazy_static!")
        || trimmed.contains("once_cell::sync::Lazy");
      if !is_declaration {
        continue;
      }
      if PRESENTATION_VOCABULARY.iter().any(|v| trimmed.contains(v)) {
        let symbol = trimmed
          .split_whitespace()
          .map(|t| t.trim_end_matches(':'))
          .find(|t| {
            !t.is_empty()
              && t.chars().all(|c| c.is_ascii_uppercase() || c == '_')
          })
          .unwrap_or(trimmed)
          .to_owned();
        found.push((path.clone(), symbol));
      }
    }
  }

  let mut expected: Vec<(String, String)> = EXEMPTIONS
    .iter()
    .map(|e| (e.path.to_owned(), e.symbol.to_owned()))
    .collect();
  expected.sort();
  found.sort();

  assert_eq!(
    found,
    expected,
    "the set of presentation globals must equal the documented \
     exemptions.\n\nA global that is here and not in `EXEMPTIONS` is a new \
     composition root inside a library: take a `&Sink` (or, for a style, a \
     value from `xi-view`) as a parameter instead.\n\nAn exemption that is \
     here and no longer in the source means the bead landed - delete the \
     entry.\n\nExemptions and their beads:\n{}",
    EXEMPTIONS
      .iter()
      .map(|e| {
        format!("  {} :: {} -> {}\n    {}", e.path, e.symbol, e.bead, e.why)
      })
      .collect::<Vec<_>>()
      .join("\n")
  );
}

/// Scenario: A test renders without a terminal - the no-terminal half.
///
/// GIVEN a consumer's unit test
/// WHEN it asserts on output
/// THEN it asserts with no terminal, no environment variable and no global
///      state involved
///
/// The scenario's full THEN also says "constructs the view model and
/// renders it with `Plain`". That half is not here and cannot be yet: no
/// consumer emits a view model until task 15.6, and `cargo run -p xtask --
/// arch` still reports zero of nineteen consumers naming the facade. It is
/// covered over `xi-view`'s own models in
/// `crates/xi-view/tests/bdd_corpus_fixtures.rs`. What is left for this
/// file is the property the collapse could have broken, asserted over a
/// surface that still emits bytes.
///
/// The surface chosen is one that task 15.3 *collapsed*:
/// `cli_help::print_styled` used to be a no-argument delegate that built
/// its own `Sink::stdio()`, with `print_styled_to` beside it holding the
/// body. After the collapse there is one function and it takes the sink,
/// so the thing this test proves is that collapsing a delegate pair made
/// the surface no harder to capture than the `*_to` half was - the
/// injectable half survived, it just lost its suffix.
#[test]
fn a_test_renders_without_a_terminal() {
  let sink = xi_core::sink::Sink::capture();

  xi_core::cli_help::print_styled("Commands:\n  alpha\n", &sink);

  assert_eq!(
    sink.captured(xi_core::sink::Stream::Out),
    "Commands:\n  alpha\n",
    "the collapsed surface must still render into a caller-owned buffer"
  );
  assert_eq!(
    sink.captured(xi_core::sink::Stream::Err),
    "",
    "help is an answer, not a diagnostic: it must not reach stderr"
  );
}

/// Two capture sinks at once must not see each other's bytes.
///
/// The property "no global state involved" is not provable by one sink in
/// isolation: a process-wide buffer would pass that test. Two independent
/// sinks disagreeing is what rules it out, and it is also what lets the
/// workspace's tests run in parallel.
#[test]
fn two_captures_do_not_share_state() {
  let first = xi_core::sink::Sink::capture();
  let second = xi_core::sink::Sink::capture();

  xi_core::cli_help::print_styled("first\n", &first);
  xi_core::cli_help::print_styled("second\n", &second);

  assert_eq!(first.captured(xi_core::sink::Stream::Out), "first\n");
  assert_eq!(second.captured(xi_core::sink::Stream::Out), "second\n");
}
