//! The runner: spawn nix, drain its event stream once, and let every
//! consumer see what it needs from that single pass.
//!
//! The ordering rule that matters: the stream is read on this thread,
//! line by line, and handed to the sink *before* it is decoded. A
//! renderer must not wait on bookkeeping.

use std::{
  io::{BufRead as _, BufReader, Read},
  time::{Instant, SystemTime, UNIX_EPOCH},
};

use subprocess::{Exec, ExitStatus, Redirection};
use tracing::{debug, warn};

use crate::{
  BuildObserver,
  BuildRecord,
  Collector,
  Discard,
  DrvPath,
  Error,
  LineSink,
  NixStoreQuery,
  NomPipe,
  StorePath,
  StoreQuery,
  parse,
};

/// The arguments that turn a nix invocation into an observable one.
///
/// `--verbose` is not decoration: without it nix omits the build
/// activities this crate decodes.
const OBSERVE_ARGS: [&str; 3] = ["--log-format", "internal-json", "--verbose"];

/// What one observed invocation produced.
#[derive(Debug)]
pub struct Run {
  /// The reduced facts about the invocation.
  pub record: BuildRecord,
  /// nix's own exit status, never the renderer's. Callers that need
  /// to fail on a failed build check this (or
  /// [`BuildRecord::succeeded`], which mirrors it).
  pub status: ExitStatus,
}

/// Add the arguments that make a nix invocation observable.
///
/// Separate from [`run`] because not every observable invocation is
/// one we build the argv for: a remote build over ssh carries these
/// flags inside the command string sent to the other host, and
/// appending them locally would hand them to `ssh` instead.
pub fn observable(nix: Exec) -> Exec {
  nix.args(OBSERVE_ARGS)
}

/// Run `nix` with rendering through `nom`, exactly as xi always has.
///
/// This is the drop-in replacement for the hand-written
/// `nix ... | nom --json` pipelines: identical rendering, identical
/// exit-status semantics, plus a [`BuildRecord`].
///
/// # Errors
///
/// Returns [`Error::Spawn`] if `nom` or nix cannot be started, and
/// [`Error::Read`] if the event stream cannot be read. A failed
/// *build* is not an error: check [`Run::status`].
pub fn run_with_nom(nix: Exec) -> Result<Run, Error> {
  let mut sink = NomPipe::start()?;
  let query = NixStoreQuery::new();

  run(observable(nix), &mut sink, &mut [], &query)
}

/// Run `nix` without rendering, keeping only the record.
///
/// # Errors
///
/// As [`run_with_nom`], minus the `nom` spawn.
pub fn run_quiet(nix: Exec) -> Result<Run, Error> {
  let mut sink = Discard;
  let query = NixStoreQuery::new();

  run(observable(nix), &mut sink, &mut [], &query)
}

/// Run `nix`, fanning raw lines to `sink` and decoded events to
/// `observers`, then reduce the invocation to a record.
///
/// `nix` must already carry the observability flags: pass it through
/// [`observable`] unless they are set some other way.
///
/// `query` answers the two questions the stream cannot: which outputs
/// each built derivation declares, and which of those now exist. If
/// those queries fail the record simply carries no `realised` paths,
/// because bookkeeping must not fail a build that worked. For an
/// invocation whose outputs land in another store, pass
/// [`crate::NoQuery`].
///
/// # Errors
///
/// Returns [`Error::Spawn`] if nix cannot be started,
/// [`Error::NoOutput`] if its stdout pipe is missing, and
/// [`Error::Read`] if the stream cannot be read. A non-zero nix exit
/// is reported through [`Run::status`], not as an error.
pub fn run(
  nix: Exec,
  sink: &mut dyn LineSink,
  observers: &mut [&mut dyn BuildObserver],
  query: &dyn StoreQuery,
) -> Result<Run, Error> {
  let started_unix = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_or(0, |since| since.as_secs());
  let clock = Instant::now();

  let cmd = nix
    // nix logs progress to stderr, so the events are there too.
    .stderr(Redirection::Merge)
    .stdout(Redirection::Pipe);
  debug!(?cmd, "observing a nix invocation");

  let mut child = cmd.start()?;
  let stdout = child.stdout.take().ok_or(Error::NoOutput)?;

  let mut collector = Collector::new();
  drain(stdout, sink, observers, &mut collector)?;

  if let Err(err) = sink.finish() {
    warn!("[build-log] renderer teardown failed: {err}");
  }

  let status = child.wait()?;
  let built = collector.take();
  let realised = settle(&built, query);

  debug!(
    built = built.len(),
    realised = realised.len(),
    succeeded = status.success(),
    "nix invocation observed"
  );

  Ok(Run {
    record: BuildRecord {
      started_unix,
      duration_ms: u64::try_from(clock.elapsed().as_millis())
        .unwrap_or(u64::MAX),
      // `None` for a signalled child, which is exactly the case a
      // caller must not read as "exit code 0".
      exit_code: status.code(),
      succeeded: status.success(),
      built,
      realised,
    },
    status,
  })
}

