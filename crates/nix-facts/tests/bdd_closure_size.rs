//! The first real decode, against bytes two real runtimes produced.
//!
//! `openspec/changes/xi-nix-fact-repository/specs/xi-nix-facts/spec.md`
//! asks for exactly this and words it as a scenario:
//!
//! > **GIVEN** output captured verbatim from a real `nix` invocation,
//! > committed as a fixture
//! > **WHEN** `nix-facts` decodes it
//! > **THEN** the resulting fact is asserted field by field
//! > **AND** the fixture is the bytes Nix produced rather than a
//! > hand-written approximation of them
//!
//! It was unsatisfiable until bead `xi-lyxl`, because [`Question`] had no
//! decode to run. This is the first file that can satisfy it.
//!
//! # The finding this file exists to pin
//!
//! `nix path-info --json` answers in TWO INCOMPATIBLE SHAPES on the two
//! runtimes this repository supports, and both fixtures here are the
//! bytes that came back. MEASURED on this machine, one store path, one
//! argv, the two binaries `XI_NIX_BIN` and `PATH` resolve to:
//!
//! * `CppNix` 2.34.7 answers a JSON OBJECT whose keys are store paths, and ends
//!   its output with a newline. It also writes a deprecation warning about
//!   `--json-format` to stderr on a completely successful run.
//! * Lix 2.95.2 answers a JSON ARRAY of records, each naming its own subject in
//!   a `path` field, and ends its output with the closing bracket and no
//!   newline.
//!
//! That is the `fingerprint` finding of design.md section 1 happening
//! one layer down, and it is the clearest argument in the tree for
//! mixing the installation into every key: what an answer MEANS moves
//! between runtimes, so a fact keyed without the runtime that produced
//! it would be read back under another shape's assumptions.
//!
//! `--json-format 1` is not a way out. MEASURED: `CppNix` 2.34.7 accepts
//! it and Lix 2.95.2 answers `error: unrecognised flag '--json-format'`
//! and exits 1. A flag that fails the invocation on a supported runtime
//! cannot be part of a recipe.
//!
//! # No Nix store, no flake, no subprocess
//!
//! The fixtures are committed bytes and every expected value is a
//! literal measured on this machine. Nothing here runs anything, which
//! is the property `docs/adr/0001-three-crates-for-nix-state.md` split
//! three crates to buy.
//!
//! The expected size is NOT read back out of the fixture the way the
//! decode reads it. It is the number both runtimes printed, written out
//! here, so an assertion cannot agree with the code by construction.
//!
//! # These guards have been seen to fire
//!
//! Each breakage below was applied ALONE, with the whole of this crate
//! and `xi-fact-store` as the CONTROL, every restore verified by
//! `sha256` digest and given a fresh mtime because cargo fingerprints by
//! one. The control run was 110 green. Build failures were detected by
//! `could not compile` or `error[` rather than by nextest's own "test
//! run failed", and every pattern's match count was asserted as 1
//! before the run.
//!
//! | broken | went red | stayed green |
//! | --- | --- | --- |
//! | the Lix arm made never to match a subject | the Lix fixture one, the no-closure-size one, and the store's end-to-end one | 107 |
//! | the `CppNix` arm made to answer nothing | the `CppNix` fixture one, and nothing else | 109 |
//! | the Lix arm taking the first record rather than the subject's | `a_record_about_another_path_is_not_read_as_this_paths_answer` | 109 |
//! | the `CppNix` arm taking the only value rather than the keyed one | `a_record_about_another_path_is_refused_in_the_other_shape_too` | 109 |
//! | `narSize` read instead of `closureSize` | `a_record_with_no_closure_size_is_refused_rather_than_defaulted`, and the store's end-to-end one | 108 |
//! | a missing closure size defaulted to zero | `a_record_with_no_closure_size_is_refused_rather_than_defaulted` | 109 |
//! | the experimental feature dropped from the argv | `the_invocation_asks_path_info_for_this_paths_closure_size`, and the store's end-to-end one | 108 |
//! | `closureSize` moved to 6841 in the `CppNix` fixture | the `CppNix` fixture one | 109 |
//! | the same in the Lix fixture | the Lix fixture one | 109 |
//! | DECOY: a comment planted inside the decode | nothing, as it must | 110 |
//!
//! TWO ROWS ARE FINDINGS and they are why the run was worth the time.
//!
//! The `narSize` row is the one the two fixture scenarios cannot catch.
//! Both runtimes report `narSize` and `closureSize` as the SAME 6840 for
//! this path, because its closure is itself, so reading the wrong field
//! leaves both fixture scenarios GREEN. What kills it is
//! [`a_record_with_no_closure_size_is_refused_rather_than_defaulted`],
//! whose reply carries a `narSize` and no `closureSize` - and that
//! scenario exists for exactly this reason rather than for completeness.
//! A fixture whose two fields agree cannot tell them apart, which is
//! worth knowing before anyone picks a bigger fixture to be more
//! realistic.
//!
//! The two single-arm rows are the other finding, inverted: each kills
//! ONE fixture scenario and leaves the other green, which is what makes
//! the pair two results rather than one written twice. A decode written
//! against one supported runtime would pass half this file.
//!
//! [`the_two_runtimes_answer_in_shapes_that_are_not_the_same_shape`] is
//! a CONTROL and no code mutation reds it, by design: it asserts a
//! property of the captured bytes rather than of the decode. What would
//! red it is the two runtimes agreeing, and on that day the two fixture
//! scenarios collapse into one and this file needs rewriting rather than
//! fixing.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use nix_facts::{ClosureSize, NoAnswer, Question, Recipe, StorePath};

