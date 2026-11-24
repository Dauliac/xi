//! The guard for bead `xi-nrwd.2.8`'s `xi-diff` half, which is a guard on
//! an **exception** rather than on a port.
//!
//! # What the bead expected, and what is actually here
//!
//! `xi-nrwd.2.8` lists one site in this crate and asks for it to be
//! converted to a `&dyn Renderer`. It was not, deliberately, and the
//! reason is recorded on `QueriedDiff::write` in `src/lib.rs`:
//! `print_dix_diff` is public and reached from `xi-home`, `xi-darwin`
//! and `xi`'s own `system` command as well as from `xi-nixos`, and none
//! of those three has a renderer to give yet. Converting only the
//! `xi-nixos` path would leave this crate rendering the same diff two
//! ways depending on which entry point asked for it.
//!
//! So the invariant worth guarding is not "the renderer is threaded".
//! It is **one spelling, one site**: for as long as the exception
//! stands, this crate must construct exactly one renderer, in exactly
//! one place, reached by both public entry points. That is what makes
//! the eventual conversion a one-line change instead of a hunt.
//!
//! # What the exception costs, measured
//!
//! `Plain` emits no escape, ever, under every environment - so the
//! answer to "how many ESC bytes does this surface carry" is zero in all
//! of them, and the zero is the defect rather than the result. The same
//! view rendered through the `Line` the composition root actually builds
//! (reconstructed from `xi-view`'s public vocabulary in a throwaway
//! crate outside the workspace, because the arch gate forbids this crate
//! from naming a renderer even in `[dev-dependencies]`):
//!
//! | renderer | environment | ESC bytes | total bytes |
//! |---|---|---|---|
//! | `Plain::bare()` (ships today) | any | 0 | 441 |
//! | `Line` | tty, `TERM=xterm-256color` | 72 | 925 |
//! | `Line` | tty, `NO_COLOR=1` | 0 | 392 |
//! | `Line` | not a tty, nothing set | 72 | 925 |
//! | `Line` | tty, `TERM=dumb` | 0 | 392 |
//!
//! 72 escapes is the largest gap any surface in this bead showed, and it
//! is not decoration: `Line` inks the `+`/`-`/`~` marks and both sides
//! of every changed row, which is the one surface in xi where colour is
//! carrying the meaning rather than repeating it. `xi os switch --diff`
//! is the command that prints it.
//!
//! The two zeroes in the `Line` rows are the capability cascade
//! answering, not the renderer failing: `NO_COLOR` suppresses the colour
//! axis and `TERM=dumb` drops the tier below `Sgr`.
//!
//! The follow-up is bead `xi-dqc4`'s successor: thread a renderer
//! through `HomeArgs::run`, `DarwinArgs::run` and `SystemArgs::run`,
//! then convert all four call sites in one commit. When that lands, the
//! count this file asserts goes to zero and
//! [`the_crate_constructs_exactly_one_renderer`] fails, which is the
//! intended way to find out that this file is finished.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

/// `crates/xi-diff/src/lib.rs`, as code: comment lines dropped and the
/// in-file `#[cfg(test)]` module cut off.
///
/// Both exclusions matter and both are the ones `lib.rs`'s own
/// `the_crate_neither_styles_nor_writes_to_a_stream_directly` already
/// makes. The module documentation on `QueriedDiff::write` *names*
/// `Plain::bare()` several times in order to explain why it is still
/// there, and the test module names renderer spellings as string
/// literals; a scan that counted either would be counting prose.
fn code() -> String {
  let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("src")
    .join("lib.rs");
  let text = fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

  text
    .split("\n#[cfg(test)]")
    .next()
    .unwrap_or(&text)
    .lines()
    .filter(|line| !line.trim_start().starts_with("//"))
    .collect::<Vec<_>>()
    .join("\n")
}

/// Scenario: the crate builds one renderer and no more.
///
/// GIVEN `src/lib.rs` with its comments and its test module removed
/// WHEN renderer constructors are counted
/// THEN `Plain::bare()` occurs exactly once,
/// AND `Line::`, `Surface::` and `Json::` do not occur at all.
///
/// The "exactly once" is the whole scenario. `> 1` is the defect the
/// comment on `QueriedDiff::write` argues against by name: two spellings
/// for one intention, so the same diff renders differently depending on
/// which entry point asked. `0` means the exception has been lifted and
/// this file should be deleted - the assertion message says so rather
/// than leaving a reader to guess why a passing-looking change went red.
///
/// Proven by revert: a second `Plain::bare()` anywhere in `src/lib.rs`
/// fails this with the count.
#[test]
fn the_crate_constructs_exactly_one_renderer() {
  let code = code();

  let plains = code.matches("Plain::").count();
  assert_eq!(
    plains, 1,
    "xi-diff must construct exactly one renderer while the exception recorded \
     on `QueriedDiff::write` stands, and it constructs {plains}. More than \
     one is the defect that comment argues against: the same diff rendering \
     two ways depending on whether `print_dix_diff` or `handle_nixos_diff` \
     was called. None at all means the renderer is finally a parameter, the \
     exception is over, and this file has done its job and should go."
  );

  for forbidden in ["Line::", "Surface::", "Json::"] {
    assert!(
      !code.contains(forbidden),
      "{forbidden} is in xi-diff's source. Only the composition root may name \
       a renderer; `cargo run -p xtask -- arch` fails the build on the \
       dependency edge this needs, and it fails it three CI minutes later \
       than this does."
    );
  }
}

/// Scenario: both public entry points converge on that one renderer.
///
/// GIVEN the same code
/// WHEN the writes and the renders are counted
/// THEN `QueriedDiff::write` is called from exactly two places,
/// AND there is exactly one `render_to_string` in the crate.
///
/// This is what makes the exception bounded rather than open-ended. The
/// cost of deferring the port is one `Plain::bare()`; the cost of
/// deferring it *badly* would be a second rendering path growing beside
/// the first while nobody is looking. `print_dix_diff` and
/// `handle_nixos_diff` are the two public functions, they both end in
/// `?.write(sink)` or `diff?.write(sink)`, and `write` holds the only
/// `render_to_string`. So the conversion, when it comes, is one
/// signature and one line.
///
/// Counted rather than asserted by name because a third entry point is
/// exactly the thing worth catching, and a named check would pass while
/// one was added beside it.
#[test]
fn both_public_entry_points_reach_the_single_render_site() {
  let code = code();

  let writes = code.matches(".write(sink)").count();
  assert_eq!(
    writes, 2,
    "xi-diff's two public entry points - `print_dix_diff` and \
     `handle_nixos_diff` - must be the only callers of `QueriedDiff::write`, \
     and {writes} call it. A third would be a third thing to convert when the \
     renderer finally becomes a parameter, and the whole reason the exception \
     is tolerable is that it is one site."
  );

  let renders = code.matches("render_to_string").count();
  assert_eq!(
    renders, 1,
    "xi-diff must hold exactly one call to a renderer, and it holds \
     {renders}. This is the single place a `&dyn Renderer` parameter will \
     land once `xi-home`, `xi-darwin` and `xi system` can each supply one."
  );
}
