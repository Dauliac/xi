//! A local cache and a remote cache do not emit the same events, and a
//! substitution is told from a local copy by its source store.
//!
//! Both requirements come out of the same pair of captures, and both are
//! about *not assuming*: not assuming a transfer accompanies every
//! substitution, and not assuming that events which look like a cache hit
//! are one.

#![allow(clippy::expect_used, clippy::panic, clippy::missing_panics_doc)]

#[path = "support/mod.rs"] mod support;

use xi_nixlog::{ActivityKind, Session, StoreRef};

/// Scenario: a `file://` substitution has no transfer activity.
///
/// A renderer that drew "downloading" for every substitution would draw
/// an empty channel here, or worse, wait for one that is never coming.
#[test]
fn a_file_substitution_has_no_transfer_activity() {
  // GIVEN a genuine substitution from a `file://` cache
  let session = support::session("s01-substitute-local");

  // WHEN activities are counted by kind
  let copies = session.graph().of_kind(ActivityKind::CopyPath).count();
  let transfers = session.graph().of_kind(ActivityKind::FileTransfer).count();

  // THEN there is one copy-path activity and zero file-transfer ones
  assert_eq!(copies, 1);
  assert_eq!(transfers, 0, "a file:// cache transfers nothing");
}

/// Scenario: an `https://` substitution has both.
#[test]
fn an_https_substitution_has_a_copy_and_a_transfer() {
  // GIVEN a substitution from `cache.nixos.org`
  let session = support::session("s02-substitute-remote");

  // WHEN activities are counted by kind
  let copies = session.graph().of_kind(ActivityKind::CopyPath).count();
  let transfer = session
    .graph()
    .of_kind(ActivityKind::FileTransfer)
    .next()
    .expect("an https substitution downloads something");

  // THEN there is one of each, and the transfer names the cache URL it
  // is fetching from
  assert_eq!(copies, 1);
  let uri = match &transfer.start.detail {
    xi_nixlog::ActivityDetail::FileTransfer { uri } => uri.clone(),
    other => panic!("a transfer must carry its uri, got {other:?}"),
  };
  assert!(
    uri.starts_with("https://cache.nixos.org/"),
    "unexpected transfer uri: {uri}"
  );
}

/// Scenario: the source store names the cache.
///
/// `fields[1]` of a copy-path activity is the store the path is coming
/// from. On a genuine substitution it names the cache.
#[test]
fn a_substitutions_source_store_names_the_cache() {
  // GIVEN a copy-path activity from each genuine substitution
  for (capture, expected) in [
    ("s01-substitute-local", "file://"),
    ("s02-substitute-remote", "https://cache.nixos.org"),
  ] {
    let session = support::session(capture);
    let copy = session
      .graph()
      .of_kind(ActivityKind::CopyPath)
      .next()
      .unwrap_or_else(|| panic!("{capture} copies one path"));

    // WHEN `fields[1]` is read
    let detail = copy.start.detail.as_copy().expect("copy detail");

    // THEN it names the cache, and the model classifies it as a source a
    // substitution can come from
    assert!(
      detail.source.as_str().starts_with(expected),
      "{capture}: unexpected source {:?}",
      detail.source
    );
    assert!(
      detail.source.is_substitution_source(),
      "{capture}: {:?} should read as a substitution source",
      detail.source
    );
  }
}

/// Scenario: a missing `--from` produces a local copy that looks like one.
///
/// `nix copy --to <store> <path>` where the path is already local emits
/// the same shapes as a cache hit. The only thing that differs is the
/// source store, so the only honest way to classify it is to read that
/// field.
#[test]
fn a_copy_out_of_the_local_daemon_is_not_a_substitution() {
  // GIVEN the events of a `nix copy --to <store>` with no `--from`
  let capture = concat!(
    r#"@nix {"action":"start","id":7,"level":0,"parent":0,"text":"","#,
    r#""type":103}"#,
    "\n",
    r#"@nix {"action":"start","fields":["/nix/store/x-thing","local://","#,
    r#""local?root=/tmp/dest"],"id":8,"level":4,"parent":7,"#,
    r#""text":"copying path","type":100}"#,
    "\n"
  );

  // WHEN the events are parsed
  let session = Session::read(capture);
  let copy = session
    .graph()
    .of_kind(ActivityKind::CopyPath)
    .next()
    .expect("one copy");
  let detail = copy.start.detail.as_copy().expect("copy detail");

  // THEN the source store is the local daemon, and the capture is a
  // local copy rather than a substitution
  assert_eq!(detail.source, StoreRef::LocalDaemon);
  assert!(!detail.source.is_substitution_source());

  // AND the shapes are otherwise indistinguishable from the real
  // substitution's, which is the whole reason the field must be read
  let real = support::session("s01-substitute-local");
  let real_copy = real
    .graph()
    .of_kind(ActivityKind::CopyPath)
    .next()
    .expect("one copy");
  assert_eq!(copy.kind(), real_copy.kind());
  assert_eq!(
    copy.start.detail.as_copy().map(|d| d.store_path.is_empty()),
    real_copy
      .start
      .detail
      .as_copy()
      .map(|d| d.store_path.is_empty())
  );
  assert!(
    real_copy
      .start
      .detail
      .as_copy()
      .expect("copy detail")
      .source
      .is_substitution_source(),
    "the real one is a substitution; only the source store says so"
  );
}

/// Scenario: every store spelling the corpus writes is classified.
#[test]
fn every_store_spelling_in_the_corpus_is_classified() {
  for capture in support::CAPTURES {
    let session = support::session(capture);
    for node in session.graph().in_stream_order() {
      if let Some(detail) = node.start.detail.as_copy() {
        assert!(
          !matches!(detail.source, StoreRef::Other(_)),
          "{capture}: unclassified source store {:?}",
          detail.source
        );
      }
    }
  }
}

/// Scenario: a store reference round-trips its spelling.
#[test]
fn a_store_reference_keeps_the_uri_it_was_given() {
  assert_eq!(StoreRef::parse(""), StoreRef::LocalDaemon);
  assert_eq!(StoreRef::parse("local://"), StoreRef::LocalDaemon);
  assert_eq!(StoreRef::parse("daemon"), StoreRef::LocalDaemon);
  assert_eq!(
    StoreRef::parse("file:///var/cache"),
    StoreRef::LocalFilesystem("file:///var/cache".to_owned())
  );
  assert_eq!(
    StoreRef::parse("https://cache.nixos.org"),
    StoreRef::BinaryCache("https://cache.nixos.org".to_owned())
  );
  assert_eq!(
    StoreRef::parse("https://cache.nixos.org").as_str(),
    "https://cache.nixos.org"
  );
  assert_eq!(StoreRef::LocalDaemon.as_str(), "local");
}
