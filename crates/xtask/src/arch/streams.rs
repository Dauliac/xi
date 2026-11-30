//! Class B: no direct stream write outside the composition root.
//!
//! Task **15.5** of `openspec/changes/xi-output-design-system/tasks.md`, and
//! the scenario "A consumer cannot write to a stream" in
//! `specs/xi-output-architecture/spec.md`:
//!
//! > **GIVEN** any crate that is not the composition root or the renderer
//! > **WHEN** its source is searched for `println!`, `print!`, `eprintln!`
//! > or a direct handle to stdout
//! > **THEN** there are none; it returns a view model to its caller instead
//!
//! This class is checked **by source scan**. It is the only one of the
//! three that reads no manifest at all, which is the reason it is a module
//! of its own rather than another [`edges::Class`](super::edges::Class):
//! `edges::check(&graph)` takes a manifest graph, and a class that cannot
//! be answered from one does not belong behind that signature.
//!
//! # What counts as a write
//!
//! Two kinds, counted together because they are one decision in two
//! spellings:
//!
//! * the four print macros, counted by
//!   [`rules::stream_writes`](crate::inventory::rules::stream_writes) - the
//!   same function the inventory gate uses, so the two gates can never disagree
//!   about what a `println!` is;
//! * a direct handle, [`HANDLES`] - which the inventory gate deliberately does
//!   **not** count, and says so in its own blind-spot list: "a direct stream
//!   handle (`io::stdout()`, `io::stderr()`, `StandardStream`) is not counted
//!   by the stream-write class, which counts the four print macros only. Task
//!   15.5's architecture gate owns that class." This is that gate, and this is
//!   where the hole is closed.
//!
//! Both are counted over the **code view** of
//! [`lex::split`](crate::inventory::lex::split), so a `println!` named in a
//! doc comment or quoted inside a string is not a `println!`. That is what
//! makes the claim true rather than asserted, and it is why this module
//! reuses that lexer instead of writing a second one.
//!
//! # What is exempt, and on what argument
//!
//! | exemption | because |
//! | --------- | ------- |
//! | [`COMPOSITION_ROOT`] | the scenario's own GIVEN excludes it |
//! | the UI definition | a renderer writing bytes is a renderer doing its job |
//! | `xtask` | build tooling; nothing it prints reaches a user of `xi` |
//! | a binary's own entry point | see [`is_entry_point`] |
//!
//! # Why a binary's own entry point is exempt
//!
//! The scenario's GIVEN excludes "the composition root", and
//! [`COMPOSITION_ROOT`] spells that as two paths inside **one** crate.
//! That is correct for the `xi` binary and wrong as a general rule: a
//! second binary is a second process, and a process is assembled in its
//! `main`. There is no caller there to return a view model to, which is
//! the alternative the scenario's THEN offers.
//!
//! The two live sites that forced the question, both in
//! `crates/xi-sources-daemon/src/main.rs` and both read before this
//! landed:
//!
//! * `control::relay_stdio(&socket_path, &mut io::stdin(), &mut io::stdout())`
//!   moves raw length-prefixed frames byte for byte, and its own doc says it
//!   "has no opinion on whether the frame it relays is a `PauseRequest` or an
//!   `AdvanceNow`". A `Sink` has nothing to carry here: these are not
//!   operator-facing bytes, and threading one through would put a renderer
//!   between two halves of a wire format.
//! * `fmt::layer().with_writer(std::io::stderr)` configures the tracing
//!   subscriber. [`BLIND_SPOTS`] already declines to count `tracing::info!`
//!   "because the decision is the subscriber's and is configured once" - so
//!   counting the one place that decision is made while ignoring its every use
//!   was the class disagreeing with itself.
//!
//! What it costs, stated without the softening the first draft of this
//! paragraph carried. It said "a consumer is a library and has no
//! `main.rs` to hide in", and that is not a bound at all: cargo
//! auto-discovers `src/main.rs` and `src/bin/*.rs`, so any library crate
//! in this workspace is one new file - and no manifest edit - away from
//! a region this class will not read. The real bound is that the
//! exemption is **sized** in the report like every other, and that the
//! size is small enough to check by eye: three entry points in this
//! workspace today, zero of them under `src/bin/`, two writes behind
//! them. A fourth appearing is a number moving in a report somebody
//! reads, which is the same protection the `xtask` exemption has and no
//! more.
//!
//! What it does **not** answer: `crates/xi-core/src/failure.rs`, which
//! the allowlist pairs with this question. That file is a library
//! module, not an entry point, so no reading of "entry point" reaches
//! it. Its blocker is that `install()` would have to take a `Sink` and
//! one of its two callers is this daemon, which holds none. That is a
//! composition decision and stays with its bead.
//!
//! The `xtask` exemption is the one worth arguing, because
//! [`super::graph::Role`] refuses the same crate the same exemption four
//! files away. Its reasoning, quoted:
//!
//! > `xtask` is a consumer here, unlike in the inventory gate, which
//! > exempts it as tooling. That exemption is about *output*: nothing
//! > `xtask` prints reaches a user of `xi`, so its print macros are not
//! > operator-facing. An edge has no such excuse.
//!
//! This class **is** about output - it is the print macros, exactly the
//! thing that sentence says are not operator-facing - so the exemption
//! applies here and the two modules agree rather than conflict. The
//! dividing line, stated once: `xtask` is exempt where the question is
//! about output and not exempt where the question is about a manifest
//! edge. Without it the gate would count its own reporter, and every
//! improvement to this file would read as a regression.
//!
//! Every exemption is disclosed with the count that sits behind it, in
//! [`Found::exempt`], because naming an exemption without sizing it leaves
//! a reader unable to tell a two-site exemption from an eighty-site one.

