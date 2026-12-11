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

// ---------------------------------------------------------------------
// Bead xi-xf9e: one grammar, and the three classes of input the two
// copies of it disagreed about
//
// `src/resolve.rs` held its own `NIX_BASE32`, `HASH_LEN`, `STORE_DIR`
// and its own spelling of the five rules, and now consumes
// `nix_facts::StorePath`. The bead and the audit that filed it both
// said the collapse was a drift hazard rather than a bug, because no
// input could be found that the two disagreed about. MEASURED FALSE: a
// 168-row differential probe over eight spellings of the store
// directory crossed with twenty-one references found 24 disagreements.
// Every scenario below is one of those rows, and each was RED on the
// committed code before the collapse.
//
// The probe found nothing wrong under `/nix/store` or `/data/nix/store`
// - the two spellings every pre-existing scenario in this file uses -
// which is why reading both implementations did not find it either. The
// disagreements are all in how the two read the store DIRECTORY, and
// the three classes are: a trailing separator, a relative name, and the
// empty string.
// ---------------------------------------------------------------------

#[test]
fn a_store_directory_spelled_with_a_trailing_separator_resolves_its_paths() {
  // GIVEN a store directory spelled with a trailing separator, which is
  // the ordinary shape of an environment variable rather than an
  // exotic input
  let catalogue = Catalogue::in_store("/data/nix/store/", Vec::new());

  // THEN it is the same directory, because one directory spelled any
  // number of ways is one store. Normalised once, where the value
  // enters, so that the dispatch in `resolve` and the grammar in
  // `parse_in` read the same thing.
  //
  // A TRIM AND NOT A SINGLE STRIP, which the doubled spelling is here
  // to pin. MEASURED: with a single `strip_suffix`, `//` leaves one
  // separator behind and this accessor reports it. That survives at
  // two separators, because `parse_in` trims its own argument again
  // and the dispatch still matches; it stops surviving at three, where
  // the dispatch no longer recognises the canonical path and the
  // reference is read as a hash prefix instead. Rather than write a
  // three-separator scenario nobody will ever type, the property is
  // asserted where it is stated.
  assert_eq!(catalogue.store(), "/data/nix/store");
  assert_eq!(
    Catalogue::in_store("/data/nix/store//", Vec::new()).store(),
    "/data/nix/store"
  );

  // AND the canonical spelling of a complete path in it resolves. This
  // is the row that makes the bead a bug fix: MEASURED on the
  // committed code, this reference was REFUSED, with `it starts with
  // the store directory but names nothing in it`, because the store's
  // trailing separator was stripped and then a second one was looked
  // for. Nix prints this spelling, so a store directory with a
  // trailing separator refused every complete path an operator could
  // paste.
  let complete = format!("/data/nix/store/{HASH_A}-hello-2.12.drv");
  assert_eq!(
    catalogue.resolve(&complete, minimum(8)),
    Ok(PathRef::store(complete.clone()))
  );

  // AND the reference comes back as it was typed. The grammar hands
  // back the path as a VALUE and this crate passes it on; it is not
  // re-spelled, so a `PathRef` cannot name something the operator did
  // not.
  assert_eq!(
    catalogue
      .resolve(&complete, minimum(8))
      .expect("it resolved above")
      .path(),
    complete
  );
}

#[test]
fn a_doubled_separator_is_not_a_second_spelling_of_a_complete_path() {
  // The inverse of the row above, and the reason the fix is not "strip
  // one separator here too". MEASURED on the committed code: with the
  // store spelled `/data/nix/store/`, the DOUBLED spelling was
  // ACCEPTED while the canonical one was refused. The rule was exactly
  // inverted.
  //
  // A doubled separator names the same store object by a second name,
  // which `nix_facts` refuses because the fact store would file a
  // second never-expiring key under it.
  let doubled = format!("/data/nix/store//{HASH_A}-hello-2.12.drv");
  for store in ["/data/nix/store", "/data/nix/store/"] {
    let refused = Catalogue::in_store(store, Vec::new())
      .resolve(&doubled, minimum(8))
      .expect_err("a doubled separator is not a store path");
    assert!(
      matches!(refused, Unresolved::NotAReference { .. }),
      "store {store:?}: {refused:?}"
    );
    assert!(
      refused.describe().contains("inside a store path"),
      "store {store:?}: {refused}"
    );
  }

  // The control, because both assertions above are refusals: the same
  // store, spelled either way, resolves the single-separator form.
  for store in ["/data/nix/store", "/data/nix/store/"] {
    let complete = format!("/data/nix/store/{HASH_A}-hello-2.12.drv");
    assert!(
      Catalogue::in_store(store, Vec::new())
        .resolve(&complete, minimum(8))
        .is_ok(),
      "store {store:?} refused the canonical spelling"
    );
  }
}

