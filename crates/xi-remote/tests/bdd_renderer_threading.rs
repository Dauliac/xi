//! The guard for bead `xi-nrwd.2.8`'s `xi-remote` half, which is a guard
//! on a **finding** rather than on a port.
//!
//! # The bead's premise, and the measurement that contradicts it
//!
//! `xi-nrwd.2.8` lists two sites in this crate - `copy.rs` and
//! `remote.rs` - and asks for each to render through a `&dyn Renderer`.
//! Both were read. Neither can:
//!
//! * `copy.rs`'s `spawn_stream_relay_thread` drains a subprocess pipe with a
//!   `BufReader` and hands each line to the sink as it arrives.
//! * `remote.rs` relays a captured `ssh` stdout verbatim when `--show-logs` is
//!   set.
//!
//! Both are **byte relays**. The bytes belong to `nix` or to the remote
//! activation, they are already rendered by the time this crate sees
//! them, and there is no view model anywhere in the crate for a renderer
//! to turn into bytes. A renderer here would have nothing to do except
//! damage what it was given.
//!
//! So the ESC-bytes-per-environment question the bead asks of every
//! other crate has a different shape here, and reporting a bare zero
//! would be misleading. The sibling crates answer "0 before, 16 after"
//! (`xi os info`) and "0 today, 72 once threaded" (`xi --diff`). This
//! crate answers: **however many the subprocess sent, in every
//! environment, because it contributes none and removes none.** That
//! property is pinned by
//! `copy.rs`'s `the_relay_hands_escape_bytes_over_unchanged`, which is
//! the behavioural half of this guard and lives beside the relay because
//! the relay is private.
//!
//! This file is the structural half: it pins that the crate has no view
//! and no renderer, so a future edit cannot quietly grow one and leave
//! the bead's two sites half-converted. Recommend striking `xi-remote`
//! from `xi-nrwd.2.8` rather than leaving it open against a surface that
//! does not exist.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

/// `crates/xi-remote`.
fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `src`, as `(path, code-only contents)`.
///
/// Comment lines are dropped, for the reason every sibling scan in this
/// workspace drops them: the module documentation above names
/// `Renderer` in order to record that there is none, and a scan that
/// counted prose would forbid the file from explaining itself.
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
  walk(&crate_root().join("src"), &mut out);
  assert!(
    !out.is_empty(),
    "no sources found under {}",
    crate_root().display()
  );
  out
}

/// Whether `manifest` declares an edge to the UI definition.
///
/// Textual rather than a TOML parse, and that is a deliberate weakening:
/// the authoritative check is `cargo run -p xtask -- arch`, which reads
/// every dependency table including the renamed `package =` spelling and
/// fails the build on the edge. This one exists to fail *here*, in the
/// crate's own suite, where the person who added the line is looking.
fn names_a_ui_crate(manifest: &str) -> Vec<&'static str> {
  [
    "xi-view",
    "xi_view",
    "xi-design-component",
    "xi-design-semantic",
  ]
  .into_iter()
  .filter(|name| manifest.contains(name))
  .collect()
}

/// Scenario: this crate holds no view and no renderer.
///
/// GIVEN every `.rs` file under `crates/xi-remote/src`, comments dropped
/// WHEN each is scanned for the view vocabulary and for a renderer
/// THEN none of `xi_view`, `Renderer`, `render_to_string`, `Plain::` or
/// `Line::` appears,
/// AND the manifest declares no edge to the UI definition either.
///
/// The two halves are different claims and both are needed. The source
/// scan catches a render growing in a file; the manifest check catches
/// the dependency that would make one possible, which is the earlier
/// and cheaper failure.
///
/// Proven by revert on the source half: a line naming any of those
/// spellings in `src` fails this by file and by needle. The manifest
/// half is proven in the same test against a fabricated manifest rather
/// than by editing the real one, because this crate's `Cargo.toml` is
/// not in this effort's write set and a `Cargo.lock` churned to prove a
/// negative is a worse trade than a synthetic positive.
#[test]
fn the_crate_holds_no_view_and_no_renderer() {
  const FORBIDDEN: &[(&str, &str)] = &[
    (
      "xi_view",
      "this crate relays another program's bytes; a view model here would \
       mean it had started composing output of its own",
    ),
    (
      "Renderer",
      "bead xi-nrwd.2.8 lists two sites here, and both are byte relays with \
       nothing to render; a renderer parameter would have nothing to do but \
       damage what it was handed",
    ),
    (
      "render_to_string",
      "the same, at the call rather than at the type",
    ),
    (
      "Plain::",
      "only the composition root may name a renderer, and this crate has no \
       view to give one",
    ),
    (
      "Line::",
      "the same, and `cargo run -p xtask -- arch` fails the build on the \
       dependency edge it would need",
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
    "xi-remote renders nothing: its two sink writes relay subprocess bytes. \
     These say otherwise:\n  {}",
    offences.join("\n  ")
  );

  // The manifest half.
  let manifest_path = crate_root().join("Cargo.toml");
  let manifest = fs::read_to_string(&manifest_path)
    .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
  let declared = names_a_ui_crate(&manifest);
  assert!(
    declared.is_empty(),
    "crates/xi-remote/Cargo.toml declares {declared:?}. A crate with no view \
     needs no edge to the UI definition, in any dependency table: the arch \
     gate counts the dev table too, because a consumer that names a renderer \
     there has compiled it into its own test graph."
  );

  // AND the check above can actually see one, proven here rather than by
  // editing the manifest it is about.
  assert_eq!(
    names_a_ui_crate("[dependencies]\nxi-view.workspace = true\n"),
    vec!["xi-view"],
    "the manifest check must detect the edge it forbids; a negative assertion \
     that cannot fail is not a guard"
  );
}
