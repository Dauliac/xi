//! Nobody spawns a bare `nix`.
//!
//! Bead xi-4uaa. The `nix` a devshell puts on `PATH` here is xi's own
//! wrapper: a shell script whose third line re-execs
//! `./target/debug/xi` RELATIVE TO THE CWD. Production never trips on
//! that, because every call site resolves through
//! `nix_command::find_real_nix_binary`, which skips the wrapper. An
//! integration test that spawns `"nix"` directly does trip on it - it
//! runs from its crate directory, where `target/debug/xi` does not
//! exist - and the failure reads as "`nix eval` failed", which is how
//! `bdd_expr_eval_concurrency` came to look like a daemon bug and sat
//! in the baseline for weeks.
//!
//! The rule is therefore the same one the git seam has: there is one
//! way to find the binary, and it is not `PATH`.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("crates/xtask has a workspace root two levels up")
    .to_path_buf()
}

/// Every `.rs` file under `crates/`, as `(repo-relative path, text)`.
fn rust_sources() -> Vec<(String, String)> {
  fn walk(dir: &Path, root: &Path, into: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
      return;
    };
    for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
        // `target` holds generated code nobody edits.
        if path.file_name().is_some_and(|name| name == "target") {
          continue;
        }
        walk(&path, root, into);
      } else if path.extension().is_some_and(|ext| ext == "rs")
        && let Ok(text) = std::fs::read_to_string(&path)
      {
        let rel = path
          .strip_prefix(root)
          .unwrap_or(&path)
          .display()
          .to_string();
        into.push((rel, text));
      }
    }
  }

  let root = workspace_root();
  let mut found = Vec::new();
  walk(&root.join("crates"), &root, &mut found);
  found
}

/// GIVEN the workspace
/// WHEN a spawn of the literal program name `nix` is searched for
/// THEN there is none
///
/// Spelled as the exact `Command::new("nix")` shape rather than as "the
/// word nix", because the word is everywhere and the shape is the
/// defect: it is the one spelling that resolves through `PATH` and so
/// can find the wrapper instead of the runtime.
#[test]
fn nothing_spawns_a_bare_nix() {
  const SPAWN: &str = "Command::new(\"nix\")";

  let offenders: Vec<String> = rust_sources()
    .into_iter()
    .flat_map(|(path, text)| {
      text
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(SPAWN))
        // A line naming the shape in prose is documentation, and this
        // file's own doc comment is the obvious example.
        .filter(|(_, line)| !line.trim_start().starts_with("//"))
        .map(|(n, _)| format!("{path}:{}", n + 1))
        .collect::<Vec<_>>()
    })
    .collect();

  assert!(
    offenders.is_empty(),
    "`{SPAWN}` resolves through PATH, where xi's own wrapper lives - a \
     shell script that re-execs `./target/debug/xi` relative to the CWD, \
     so it is absent whenever the CWD is not the workspace root (bead \
     xi-4uaa). Use `nix_command::find_real_nix_binary()`, which every \
     production call site already uses, and add `nix-command` to \
     `[dev-dependencies]` if the caller is a test. Found: {offenders:#?}"
  );
}
