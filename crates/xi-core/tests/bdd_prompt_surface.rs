//! Task 14.6, as a regression rather than a note in a commit message.
//!
//! `inquire` was named by seven manifests and drawn at eleven call sites.
//! The lift put every one of them behind `xi_core::prompt`, which is a
//! structural claim, and a structural claim that nothing checks is a
//! structural claim that lasts until the next feature branch: adding
//! `inquire.workspace = true` back to a consumer is one line, and nothing
//! about that line looks wrong in review.
//!
//! These scenarios read the workspace's own manifests and sources and fail
//! the build if the lift un-lifts. They are the same idea as the
//! `indicatif` scenarios next door, and the narrow half of `xtask
//! inventory`'s `inquire` class - the gate ratchets a count and can be
//! blessed, a failing test cannot.
//!
//! The policy itself (what happens with no terminal, with `--force`, with
//! `--ask` unset) is unit-tested inside `crates/xi-core/src/prompt.rs`,
//! where it can reach the private seam that makes "no terminal" a value
//! rather than an ambient fact about the test runner.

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

/// The one crate allowed to declare the prompt library.
///
/// `xi-view` is the eventual home of the request/answer pair, but it has
/// zero dependencies in both manifest tables and keeps them; `xi-core` is
/// the crate every consumer already depends on, so it is where the single
/// definition sits until the facade can carry it.
const DEFINITION_SITE: &str = "xi-core";

/// The module the definition lives in, relative to its crate.
const DEFINITION_MODULE: &str = "src/prompt.rs";

/// Crates whose job is to *name* the banned vocabulary, and which would
/// therefore report themselves: `xtask` is the inventory gate, which has
/// to spell out every symbol it counts, and `xi-view`, `xi-design-component`,
/// `xi-nixlog`, `xi-design-semantic` and `xi-live` each carry the same banned
/// list in their own `tests/bdd_manifest_discipline.rs`. The exemption is from
/// this source scan and from nothing else: each crate's own
/// `no_source_line_names_a_presentation_crate` scans its `src/` against a
/// strictly larger banned set, and the inventory and arch gates already
/// exempt the same six names, where every crate beside the facade
/// measures zero.
///
/// `xi-live` joined the list when it was created, in task 6.1, for the
/// same reason as the others: a crate that argues in writing against a
/// dependency has to be allowed to spell its name.
///
/// `xi-timings` joined in task 7.1, and is the first entry that is neither
/// the inventory gate nor part of the UI definition. It is a consumer, and
/// the exemption is from this source scan and from nothing else.
///
/// `xi-profile` joined in task 5.1 of `xi-package-verbs`, on the same
/// argument. It is a consumer that carries the banned list in its own
/// discipline test, written in the commit that created the crate, and the
/// only way to keep the name out of this list would be to spell `inquire`
/// in fragments - which is the string-matched guard this workspace has
/// already repaired three times. Note what the exemption does NOT relax:
/// the manifest half of this file, `inquire_is_declared_by_exactly_one_crate`,
/// reads every member manifest with no exemption at all, so a prompt
/// dependency arriving in `xi-profile` still fails here.
const EXEMPT_CRATES: &[&str] = &[
  "xtask",
  "xi-view",
  "xi-design-component",
  "xi-nixlog",
  "xi-design-semantic",
  "xi-live",
  "xi-timings",
  "xi-profile",
];

/// `inquire`'s public surface. A source line naming any of these is a
/// prompt site. Kept in step with the lift: every one of them draws
/// glyphs, so every one of them belongs behind the facade.
const INQUIRE_SYMBOLS: &[&str] = &[
  "inquire",
  "Confirm::new",
  "Password::new",
  "Select::new",
  "MultiSelect::new",
  "Text::new",
  "Editor::new",
  "CustomType::new",
  "DateSelect::new",
];

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The workspace root, i.e. the parent of `crates/`.
fn workspace_root() -> PathBuf {
  crate_root()
    .parent()
    .and_then(Path::parent)
    .expect("this crate lives at <workspace>/crates/<name>")
    .to_path_buf()
}

