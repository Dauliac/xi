//! The `nix-build-log` capability: one place that knows what a nix
//! invocation actually did.
//!
//! Five call sites used to hand-write the same three facts about nix:
//! that `--log-format internal-json --verbose` exists, that nix logs
//! progress to stderr (so it has to be merged into the pipe), and that
//! the stream is fed to `nom --json` for rendering. Not one of them
//! could answer "what did this build produce", because the stream went
//! straight from nix's stdout into another process and xi never saw a
//! byte of it.
//!
//! This crate owns that stream instead. It spawns nix, reads the
//! events itself, fans every raw line out to a [`LineSink`] (so `nom`
//! still renders exactly as before), decodes the lines it understands
//! into [`BuildEvent`]s for any [`BuildObserver`], and reduces the run
//! to one [`BuildRecord`].
//!
//! # What the interface promises
//!
//! - [`run_with_nom`] is the drop-in for the old pipelines: same rendering,
//!   same exit-status semantics (nix's status, never the renderer's), plus a
//!   record.
//! - [`run`] is the same thing with the sink, the observers and the store query
//!   supplied by the caller.
//! - A failed render is never a failed build. Sink errors are logged and the
//!   run continues, because losing the pretty output is not a reason to fail an
//!   activation that otherwise succeeded.
//! - Unknown events are ignored, never an error. See *Event decoding*.
//!
//! # Event decoding
//!
//! nix's internal-json protocol is not a stability promise, so every
//! assumption lives in one module ([`parse`]) and is pinned by a
//! fixture recorded from a real build (`tests/fixtures`).
//!
//! The one trap worth naming here: `type` is a different enum
//! depending on `action`. An `action: "start"` carries an *activity*
//! type, where `105` means a derivation began building, while an
//! `action: "result"` carries a *result* type, where `105` means
//! download progress. Matching on `type` alone mistakes one for the
//! other, so [`parse::decode_line`] requires the action, the type and
//! the shape of `fields` to agree.
//!
//! Verified against Lix 2.95.2. Only the build-start activity is
//! decoded today; substitutions are deliberately absent until their
//! activity number is verified against a real download.
//!
//! # Why a crate and not a module
//!
//! Decoding nix's event protocol is nix knowledge, not xi policy, so
//! it sits beside `nix-command` (which owns what a nix invocation
//! *is*) rather than inside `xi-core`. `nix-command` is deliberately
//! pure argv modelling with no process spawning; this crate is the one
//! that spawns and reads, and keeping them apart preserves that.

use std::io;

use serde::{Deserialize, Serialize};

mod collect;
mod outputs;
pub mod parse;
mod persist;
mod pipe;
mod run;

pub use crate::{
  collect::Collector,
  outputs::{NixStoreQuery, NoQuery},
  persist::{JsonlStore, MemoryStore},
  pipe::{Discard, NomPipe},
  run::{Run, observable, run, run_quiet, run_with_nom},
};

/// A store path ending in `.drv`: a recipe, not a result.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DrvPath(String);

impl DrvPath {
  /// Wrap `path` if it looks like a derivation, otherwise `None`.
  ///
  /// The extension check is the whole validation: nix hands us these
  /// paths, so the only realistic failure is a caller passing an
  /// output path where a recipe belongs.
  #[must_use]
  pub fn new(path: &str) -> Option<Self> {
    std::path::Path::new(path)
      .extension()
      .is_some_and(|ext| ext.eq_ignore_ascii_case("drv"))
      .then(|| Self(path.to_owned()))
  }

  /// The path as nix spelled it.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// Any other store path: an output, a source, a fetched tarball.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StorePath(String);

impl StorePath {
  /// Wrap `path` verbatim.
  #[must_use]
  pub fn new(path: impl Into<String>) -> Self {
    Self(path.into())
  }

