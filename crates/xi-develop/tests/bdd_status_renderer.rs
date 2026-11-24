//! BDD: `xi develop status` renders through the renderer its caller
//! handed down, not through one it picked for itself.
//!
//! Bead xi-nrwd.2.9. `status::report` was the last site in `xi-develop`
//! naming `Plain::bare()` inline, in a crate whose four other rendering
//! sites - `PackageDiff::show`, `ui::emit`, `list` and the daemon
//! protocol's report - already take a `&dyn Renderer`. The composition
//! root has handed `DevelopArgs::run` a renderer since the dispatch arm
//! was wired, so the only thing missing was the last hop into `report`.
//!
//! # Why this guard calls a function instead of spawning the binary
//!
//! `crates/xi-flake/tests/bdd_doctor_renderer.rs` spawns `xi` because the
//! thing it tests - *which* renderer the composition root resolved from
//! the capability cascade - is only observable from the process's bytes.
//! That is not the question here. Here the question is whether `report`
//! uses the renderer in its own signature or ignores it, and an argument
//! a function ignores is observable from inside the process: hand it a
//! renderer that writes bytes no `Plain` would ever emit and look at the
//! `Sink`.
//!
//! Calling rather than spawning also sidesteps the hazard bead
//! xi-nrwd.2.1.5 recorded, where a crate-scoped run asserts against a
//! stale `xi` binary and reports a false green. A test that links the
//! library cannot assert against a stale one: cargo rebuilt it to link
//! it.
//!
//! # Why the body is asserted and not just the marker
//!
//! A `report` that rendered twice - once through `renderer` and once
//! through a leftover `Plain` - would still contain the marker. Asserting
//! that the capture is *exactly* the sentinel's bytes, and that the
//! `Plain` rendering of the same view is absent from it, is what rules
//! that out.
//!
//! # Why a temporary working directory
//!
//! `report` calls `status::observe`, which reads the process's working
//! directory. From a directory with no flake above it, `observe` returns
//! `Observed::NoFlake` before it opens a socket, reads an environment
//! variable, touches a git index or looks at the cache queue, so this
//! guard needs no daemon, no `nix` and no fixture. Both assertions live
//! in one `#[test]` on purpose: `set_current_dir` is process-wide, and
//! one test function cannot race itself under a runner that shares a
//! process between tests.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use core::fmt;
use std::{
  path::PathBuf,
  sync::atomic::{AtomicUsize, Ordering},
};

use xi_core::sink::{Sink, Stream};
use xi_develop::status::{self, Observed, view};
use xi_view::{Plain, Renderer, View};

/// Bytes no `Plain` can produce, so their presence names the renderer.
///
/// Two lines, because `report` splits its rendering on `lines()` and
/// writes each one separately: a single-line sentinel would pass even if
/// that loop dropped everything after the first newline.
const SENTINEL: &str = "<<sentinel line one>>\n<<sentinel line two>>";

/// A renderer that ignores the view and writes [`SENTINEL`].
///
/// It ignores the view deliberately. What is under test is the
/// *dispatch* - whose `render` ran - and a sentinel that depended on the
/// view would couple this guard to the status view model, which
/// `tests/bdd_status_view.rs` already owns.
#[derive(Default)]
struct Sentinel {
  calls: AtomicUsize,
}

impl Renderer for Sentinel {
  fn render(&self, _view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
    self.calls.fetch_add(1, Ordering::Relaxed);
    out.write_str(SENTINEL)
  }
}

/// Restores the working directory when it drops.
///
/// Without this a failing assertion leaves every later test in this
/// binary running from a deleted temporary directory, which fails them
/// for a reason that has nothing to do with what they assert.
struct Cwd(PathBuf);

impl Drop for Cwd {
  fn drop(&mut self) {
    let _ = std::env::set_current_dir(&self.0);
  }
}

#[test]
fn report_renders_through_the_renderer_it_was_given() {
  let home = std::env::current_dir().expect("a readable working directory");
  let _restore = Cwd(home);
  let dir = tempfile::tempdir().expect("a temporary directory");
  std::env::set_current_dir(dir.path()).expect("enter the temporary directory");

  // GIVEN a directory with no flake above it, so the facts are fixed and
  // nothing is read but the working directory itself.
  assert!(
    matches!(
      status::observe().expect("observe a flakeless directory"),
      Observed::NoFlake
    ),
    "the temporary directory must have no flake above it, or this guard would \
     be reading the developer's own tree"
  );

  // WHEN the caller hands `report` a renderer.
  let sentinel = Sentinel::default();
  let sink = Sink::capture();
  status::report(&sink, &sentinel).expect("report a flakeless directory");

  // THEN that renderer produced every byte that reached the sink.
  let out = sink.captured(Stream::Out);
  assert_eq!(
    out,
    format!("{SENTINEL}\n"),
    "`report` must write what the renderer it was handed produced, and \
     nothing else; reverting it to `Plain::bare()` fails here"
  );
  assert_eq!(
    sentinel.calls.load(Ordering::Relaxed),
    1,
    "`report` must render once"
  );

  // AND nothing rendered a second copy through a renderer of its own: the
  // `Plain` bytes for the same view are absent.
  let plain = Plain::bare().render_to_string(&view(&Observed::NoFlake));
  let first = plain
    .lines()
    .next()
    .expect("Plain renders at least one line");
  assert!(!first.is_empty(), "the fixture view must render something");
  assert!(
    !out.contains(first),
    "`report` rendered the view through a second, self-chosen renderer as \
     well; it must name no renderer at all"
  );

  // AND the record went to stdout, not stderr: `xi develop status` is a
  // query whose answer a caller may pipe.
  assert_eq!(sink.captured(Stream::Err), "", "status writes no stderr");
}