/// Read every line once, feeding the sink first and the decoders
/// second.
///
/// Lines are read as bytes, not as `String`s: a merged build log
/// carries whatever the builder printed, and a compiler emitting
/// non-UTF-8 output must not end the stream. The decoder sees a lossy
/// view, which is safe because the structured lines are ASCII.
fn drain(
  stdout: impl Read,
  sink: &mut dyn LineSink,
  observers: &mut [&mut dyn BuildObserver],
  collector: &mut Collector,
) -> Result<(), Error> {
  let mut reader = BufReader::new(stdout);
  let mut line = Vec::new();

  loop {
    line.clear();
    let read = reader.read_until(b'\n', &mut line).map_err(Error::Read)?;
    if read == 0 {
      return Ok(());
    }

    while matches!(line.last(), Some(&b'\n' | &b'\r')) {
      line.pop();
    }

    if let Err(err) = sink.write_line(&line) {
      // The build is still going; losing the display is not a reason
      // to abandon it. Warn once per line at most, and keep draining
      // so nix never blocks on a full pipe.
      warn!("[build-log] renderer write failed: {err}");
    }

    let Some(event) = parse::decode_line(&String::from_utf8_lossy(&line))
    else {
      continue;
    };

    collector.observe(&event);
    for observer in observers.iter_mut() {
      observer.observe(&event);
    }
  }
}

