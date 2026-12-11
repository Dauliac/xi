//! Task 3.1: `type` is interpreted within its action's numbering space.
//!
//! "The two numbering spaces are the single most likely source of a
//! silent bug: `type=105` is a build start on `start` and a progress
//! result on `result`."
//!
//! The defence is not a comment and not a review habit. [`ActivityKind`]
//! and [`ResultKind`] are two types, each with exactly one constructor
//! and each constructor named for the action whose space it reads. These
//! fixtures measure what that buys, on the real corpus.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use std::collections::BTreeMap;

use xi_nixlog::{ActivityKind, Discriminant, Event, ResultKind, ResultPayload};

/// Scenario: the same integer means two different things.
///
/// `b08-check-phase` is the capture the specification names. In it,
/// `type=105` arrives once as a build start and ten times as a progress
/// report, and nothing is counted as both.
#[test]
fn the_same_integer_means_two_different_things() {
  // GIVEN the corpus capture `b08-check-phase/internal.jsonl`
  let session = support::session("b08-check-phase");

  // WHEN every event is parsed
  let builds = session.count_of(Discriminant::Start(ActivityKind::Build));
  let progress = session.count_of(Discriminant::Result(ResultKind::Progress));

  // THEN the one build start and the ten progress reports are separate
  // populations, even though both are written `105`
  assert_eq!(ActivityKind::Build.start_type(), 105);
  assert_eq!(ResultKind::Progress.result_type(), 105);
  assert_eq!(builds, 1, "b08 builds one derivation");
  assert_eq!(progress, 10, "b08 reports progress ten times");

  // AND no event was classified as both, which here is a property of the
  // types: a `Discriminant::Start` and a `Discriminant::Result` are
  // different values however equal their type codes are.
  assert_ne!(
    Discriminant::Start(ActivityKind::Build),
    Discriminant::Result(ResultKind::Progress)
  );
  for (shape, count) in session.shapes() {
    assert!(*count > 0, "{} was counted zero times", shape.word());
  }
}

/// Scenario: across the whole corpus, one number, two populations.
///
/// The ratio is the reason this matters. A parser keyed on `type` alone
/// would read 1014 progress reports as build starts and claim a thousand
/// derivations were built by 44 invocations that built ten.
#[test]
fn the_corpus_writes_one_hundred_and_five_in_both_spaces() {
  // GIVEN every capture
  let mut starts = 0_usize;
  let mut results = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);
    starts += session.count_of(Discriminant::Start(ActivityKind::Build));
    results += session.count_of(Discriminant::Result(ResultKind::Progress));
  }

  // THEN `105` is a build start ten times and a progress report 1014
  // times
  assert_eq!(starts, 10, "the corpus builds ten derivations");
  assert_eq!(results, 1014, "the corpus reports progress 1014 times");
}

/// Scenario: every pair the corpus writes is decoded, in its own space.
///
/// A census, so that a nix release adding a type shows up here as an
/// `other(N)` rather than as silence.
#[test]
fn every_pair_in_the_corpus_decodes_within_its_own_space() {
  // GIVEN every capture
  let mut census: BTreeMap<String, usize> = BTreeMap::new();
  for capture in support::CAPTURES {
    for (shape, count) in support::session(capture).shapes() {
      *census.entry(shape.word()).or_insert(0) += count;
    }
  }

  // THEN the pairs are exactly these, and each word names its action
  // first so the two spaces can never be read as one
  let expected: BTreeMap<String, usize> = [
    ("msg", 3687_usize),
    ("stop", 172),
    ("start/unknown", 108),
    ("start/copy-path", 3),
    ("start/file-transfer", 1),
    ("start/realise", 15),
    ("start/copy-paths", 17),
    ("start/builds", 15),
    ("start/build", 10),
    ("start/query-path-info", 2),
    ("start/substitute", 1),
    ("result/build-log-line", 2049),
    ("result/set-phase", 5),
    ("result/progress", 1014),
    ("result/set-expected", 120),
  ]
  .into_iter()
  .map(|(word, count)| (word.to_owned(), count))
  .collect();
  assert_eq!(census, expected);

  // AND no pair was decoded into the other space's vocabulary
  for word in census.keys() {
    assert!(
      word == "msg" || word == "stop" || word.contains('/'),
      "{word} does not name its action"
    );
  }
}

