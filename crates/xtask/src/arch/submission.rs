//! Class G: no nix build submission that cannot draw, silently.
//!
//! Bead xi-amyk, whose one sentence is the whole of this module: make it
//! impossible to add a nix-build-execution site that cannot draw without
//! saying so out loud.
//!
//! The renderer inversion [`super::edges`] enforces is what makes that a
//! question at all. A consumer may not name a renderer, so a consumer
//! cannot open its own live region; the only legal mechanism is the
//! composition root threading `Option<&mut dyn Monitor>` down to the
//! submission. Nothing asserted that the threading had happened, and the
//! cost was measured before this class existed:
//! `crates/xi/src/interface.rs` numbers its own progress in prose - "the
//! one verb wired to the live region so far", then "the second verb",
//! then "the third verb" - while every lane stayed green over the rest.
//!
//! # The rule, exactly as the scan decides it
//!
//! For every `crates/*/src/**/*.rs`, over the **code view** of
//! [`lex::split`](crate::inventory::lex::split) with
//! [`test_lines`](crate::inventory::rules::test_lines) applied:
//!
//! * a file holding at least one [`SUBMISSION`] is a build-execution
//!   site;
//! * it is clean when the same code view also names [`MONITOR`];
//! * otherwise it is a finding, keyed by path, counted by submissions.
//!
//! That is "saying so out loud" taken literally. A file that constructs a
//! nix build and never writes the word `Monitor` has made no visible
//! choice about whether that build draws: a reader cannot tell a decision
//! from an omission, which is the only distinction this bead is about. A
//! file that writes `Option<&mut dyn Monitor>` in a signature has threaded
//! one; a file that writes the type and passes `None` has declined, in
//! public, where a reviewer reads it.
//!
//! # Why the key is the file and not the call
//!
//! The honest per-construction rule is "this construction's terminal
//! method is `.output()`, `.run_inherited()` or
//! `to_std_command().status()` rather than a hand-off to the port". It is
//! not decidable with this gate's machinery, and the measurement is worth
//! writing down rather than rediscovering: [`lex::split`] is
//! line-oriented, and the terminal method sits five to ten lines below the
//! construction behind a builder chain. `crates/xi-vm/src/manifest.rs`
//! constructs at 107 and calls `.output()` at 114;
//! `crates/xi-deploy/src/backend/builtin.rs` constructs at 109 and calls
//! `.output()` at 113.
//!
//! Equally undecidable is the monitor ARGUMENT, which is the shape the
//! bead's own description reaches for. `monitor: None,` sits alone on its
//! line at `crates/xi-flake/src/ci.rs:855`, `.run(sink, None)` is one line
//! at `crates/xi/src/system/mod.rs:146`, and `args.run_live(` spans four
//! lines at `crates/xi/src/interface.rs:870`. Nothing binds a `None` to
//! the call it belongs to without a parser, and a parser is a dependency
//! and a second failure mode for a gate whose whole value is that it runs
//! in CI. [`super::layers`] carries a rustdoc pass and a fallback for
//! exactly that reason, and it is the most complicated module here.
//!
//! So the file is the strongest key this lexer can decide, and the
//! **count** is what makes it sufficient. A new build site in a clean file
//! is a new key, which [`Allowlist::rises`](super::allowlist::Allowlist::rises)
//! fails on because there is no entry. A new build site in an allowlisted
//! file raises the count over its entry, which fails on the same path.
//!
//! # Why this is a module and not another class of an existing one
//!
//! [`super::streams`] states the argument for a source-scan class being a
//! module of its own, and this class inherits it: `edges::check(&graph)`
//! takes a manifest graph, and a question that cannot be answered from one
//! does not belong behind that signature. `Class::ConsumerNamesRenderer`
//! reads `node.tables_naming` over a `Cargo.toml` and could not express
//! this if it wanted to.
//!
//! It is also not an extension of [`super::streams`]. That class counts
//! bytes leaving the process - the four print macros plus
//! [`HANDLES`](super::streams::HANDLES); this one counts whether a build
//! submission carries a monitor. Folding it in would make `streams::check`
//! and its `CLASS` key, `stream-write-outside-root`, both false, which is
//! the same mistake [`super::presentation`] declines to make when it
//! refuses to live inside `edges.rs`. Same report, one more module.
//!
//! `crates/xi/tests/bdd_composition_root.rs` also scans source, and its
//! `one_construction_site` is the precedent for why the compiler half of
//! bead xi-amyk mattered - it is "the regression that stops task 14.4's
//! delegate pairs growing back". It is still not the home for this. Four
//! reasons, in the order they bite: it runs in `cargo test -p xi` while
//! this subject spans `xi-flake`, `xi-vm`, `xi-deploy`, `xi-remote` and
//! `xi-develop`, and its own module doc hands the arch gate anything that
//! is not a property of the crate that IS the composition root; it has no
//! ratchet and no `--bless`, so a count that falls cannot be pruned; its
//! `EXEMPTIONS` table gives every entry a `bead`, so a permanent exemption
//! would have to lie about being temporary; and it reads raw
//! `text.lines()` with one `starts_with("//")` filter rather than the
//! lexer's code view, so a spelling inside `/* */` or after code on the
//! same line counts.
//!
//! # The compiler closed two doors first, and could not close the third
//!
//! This scan is the fallback for what a signature cannot express, and the
//! parts a signature COULD express were done rather than scanned, because
//! a compiler error cannot be forgotten and has no file to rot:
//!
//! * `xi_core::nixlog::run` and `run_filtered` are deleted. They were
//!   public append-only doors with no caller left outside their own
//!   module, so making them private would have changed nothing and
//!   nothing could rot behind them either. [`run_live`] with `None` is
//!   byte-for-byte what they did.
//! * `xi_flake::execute_build` is deleted. Its entire body was
//!   `execute_build_live(cmd, dry, sink, None)`, and its four callers each
//!   submitted a real nix build with a hardcoded `None` they had never
//!   typed. Each now types it, beside the bead that owns removing it.
//!
//! What the compiler cannot do is the reason this class exists anyway:
//! `Option<&mut dyn Monitor>` means `None` is always typeable, so deleting
//! the mute delegates makes muteness EXPLICIT and never FORBIDDEN.
//! Forbidding it needs a type that can only be built by naming a reason,
//! a `Watch::Muted(&'static str)` threaded through six crates'
//! signatures, which is more new code than this module, a new vocabulary
//! in the hottest signature on the build path, and it buys what
//! `arch-allowlist.json` already buys.
//!
//! # The one exemption, and why it is not an allowlist entry
//!
//! [`TEST_FILE_MODULES`]. `crates/xtask/src/arch/allowlist.rs`'s own NOTE
//! draws the line this honours: "an exemption is a statement that a rule
//! does not apply, and those live in the source, named, in each class
//! module". An allowlist entry asserts a breach that a bead will remove,
//! and no bead can remove a false positive.
//!
//! Every exemption is disclosed with the count behind it, in
//! [`Found::exempt`], for the reason [`super::streams`] gives: naming an
//! exemption without sizing it leaves a reader unable to tell a
//! three-submission exemption from an eighty-submission one. And the list
//! is pinned by `the_exempt_file_list_cannot_grow_quietly`, because
//! granting a permission removes findings and no ratchet anywhere can tell
//! that from work completed - the argument [`super::facts`] and
//! [`super::presentation`] each make for their own home lists.

