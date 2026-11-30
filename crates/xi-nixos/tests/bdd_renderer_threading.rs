//! The guard for bead `xi-nrwd.2.8`'s `xi-nixos` half: this crate renders
//! through the renderer it is handed, and constructs none of its own.
//!
//! # What was swapped, and what it moved
//!
//! `nixos.rs`'s private `render` used to open with `Plain::bare()`. Bead
//! `xi-dqc4` replaced that with a `&dyn Renderer` parameter threaded from
//! `OsArgs::run`, which the composition root fills with
//! `xi::live::renderer()` - a `Line` built from the measured capability
//! cascade, never a `Plain`.
//!
//! That is not a refactor. It moves bytes, and the move was measured
//! rather than assumed. Rendering the same `info_view::view` of two
//! generations both ways:
//!
//! | renderer | environment | ESC bytes | total bytes |
//! |---|---|---|---|
//! | `Plain::bare()` (before) | any | 0 | 268 |
//! | `Line` | tty, `TERM=xterm-256color` | 16 | 349 |
//! | `Line` | tty, `NO_COLOR=1` | 0 | 229 |
//! | `Line` | not a tty, nothing set | 16 | 349 |
//! | `Line` | tty, `TERM=dumb` | 0 | 229 |
//!
//! The two zeroes are the cascade answering, not the swap failing.
//! `NO_COLOR` suppresses the colour axis and `TERM=dumb` drops the tier
//! below `Sgr`; `Capabilities::may_emit_sgr` is false in both, so `Line`
//! writes none. The third row is the one worth knowing about: the colour
//! axis in `xi-design-semantic` deliberately does not read `isatty`
//! ("a pipe that is not a tty is still read by something that renders
//! SGR"), so `xi os info | cat` now carries 16 escapes where it carried
//! none. That is the design, stated in `capability.rs`, and it is stated
//! here too because a reader of this crate cannot see it from here.
//!
//! # Why this file scans source instead of rendering
//!
//! It would be better to assert the bytes. It cannot: the arch gate
//! (`cargo run -p xtask -- arch`) forbids a consumer from naming a
//! renderer crate in **any** dependency table, dev included - "a
//! consumer that names a renderer in `[dev-dependencies]` has compiled
//! the renderer into its own test graph". So no test in this crate can
//! construct the `Line` whose bytes the table above records; the table
//! was measured from a throwaway crate outside the workspace.
//!
//! What is left is [`the_crate_constructs_no_renderer_of_its_own`], and
//! it is the half that fails on the actual revert. It is also enough on
//! its own: this crate renders, and it may construct nothing to render
//! through, so the renderer reaching the surface is necessarily the one
//! the composition root measured and handed down.
//!
//! The other half used to be a scenario here that cast `OsArgs::run` to
//! a five-arity function pointer and never called it. It is gone,
//! because it asserted nothing the build does not already assert:
//! `crates/xi/src/interface.rs` is `run`'s only caller, so deleting a
//! parameter or reordering two fails to compile there whether or not a
//! test says so. And what the cast could not see is the thing worth
//! seeing - whether the `Monitor` it named reaches the eight sites
//! below `run` that hand it down. Replacing all eight with `None` kept
//! it green. That gap is real and still unguarded (bead `xi-u3kj`):
//! closing it needs a submission seam this crate does not have, of the
//! kind `crates/xi-flake/tests/bdd_build_submission_seam.rs` drives a
//! recorder through. A dead cast was not a stand-in for one.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

/// `crates/xi-nixos/src`.
fn src_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `.rs` file under `src_root`, as `(path, code-only contents)`.
///
/// Comment lines are dropped for the reason the sibling scan in
/// `bdd_output_surface.rs` drops them: this crate's own documentation
/// names `Plain::bare()` in order to record that it is gone, and a scan
/// that counted prose would forbid the file from explaining itself.
fn code_of_each_source() -> Vec<(PathBuf, String)> {
  fn walk(dir: &PathBuf, out: &mut Vec<(PathBuf, String)>) {
    let entries = fs::read_dir(dir)
      .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in entries {
      let path = entry.expect("a readable directory entry").path();
      if path.is_dir() {
        walk(&path, out);
      } else if path.extension().is_some_and(|ext| ext == "rs") {
        let text = fs::read_to_string(&path)
          .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let code = text
          .lines()
          .filter(|line| !line.trim_start().starts_with("//"))
          .collect::<Vec<_>>()
          .join("\n");
        out.push((path, code));
      }
    }
  }

  let mut out = Vec::new();
  walk(&src_root(), &mut out);
  assert!(
    !out.is_empty(),
    "no sources found under {}",
    src_root().display()
  );
  out
}

/// Scenario: no source file in this crate builds a renderer.
///
/// GIVEN every `.rs` file under `crates/xi-nixos/src`, comments dropped
/// WHEN each is scanned for a renderer constructor or a surface
/// THEN none of `Plain::`, `Line::`, `Json::` or `Surface::` appears.
///
/// The regression half, and the one that fails on the actual revert.
/// `render` carried `Plain::bare()` until bead `xi-dqc4`; putting it
/// back - anywhere in `src`, not only in `render` - names the file and
/// the spelling here.
///
/// `Line::`, `Json::` and `Surface::` are forbidden for a different
/// reason than `Plain::`: they are not reachable from this crate at all
/// today, because the arch gate keeps `xi-design-component` out of the
/// manifest. Listing them means that if someone ever adds that edge, the
/// test that fails says *renderer* rather than leaving the arch gate to
/// say *dependency* three CI minutes later.
///
/// The trait name `Renderer` is deliberately NOT forbidden: naming the
/// type is exactly what the port requires, and `nixos.rs` names it in
/// three signatures.
#[test]
fn the_crate_constructs_no_renderer_of_its_own() {
  const FORBIDDEN: &[(&str, &str)] = &[
    (
      "Plain::",
      "bead xi-dqc4: `render` takes the composition root's `&dyn Renderer`; a \
       `Plain` built here renders a monochrome block on a terminal that was \
       already measured as able to do more",
    ),
    (
      "Line::",
      "only the composition root may name a renderer; `cargo run -p xtask -- \
       arch` fails the build on the dependency edge this would need",
    ),
    (
      "Json::",
      "the machine-readable surface is the composition root's choice too, \
       taken once from `--output`",
    ),
    (
      "Surface::",
      "a surface is capabilities plus a measured width; both are facts about \
       the host, and this crate is forbidden to read one",
    ),
  ];

  let mut offences: Vec<String> = Vec::new();
  for (path, code) in code_of_each_source() {
    for (needle, why) in FORBIDDEN {
      if code.contains(needle) {
        offences.push(format!("{}: {needle} ({why})", path.display()));
      }
    }
  }

  assert!(
    offences.is_empty(),
    "bead xi-dqc4 left xi-nixos constructing no renderer; these are back:\n  \
     {}",
    offences.join("\n  ")
  );
}