/// Every `crates/*/Cargo.toml` present in the tree.
///
/// Present, not expected: the Nix build assembles per-member source trees
/// in which sibling crates are reduced to stub manifests. Counting the
/// crates that *do* declare a dependency stays correct under that.
fn member_manifests() -> Vec<(String, String)> {
  let crates_dir = workspace_root().join("crates");
  let mut out = Vec::new();
  let entries =
    fs::read_dir(&crates_dir).expect("the workspace has a crates/ directory");

  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    let manifest = path.join("Cargo.toml");
    if !manifest.is_file() {
      continue;
    }
    let name = path
      .file_name()
      .expect("a directory has a name")
      .to_string_lossy()
      .into_owned();
    out.push((
      name,
      fs::read_to_string(&manifest)
        .unwrap_or_else(|e| panic!("read {}: {e}", manifest.display())),
    ));
  }

  assert!(
    !out.is_empty(),
    "no member manifests found under {}",
    crates_dir.display()
  );
  out
}

/// The dependency names declared under any `*dependencies*` table.
///
/// Deliberately includes dev- and build-dependencies: a prompt drawn from
/// a test is still a prompt drawn outside the one place that owns them.
///
/// Dotted keys are reduced to the crate name, because this workspace
/// spells almost every dependency `name.workspace = true` and a parser
/// that compared the whole key would quietly match nothing - which is a
/// structural test that passes for the wrong reason.
fn declared_dependencies(manifest: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut in_deps = false;

  for line in manifest.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
      // `[dependencies.<name>]` names the dependency in the HEADER; its
      // body holds fields (`workspace`, `version`), not package names. A
      // parser that only looked at `key = value` lines under a table
      // whose name contains "dependencies" would harvest `workspace`
      // from that subtable and never see `<name>` - a false negative
      // reachable by respelling one line.
      if let Some((_, rest)) = header.split_once("dependencies.") {
        let name = rest
          .split('.')
          .next()
          .unwrap_or(rest)
          .trim()
          .trim_matches('"');
        if !name.is_empty() {
          out.push(name.to_owned());
        }
        in_deps = false;
      } else {
        in_deps = header.contains("dependencies");
      }
      continue;
    }
    if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((key, _)) = trimmed.split_once('=') {
      let key = key.trim().trim_matches('"');
      let name = key.split('.').next().unwrap_or(key).trim_matches('"');
      if !name.is_empty() {
        out.push(name.to_owned());
      }
    }
  }

  out
}

/// The code half of a source line, with any `//` comment removed.
///
/// The lift left behind comments that name what moved and why, and a rule
/// forbidding a crate from naming the thing it stopped calling would force
/// those comments to be vague.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Whether `code` names one of [`INQUIRE_SYMBOLS`] as its own word.
///
/// Substring matching is not enough: `StyledText::new()` in `xi-repl`'s
/// highlighter contains `Text::new` and has nothing to do with prompts. A
/// match preceded by an identifier character is part of a longer name.
fn names_a_prompt_type(code: &str) -> bool {
  INQUIRE_SYMBOLS.iter().any(|symbol| {
    code.match_indices(symbol).any(|(at, _)| {
      code[..at]
        .chars()
        .next_back()
        .is_none_or(|prev| !prev.is_alphanumeric() && prev != '_')
    })
  })
}

/// Every `.rs` file under `dir`, recursively.
fn rust_sources(dir: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return out;
  }

  let entries = fs::read_dir(dir)
    .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));

  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    if path.is_dir() {
      out.extend(rust_sources(&path));
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      out.push(path);
    }
  }

  out
}

// -- Requirement: the prompt library has exactly one home ---------------