use std::{fs, path::Path};

use serde::Serialize;

use super::{Finding, graph::Graph, streams::at_lines};
use crate::inventory::{
  lex,
  rules::{count_token, rust_sources, test_lines},
};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "build-submission-without-monitor";

/// One line naming what the class forbids.
pub const TITLE: &str = "every nix build submission names a monitor";

/// What makes a file a build-execution site, as a lexical needle.
///
/// The construction, not the spawn: every one of this tree's submissions
/// is spelled `NixCommand::new(CommandKind::Build)` on a single line,
/// verified across all 26 occurrences, so no cross-line binding is
/// needed. The terminal method is what a reader wants and is five to ten
/// lines away; see this module's documentation for why the construction is
/// what the scan can have.
pub const SUBMISSION: &str = "CommandKind::Build";

/// The word a file must say for its submissions to be a visible choice.
///
/// The TYPE, not the parameter name. `monitor` in lower case is a field
/// initialiser (`monitor: None`) or a local, and a file can carry one
/// while saying nothing about the build beside it; `Monitor` only appears
/// where the capability itself is named -
/// `Option<&mut dyn xi_core::nixlog::Monitor>` in a signature, or a `use`
/// of it. [`count_token`] guards the character before a match, so
/// `ProgressMonitor` is not this needle.
pub const MONITOR: &str = "Monitor";

