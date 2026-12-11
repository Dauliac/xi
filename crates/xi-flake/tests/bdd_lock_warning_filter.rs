//! BDD: the lock warning an aggregate build cannot avoid is filtered, and
//! the warnings beside it are not.
//!
//! Bead `xi-v9n9.6.5`, task 5.5 of `xi-single-build-backend`. The task
//! says "one function", and this file is the evidence for *which* one
//! function - a second predicate beside
//! `should_filter_check_line`, not that predicate widened.
//!
//! # The capture these scenarios are built from
//!
//! Reproduced twice, by adding a wrapper flake whose only input is
//! `inputs.flake = { }` to the store and evaluating it with
//! `--override-input flake <local path>`, which is the submission shape
//! `build_all_for_flake_ref` uses:
//!
//! | implementation | prints the warning | `--no-write-lock-file` suppresses it |
//! | -------------- | ------------------ | ------------------------------------ |
//! | Lix 2.95.2     | yes                | **no**, byte-identical output        |
//! | Nix 2.34.7     | yes                | **no**, byte-identical output        |
//!
//! So the task's two factual claims both held. The two it does not make
//! are the ones that decide the code:
//!
//! * the warning is **one message block**, not one line. On `--log-format
//!   internal-json` the sentence, the `•` bullet and the indented input ref
//!   arrive inside a single `{"action":"msg","level":1,...}`, with the newlines
//!   embedded in `msg`. One predicate call sees all three, which is why there
//!   is nothing to filter line-by-line and why
//!   [`xi_flake::should_filter_lock_warning`] is written against a block.
//! * it is printed by the **aggregate build**, not by `nix flake check`. `xi
//!   check` with no target runs `nix flake check .` against the author's own
//!   writable flake and passes no `--override-input`, so no lock is modified
//!   and none is declined. A clause added to `should_filter_check_line` would
//!   therefore have suppressed nothing at all, and the build would have kept
//!   printing the warning.
//!
//! # Why suppressing it cannot cost an author a fact
//!
//! On this one path the flake whose lock nix declines to write is always
//! the read-only *wrapper*, never the author's: `build_all_for_flake_ref`
//! calls `verify_flake_lock_in_sync`, which is
//! `nix flake lock --no-update-lock-file`, before it submits anything, so
//! an author whose own `flake.lock` has drifted gets an error that stops
//! the build rather than a warning they might miss.
//!
//! The scenarios below are two halves of one claim: the real block goes,
//! and the warnings that merely look like it stay.

use std::io::{BufReader, Cursor};

use xi_core::sink::{Sink, Stream};
use xi_flake::should_filter_lock_warning;

/// The lock warning, verbatim from Lix 2.95.2 under
/// `--log-format internal-json`. Only the two paths are site-specific;
/// the escapes, the embedded newlines and `"level":1` are nix's.
///
/// rustfmt's string-literal formatting rewrites escaped JSON captures
/// like this one into something that is no longer the bytes nix wrote -
/// `bdd_sources_log.rs` keeps its fixture hand-formatted for the same
/// reason.
#[rustfmt::skip]
const LOCK_WARNING: &str = "@nix {\"action\":\"msg\",\"level\":1,\"msg\":\"\\u001b[35;1mwarning:\\u001b[0m not writing modified lock file of flake '\\u001b[35;1mpath:/nix/store/w6b5s8srbvgm0r9qqqnghddxyxgcl30p-xi-mirror-probe-lix\\u001b[0m':\\n\\u001b[35;1m• \\u001b[32;1mAdded input 'flake':\\u001b[0m\\n    'path:/tmp/xi-probe/target?lastModified=1795559010&narHash=sha256-%2B9wHtCEtxYBP2IX8WYGeQvAzC18NvtFa8Mfz/EtWefI%3D' (2026-11-24)\\u001b[0m\"}";

/// A genuine warning from the same stream, verbatim from Nix 2.34.7:
/// the author built from a dirty git tree and needs to know the build
/// does not match what is committed. Same `"level":1`, same painted
/// `warning:` prefix, and therefore the honest neighbour to test against.
#[rustfmt::skip]
const DIRTY_TREE_WARNING: &str = "@nix {\"action\":\"msg\",\"level\":1,\"msg\":\"\\u001b[35;1mwarning:\\u001b[0m Git tree '/tmp/xi-probe/target' is dirty\"}";