use std::{fs, path::Path};

use serde::Serialize;

use super::{
  Finding,
  graph::{Graph, Role},
};
use crate::inventory::{
  lex,
  rules::{self, count_token, rust_sources, stream_writes, test_lines},
};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "stream-write-outside-root";

/// One line naming what the class forbids.
pub const TITLE: &str = "no stream write outside the composition root";

/// The composition root, as path prefixes relative to the workspace root.
///
/// Named, not detected, and deliberately two entries rather than one:
///
/// * `crates/xi/src/` is the binary's entry point. Task 15.3 put the single
///   `Sink::stdio()` construction at `crates/xi/src/lib.rs`, and
///   `crates/xi/tests/bdd_composition_root.rs` fails the build if a second one
///   appears. The crate that chooses the sink is the crate allowed to write
///   without one - that is what "composition root" means.
/// * `crates/xi-core/src/sink.rs` is the `Sink` itself, whose own module doc
///   calls it "the one place bytes leave this process". It lives in a library
///   crate for a type reason, not an architectural one: 15.4 forbids a global,
///   so the sink had to be a *value* that the root constructs and everything
///   else receives. Gating the file that owns the only real handle would forbid
///   the mechanism that makes the rule satisfiable at all.
///
/// A trailing `/` on the directory entry is load-bearing: without it
/// `crates/xi/src` would also prefix-match `crates/xi-core/src`.
pub const COMPOSITION_ROOT: &[&str] =
  &["crates/xi/src/", "crates/xi-core/src/sink.rs"];

/// Direct handle acquisition, as lexical needles over the code view.
///
/// `io::stdout` and `io::stderr` carry no `(` on purpose, so the
/// *reference* form is caught as well as the call:
/// `.with_writer(std::io::stderr)` hands tracing the function and is
/// exactly as much a direct stream acquisition as calling it would be.
///
/// A bare `stdout(` is deliberately **not** a needle. `Command::stdout` is
/// spelled `.stdout(Stdio::piped())` and appears in 19 files of this
/// workspace; a needle that matched it would report process plumbing as
/// operator-facing output and the gate would be ignored within a week.
pub const HANDLES: &[&str] = &[
  "io::stdout",
  "io::stderr",
  "StandardStream",
  "stdout_locked",
  "stderr_locked",
];

/// Is this workspace-relative path a binary crate's own entry point?
///
/// `src/main.rs` and `src/bin/*.rs` are the two spellings cargo gives a
/// binary target. Matched on the path rather than read out of the
/// manifest because a `[[bin]]` stanza can name any path it likes, and a
/// gate that trusted the manifest would hand every crate a one-line way
/// to declare its library an entry point.
///
/// The leading `/` on `/src/` is load-bearing in the same way the
/// trailing one in [`COMPOSITION_ROOT`] is: a crate literally named
/// `src` is not what this means.
#[must_use]
pub fn is_entry_point(rel: &str) -> bool {
  rel.ends_with("/src/main.rs")
    || (rel.contains("/src/bin/") && rel.ends_with(".rs"))
}

/// What a source scan for writers cannot see.
pub const BLIND_SPOTS: &[&str] = &[
  "- a write reached through a re-export or an alias. `use std::io::",
  "  {stdout, Write};` then a bare `stdout()` matches no needle here, and",
  "  neither does a helper crate that wraps `println!` in a macro of its",
  "  own. The needles are the direct spellings; laundering one through a",
  "  rename is the hole, and it is a small one only because the",
  "  workspace has no such wrapper today.",
  "- `tracing::info!`/`warn!`/`error!`. They reach a subscriber that",
  "  writes to stderr, so bytes do leave the process, but the decision",
  "  is the subscriber's and is configured once. This class counts",
  "  macros and handles, not the logging facade.",
  "- a raw SGR escape typed into a format string. A write is counted",
  "  here; what the write CARRIES is not read at all, so `\\x1b[31m` in a",
  "  format string is invisible to every class of this gate, and to the",
  "  inventory gate's yansi rule besides.",
  "- a glyph written as a \\u{...} escape. The lexer keeps the escape's",
  "  ASCII text, so it reads as ASCII while printing the same byte.",
  "- crates/*/tests/ and benches/ and examples/ and build.rs. Only",
  "  crates/<crate>/src/**/*.rs is scanned, the same roots the inventory",
  "  gate uses: a harness is not an operator-facing surface.",
  "- test code inside src/. #[cfg(test)] items are skipped, by the same",
  "  brace-tracking the inventory gate uses.",
];