/// Source files that are entirely test code the lexer cannot see as such.
///
/// [`test_lines`] brace-tracks `#[cfg(test)]` within one file. These three
/// are `#[cfg(test)] mod <name>;` declarations, so the attribute lives in
/// the PARENT file and nothing in the module's own text says it is test
/// code at all. A submission inside one is a fixture, not a breach, which
/// is why this is a named exemption here rather than an entry in
/// `arch-allowlist.json`.
///
/// Three is the whole list in this workspace, which is what makes it
/// checkable by eye, and a fourth appearing moves a number in a report
/// somebody reads. `crates/xi-core/src/override_input/tests.rs` is the one
/// that holds submissions today - three of them.
pub const TEST_FILE_MODULES: &[&str] = &[
  "crates/xi-core/src/override_input/tests.rs",
  "crates/xi-core/src/test_utils.rs",
  "crates/xi-fact-store/src/obtaining.rs",
];

/// What a scan keyed on a construction and a type name cannot see.
pub const BLIND_SPOTS: &[&str] = &[
  "- a mute submission in a file that already names a Monitor. The key",
  "  is the file, so one clean call makes its neighbours invisible, and",
  "  three live sites sit in that shadow today:",
  "  crates/xi-core/src/command.rs:1344, the elevated build, whose",
  "  in-source reason is that `the stream belongs to sudo as much as to",
  "  nix` and whose bead is xi-jyx8; crates/xi-flake/src/lib.rs:784, the",
  "  `xi fmt` formatter derivation, bead xi-n8ci; and the second mute",
  "  submission in crates/xi-flake/src/ci.rs. The second and third are",
  "  the reason bead xi-amyk deleted `xi_flake::execute_build` as well",
  "  as writing this class: the compiler is what reaches inside a file",
  "  the scan has already called clean.",
  "- a nix build spawned without `NixCommand`. Nothing keyed on",
  "  CommandKind::Build can see crates/xi-develop/src/env_file.rs:353,",
  "  which runs std::process::Command::new(find_real_nix_binary()) with",
  "  `print-dev-env --profile` and so REALISES the devshell. `xi develop",
  "  switch` and `xi develop exec` are mute through that path (bead",
  "  xi-n8ci), and this is the same hole arch/facts.rs already names for",
  "  its own class: an invocation that names nix-command nowhere leaves",
  "  no manifest edge either.",
  "- the monitor ARGUMENT. Whether a named Monitor is threaded or passed",
  "  as None is not read at all, by construction: see this module's",
  "  documentation for the measurement. `None` is always typeable, so",
  "  this class makes muteness explicit and never forbids it.",
  "- a type of this project's own called `Monitor` that has nothing to do",
  "  with a live region. There is none today; one would silence this",
  "  class for its whole file.",
  "- crates/*/tests/ and benches/ and examples/ and build.rs. Only",
  "  crates/<crate>/src/**/*.rs is scanned, the same roots every other",
  "  source class here uses.",
  "- test code inside src/, by the same brace-tracking the inventory",
  "  gate uses - plus the three whole-file exemptions in",
  "  TEST_FILE_MODULES, which that tracking cannot reach.",
];

/// One exemption, with the number that sits behind it.
#[derive(Debug, Clone, Serialize)]
pub struct Exempt {
  /// What is exempt: a workspace-relative path.
  pub what:        String,
  /// Why, in one phrase.
  pub reason:      &'static str,
  /// Submissions it would have contributed, had it not been exempt.
  pub submissions: usize,
}

/// Everything the submission class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per file submitting a build without naming a monitor, counted.
  pub findings: Vec<Finding>,
  /// Every exemption, sized.
  pub exempt:   Vec<Exempt>,
  /// Files holding at least one submission, exemptions included. The
  /// denominator: a scan that looked at nothing also reports clean, and
  /// this is the only number that tells the two apart.
  pub sites:    usize,
  /// The sites that DO name a monitor, in scan order. The positive half,
  /// reported because a finding can never reveal it.
  pub naming:   Vec<String>,
}