#[test]
fn a_relative_store_directory_is_refused_rather_than_guessed_at() {
  // GIVEN a relative store directory. `NIX_STORE_DIR` can hold one -
  // `crates/xi-timings/src/home.rs:64` records `nix/store` as a value
  // it has had to handle - and this is a behaviour CHANGE rather than
  // a pure win, so it is written down.
  //
  // MEASURED on the committed code: `nix/store/<hash>-hello` under a
  // store of `nix/store` RESOLVED, and handed back a `PathRef`
  // naming a different file per working directory xi was invoked in.
  let catalogue = Catalogue::in_store("nix/store", Vec::new());
  let refused = catalogue
    .resolve(&format!("nix/store/{HASH_A}-hello-2.12.drv"), minimum(8))
    .expect_err("a relative store directory cannot name a path");

  // THEN it is refused, and the refusal names the directory rather
  // than the rule, because the directory is the thing the operator can
  // change.
  assert!(
    matches!(refused, Unresolved::NotAReference { .. }),
    "{refused:?}"
  );
  assert!(refused.describe().contains("is not absolute"), "{refused}");
  assert!(refused.describe().contains("nix/store"), "{refused}");

  // AND the control, which is what makes this a statement about the
  // DIRECTORY and not about relative text: the same catalogue still
  // reads a hash prefix, so an operator under a misconfigured store
  // has not lost the other form of reference.
  let catalogue = Catalogue::in_store("nix/store", vec![store_path(
    HASH_C,
    "goodbye-3.1.drv",
  )]);
  assert_eq!(
    catalogue.resolve(&HASH_C[..8], minimum(8)),
    Err(Unresolved::Unknown {
      prefix:  HASH_C[..8].to_owned(),
      against: 1,
    }),
    "a prefix is still read as a prefix"
  );
}

#[test]
fn an_empty_store_directory_resolves_nothing() {
  // The third class. MEASURED on the committed code: with the store
  // directory empty, `/<hash>-hello` RESOLVED, because every string
  // starts with the empty string and so `strip_prefix` succeeded on
  // any absolute path. A catalogue over no store directory at all
  // claimed every absolute path as a store path.
  let complete = format!("/{HASH_A}-hello-2.12.drv");
  for nowhere in [Catalogue::in_store("", Vec::new()), Catalogue::default()] {
    let refused = nowhere
      .resolve(&complete, minimum(8))
      .expect_err("there is no store directory to be under");
    assert!(
      refused.describe().contains("is not absolute"),
      "{refused} (store {:?})",
      nowhere.store()
    );
  }

  // `Catalogue::default()` is in that list because it is a second way
  // in: it is derived, so it never passes through `in_store` and no
  // normalisation there can reach it. Its store is the empty string.
  assert_eq!(Catalogue::default().store(), "");
}

#[test]
fn the_root_is_a_store_directory_and_not_the_empty_prefix() {
  // The two are one trim apart and must not be collapsed into each
  // other: `""` is the vacuous prefix that must resolve nothing, and
  // `/` is a real directory whose entries are the names directly under
  // it. `nix_facts::StorePath::parse_in` keeps them apart by checking
  // absoluteness before its own trim, and this crate's normalisation
  // has to agree with it or the two disagree about `/` instead.
  //
  // MEASURED on the committed code: with a store of `/`, this crate
  // refused `/<hash>-hello` and ACCEPTED `//<hash>-hello`, the same
  // inversion as the trailing-separator row.
  let root = Catalogue::in_store("/", Vec::new());
  assert_eq!(root.store(), "/");

  let complete = format!("/{HASH_A}-hello-2.12.drv");
  assert_eq!(
    root.resolve(&complete, minimum(8)),
    Ok(PathRef::store(complete.clone()))
  );

  // AND a name one level deeper is a file inside a store object, which
  // is the same rule the default store applies.
  let deeper = format!("/{HASH_A}-hello-2.12.drv/bin/hello");
  let refused = root
    .resolve(&deeper, minimum(8))
    .expect_err("that is a file inside a store object");
  assert!(
    matches!(refused, Unresolved::NotAReference { .. }),
    "{refused:?}"
  );

  // AND the contrast that gives this scenario its name: the empty
  // store refuses the very path the root resolves.
  assert!(
    Catalogue::in_store("", Vec::new())
      .resolve(&complete, minimum(8))
      .is_err()
  );
}

