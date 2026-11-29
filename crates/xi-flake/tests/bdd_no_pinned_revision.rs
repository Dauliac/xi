//! BDD: no revision of anything the build path fetches is pinned in
//! program source.
//!
//! Task 1.4 of `openspec/changes/xi-single-build-backend`, and the
//! second scenario of `[BB-002]`: "every answer is recorded where Nix
//! can report it, AND no revision is pinned in program source".
//!
//! # Why this is a source-level guard, unlike the others in this change
//!
//! Elsewhere in this change I deleted a source-grep guard because the
//! compiler already enforced the property. Here nothing does. Anyone
//! could add
//!
//! ```text
//! const SOME_FLAKE_REV: &str = "e65d15fd4ef46dbde90ac59be581b2a286c35d0f";
//! ```
//!
//! tomorrow and the whole workspace would compile, every test would
//! pass, and the build path would quietly carry a pin that `flake.lock`
//! cannot see, `nix flake metadata` cannot report and no update tooling
//! can refresh. That is not hypothetical: it is the literal state this
//! crate was in, as `DEVOUR_FLAKE_REV`, until commit 8805a0e.
//!
//! So the property is about what the source says, and a test about what
//! the source says is the honest encoding of it.
//!
//! # What makes the claim true rather than merely asserted
//!
//! The mirror declares exactly one input and that input has no url:
//! `inputs.flake = { }`. Measured with real Nix 2.34.7, asking
//! `nix flake metadata` about the mirror with its input supplied
//! reports a single entry:
//!
//! ```text
//! Inputs:
//! └───flake: path:/home/…/probe
//! ```
//!
//! That is the operator's own flake and nothing else. The build path
//! therefore adds no fetched dependency at all, which satisfies
//! `[BB-002]` in a stronger form than "accounted for": there is nothing
//! for Nix to be unable to account for.
//!
//! One behaviour worth knowing, recorded in
//! `measurement-offline-after-the-mirror.md`: on Nix 2.34.7 the same
//! command WITHOUT the override fails, because a url-less input cannot
//! be resolved on its own. That is not a gap, because the mirror is
//! never used standalone, but it does mean "run nix flake metadata on
//! the mirror" is not a diagnostic an operator can be told to run.

use std::{fs, path::PathBuf};

/// A git revision as nix spells one in a flake reference: forty
/// lowercase hex characters.
///
/// Matched by shape rather than by name. A guard looking for
/// `DEVOUR_FLAKE_REV` would pass the moment someone chose a different
/// constant name for the same mistake, which is the failure mode of
/// every grep-for-the-last-bug test.
fn looks_like_a_revision(token: &str) -> bool {
  token.len() == 40
    && token
      .chars()
      .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Every `.rs` file under this crate's `src`.
fn sources() -> Vec<(PathBuf, String)> {
  let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
  let mut found = Vec::new();
  let mut stack = vec![root];

  while let Some(dir) = stack.pop() {
    for entry in fs::read_dir(&dir).expect("src is readable").flatten() {
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        let text = fs::read_to_string(&path).expect("a source file reads");
        found.push((path, text));
      }
    }
  }

  assert!(!found.is_empty(), "no sources found; the walk is broken");
  found
}

/// Scenario: no string literal in this crate's source is a git
/// revision.
///
/// Scoped to string literals rather than to the whole text, because a
/// forty-hex token can legitimately appear in a doc comment quoting a
/// capture or a store path. What `[BB-002]` forbids is a revision the
/// program USES, and using one means it is a literal.
#[test]
fn no_source_literal_pins_a_git_revision() {
  let mut offenders = Vec::new();

  for (path, text) in sources() {
    for (n, line) in text.lines().enumerate() {
      // Doc comments and ordinary comments are prose about the code,
      // not the code. `lib.rs` carries one explaining what the deleted
      // constant used to be, and that sentence must stay legal.
      let trimmed = line.trim_start();
      if trimmed.starts_with("//") {
        continue;
      }

      for piece in line.split('"').skip(1).step_by(2) {
        if looks_like_a_revision(piece) {
          offenders.push(format!("{}:{}: {piece}", path.display(), n + 1));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a revision pinned in source is invisible to flake.lock, to `nix flake \
     metadata` and to every update tool. Put it in a flake input instead. \
     Found:\n{}",
    offenders.join("\n")
  );
}

/// Scenario: the guard can actually fail.
///
/// An emptiness assertion over a scan is worth nothing if the scan
/// never matches anything, and that is the most common way a test like
/// this rots. This pins the predicate against the exact revision this
/// crate used to carry.
#[test]
fn the_guard_recognises_the_revision_this_crate_used_to_pin() {
  assert!(
    looks_like_a_revision("e65d15fd4ef46dbde90ac59be581b2a286c35d0f"),
    "the predicate must match the real `DEVOUR_FLAKE_REV` value, or the \
     scenario above proves nothing"
  );

  // And does not fire on things that merely look long and hexish.
  assert!(!looks_like_a_revision("e65d15fd"), "too short");
  assert!(
    !looks_like_a_revision("E65D15FD4EF46DBDE90AC59BE581B2A286C35D0F"),
    "nix writes revisions lowercase; an uppercase token is something else"
  );
  assert!(
    !looks_like_a_revision("zzzz15fd4ef46dbde90ac59be581b2a286c35d0f"),
    "not hex"
  );
}