impl Found {
  /// Total submissions behind the findings.
  #[must_use]
  pub fn submissions(&self) -> usize {
    self.findings.iter().map(|found| found.count).sum()
  }
}

/// Is this workspace-relative path a whole-file test module?
#[must_use]
pub fn is_test_file_module(rel: &str) -> bool {
  TEST_FILE_MODULES.contains(&rel)
}

/// Find every build submission in `root`'s crates that names no monitor.
///
/// No crate is exempt, deliberately: `xtask` is exempt from the output
/// classes because nothing it prints reaches a user of `xi`, and that
/// argument says nothing about spawning a build. It submits none today, so
/// the permission would be unmeasured as well as unargued.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read.
pub fn check(root: &Path, graph: &Graph) -> Result<Found, String> {
  let mut findings = Vec::new();
  let mut exempt = Vec::new();
  let mut sites = 0_usize;
  let mut naming = Vec::new();

  for node in &graph.crates {
    // `node.dir` is root-relative, because the workspace has two member
    // roots and a bare directory name could not tell them apart. See
    // `streams::check`, which pays the same tax for the same reason.
    let dir = root.join(&node.dir).join("src");
    for path in rust_sources(&dir)? {
      let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
      let lines = lex::split(&text);
      let test = test_lines(&lines);

      let hits: Vec<(usize, usize)> = lines
        .iter()
        .zip(&test)
        .filter(|(_, in_test)| !**in_test)
        .map(|(view, _)| (view.number, count_token(&view.code, SUBMISSION)))
        .filter(|&(_, found)| found > 0)
        .collect();
      if hits.is_empty() {
        continue;
      }
      sites += 1;
      let count: usize = hits.iter().map(|&(_, found)| found).sum();

      if is_test_file_module(&rel) {
        exempt.push(Exempt {
          what:        rel,
          reason:      "a whole-file #[cfg(test)] module; the attribute is \
                        in the parent, so test_lines cannot see it",
          submissions: count,
        });
        continue;
      }

      // The same code view the submissions were counted over, so a
      // `Monitor` named only in a doc comment or a string does not clear
      // a file. `crates/xi-flake/src/ci.rs` is why that is not a
      // hypothetical: its only occurrence of the word is a comment at
      // line 851 saying `xi ci` has none to pass, and the build at 447
      // is mute.
      if names_a_monitor(&lines, &test) {
        naming.push(rel);
        continue;
      }

      findings.push(Finding {
        class: CLASS,
        key: rel.clone(),
        origin: rel,
        detail: format!(
          "{count} nix build submission(s), at {}; this file never names a \
           `Monitor`, so whether they draw cannot be read here - thread one, \
           or pass `None` and say why",
          at_lines(&hits)
        ),
        count,
        bead: None,
      });
    }
  }

  Ok(Found {
    findings,
    exempt,
    sites,
    naming,
  })
}

