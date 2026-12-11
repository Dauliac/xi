//! BDD: no shipped `xi deploy` invocation hides a flag behind its
//! positional.
//!
//! `DeployArgs.targets` is `#[arg(trailing_var_arg = true)]`
//! (crates/xi-deploy/src/unified_args.rs:93), so every token after the
//! first positional is captured raw as a target name. A flag written
//! after the target therefore parses, exits 0, and becomes the name of
//! a machine to deploy to - no diagnostic at all.
//!
//! The scan joins backslash continuations before matching, because the
//! re-scan that let `run-switch.sh` through matched `^xi deploy` per
//! line, and a continued invocation structurally cannot match per line.
//!
//! Flag arity comes from the binary's own `--help` rather than a list
//! here: a list would be a second copy of the clap declaration and
//! would drift away from it without failing.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  collections::HashSet,
  fs,
  path::{Path, PathBuf},
  process::Command,
};

/// The workspace root.
fn repo_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("crates/xi has a grandparent")
    .to_path_buf()
}

/// Path to the binary under test, as cargo built it for this run.
fn xi() -> PathBuf {
  let mut p = std::env::current_exe().expect("test exe path");
  p.pop(); // deps/
  p.pop(); // debug/
  p.push("xi");
  p
}

/// The long flags of `xi deploy` that consume a following token.
fn value_taking_flags() -> HashSet<String> {
  let out = Command::new(xi())
    .args(["deploy", "--help"])
    .env("NO_COLOR", "1")
    .env("XI_NO_CHECKS", "1")
    .output()
    .expect("spawn xi deploy --help");
  let help = String::from_utf8_lossy(&out.stdout);
  let mut flags = HashSet::new();
  for line in help.lines() {
    let mut words =
      line.split_whitespace().skip_while(|w| !w.starts_with("--"));
    if let (Some(flag), Some(next)) = (words.next(), words.next())
      && next.starts_with('<')
    {
      flags.insert(flag.to_owned());
    }
  }
  flags
}

/// Every file that could carry a shipped invocation.
///
/// Skipped on purpose: `changes` and `research` under `openspec` are
/// historical records of the design that produced the old spellings;
/// `logs`, `snapshots` and `corpus*` are frozen recordings of runs of
/// an older binary rather than live assertions against this one; and
/// `lab` is the design scratch area, whose HTML mockups put markup in
/// the token stream and ship to nobody.
fn candidate_files() -> Vec<PathBuf> {
  const SKIP: [&str; 7] = [
    ".git",
    "target",
    "lab",
    "logs",
    "snapshots",
    "changes",
    "research",
  ];
  fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
      return;
    };
    for entry in entries.flatten() {
      let path = entry.path();
      let name = entry.file_name();
      let name = name.to_string_lossy();
      if path.is_dir() {
        if SKIP.contains(&name.as_ref()) || name.starts_with("corpus") {
          continue;
        }
        walk(&path, out);
      } else if name != "bdd_deploy_flag_order.rs" {
        // This file's own fixtures are deliberately wrong argv - a
        // gate that scans itself fails on its own negative cases.
        out.push(path);
      }
    }
  }
  let mut out = Vec::new();
  walk(&repo_root(), &mut out);
  out
}

/// `text` with every backslash-newline joined into a single space.
fn join_continuations(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut rest = text;
  while let Some(at) = rest.find("\\\n") {
    // The space before the backslash and the indent after it collapse
    // into one, or `xi \<nl>  deploy` joins to `xi  deploy` and the
    // literal match below misses the very invocation it exists for.
    out.push_str(rest[..at].trim_end_matches([' ', '\t']));
    out.push(' ');
    rest = rest[at + 2..].trim_start_matches([' ', '\t']);
  }
  out.push_str(rest);
  out
}

/// Each `xi deploy` invocation in `text`, as its argument tokens.
///
/// shortcut: anchors on the literal `xi deploy`, so the piped install
/// form `| sh -s -- deploy ...` (scripts/bootstrap.sh:11) is not
/// covered; widen the anchor if a second such site appears.
fn invocations(text: &str) -> Vec<Vec<String>> {
  let joined = join_continuations(text);
  let mut found = Vec::new();
  for (at, _) in joined.match_indices("xi deploy") {
    // A bare `xi` token, not the tail of some longer word.
    if joined[..at]
      .chars()
      .next_back()
      .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
      continue;
    }
    let tail = &joined[at + "xi deploy".len()..];
    let end = tail.find(['\n', ';', '|', '&', '`']).unwrap_or(tail.len());
    found.push(tail[..end].split_whitespace().map(str::to_owned).collect());
  }
  found
}