/// Scenario: an aggregate is not a build.
///
/// A `start` with `type` in {102, 103, 104} and empty `text` is an
/// aggregate. It parents other activities and reports their totals; it
/// names no derivation. Treating one as a build would add three phantom
/// derivations to every invocation.
///
/// The corpus also shows the limit of the "empty text" heuristic: two of
/// its 47 aggregates DO carry text (`copying 1 paths`). That is why the
/// model keys on the kind and not on the emptiness, and why the
/// specification's scenario is asserted here as "every empty-text 102,
/// 103 or 104 is an aggregate" rather than as its converse.
#[test]
fn an_aggregate_start_is_never_a_derivation_build() {
  // GIVEN every capture
  let mut aggregates = 0_usize;
  let mut empty_text = 0_usize;
  for capture in support::CAPTURES {
    let session = support::session(capture);

    // WHEN the aggregates are found
    for node in session.graph().aggregates() {
      aggregates += 1;
      if node.start.text.is_empty() {
        empty_text += 1;
      }

      // THEN each is one of the three aggregate kinds
      assert!(
        matches!(
          node.kind(),
          ActivityKind::Realise
            | ActivityKind::CopyPaths
            | ActivityKind::Builds
        ),
        "{capture}: {:?} is not an aggregate kind",
        node.kind()
      );

      // AND is not a build, and has no build detail to read
      assert!(!node.kind().is_build());
      assert!(node.start.detail.as_build().is_none());
      assert_eq!(node.start.detail, xi_nixlog::ActivityDetail::Aggregate);
    }
  }

  // AND the corpus has 47 of them against its 10 builds, 45 with the
  // empty text the specification describes and two naming their work
  assert_eq!(aggregates, 47, "15 realise + 17 copy-paths + 15 builds");
  assert_eq!(empty_text, 45, "two copy-paths aggregates carry text");
}

/// Scenario: an aggregate's id may parent other activities.
///
/// The second half of the specification's scenario, and the reason an
/// aggregate exists at all.
#[test]
fn an_aggregates_id_may_parent_other_activities() {
  // GIVEN a capture whose transfer hangs beneath a copy
  let session = support::session("s02-substitute-remote");

  // WHEN the parents are followed
  let parented: usize = session
    .graph()
    .in_stream_order()
    .filter(|node| node.start.parent.is_some())
    .count();

  // THEN at least one activity names a parent, and every parent named is
  // an activity this stream already opened
  assert!(parented > 0, "the corpus has parented activities");
  for node in session.graph().in_stream_order() {
    if let Some(parent) = node.start.parent {
      assert!(
        session.graph().get(parent).is_some(),
        "an activity named a parent that never started: {parent}"
      );
    }
  }
}

/// Scenario: the payload of a `set-expected` reads the OTHER space.
///
/// `resSetExpected`'s `fields[0]` is an **activity** kind arriving inside
/// a **result**. It is the one place the two spaces meet in one value,
/// and it is decoded with `ActivityKind::from_start_type` because that is
/// the space it is written in.
#[test]
fn a_set_expected_payload_names_a_kind_from_the_start_space() {
  // WHEN the payload of its totals is read
  let mut seen = 0_usize;
  for event in events_of("s01-substitute-local") {
    if let Event::Result {
      payload: ResultPayload::SetExpected(expectation),
      ..
    } = event
    {
      seen += 1;
      // THEN `fields[0] == 100` decoded as the copy-path ACTIVITY kind,
      // not as the file-linked RESULT kind, which is also 100
      assert_eq!(expectation.about(), ActivityKind::CopyPath);
      assert_eq!(expectation.about().start_type(), 100);
      assert_eq!(ResultKind::FileLinked.result_type(), 100);
    }
  }
  assert!(seen > 0, "s01 reports at least one total");
}

/// Every event of one capture, in order.
fn events_of(capture: &str) -> Vec<Event> {
  let mut session = xi_nixlog::Session::new();
  let mut events = Vec::new();
  for line in support::read(capture, "internal.jsonl").split('\n') {
    if line.is_empty() {
      continue;
    }
    if let xi_nixlog::Line::Event(event) = session.observe_line(line) {
      events.push(event);
    }
  }
  events
}
