//! The formatter may change layout, never program data.
//!
//! Bead xi-la10. `format_strings = true` is the one rustfmt option this
//! repository ever enabled that rewrites a string's VALUE rather than
//! its layout: it wraps long literals with line continuations, and a
//! wrap that lands between the backslash and the `n` of an escape
//! deletes the newline. That is not hypothetical here - it deleted the
//! `ExecMainCode=` line from a `systemctl show` fixture in
//! `push::orchestrate`, which `reattach.rs` then refused, and that test
//! failed at every HEAD until this bead. It did the same to two strings
//! written while bead xi-sk15 was being fixed, one of which was an
//! operator-facing notice.
//!
//! The cost of the removal is stated rather than hidden: long literals
//! are no longer wrapped for us, so they are wrapped by hand and some
//! assignment lines run past `max_width`. A formatter that silently
//! rewrites data is the worse trade.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .and_then(Path::parent)
    .expect("crates/xtask has a workspace root two levels up")
    .to_path_buf()
}

/// GIVEN the repository's rustfmt configuration
/// WHEN it is read
/// THEN it does not enable `format_strings`
///
/// Spelled as "the key does not appear at all" rather than "is not
/// true", because `format_strings = false` is the default and writing
/// it would invite a later edit to flip the value rather than ask why
/// the key is there. The comment in the file carries the why.
#[test]
fn the_formatter_may_not_rewrite_string_contents() {
  let path = workspace_root().join(".rustfmt.toml");
  let config = std::fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

  let enabled: Vec<(usize, &str)> = config
    .lines()
    .enumerate()
    .filter(|(_, line)| !line.trim_start().starts_with('#'))
    .filter(|(_, line)| line.contains("format_strings"))
    .map(|(n, line)| (n + 1, line.trim()))
    .collect();

  assert!(
    enabled.is_empty(),
    "`format_strings` rewrites string VALUES, not layout, and has \
     silently deleted escapes from three literals in this repository \
     (bead xi-la10). Found at {enabled:?} in {}. If a long literal needs \
     wrapping, wrap it by hand or build it with `concat!` of short \
     pieces, which nothing can split.",
    path.display()
  );
}

/// GIVEN the fixture whose escape the formatter deleted
/// WHEN it is read
/// THEN it is built from pieces too short to wrap
///
/// The regression test for the specific corruption, at the level the
/// corruption happened: `push::orchestrate`'s own test asserts the
/// reattach ROUND TRIP, and it passed for years while this literal was
/// intact, so it is not evidence about how the literal is written. This
/// is.
#[test]
fn the_reattach_fixture_cannot_be_rewrapped() {
  let path = workspace_root().join("crates/xi-deploy/src/push/orchestrate.rs");
  let source = std::fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

  assert!(
    source.contains("\"ExecMainCode=1\\n\","),
    "the `systemctl show` fixture must keep `ExecMainCode` on a line of \
     its own, as one short `concat!` piece: a reply whose `ExecMainCode=` \
     does not start a line is refused by reattach.rs, which is exactly \
     what a wrapped literal produced (bead xi-la10)."
  );
}