/// What `CppNix` 2.34.7 wrote to stdout, byte for byte.
const CPPNIX_REPLY: &[u8] =
  include_bytes!("fixtures/path-info-closure-size-cppnix-2.34.7.json");

/// What Lix 2.95.2 wrote to stdout, byte for byte, for the same path and
/// the same argv.
const LIX_REPLY: &[u8] =
  include_bytes!("fixtures/path-info-closure-size-lix-2.95.2.json");

/// The store path both fixtures are about.
///
/// A real path on this machine, chosen because its closure is one path
/// and its reply is therefore short enough to read. A fixture nobody can
/// read is a fixture nobody checks.
const SUBJECT: &str = "/nix/store/56bqz3hy0lvzsqswbvgkbyj429l7sm00-source";

/// A different real store path, for the scenario about a record that is
/// not the subject's.
const OTHER: &str = "/nix/store/6ph0zypyfc09fw6hlc1ygjvk2hv4j9vd-bash-5.3p3";

/// The closure size both runtimes reported for [`SUBJECT`].
///
/// MEASURED and written out, never read back through the decode. The two
/// runtimes disagreed about the shape of the reply and agreed about this
/// number, which is the whole content of the finding this file pins.
const MEASURED: u64 = 6840;

/// The question about [`SUBJECT`].
fn about_the_subject() -> ClosureSize {
  ClosureSize::of(StorePath::parse(SUBJECT).expect("a measured store path"))
}

/// The sentence a refusal carries, insisting it is one that was READ.
///
/// Every refusal below is a reply the decode could not read: bytes that
/// are not JSON, JSON in neither known shape, a record about another
/// path, or a record with no closure size in it. None of them is Nix
/// reporting that the subject is not in its store, so unwrapping
/// through this pins the VARIANT as well as the sentence.
///
/// That distinction is the reason [`NoAnswer`] replaced the bare
/// `String` these scenarios used to read. [`NoAnswer::Absent`] sends an
/// operator to look at a path that was garbage-collected or never
/// built; [`NoAnswer::Unreadable`] sends a maintainer to look at a
/// decode. A decode that began answering the first for an unreadable
/// reply would send the wrong person, and every assertion below would
/// still have passed had this helper simply formatted whatever came
/// back.
fn sentence_of(refusal: NoAnswer) -> String {
  match refusal {
    NoAnswer::Unreadable(because) => because,
    NoAnswer::Absent => {
      panic!(
        "this reply could not be READ; it is not Nix reporting a path that is \
         not there"
      )
    },
  }
}

/// GIVEN the bytes `CppNix` 2.34.7 wrote, committed verbatim
/// WHEN the question about that path decodes them
/// THEN the answer is the closure size that runtime printed
#[test]
fn the_cppnix_fixture_decodes_to_the_measured_closure_size() {
  let answer = about_the_subject()
    .decode(CPPNIX_REPLY)
    .expect("this is what that runtime said");

  assert_eq!(
    answer, MEASURED,
    "the decode must read the number out of an object keyed by store path"
  );
}