/// Scenario: exactly one manifest in the workspace declares `inquire`.
///
/// Seven did. The count, not just the names, is the assertion: a second
/// crate picking it up is the regression, whichever crate it is.
#[test]
fn inquire_is_declared_by_exactly_one_crate() {
  // GIVEN every member manifest in the workspace
  let manifests = member_manifests();

  // WHEN their dependency tables are read
  let declaring: Vec<String> = manifests
    .iter()
    .filter(|(_, text)| {
      declared_dependencies(text)
        .iter()
        .any(|dep| dep == "inquire")
    })
    .map(|(name, _)| name.clone())
    .collect();

  // THEN only the definition site names it
  assert_eq!(
    declaring,
    vec![DEFINITION_SITE.to_owned()],
    "task 14.6 lifted seven crates' prompts behind \
     `{DEFINITION_SITE}::prompt`; these crates declare `inquire`: \
     {declaring:?}. A prompt picks glyphs, colours and a layout exactly as a \
     report does, so it is a UI surface and may not go back to the call site. \
     Ask `Confirmation` for a decision instead."
  );
}

/// Scenario: the definition site actually carries the definition.
///
/// Pins the other half of the previous scenario. A manifest naming
/// `inquire` in a crate with no prompt module would be a leftover, and a
/// prompt module in a crate that does not name `inquire` would not build.
#[test]
fn the_definition_site_owns_the_one_prompt_module() {
  // GIVEN the crate allowed to declare the prompt library
  let module = workspace_root()
    .join("crates")
    .join(DEFINITION_SITE)
    .join(DEFINITION_MODULE);

  // WHEN it is looked for
  // THEN it is there, and it is what the consumers call
  assert!(
    module.is_file(),
    "{} is the single confirmation function's home; without it the manifest \
     rule points at nothing",
    module.display()
  );

  let text = fs::read_to_string(&module)
    .unwrap_or_else(|e| panic!("read {}: {e}", module.display()));
  for required in ["pub fn ask", "pub fn ask_or_refuse", "pub fn secret"] {
    assert!(
      text.contains(required),
      "{} no longer exposes `{required}`; the consumers call it",
      module.display()
    );
  }
}

/// Scenario: no crate other than the definition site names a prompt type.
///
/// The manifest is the supply, this is the demand. It also covers the
/// re-export route, which is how a dependency spreads without a manifest
/// ever changing.
#[test]
fn no_other_crate_names_a_prompt_type() {
  // GIVEN every Rust source of every non-exempt crate but the definition
  // site
  let crates_dir = workspace_root().join("crates");
  let mut scanned = 0usize;
  let mut offenders: Vec<String> = Vec::new();

  for (name, _) in member_manifests() {
    if EXEMPT_CRATES.contains(&name.as_str()) || name == DEFINITION_SITE {
      continue;
    }

    // WHEN each line is scanned for a prompt type
    for path in rust_sources(&crates_dir.join(&name)) {
      scanned += 1;
      let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
      for (idx, line) in text.lines().enumerate() {
        let code = code_of(line);
        if names_a_prompt_type(code) {
          offenders.push(format!("{}:{}", path.display(), idx + 1));
        }
      }
    }
  }

  assert!(
    scanned > 0,
    "no sources found under {}",
    crates_dir.display()
  );

  // THEN there are none
  assert!(
    offenders.is_empty(),
    "these lines draw a prompt outside `{DEFINITION_SITE}::prompt`: \
     {offenders:?}. Build a `Confirmation` and ask it; if the question is not \
     a yes/no, the facade needs a new request shape rather than a new call \
     site."
  );
}

/// Scenario: the definition site draws prompts in one module and no other.
///
/// `xi-core` is allowed to name `inquire`; that permission is for
/// `src/prompt.rs`, not for the rest of a 20-module crate.
#[test]
fn the_definition_site_draws_prompts_in_one_module_only() {
  // GIVEN every Rust source of the definition site
  let src = workspace_root()
    .join("crates")
    .join(DEFINITION_SITE)
    .join("src");
  let module = src.join("prompt.rs");
  let mut offenders: Vec<String> = Vec::new();

  // WHEN each line outside the prompt module is scanned
  for path in rust_sources(&src) {
    if path == module {
      continue;
    }
    let text = fs::read_to_string(&path)
      .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    for (idx, line) in text.lines().enumerate() {
      let code = code_of(line);
      if names_a_prompt_type(code) {
        offenders.push(format!("{}:{}", path.display(), idx + 1));
      }
    }
  }

  // THEN there are none
  assert!(
    offenders.is_empty(),
    "`{DEFINITION_SITE}` may declare `inquire` because {DEFINITION_MODULE} \
     owns it; these lines reach past that module: {offenders:?}"
  );
}