/// Index of the first token clap would read as a positional.
///
/// A bare `...` is an elision in prose, not argv: no real target is
/// spelled that way, and the text it stands for is by definition
/// unknown, so this scan cannot judge what follows it. Counting it as
/// the positional is what made a sentence in `q8ba-repro.py` - "drove
/// `xi deploy ... --adopt /srv/cfg`" - read as a swallowed `--adopt`.
fn first_positional(
  toks: &[String],
  value_taking: &HashSet<String>,
) -> Option<usize> {
  let mut i = 0;
  while let Some(tok) = toks.get(i) {
    if !tok.starts_with('-') && tok != "..." {
      return Some(i);
    }
    i += if value_taking.contains(tok.as_str()) && !tok.contains('=') {
      2
    } else {
      1
    };
  }
  None
}

/// Scenario: the scan reaches the files that carry invocations.
///
/// Without this the suite could go green by scanning nothing at all,
/// which is how the shell-level re-scan reported a clean tree.
#[test]
fn the_scan_finds_the_known_invocation_sites() {
  let root = repo_root();
  let expected = [
    "run-switch.sh",
    "docs/guides/install/bootstrap-direct.md",
    "docs/guides/install/bootstrap-push-gitops.md",
    "crates/xtask/src/man.rs",
  ];
  for rel in expected {
    let text = fs::read_to_string(root.join(rel)).expect(rel);
    assert!(
      !invocations(&text).is_empty(),
      "{rel} carries an `xi deploy` invocation the scan must see"
    );
  }
}

/// Scenario: a continued invocation is still one invocation.
#[test]
fn a_backslash_continuation_does_not_hide_the_argv() {
  let toks =
    invocations("exec /opt/xi \\\n  deploy --adopt url --branch master\n");
  assert_eq!(
    toks,
    vec![vec![
      "--adopt".to_owned(),
      "url".to_owned(),
      "--branch".to_owned(),
      "master".to_owned(),
    ]],
    "continuations join before matching"
  );
}

/// Scenario: no shipped invocation writes a flag after its target.
#[test]
fn no_shipped_invocation_puts_a_flag_after_the_positional() {
  let value_taking = value_taking_flags();
  assert!(
    value_taking.contains("--branch"),
    "the arity table came from a real --help"
  );

  let root = repo_root();
  let mut swallowed = Vec::new();
  for path in candidate_files() {
    let Ok(text) = fs::read_to_string(&path) else {
      continue; // not UTF-8 text
    };
    for toks in invocations(&text) {
      let Some(pos) = first_positional(&toks, &value_taking) else {
        continue;
      };
      if toks[pos + 1..].iter().any(|t| t.starts_with('-')) {
        let rel = path.strip_prefix(&root).unwrap_or(&path);
        swallowed.push(format!(
          "{}: xi deploy {}",
          rel.display(),
          toks.join(" ")
        ));
      }
    }
  }

  assert!(
    swallowed.is_empty(),
    "these flags are captured as target names, not parsed: {swallowed:#?}"
  );
}

/// Scenario: an elided argv is skipped, but only the elision itself.
///
/// The exemption has to be this narrow: `...` buys nothing for a real
/// target, so a swallowed flag after a hostname still fails even when
/// an ellipsis appears earlier in the same line.
#[test]
fn an_ellipsis_is_an_elision_not_a_positional() {
  let value_taking = value_taking_flags();
  let elided = invocations("`xi deploy ... --adopt /srv/cfg`\n");
  assert_eq!(elided.len(), 1, "the line is still scanned");
  assert!(
    first_positional(&elided[0], &value_taking)
      .is_none_or(|at| elided[0][at] == "/srv/cfg"),
    "`...` is not the positional; `/srv/cfg` is, and nothing follows it"
  );

  let real = invocations("xi deploy ... web-01 --retry 5\n");
  let at = first_positional(&real[0], &value_taking)
    .expect("`web-01` is a positional");
  assert_eq!(real[0][at], "web-01");
  assert!(
    real[0][at + 1..].iter().any(|t| t.starts_with('-')),
    "a flag after a real target still fails, ellipsis or not"
  );
}