/// One exemption, with the number that sits behind it.
#[derive(Debug, Clone, Serialize)]
pub struct Exempt {
  /// What is exempt: a crate name, or a composition-root path prefix.
  pub what:   String,
  /// Why, in one phrase.
  pub reason: &'static str,
  /// Writes it would have contributed, had it not been exempt.
  pub writes: usize,
}

/// Everything the stream class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per file holding at least one write, counted.
  pub findings: Vec<Finding>,
  /// Every exemption, sized.
  pub exempt:   Vec<Exempt>,
}

impl Found {
  /// Total writes outside the exemptions.
  #[must_use]
  pub fn writes(&self) -> usize {
    self.findings.iter().map(|found| found.count).sum()
  }
}

/// Count stream writes in `root`'s crates, skipping the exempt ones.
///
/// `graph` supplies each crate's `[package] name`, so the exemptions are
/// keyed on the identity cargo links by rather than on a directory name a
/// `mkdir` could claim.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read.
pub fn check(root: &Path, graph: &Graph) -> Result<Found, String> {
  let mut findings = Vec::new();
  let mut exempt: Vec<Exempt> = Vec::new();
  let mut root_writes = 0_usize;
  let mut entry_writes = 0_usize;

  for node in &graph.crates {
    let tooling = rules::TOOLING_CRATES.contains(&node.name.as_str());
    let ui = node.role != Role::Consumer;
    let mut mine = 0_usize;

    // `node.dir` is root-relative (`crates/xi-view`,
    // `design-system/semantic`), because the workspace has two member
    // roots and a bare directory name could not tell them apart. Joining
    // `crates/` here again would silently scan nothing, which this class
    // cannot afford: a scan that finds no files reports no violations and
    // is indistinguishable from a clean tree.
    let dir = root.join(&node.dir).join("src");
    for path in rust_sources(&dir)? {
      let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
      let hits = writes_in(&text);
      if hits.is_empty() {
        continue;
      }
      let count: usize = hits.iter().map(|&(_, writes)| writes).sum();
      if in_composition_root(&rel) {
        root_writes += count;
        continue;
      }
      if tooling || ui {
        mine += count;
        continue;
      }
      // After the two above on purpose: a tooling crate's `main.rs` is
      // still reported under the tooling exemption, which is the
      // stronger statement of the two and the one a reader wants.
      if is_entry_point(&rel) {
        entry_writes += count;
        continue;
      }
      findings.push(Finding {
        class: CLASS,
        key: rel.clone(),
        origin: rel,
        detail: format!(
          "{count} direct stream write(s), at {}; a consumer returns a view \
           model to its caller, or receives a `Sink`",
          at_lines(&hits)
        ),
        count,
        bead: None,
      });
    }

    if tooling || ui {
      exempt.push(Exempt {
        what:   node.name.clone(),
        reason: if tooling {
          "build tooling; nothing it prints reaches a user of xi"
        } else {
          "the UI definition; writing bytes is what a renderer is for"
        },
        writes: mine,
      });
    }
  }

  exempt.push(Exempt {
    what:   COMPOSITION_ROOT.join(", "),
    reason: "the composition root, and the sink it constructs",
    writes: root_writes,
  });
  exempt.push(Exempt {
    what:   "*/src/main.rs, */src/bin/*.rs".to_owned(),
    reason: "a binary's own entry point; a process is assembled in main",
    writes: entry_writes,
  });

  Ok(Found { findings, exempt })
}

/// Writes in one file's code view, outside `#[cfg(test)]`, as
/// `(line number, writes on it)` for each line that holds at least one.
///
/// The line numbers are the point. A finding keyed by file alone leaves
/// whoever has to act on it re-deriving the scan with a grep, and a grep
/// reads the raw bytes where this reads the code view - so the two can
/// disagree about which lines they are even discussing, silently.
fn writes_in(text: &str) -> Vec<(usize, usize)> {
  let lines = lex::split(text);
  let test = test_lines(&lines);
  lines
    .iter()
    .enumerate()
    .filter(|(idx, _)| !test[*idx])
    .map(|(_, line)| {
      let writes = stream_writes(&line.code)
        + HANDLES
          .iter()
          .map(|needle| count_token(&line.code, needle))
          .sum::<usize>();
      (line.number, writes)
    })
    .filter(|&(_, writes)| writes > 0)
    .collect()
}