/// The same sentence arriving at `"level":0`, which is how nix spells an
/// error. Fabricated rather than captured: nix has no code path that
/// emits this one as an error, and the point of the scenario is that the
/// reader would refuse to suppress it even if it did.
#[rustfmt::skip]
const LOCK_WARNING_AS_ERROR: &str = "@nix {\"action\":\"msg\",\"level\":0,\"msg\":\"\\u001b[31;1merror:\\u001b[0m not writing modified lock file of flake 'path:/nix/store/deadbeef-mirror'\"}";

/// Read `lines` through the real reader with the real predicate, and
/// return what the operator would have seen on stderr.
///
/// Through `drain_filtered` rather than by calling the predicate alone,
/// because the predicate is handed the *rendered plain* text and not the
/// bytes on the wire. A test that only called the predicate would pass
/// with a predicate that can never fire in production, which is the exact
/// regression `xi-core`'s `show_message` documents as having nearly
/// shipped once.
fn operator_sees(lines: &[&str]) -> String {
  let sink = Sink::capture();
  let stream = format!("{}\n", lines.join("\n"));
  let _session = xi_core::nixlog::drain_filtered(
    BufReader::new(Cursor::new(stream)),
    &sink,
    should_filter_lock_warning,
  );
  sink.captured(Stream::Err)
}

#[test]
fn the_lock_warning_from_a_read_only_flake_never_reaches_the_operator() {
  let seen = operator_sees(&[LOCK_WARNING]);

  assert!(
    !seen.contains("not writing modified lock file"),
    "the warning the aggregate build cannot act on was shown: {seen:?}"
  );
}

#[test]
fn the_lock_diff_under_the_warning_goes_with_it_because_it_is_one_block() {
  let seen = operator_sees(&[LOCK_WARNING]);

  assert!(
    !seen.contains("Added input"),
    "the diff nix hangs under the warning survived on its own: {seen:?}"
  );
  assert!(
    seen.is_empty(),
    "nothing else was in the stream, so nothing should have been written: \
     {seen:?}"
  );
}

#[test]
fn a_genuine_warning_standing_beside_it_still_reaches_the_operator() {
  let seen = operator_sees(&[LOCK_WARNING, DIRTY_TREE_WARNING]);

  assert!(
    seen.contains("Git tree '/tmp/xi-probe/target' is dirty"),
    "a warning the author needs was filtered with the one they do not: \
     {seen:?}"
  );
  assert!(
    !seen.contains("not writing modified lock file"),
    "the lock warning rode in beside the dirty-tree one: {seen:?}"
  );
}

#[test]
fn the_predicate_matches_the_plain_rendering_and_not_the_painted_bytes() {
  // What nix actually put in `msg`: the sentence with its SGR intact.
  // The predicate is called with `rendered_plain()`, so this is the
  // string it must NOT be written against - recorded as a scenario
  // because matching it instead would still look correct in review.
  let painted =
    "\u{1b}[35;1mwarning:\u{1b}[0m not writing modified lock file of flake 'x'";

  assert!(
    !should_filter_lock_warning(painted),
    "the predicate matched the wire bytes, which is the half of this that the \
     reader already strips"
  );
  assert!(
    should_filter_lock_warning(
      "warning: not writing modified lock file of flake 'x'"
    ),
    "the predicate did not match the text the operator reads"
  );
}

#[test]
fn nixs_other_lock_file_sentences_are_not_claimed_by_this_predicate() {
  // The other two things nix says about a lock file, as its own help
  // text and messages spell them. Both are about the author's own flake
  // and both are facts they can act on.
  for sentence in [
    "warning: creating lock file '/home/me/project/flake.lock'",
    "warning: updating lock file '/home/me/project/flake.lock'",
    "error: flake.lock is out of sync with flake.nix inputs",
  ] {
    assert!(
      !should_filter_lock_warning(sentence),
      "a lock message an author must read was claimed: {sentence:?}"
    );
  }
}

#[test]
fn the_two_nix_flake_check_noise_lines_are_not_claimed_by_this_predicate() {
  // The scope is the point. This predicate is reached from the aggregate
  // build and `should_filter_check_line` from `nix flake check`; neither
  // is the other widened, and this is the half of that which is
  // observable from outside the crate.
  for sentence in [
    "warning: The check omitted these incompatible systems: aarch64-darwin",
    "Use '--all-systems' to check all.",
  ] {
    assert!(
      !should_filter_lock_warning(sentence),
      "the check filter's lines were claimed here too: {sentence:?}"
    );
  }
}

#[test]
fn an_error_carrying_the_same_sentence_is_shown_anyway() {
  let seen = operator_sees(&[LOCK_WARNING_AS_ERROR]);

  assert!(
    seen.contains("not writing modified lock file"),
    "an error matched the predicate and was swallowed, which is the one thing \
     the reader promises cannot happen: {seen:?}"
  );
}