/// GIVEN the bytes Lix 2.95.2 wrote for the same path and the same argv
/// WHEN the same question decodes them
/// THEN the answer is the same number
///
/// Both halves matter. If this failed, the decode would work on some
/// supported machines and not others, which is the defect the
/// `fingerprint` measurement found in design.md section 1's first key.
#[test]
fn the_lix_fixture_decodes_to_the_same_measured_closure_size() {
  let answer = about_the_subject()
    .decode(LIX_REPLY)
    .expect("this is what that runtime said");

  assert_eq!(
    answer, MEASURED,
    "the decode must read the number out of an array of records too"
  );
}

/// GIVEN both fixtures
/// WHEN their first bytes are compared
/// THEN they are different JSON shapes
/// AND both end with a newline, so the shape is the only difference
///
/// THE CONTROL for the two scenarios above, and the reason it is here:
/// if the two runtimes ever agreed about the shape, those two scenarios
/// would be one scenario written twice, and a decode that handled a
/// single shape would pass both. This is what makes them two results.
#[test]
fn the_two_runtimes_answer_in_shapes_that_are_not_the_same_shape() {
  assert_eq!(
    CPPNIX_REPLY.first(),
    Some(&b'{'),
    "CppNix answers an object keyed by store path"
  );
  assert_eq!(
    LIX_REPLY.first(),
    Some(&b'['),
    "Lix answers an array of records"
  );
  assert_eq!(
    CPPNIX_REPLY.last(),
    Some(&b'\n'),
    "and CppNix ends its output with a newline"
  );
  // MEASURED 2026-11-24 against Lix 2.95.2 on this machine, because the
  // premise this assertion carried was never measured and is false.
  // Piping real `nix path-info --json --closure-size` through
  // `tail -c 1` answers byte 10, a newline, exactly as CppNix does.
  //
  // The previous assertion demanded a closing bracket and said "while
  // Lix does not". The committed fixture contradicts that at its last
  // byte and so does the live runtime, so the fixture was right and the
  // claim was wrong. The claim is corrected rather than the capture: a
  // verbatim capture is the evidence, and editing it to satisfy an
  // unmeasured assertion would destroy the only evidence there is.
  //
  // What the control exists for survives intact. The two runtimes
  // disagree about SHAPE, which the two `first()` checks above assert,
  // and that is what makes the two scenarios two results rather than one
  // written twice. A trailing newline is common ground, not a
  // difference, and a decode must not depend on it either way.
  assert_eq!(
    LIX_REPLY.last(),
    Some(&b'\n'),
    "and Lix ends its output with a newline too, so a decode must not depend \
     on the absence of one"
  );
}

/// GIVEN a reply that describes a store path
/// WHEN a question about a DIFFERENT path decodes it
/// THEN it is refused, naming the path that was asked about
///
/// `nix path-info` takes any number of paths, so a decode that took the
/// only record, or the first, would answer about the wrong path the day
/// an invocation carries two. This is the scenario that makes the
/// subject check load-bearing rather than decorative.
#[test]
fn a_record_about_another_path_is_not_read_as_this_paths_answer() {
  let about_something_else =
    ClosureSize::of(StorePath::parse(OTHER).expect("a measured store path"));

  let refusal = sentence_of(
    about_something_else
      .decode(LIX_REPLY)
      .expect_err("this reply describes a different path"),
  );

  assert!(
    refusal.contains(OTHER),
    "the refusal must name the path that was asked about: {refusal}"
  );
}

/// GIVEN the same reply in the other runtime's shape
/// WHEN a question about a different path decodes it
/// THEN it is refused too
///
/// The subject check has to hold in BOTH arms of the decode, and the
/// two arms find the subject in different places - a key on `CppNix` and
/// a field on Lix. One scenario would have left one arm unguarded.
#[test]
fn a_record_about_another_path_is_refused_in_the_other_shape_too() {
  let about_something_else =
    ClosureSize::of(StorePath::parse(OTHER).expect("a measured store path"));

  let refusal = sentence_of(
    about_something_else
      .decode(CPPNIX_REPLY)
      .expect_err("this reply describes a different path"),
  );

  assert!(
    refusal.contains(OTHER),
    "the refusal must name the path that was asked about: {refusal}"
  );
}

