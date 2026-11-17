//! Resolving a derivation reference, or refusing to.
//!
//! Task 11.4 of `openspec/changes/xi-output-design-system/tasks.md`,
//! bead `xi-l5pq.12.4`. The requirement is in the `xi-output-debug`
//! delta:
//!
//! > A short reference that could match more than one derivation MUST
//! > be refused rather than resolved.
//!
//! Test names are the scenario sentences, verbatim.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::num::NonZeroUsize;

use xi_debug::{Catalogue, Cursor, DebugConfig, Fidelity, Session, Unresolved};
use xi_view::{Failure, Layer, Outcome, PathRef};

/// Three store hashes, in nix's base32 alphabet, which omits `e`, `o`,
/// `u` and `t`.
///
/// The first two share every character but the last, so any prefix of
/// them is ambiguous; the third differs at the first character, so a
/// one-character prefix already picks it out. That is what makes the
/// minimum-length rule visible: the third is uniquely identified by
/// four characters and is refused anyway.
const HASH_A: &str = "1a2b3c4d5f6g7h8i9j0k1l2m3n4p5q6r";
const HASH_B: &str = "1a2b3c4d5f6g7h8i9j0k1l2m3n4p5q6s";
const HASH_C: &str = "9z8y7x6w5v4s3r2q1p0n9m8l7k6j5h4g";

fn store_path(hash: &str, name: &str) -> PathRef {
  assert_eq!(hash.len(), 32, "a store hash is 32 characters");
  PathRef::store(format!("/nix/store/{hash}-{name}"))
}

fn catalogue() -> Catalogue {
  Catalogue::of(vec![
    store_path(HASH_A, "hello-2.12.drv"),
    store_path(HASH_B, "world-1.0.drv"),
    store_path(HASH_C, "goodbye-3.1.drv"),
  ])
}

const fn minimum(n: usize) -> NonZeroUsize {
  match NonZeroUsize::new(n) {
    Some(value) => value,
    None => NonZeroUsize::MIN,
  }
}

fn session() -> Session {
  Session::over(
    Cursor::on(store_path(HASH_A, "hello-2.12.drv")),
    Failure::rejected(Layer::Build, "builder for hello-2.12 exited 1"),
    vec!["error: nope".to_owned()],
    Fidelity::Gone,
    DebugConfig::default(),
  )
  .over_catalogue(catalogue())
}

// ---------------------------------------------------------------------
// The fixture carries the property the rule is about
// ---------------------------------------------------------------------

#[test]
fn the_fixture_holds_one_colliding_pair_and_one_singleton() {
  assert_eq!(HASH_A.len(), 32);
  assert_eq!(HASH_B.len(), 32);
  assert_eq!(HASH_C.len(), 32);
  assert_ne!(HASH_A, HASH_B);
  assert_eq!(&HASH_A[..31], &HASH_B[..31], "the pair collides everywhere");
  assert_ne!(&HASH_A[..1], &HASH_C[..1], "the singleton stands alone");
  for hash in [HASH_A, HASH_B, HASH_C] {
    for c in hash.chars() {
      assert!(
        "0123456789abcdfghijklmnpqrsvwxyz".contains(c),
        "{c} is not in nix's base32 alphabet"
      );
    }
  }
}

// ---------------------------------------------------------------------
// Requirement: resolved unambiguously or refused
// ---------------------------------------------------------------------