/// Scenario: the pin sees a dependency however its manifest spells it.
///
/// TOML has two spellings for the same edge: `inquire.workspace = true`
/// under `[dependencies]`, and a `[dependencies.inquire]` subtable whose
/// body carries the fields. A scan that only harvested `key = value`
/// lines from tables named "...dependencies..." read `workspace` out of
/// the second one and never saw `inquire`, so re-declaring the prompt
/// library in a second crate passed this file by changing one line's
/// shape. This fixes the parser in place rather than trusting the
/// spelling the workspace happens to use today.
#[test]
fn a_dependency_subtable_is_read_as_a_dependency() {
  // GIVEN the three shapes a manifest can declare a dependency in
  let manifest = [
    "[package]",
    "name = \"probe\"",
    "",
    "[dependencies]",
    "serde.workspace = true",
    "",
    "[dependencies.inquire]",
    "workspace = true",
    "",
    "[target.'cfg(unix)'.dev-dependencies.dialoguer]",
    "version = \"0.11\"",
  ]
  .join("\n");

  // WHEN the manifest is read
  let declared = declared_dependencies(&manifest);

  // THEN every package name is found, in whichever shape it was written
  assert!(
    declared.iter().any(|d| d == "serde"),
    "the dotted-key spelling still works: {declared:?}"
  );
  assert!(
    declared.iter().any(|d| d == "inquire"),
    "a `[dependencies.<name>]` subtable declares <name>: {declared:?}"
  );
  assert!(
    declared.iter().any(|d| d == "dialoguer"),
    "a target-specific dev subtable declares it too: {declared:?}"
  );
  assert!(
    !declared.iter().any(|d| d == "workspace"),
    "a subtable's fields are not package names: {declared:?}"
  );
}

/// Scenario: the one prompt asks where the prompt draws.
///
/// `inquire` draws through `crossterm`, which reads the keyboard from
/// stdin when stdin is a terminal and from `/dev/tty` when it is not. Ten
/// of the eleven lifted call sites had no `is_terminal` check of their
/// own, so they asked an operator whose stdin was redirected - a `while
/// read` loop, a recipe, `xargs`. A sampler that looks only at stdin
/// refuses those operators, and refuses them by saying no terminal is
/// attached while they are sitting at one.
///
/// Structural rather than behavioural because the behaviour needs a pty:
/// the module may name `/dev/tty`, and may sample stdin in exactly one
/// place - the sampler itself - so neither `ask` nor `secret` can quietly
/// go back to asking stdin alone.
#[test]
fn the_prompt_samples_the_controlling_terminal_too() {
  // GIVEN the one module that draws prompts
  let module = crate_root().join(DEFINITION_MODULE);
  let text = fs::read_to_string(&module)
    .unwrap_or_else(|e| panic!("read {}: {e}", module.display()));
  let code: Vec<&str> = text
    .lines()
    .map(code_of)
    .filter(|line| !line.trim_start().starts_with("//"))
    .collect();

  // WHEN its code is read
  let names_tty = code.iter().any(|line| line.contains("/dev/tty"));
  let samples_stdin = code
    .iter()
    .filter(|line| line.contains("stdin().is_terminal()"))
    .count();

  // THEN the controlling terminal is one of the places it looks
  assert!(
    names_tty,
    "the prompt backend falls back to /dev/tty, so the question of whether \
     anyone is there has to be asked there too"
  );

  // AND stdin is sampled in exactly one place, the sampler
  assert_eq!(
    samples_stdin, 1,
    "stdin is sampled once, inside the sampler: a second \
     `stdin().is_terminal()` is a call site deciding for itself again"
  );
}