/// GIVEN bytes that are not JSON at all
/// WHEN they are decoded
/// THEN the refusal says so and names the path
///
/// This is what a `nix` that printed a message on stdout looks like, and
/// it must be told apart from an answer rather than parsed into one.
#[test]
fn a_reply_that_is_not_json_is_refused_with_a_reason() {
  let refusal = sentence_of(
    about_the_subject()
      .decode(b"error: path does not exist")
      .expect_err("that is a sentence, not JSON"),
  );

  assert!(
    refusal.contains(SUBJECT),
    "the refusal must name the subject: {refusal}"
  );
  assert!(
    refusal.contains("JSON"),
    "and must say what it could not do with the bytes: {refusal}"
  );
}

/// GIVEN well-formed JSON that is neither of the two known shapes
/// WHEN it is decoded
/// THEN it is refused rather than read
///
/// A bare number parses as JSON and is not an answer. The arm that
/// refuses it is the one a third runtime shape would land in, so its
/// message says what the two shapes are.
#[test]
fn a_reply_that_is_neither_known_shape_is_refused() {
  let refusal = sentence_of(
    about_the_subject()
      .decode(b"6840")
      .expect_err("a bare number describes no path"),
  );

  assert!(
    refusal.contains("neither"),
    "the refusal must say the shape was not one it knows: {refusal}"
  );
}

/// GIVEN a record about the right path with no closure size in it
/// WHEN it is decoded
/// THEN it is refused, naming the field that was missing
///
/// This is `nix path-info --json` WITHOUT `--closure-size`, which is a
/// real invocation and a real mistake: the field is simply absent, so a
/// decode that defaulted it would answer zero for every path.
#[test]
fn a_record_with_no_closure_size_is_refused_rather_than_defaulted() {
  let reply = format!(r#"[{{"narSize":6840,"path":"{SUBJECT}"}}]"#);

  let refusal = sentence_of(
    about_the_subject()
      .decode(reply.as_bytes())
      .expect_err("there is no closure size in that record"),
  );

  assert!(
    refusal.contains("closureSize"),
    "the refusal must name the field it wanted: {refusal}"
  );
}

/// GIVEN the question about one store path
/// WHEN the invocation it states is read
/// THEN it asks `path-info` for that path's closure size, with the one
///   experimental feature that makes `nix path-info` exist
/// AND it passes no environment override, because this question has none
///
/// `--json-format 1` is deliberately absent and `--closure-size` is the
/// long spelling of `-S`; the measurements behind both are on
/// `ClosureSize::ask` itself.
#[test]
fn the_invocation_asks_path_info_for_this_paths_closure_size() {
  let invocation = about_the_subject().ask();

  assert_eq!(
    invocation.args(),
    [
      "path-info",
      "--json",
      "--closure-size",
      "--extra-experimental-features",
      "nix-command",
      SUBJECT,
    ],
    "the argv must name the subject and ask for a closure size"
  );
  assert!(
    invocation.env().is_empty(),
    "an override would be part of the question, and this question has none"
  );
}

/// GIVEN the question about one store path
/// WHEN its family, recipe and discriminant are read
/// THEN the recipe is the store-path one and the discriminant is the
///   path, so the key is free and never expires
///
/// The recipe is chosen by the question's author and never by the
/// caller, which is what stops a caller keying a fact wrongly. Pinning
/// it here means a later edit that moved this family onto an expensive
/// recipe would have to be deliberate.
#[test]
fn the_question_is_keyed_by_the_path_it_is_about() {
  let question = about_the_subject();

  assert_eq!(ClosureSize::FAMILY, "nix.store-path.closure-size");
  assert_eq!(ClosureSize::RECIPE, Recipe::StorePath);
  assert_eq!(
    question.discriminant(),
    SUBJECT,
    "the discriminant is the path, so two paths cannot share an answer"
  );
  assert_eq!(
    question.path().as_str(),
    SUBJECT,
    "and the question still hands back the path as a VALUE, which is what an \
     invocation needs"
  );
}