/// Does this file's non-test code view name [`MONITOR`]?
fn names_a_monitor(lines: &[lex::LineViews], test: &[bool]) -> bool {
  lines
    .iter()
    .zip(test)
    .any(|(view, in_test)| !in_test && count_token(&view.code, MONITOR) > 0)
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The views a scan reads, as `check` builds them.
  fn views(src: &str) -> (Vec<lex::LineViews>, Vec<bool>) {
    let lines = lex::split(src);
    let test = test_lines(&lines);
    (lines, test)
  }

  fn names(src: &str) -> bool {
    let (lines, test) = views(src);
    names_a_monitor(&lines, &test)
  }

  #[test]
  fn a_monitor_in_a_signature_clears_the_file() {
    // The live shape, from crates/xi-flake/src/lib.rs:186.
    assert!(names(
      "fn go(m: Option<&mut dyn xi_core::nixlog::Monitor>) -> R { f(m) }\n"
    ));
  }

  #[test]
  fn a_monitor_named_only_in_a_comment_does_not() {
    // This is the half the class turns on, and it is not hypothetical:
    // crates/xi-flake/src/ci.rs's only occurrence of the word is the
    // comment at line 851 saying `xi ci` has no `Monitor` to pass, while
    // the build at 447 is mute. Reading the raw bytes would have called
    // that file clean - which is exactly the failure
    // crates/xi/tests/bdd_composition_root.rs patches with one
    // `starts_with("//")` filter and this gate gets from the lexer.
    assert!(!names("// `xi ci` has no `Monitor` to pass.\nfn go() {}\n"));
    assert!(!names("fn go() {} // and no Monitor here either\n"));
    assert!(!names("fn go() { say(\"needs a Monitor\"); }\n"));
  }

  #[test]
  fn a_longer_name_ending_in_monitor_is_not_the_needle() {
    // `count_token` guards the character before a match. Without that,
    // any unrelated `ProgressMonitor` would clear a whole file of mute
    // submissions.
    assert!(!names("fn go(p: &mut ProgressMonitor) {}\n"));
    assert!(names("fn go(p: &mut dyn Monitor) {}\n"));
  }

  #[test]
  fn a_monitor_inside_cfg_test_does_not_clear_the_production_code() {
    // A fixture naming the type says nothing about the build above it,
    // and the two halves of the rule have to read the same lines or the
    // class contradicts itself.
    let src = "fn go() { NixCommand::new(CommandKind::Build).output(); }\n\
               #[cfg(test)]\nmod t {\n  fn f(m: &mut dyn Monitor) {}\n}\n";
    assert!(!names(src));
  }

  #[test]
  fn a_submission_quoted_in_a_doc_comment_is_not_a_submission() {
    // The counting half of the same argument. This module's own
    // documentation quotes `CommandKind::Build` several times.
    let (lines, test) = views(
      "/// Spelled `NixCommand::new(CommandKind::Build)` on one line.\n\
       fn go() {}\n",
    );
    let found: usize = lines
      .iter()
      .zip(&test)
      .map(|(view, _)| count_token(&view.code, SUBMISSION))
      .sum();
    assert_eq!(found, 0);
  }

  #[test]
  fn the_exempt_file_list_cannot_grow_quietly() {
    // Pinned for the reason `super::facts` and `super::presentation` each
    // pin their home lists: this list GRANTS a permission, so adding to
    // it removes findings, and nothing in the report or the ratchet can
    // tell that from work completed. Adding a fourth path now costs an
    // edit to a test, which is where the argument for it has to be
    // written down.
    //
    // The list is every `#[cfg(test)] mod <name>;` in the workspace -
    // crates/xi-core/src/override_input.rs:652,
    // crates/xi-core/src/lib.rs:125 and
    // crates/xi-fact-store/src/lib.rs:184. One of the three holds
    // submissions; the other two are listed because the exemption is a
    // statement about what the lexer cannot see, not about what happens
    // to be in the file today.
    assert_eq!(TEST_FILE_MODULES, [
      "crates/xi-core/src/override_input/tests.rs",
      "crates/xi-core/src/test_utils.rs",
      "crates/xi-fact-store/src/obtaining.rs",
    ]);
    assert!(is_test_file_module("crates/xi-core/src/test_utils.rs"));
    // A near miss, because the match is the whole path: the exemption is
    // for three named files and not for a directory or a suffix.
    assert!(!is_test_file_module("crates/xi-core/src/override_input.rs"));
    assert!(!is_test_file_module("crates/xi-vm/src/test_utils.rs"));
  }

  #[test]
  fn every_exempt_file_is_one_this_workspace_actually_has() {
    // An exemption for a file that does not exist is a permission
    // granted to nobody, and it rots silently: the file it was written
    // for gets renamed, the exemption keeps matching nothing, and the
    // pin above keeps passing. `super::facts`'s
    // `every_home_is_a_crate_this_workspace_actually_has` is the same
    // test for the same reason.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
      .ancestors()
      .nth(2)
      .expect("the workspace root is two above crates/xtask")
      .to_path_buf();
    for rel in TEST_FILE_MODULES {
      assert!(root.join(rel).is_file(), "exempt file is gone: {rel}");
    }
  }

  #[test]
  fn the_needles_cannot_change_quietly() {
    // Both halves of the rule, pinned. Widening `MONITOR` to `monitor`
    // would clear every file holding a `monitor: None` field initialiser
    // - which is most of the mute ones - and narrowing `SUBMISSION`
    // would empty the class. Either edit reads as a tidy-up in a diff
    // and neither raises a finding, so neither is visible anywhere but
    // here.
    assert_eq!(SUBMISSION, "CommandKind::Build");
    assert_eq!(MONITOR, "Monitor");
  }
}
