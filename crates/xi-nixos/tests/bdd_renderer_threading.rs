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
//! What is left is still enough to pin the property, because the
//! property has exactly two halves and both are checkable from here:
//!
//! * [`the_entry_point_takes_the_composition_roots_renderer`] is a compile-time
//!   proof that the renderer arrives from outside. Delete the parameter and
//!   this file stops compiling.
//! * [`the_crate_constructs_no_renderer_of_its_own`] is the other half: having
//!   been handed one, nothing here may build a second. Put the `Plain::bare()`
//!   back in `render` and this fails by name.
//!
//! Together they say: the only renderer this crate can reach is the one
//! the composition root measured. Neither half alone does - a crate can
//! take a renderer and ignore it, and a crate can construct none while
//! having none to use.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

use color_eyre::Result;
use xi_core::{command::ElevationStrategy, nixlog::Monitor, sink::Sink};
use xi_nixos::args::OsArgs;
use xi_view::Renderer;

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

/// Scenario: the one rendering surface in this crate is reached through
/// an entry point that takes the composition root's renderer.
///
/// GIVEN `OsArgs::run`, the only way into this crate's `os` family
/// WHEN its signature is named in full
/// THEN it accepts a `&dyn Renderer` and a `Monitor` alongside the sink
/// and the elevation strategy.
///
/// A compile-time scenario with no body worth running: the assertion is
/// that `threaded` type-checks. `OsArgs::run` is the single caller of
/// `OsGenerationsArgs::info`, which is the single caller of `render`,
/// which is the single `render_to_string` in the crate - so a renderer
/// that reaches `run` reaches the surface, and there is no second path
/// for one to arrive by.
///
/// This is deliberately a *signature* test rather than a behaviour one.
/// `xi os info` reads a real NixOS system profile and its generation
/// symlinks, so driving it end to end needs a NixOS host; the shape of
/// the entry point does not, and the shape is what the port changed.
///
/// Delete the `renderer` parameter and this file fails to compile,
/// naming the call. Reorder the parameters and it fails too, which is
/// the point of spelling all five.
///
/// The fifth is the live region, threaded by bead xi-u3kj for the same
/// reason as the renderer: a build this family submits is drawn by a
/// `Monitor` the root opened, and nothing below the root may construct
/// one either.
#[test]
fn the_entry_point_takes_the_composition_roots_renderer() {
  fn threaded(
    args: OsArgs,
    elevation: ElevationStrategy,
    sink: &Sink,
    renderer: &dyn Renderer,
    monitor: Option<&mut dyn Monitor>,
  ) -> Result<()> {
    args.run(elevation, sink, renderer, monitor)
  }

  // Never called: a NixOS profile is not available here, and the claim
  // is about the type, which the compiler has already checked by the
  // time this runs. The cast is the assertion - it is what fails when
  // the parameter list changes.
  let _ = threaded
    as fn(
      OsArgs,
      ElevationStrategy,
      &Sink,
      &dyn Renderer,
      Option<&mut dyn Monitor>,
    ) -> Result<()>;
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