/// `line 415`, or `lines 415, 468 (2)` - the count only where a line
/// carries more than one write.
///
/// `pub` for [`super::submission`], which owes its readers the same line
/// numbers: the allowlist's NOTE made that a standing requirement of
/// every class before that one existed. `formatting.rs` carries its own
/// copy, written before this was shared; a third copy would have been a
/// third place to keep that sentence true.
#[must_use]
pub fn at_lines(hits: &[(usize, usize)]) -> String {
  let label = if hits.len() == 1 { "line" } else { "lines" };
  let listed: Vec<String> = hits
    .iter()
    .map(|&(number, writes)| {
      if writes > 1 {
        format!("{number} ({writes})")
      } else {
        number.to_string()
      }
    })
    .collect();
  format!("{label} {}", listed.join(", "))
}

/// Is this workspace-relative path inside the composition root?
#[must_use]
pub fn in_composition_root(rel: &str) -> bool {
  COMPOSITION_ROOT.iter().any(|prefix| {
    rel == prefix.trim_end_matches('/') || rel.starts_with(prefix)
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn an_entry_point_is_a_main_or_a_bin_target() {
    // Both spellings cargo gives a binary target, because cargo
    // auto-discovers both and the exemption has to cover what cargo
    // builds rather than what a manifest happens to spell out.
    assert!(is_entry_point("crates/xi-sources-daemon/src/main.rs"));
    assert!(is_entry_point("crates/xi-core/src/bin/probe.rs"));
    // `src/bin/<name>/main.rs` is the directory form of the same target.
    assert!(is_entry_point("crates/xi-core/src/bin/probe/main.rs"));
  }

  #[test]
  fn a_library_is_not_an_entry_point_however_it_is_spelled() {
    // The half of the predicate that has to hold, because the whole
    // exemption rests on it: the library beside a `main.rs` keeps the
    // rule. `bin.rs` and `binary.rs` are the near misses - the needle
    // carries both slashes so a file merely NAMED after the directory
    // cannot claim it, the same shape `sinker.rs` cannot claim
    // `sink.rs`'s exemption.
    assert!(!is_entry_point("crates/xi-core/src/lib.rs"));
    assert!(!is_entry_point("crates/xi-core/src/bin.rs"));
    assert!(!is_entry_point("crates/xi-core/src/binary.rs"));
    // A module called `main` that is not the crate root's `main.rs`.
    assert!(!is_entry_point("crates/xi-core/src/daemon/main.rs"));
  }

  #[test]
  fn the_leading_slash_keeps_a_crate_named_src_out() {
    // The doc calls this load-bearing, so it is asserted rather than
    // claimed: a crate whose directory is literally `src` would end in
    // `src/main.rs` with nothing before it.
    assert!(!is_entry_point("src/main.rs"));
    assert!(!is_entry_point("src/bin/tool.rs"));
  }

  #[test]
  fn a_handle_reference_counts_as_much_as_the_call() {
    // `.with_writer(std::io::stderr)` hands tracing the function. The
    // needles carry no `(` for exactly this, and this is the live shape
    // at crates/xi-sources-daemon/src/main.rs.
    assert_eq!(writes_in("fn a() { let _ = io::stdout(); }\n").len(), 1);
    assert_eq!(
      writes_in("fn a() { f().with_writer(std::io::stderr); }\n").len(),
      1
    );
  }

  #[test]
  fn a_command_builder_is_not_a_handle() {
    // `Command::stdout` is spelled `.stdout(` and appears in 19 files of
    // process plumbing. A needle that matched it would make this class
    // noise, which is the argument that keeps a bare `stdout(` out of
    // `HANDLES`.
    assert!(
      writes_in("fn a(c: &mut Command) { c.stdout(piped()); }\n").is_empty()
    );
  }

  #[test]
  fn the_report_names_the_line_it_counted() {
    // The number a reader needs and the class used to withhold. A grep
    // reads raw bytes where this reads the lexer's code view, so the two
    // can disagree about which lines they are discussing; printing the
    // line this class actually counted is what settles that.
    assert_eq!(at_lines(&[(415, 1)]), "line 415");
    assert_eq!(at_lines(&[(415, 1), (468, 2)]), "lines 415, 468 (2)");
  }

  #[test]
  fn a_sibling_of_the_root_path_is_not_the_root() {
    // The trailing `/` the constant's doc calls load-bearing.
    assert!(in_composition_root("crates/xi/src/lib.rs"));
    assert!(in_composition_root("crates/xi-core/src/sink.rs"));
    assert!(!in_composition_root("crates/xi-core/src/sinker.rs"));
    assert!(!in_composition_root("crates/xi-core/src/lib.rs"));
  }
}