  /// The path as nix spelled it.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// One fact nix reported during an invocation.
///
/// Today this carries a single variant. That is not an oversight: it
/// is every event whose wire encoding has been verified. The enum is
/// the extension point, and growing it is tracked work, not a
/// redesign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildEvent {
  /// A derivation entered a local build. This is the signal that
  /// something was realised *here* rather than downloaded, which is
  /// exactly the set no substituter can serve.
  Building {
    /// The recipe that started building.
    drv: DrvPath,
  },
}

/// Anything that consumes decoded events as they arrive.
///
/// Implementors must not block: they run inline on the thread draining
/// nix's stdout, and a slow observer stalls the build it is watching.
pub trait BuildObserver {
  /// Called once per decoded event, in stream order.
  fn observe(&mut self, event: &BuildEvent);
}

/// Anything that consumes the raw lines, for rendering.
///
/// The seam exists because the renderer is a separate process today
/// (`nom`) and should not have to be one forever.
pub trait LineSink {
  /// Called once per line read from nix, without the line terminator.
  ///
  /// Bytes rather than `&str` because a merged build log carries
  /// whatever the builder printed, and a renderer should receive it
  /// unchanged rather than through a lossy conversion.
  ///
  /// # Errors
  ///
  /// Returns the write error. [`run`] logs it and keeps going rather
  /// than failing the build.
  fn write_line(&mut self, line: &[u8]) -> io::Result<()>;

  /// Called once after the last line. Must tolerate being called when
  /// no line was ever written.
  ///
  /// # Errors
  ///
  /// Returns the flush or teardown error.
  fn finish(&mut self) -> io::Result<()>;
}

/// The store questions a record cannot answer from the stream alone.
pub trait StoreQuery {
  /// Every output path the given derivations declare, flattened.
  ///
  /// Flat rather than grouped per derivation because the only stable
  /// interface that answers this (`nix-store --query --outputs`)
  /// prints a flat list, and the consumers want the set, not the
  /// mapping.
  ///
  /// # Errors
  ///
  /// Returns an error if the query program cannot be run or its output
  /// cannot be decoded.
  fn outputs_of(&self, drvs: &[DrvPath]) -> Result<Vec<StorePath>, Error>;

  /// The subset of `paths` that are valid (present) in the store.
  ///
  /// # Errors
  ///
  /// Returns an error if the query program cannot be run.
  fn valid(&self, paths: &[StorePath]) -> Result<Vec<StorePath>, Error>;
}

/// Where records go to outlive the invocation that produced them.
pub trait BuildRecordStore {
  /// Append `record`.
  ///
  /// # Errors
  ///
  /// Returns an error if the record cannot be persisted.
  fn put(&self, record: &BuildRecord) -> Result<(), Error>;

  /// The most recent `limit` records, newest first.
  ///
  /// # Errors
  ///
  /// Returns an error if the stored records cannot be read back.
  fn last(&self, limit: usize) -> Result<Vec<BuildRecord>, Error>;
}

/// The reduced, durable result of one nix invocation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildRecord {
  /// Wall-clock start, as seconds since the Unix epoch.
  pub started_unix: u64,
  /// How long the invocation took.
  pub duration_ms:  u64,
  /// nix's own exit code, absent when it was killed by a signal.
  pub exit_code:    Option<u32>,
  /// Whether nix exited successfully.
  pub succeeded:    bool,
  /// Derivations that entered a local build, in stream order.
  pub built:        Vec<DrvPath>,
  /// Valid outputs of those derivations after the run. This is the
  /// set no substituter can serve, so it is the set worth pushing to
  /// a binary cache.
  pub realised:     Vec<StorePath>,
}

/// Everything that can go wrong around a build, never the build
/// failing itself: a non-zero nix exit is reported through
/// [`BuildRecord::succeeded`], not as an error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
  /// nix, `nom`, or a query program could not be started.
  #[error("could not start a child process: {0}")]
  Spawn(#[from] io::Error),
  /// nix was started but its stdout pipe was not available.
  #[error("nix produced no stdout pipe to read")]
  NoOutput,
  /// Reading nix's event stream failed partway through.
  #[error("reading the nix event stream failed: {0}")]
  Read(#[source] io::Error),
  /// A store query program failed.
  #[error("{program} failed: {status:?}")]
  Query {
    /// The program that was run.
    program: String,
    /// How it exited.
    status:  subprocess::ExitStatus,
  },
  /// A store query program's output could not be decoded.
  #[error("could not decode {program} output: {source}")]
  QueryDecode {
    /// The program that was run.
    program: String,
    /// The decoding failure.
    #[source]
    source:  serde_json::Error,
  },
  /// A record could not be written or read back.
  #[error("build record store failed: {0}")]
  Store(#[source] io::Error),
}