#[test]
fn a_prefix_does_not_resolve_to_an_entry_that_is_not_a_store_path() {
  // One rule, one answer, whichever side of the catalogue the path is
  // on. `resolve` refuses a REFERENCE that names a file inside a store
  // object - "resolving it to the object around it would be the
  // session answering a question nobody asked" - but the prefix match
  // read its ENTRIES with a bare thirty-two-character slice and asked
  // nothing else, so the same spelling was matched happily when it
  // arrived in the catalogue instead.
  //
  // MEASURED: on the committed code this prefix resolved to the file,
  // and the session would have stepped onto a path it refuses to be
  // handed directly.
  let inside =
    PathRef::store(format!("/nix/store/{HASH_C}-goodbye-3.1.drv/bin/goodbye"));
  let refused = Catalogue::of(vec![inside])
    .resolve(&HASH_C[..8], minimum(8))
    .expect_err("a file inside a store object is not a derivation");
  assert_eq!(refused, Unresolved::Unknown {
    prefix:  HASH_C[..8].to_owned(),
    against: 1,
  });

  // AND the entry that pins WHICH half does the refusing. The one
  // above is also refused by a lenient reading that just takes the
  // last component and splits it on `-`, because `goodbye` carries no
  // hash. This one is not: its last component is a perfectly
  // well-formed `<hash>-<name>`, and only asking the grammar whether
  // the WHOLE path is a store path in this store refuses it. Without
  // that question a store object that happens to contain a store-path
  // -shaped name would answer a prefix on behalf of the object it is
  // inside.
  let nested =
    PathRef::store(format!("/nix/store/{HASH_A}-src/{HASH_C}-goodbye"));
  let refused = Catalogue::of(vec![nested])
    .resolve(&HASH_C[..8], minimum(8))
    .expect_err("a name inside a store object is not a store path");
  assert_eq!(refused, Unresolved::Unknown {
    prefix:  HASH_C[..8].to_owned(),
    against: 1,
  });

  // The control: the store object the file lives in is matched by the
  // same prefix, so this is a statement about the entry and not about
  // the prefix.
  let object = store_path(HASH_C, "goodbye-3.1.drv");
  assert_eq!(
    Catalogue::of(vec![object.clone()]).resolve(&HASH_C[..8], minimum(8)),
    Ok(object)
  );
}

#[test]
fn a_refusal_names_the_reference_once() {
  // `Unresolved::describe` already names the offending reference, and
  // the grammar's own sentence names the path too, so the refusal is
  // carried through by its REASON rather than whole. The expected text
  // is spelled here as a literal taken from `nix_facts`'s observed
  // output, not assembled the way `resolve.rs` assembles it.
  let refused = catalogue()
    .resolve("/nix/store/abc-hello", minimum(8))
    .expect_err("three characters is not a hash");
  let text = refused.describe();
  assert_eq!(
    text,
    "`/nix/store/abc-hello` is not a reference: its hash is not 32 characters \
     of Nix's base-32 alphabet"
  );
  assert_eq!(
    text.matches("/nix/store/abc-hello").count(),
    1,
    "the reference is named twice: {text}"
  );
}

#[test]
fn the_prefix_alphabet_is_the_grammars_alphabet() {
  // The one piece of vocabulary the two halves still share. A hash
  // PREFIX is something an operator typed, so this crate owns the rule
  // about it, but it has to use the same alphabet that
  // `nix_facts::StorePath` checks a complete hash against - and that
  // crate's copy is private, so the only honest way to hold the two
  // together is to ask the grammar what it accepts rather than to
  // compare two literals.
  //
  // This is what makes the remaining duplication a guarded invariant:
  // change either alphabet and this goes red. Bead `xi-xf9e` escalates
  // the accessor that would remove the duplication outright.
  let store = "/nix/store";
  let mut accepted = 0_usize;
  let candidates = (0x20_u8..0x7F)
    .map(char::from)
    .chain(['\u{e9}', '\u{3b1}', '\u{2022}']);
  for candidate in candidates {
    let hash: String = core::iter::repeat_n(candidate, 32).collect();

    // This crate's answer: a reference it reads as a hash prefix at
    // all is one it did not refuse outright.
    let typed = catalogue().resolve(&hash, minimum(8));
    let read_as_a_prefix =
      !matches!(typed, Err(Unresolved::NotAReference { .. }));

    // The grammar's answer, on a complete path whose hash is the same
    // thirty-two characters.
    let path = format!("{store}/{hash}-hello");
    let is_a_hash = nix_facts::StorePath::parse_in(store, &path).is_ok();

    assert_eq!(
      read_as_a_prefix, is_a_hash,
      "{candidate:?}: this crate says {read_as_a_prefix}, the grammar says \
       {is_a_hash}"
    );
    if is_a_hash {
      accepted += 1;
    }
  }

  // The control, and it is the whole reason this is not vacuous: two
  // implementations that refused every character would agree on every
  // assertion above. Nix's base-32 alphabet has thirty-two characters.
  assert_eq!(accepted, 32, "the two agreed only on refusals");
}