/// Turn the derivations that built into the paths that now exist.
///
/// A query failure yields an empty answer rather than an error: the
/// build already happened, and failing it over bookkeeping would be
/// the wrong trade. The same is true of a build whose outputs are in
/// another store (see [`crate::NoQuery`]).
fn settle(built: &[DrvPath], query: &dyn StoreQuery) -> Vec<StorePath> {
  if built.is_empty() {
    return Vec::new();
  }

  let declared = match query.outputs_of(built) {
    Ok(declared) => declared,
    Err(err) => {
      warn!("[build-log] could not resolve built outputs: {err}");
      return Vec::new();
    },
  };

  match query.valid(&declared) {
    Ok(valid) => valid,
    Err(err) => {
      warn!("[build-log] could not check output validity: {err}");
      Vec::new()
    },
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use std::io::{self, Cursor};

  use super::*;
  use crate::{BuildEvent, LineSink};

  /// Records what the renderer was handed, byte for byte.
  #[derive(Default)]
  struct SpySink {
    lines:    Vec<Vec<u8>>,
    finished: bool,
  }

  impl LineSink for SpySink {
    fn write_line(&mut self, line: &[u8]) -> io::Result<()> {
      self.lines.push(line.to_vec());
      Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
      self.finished = true;
      Ok(())
    }
  }

  /// A sink that fails every write, to prove rendering failures do not
  /// stop the drain.
  struct BrokenSink;

  impl LineSink for BrokenSink {
    fn write_line(&mut self, _line: &[u8]) -> io::Result<()> {
      Err(io::Error::other("the renderer died"))
    }

    fn finish(&mut self) -> io::Result<()> {
      Err(io::Error::other("and stayed dead"))
    }
  }

  /// Counts the events an extra observer saw.
  #[derive(Default)]
  struct SpyObserver {
    seen: Vec<BuildEvent>,
  }

  impl BuildObserver for SpyObserver {
    fn observe(&mut self, event: &BuildEvent) {
      self.seen.push(event.clone());
    }
  }

  /// Answers from a fixed table, spawning nothing.
  struct FakeQuery {
    outputs: Vec<StorePath>,
    valid:   Vec<StorePath>,
  }

  impl StoreQuery for FakeQuery {
    fn outputs_of(&self, _drvs: &[DrvPath]) -> Result<Vec<StorePath>, Error> {
      Ok(self.outputs.clone())
    }

    fn valid(&self, _paths: &[StorePath]) -> Result<Vec<StorePath>, Error> {
      Ok(self.valid.clone())
    }
  }

  /// A query that cannot answer, to prove bookkeeping failures are not
  /// build failures.
  struct DeadQuery;

  impl StoreQuery for DeadQuery {
    fn outputs_of(&self, _drvs: &[DrvPath]) -> Result<Vec<StorePath>, Error> {
      Err(Error::NoOutput)
    }

    fn valid(&self, _paths: &[StorePath]) -> Result<Vec<StorePath>, Error> {
      Err(Error::NoOutput)
    }
  }

  const BUILD_START: &str = r#"@nix {"action":"start","fields":["/nix/store/aaa-probe.drv","",1,1],"id":1,"level":3,"parent":0,"text":"building","type":105}"#;

  fn drv() -> DrvPath {
    DrvPath::new("/nix/store/aaa-probe.drv").expect("ends in .drv")
  }

  fn out() -> StorePath {
    StorePath::new("/nix/store/bbb-probe")
  }

  #[test]
  fn every_line_reaches_the_renderer_and_builds_reach_the_observers() {
    let stream =
      format!("plain output\n{BUILD_START}\nmore output\n").into_bytes();
    let mut sink = SpySink::default();
    let mut spy = SpyObserver::default();
    let mut collector = Collector::new();

    drain(
      Cursor::new(stream),
      &mut sink,
      &mut [&mut spy],
      &mut collector,
    )
    .expect("the cursor cannot fail");

    assert_eq!(sink.lines.len(), 3, "the renderer sees every line");
    assert_eq!(collector.built(), [drv()]);
    assert_eq!(spy.seen, vec![BuildEvent::Building { drv: drv() }]);
  }

  #[test]
  fn a_line_without_a_trailing_newline_is_still_delivered() {
    let mut sink = SpySink::default();
    let mut collector = Collector::new();

    drain(
      Cursor::new(BUILD_START.as_bytes().to_vec()),
      &mut sink,
      &mut [],
      &mut collector,
    )
    .expect("the cursor cannot fail");

    assert_eq!(sink.lines.len(), 1);
    assert_eq!(collector.built(), [drv()]);
  }

  #[test]
  fn invalid_utf8_in_a_build_log_does_not_end_the_stream() {
    let mut stream = b"\xff\xfe broken bytes\n".to_vec();
    stream.extend_from_slice(BUILD_START.as_bytes());
    let mut sink = SpySink::default();
    let mut collector = Collector::new();

    drain(Cursor::new(stream), &mut sink, &mut [], &mut collector)
      .expect("invalid bytes are passed through, not rejected");

    assert_eq!(sink.lines.len(), 2);
    assert_eq!(sink.lines[0], b"\xff\xfe broken bytes");
    assert_eq!(collector.built(), [drv()]);
  }

  #[test]
  fn a_failing_renderer_does_not_stop_the_drain() {
    let stream = format!("{BUILD_START}\n").into_bytes();
    let mut collector = Collector::new();

    drain(
      Cursor::new(stream),
      &mut BrokenSink,
      &mut [],
      &mut collector,
    )
    .expect("a broken renderer is not a read failure");

    assert_eq!(collector.built(), [drv()]);
  }

  #[test]
  fn settling_keeps_only_the_outputs_that_exist_after_the_run() {
    let other = DrvPath::new("/nix/store/ccc-other.drv").expect("ends in .drv");
    let query = FakeQuery {
      // Two derivations declared an output; only one of them is
      // valid afterwards, which is what a half-failed run looks like.
      outputs: vec![out(), StorePath::new("/nix/store/ddd-other")],
      valid:   vec![out()],
    };

    assert_eq!(settle(&[drv(), other], &query), vec![out()]);
  }

  #[test]
  fn a_remote_build_records_its_derivations_but_realises_nothing_locally() {
    assert!(
      settle(&[drv()], &crate::NoQuery).is_empty(),
      "the outputs are in another store"
    );
  }

  #[test]
  fn settling_asks_nothing_when_nothing_was_built() {
    assert!(settle(&[], &DeadQuery).is_empty());
  }

  #[test]
  fn a_store_query_failure_leaves_an_empty_record_not_an_error() {
    assert!(settle(&[drv()], &DeadQuery).is_empty());
  }
}