#[test]
fn a_too_short_reference_is_refused() {
  // GIVEN a store-hash prefix shorter than the configured minimum, and
  // one that identifies a derivation uniquely: `9z8y` matches the
  // third entry and nothing else.
  let catalogue = catalogue();
  let unique = &HASH_C[..4];
  assert_eq!(
    catalogue.resolve(unique, minimum(4)),
    Ok(store_path(HASH_C, "goodbye-3.1.drv")),
    "the fixture's short prefix must be unique, or this proves nothing"
  );

  // WHEN it is used as a reference against the configured minimum
  let refused = catalogue
    .resolve(unique, minimum(8))
    .expect_err("four characters is below eight");

  // THEN it is refused rather than resolved, so a collision can never
  // be silent. Refused even here, where it would have resolved: the
  // length is checked before the match, because resolving it teaches
  // the operator that four characters are enough in a session where
  // they happened to be.
  assert_eq!(refused, Unresolved::TooShort {
    given:   4,
    minimum: 8,
  });
  assert!(refused.describe().contains("minimum of 8"), "{refused}");
  assert_eq!(refused.note().outcome, Outcome::Fail);
}

#[test]
fn a_prefix_at_the_minimum_resolves() {
  // The positive control for the test above. A resolver that refused
  // every prefix would satisfy it, and would make the whole feature
  // unreachable.
  let catalogue = catalogue();
  assert_eq!(
    catalogue.resolve(&HASH_C[..8], minimum(8)),
    Ok(store_path(HASH_C, "goodbye-3.1.drv"))
  );
  assert_eq!(
    catalogue.resolve(HASH_C, minimum(8)),
    Ok(store_path(HASH_C, "goodbye-3.1.drv"))
  );
}

#[test]
fn an_ambiguous_prefix_is_refused_and_says_what_it_hit() {
  // A prefix long enough to pass the minimum and still ambiguous. The
  // minimum is not what prevents a collision; this is.
  let refused = catalogue()
    .resolve(&HASH_A[..8], minimum(8))
    .expect_err("the pair collides");

  let Unresolved::Ambiguous { matches } = refused else {
    panic!("expected an ambiguous refusal, got {refused:?}");
  };
  assert_eq!(matches.len(), 2);
  assert!(matches.contains(&store_path(HASH_A, "hello-2.12.drv")));
  assert!(matches.contains(&store_path(HASH_B, "world-1.0.drv")));

  // AND nothing was chosen. The list is what the prefix hit, so the
  // operator can lengthen it; the point is that this crate did not
  // pick one of them.
  assert!(
    matches.len() > 1,
    "a refusal that named one would be a choice"
  );

  // AND one character more resolves, which is the control: the refusal
  // is about this prefix rather than about this catalogue.
  assert_eq!(
    catalogue().resolve(HASH_A, minimum(8)),
    Ok(store_path(HASH_A, "hello-2.12.drv"))
  );
}

#[test]
fn the_full_path_always_works() {
  // GIVEN a complete store path
  let complete = store_path(HASH_A, "hello-2.12.drv");

  // WHEN it is used as a reference
  // THEN it resolves, as the one form that is always unambiguous. The
  // minimum does not apply to it, because the minimum is a rule about
  // guesses and a complete path is not one.
  assert_eq!(
    catalogue().resolve(complete.path(), minimum(32)),
    Ok(complete.clone())
  );

  // AND it resolves without the catalogue, which is what "always"
  // means: a complete path resolves in a session that has never heard
  // of the derivation.
  assert_eq!(
    Catalogue::of(Vec::new()).resolve(complete.path(), minimum(32)),
    Ok(complete.clone())
  );

  // AND a prefix of the same derivation is still subject to both
  // rules, which is the control: the exemption is for the complete
  // form and not for the derivation.
  assert!(catalogue().resolve(&HASH_A[..8], minimum(8)).is_err());
}

#[test]
fn a_relocated_store_still_resolves_a_complete_path() {
  // The store directory is read rather than hardcoded. `NIX_STORE_DIR`
  // can move the store, and a hardcoded `/nix/store` would refuse the
  // one form the requirement says must always work.
  let moved = "/data/nix/store";
  let complete = format!("{moved}/{HASH_A}-hello-2.12.drv");
  let catalogue = Catalogue::in_store(moved, Vec::new());

  assert_eq!(catalogue.store(), moved);
  assert_eq!(
    catalogue.resolve(&complete, minimum(8)),
    Ok(PathRef::store(complete.clone()))
  );

  // AND the control: the same path is not a reference in a session
  // whose store is somewhere else, rather than being silently read as
  // a hash prefix.
  let elsewhere = Catalogue::of(Vec::new())
    .resolve(&complete, minimum(8))
    .expect_err("a path from another store is not a reference here");
  assert!(matches!(elsewhere, Unresolved::NotAReference { .. }));
}

#[test]
fn a_malformed_store_path_is_not_a_reference() {
  let catalogue = catalogue();
  let cases = [
    // A file inside a store object is a file, not a derivation.
    format!("/nix/store/{HASH_A}-hello/bin/hello"),
    // A hash shorter than a store hash.
    "/nix/store/abc-hello".to_owned(),
    // A hash with a character nix's base32 does not use.
    format!("/nix/store/e{}-hello", &HASH_A[1..]),
    // A hash and no name.
    format!("/nix/store/{HASH_A}-"),
    // The store directory and nothing in it.
    "/nix/store".to_owned(),
    // Not base32 at all.
    "hello-2.12".to_owned(),
    // Nothing.
    String::new(),
  ];
  for case in cases {
    let refused = catalogue
      .resolve(&case, minimum(8))
      .expect_err("a malformed reference must be refused");
    assert!(
      matches!(refused, Unresolved::NotAReference { .. }),
      "`{case}` was refused for the wrong reason: {refused:?}"
    );
    assert!(refused.describe().contains("not a reference"), "{refused}");
  }

  // The control, because every assertion above is a refusal and a
  // resolver that refused everything would satisfy all of them.
  assert!(catalogue.resolve(HASH_A, minimum(8)).is_ok());
  assert!(
    catalogue
      .resolve(store_path(HASH_A, "hello-2.12.drv").path(), minimum(8))
      .is_ok()
  );
}

#[test]
fn a_refused_reference_leaves_the_cursor_where_it_was() {
  // The consequence that makes the refusal worth having: a session
  // that refused a prefix and moved anyway would be standing somewhere
  // nobody chose.
  let mut prompt = session().enter().into_prompt();
  let before = prompt.cursor().clone();

  for bad in [&HASH_C[..4], &HASH_A[..8], "nothinghere"] {
    let refused = prompt
      .continue_to_reference(bad)
      .expect_err("the reference is refused");
    assert_eq!(
      prompt.cursor(),
      &before,
      "the cursor moved on `{bad}`: {refused}"
    );
  }

  // The control: a reference that resolves does move it.
  let realise = prompt
    .continue_to_reference(HASH_C)
    .expect("a complete hash resolves");
  assert_eq!(realise.derivation(), &store_path(HASH_C, "goodbye-3.1.drv"));
  assert_ne!(prompt.cursor(), &before);
}

#[test]
fn an_unknown_prefix_says_how_many_it_was_matched_against() {
  // "No such derivation" and "this session was never handed the graph"
  // are different answers, and an operator cannot tell them apart from
  // a bare refusal.
  let refused = catalogue()
    .resolve("5v4s3r2q", minimum(8))
    .expect_err("nothing starts with that");
  assert_eq!(refused, Unresolved::Unknown {
    prefix:  "5v4s3r2q".to_owned(),
    against: 3,
  });
  assert!(refused.describe().contains('3'), "{refused}");

  // The session that was not handed a catalogue says so by saying one.
  let bare = Session::over(
    Cursor::on(store_path(HASH_A, "hello-2.12.drv")),
    Failure::rejected(Layer::Build, "exit 1"),
    Vec::new(),
    Fidelity::Gone,
    DebugConfig::default(),
  );
  assert_eq!(bare.catalogue().entries().len(), 1);
  let refused = bare.resolve("5v4s3r2q").expect_err("nothing matches");
  assert_eq!(refused, Unresolved::Unknown {
    prefix:  "5v4s3r2q".to_owned(),
    against: 1,
  });
}
