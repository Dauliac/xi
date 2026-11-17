//! The history on disk: a file per key, a read that cannot fail and a
//! write that cannot fail a build.
//!
//! # The rule
//!
//! **A missing or corrupt history degrades every prediction to silence,
//! never to a wrong number.**
//!
//! This is the crate's whole justification for keeping state outside the
//! store, so it is a property of the signatures rather than of the
//! callers. [`HistoryStore::load`] returns a [`History`] and not a
//! `Result`: there is no error arm to propagate, because every way a
//! read can go wrong has the same answer, which is a history with
//! nothing in it. An empty history already means "no prediction and no
//! delta" - [`History::compared_at`] hands back [`None`] - so silence is
//! reached by the path a cold cache already takes rather than by a
//! second one written for failures.
//!
//! # The rule about the other direction
//!
//! **History is never the reason a build fails.**
//!
//! [`HistoryStore::record`] returns a [`Filing`], which is not a
//! `Result`, implements no [`Try`](core::ops::Try) and carries no
//! [`io::Error`](std::io::Error). `?` does not compile on it, so the shortest
//! way to turn a failed write into a failed build is not available; and
//! [`Unwritten`], the refusal it carries, holds an
//! [`io::ErrorKind`](std::io::ErrorKind) rather than an
//! [`io::Error`](std::io::Error). That is the load-bearing choice:
//! `io::Error`
//! implements [`Error`](std::error::Error), so it converts into
//! whatever error type a caller's `main` returns, and one `?` in the
//! composition root would make a read-only state directory a build
//! failure. `ErrorKind` implements no such trait, and the orphan rule
//! means no downstream crate can give it one.
//!
//! What a caller does with a [`Filing::Dropped`] is write it down. The
//! requirement says the write failure is "at most a debug-level note",
//! and this crate is a consumer, so it hands back a value and the
//! composition root decides whether anything is logged. There is
//! deliberately no [`Outcome`](xi_view::Outcome) on it: the facade's
//! severities start at `Info` and the requirement caps this one below
//! that, so attaching one would be the crate asserting a loudness the
//! spec forbids.
//!
//! # The format, and why it is this small
//!
//! ```text
//! xi-timings 1
//! 64000000000 16
//! 63000000000 -
//! ```
//!
//! A magic word and a format number, then one line per sample, oldest
//! first, each a duration in nanoseconds and the job limit the run was
//! given, with `-` for a limit nobody recorded. No dependency parses it,
//! which is why `tests/bdd_manifest_discipline.rs` still passes with an
//! empty dependency table: a serialiser here would be a third party's
//! opinion about what a malformed file is, and this module's whole
//! contract is that the answer is always the same one.
//!
//! The reading is deliberately all-or-nothing. A file with one bad line
//! yields *nothing*, not the lines around it, because partial salvage is
//! how a corrupt file becomes a wrong number: the truncated line
//! `64000000000 16` is also the well-formed line `6400000000 16`, an
//! order of magnitude out and perfectly parseable. The trailing newline
//! is required for the same reason - it is what makes a truncation
//! mid-line detectable at all - and a file truncated exactly at a line
//! boundary loses samples it cannot detect, which costs a shorter window
//! and never a number no run measured.
//!
//! # Where a key lands
//!
//! ```text
//! <home>/<system>/local/<pname>.timings
//! <home>/<system>/remote/<builder>/<pname>.timings
//! ```
//!
//! `local` and `remote` are two directories rather than one namespace,
//! so a remote builder literally called `local` cannot be filed where
//! the local builds are. The `.timings` suffix does the same job one
//! level down: the scratch file a write renames from is
//! `<pname>.timings.<pid>`, and no history file ends in digits, so the
//! two names cannot collide however a package is spelled.
//!
//! # Why a builder can be unfilable
//!
//! [`Origin::Remote`] carries an unvalidated [`String`], because
//! `xi-nixlog` reads it verbatim out of a build start's machine field
//! and a validator narrower than the thing it validates turns a working
//! machine into a silent one. A machine field of `../../..` is therefore
//! representable, and joining it would file this key on top of another
//! one: a hit against a history belonging to a different derivation,
//! which is the one outcome worse than no history at all.
//!
//! So the refusal is here rather than on [`HistoryKey`], which would
//! have made the key fallible for a reason the key does not have. A
//! builder that is not one filing component has no path, and a key with
//! no path reads empty and writes [`Unwritten::Unfilable`]. The test is
//! `key::is_one_filing_component`, the same one `pname` and `system`
//! already pass, because a second spelling of "can this be a file name"
//! is a second answer.
//!
//! # What this module does not promise
//!
//! Nothing here calls `fsync`. A write that survives `rename` but not a
//! power cut costs a sample, and a shorter window is a quieter history
//! rather than a wrong one; a flush is a blocking syscall in a crate
//! whose contract is that it never blocks a build.
//!
//! Two runs recording the same key at the same moment both read, both
//! append and both rename, so the later rename wins and one sample is
//! lost. Same trade, stated rather than discovered: every sample in the
//! surviving file was measured, and the median is over a window one
//! short.

use core::{fmt, time::Duration};
use std::{
  fs,
  io::ErrorKind,
  path::{Path, PathBuf},
  process,
};

use xi_view::Origin;

use crate::{
  history::History,
  home::HistoryHome,
  key::{HistoryKey, is_one_filing_component},
  sample::{Concurrency, Sample},
};

/// The first line of every history file.
///
/// The magic word keeps a file something else wrote from being read as
/// a history, and the number keeps a *later* format from being read as
/// this one. Both failures are the same failure - a number that was
/// never measured - so both are refused by the same `strip_prefix`.
const HEADER: &str = "xi-timings 1";

/// How a sample whose job limit was never recorded is written.
///
/// A sentinel rather than an omitted field, so every line has the same
/// shape and a line with one column is malformed rather than lenient.
const UNKNOWN_JOBS: &str = "-";

/// The directory local builds are filed under.
const LOCAL: &str = "local";

/// The directory remote builders get one directory each under.
const REMOTE: &str = "remote";

/// What every history file's name ends in.
///
/// Fixed, which is what makes it impossible for a history file to end
/// in the digits a scratch file ends in.
const SUFFIX: &str = ".timings";

/// The most a history file may be, before it is corrupt by size alone.
///
/// A well-formed file is a header and a handful of lines of about
/// twenty-five bytes, so four kibibytes is two orders of magnitude of
/// headroom and still a bound. It is here because "never blocks a
/// build" has to survive the state directory containing a four-gigabyte
/// file under this crate's own name, and reading that to find out it is
/// malformed is the block the contract forbids.
const MAX_BYTES: u64 = 4096;

/// The duration history, as files under a [`HistoryHome`].
///
/// # Why it holds a home and not a path
///
/// [`HistoryHome`] is the type that refused to resolve inside the nix
/// store, and it holds its path privately so the refusal cannot be
/// undone afterwards. Copying the path out here would keep the
/// behaviour and lose the proof: this type would then be a directory
/// like any other, constructible from any [`Path`] the next caller
/// happened to have. Holding the home is what makes
/// [`HistoryStore::at`] the only way in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryStore {
  /// The home every key is filed beneath.
  home: HistoryHome,
}

impl HistoryStore {
  /// The store kept at `home`.
  #[must_use]
  pub fn at(home: &HistoryHome) -> Self {
    Self { home: home.clone() }
  }

  /// Where `key` is filed, or nothing when it cannot be.
  ///
  /// [`None`] is a builder name that is not one filing component. See
  /// the module's note on why the refusal is here and not on the key.
  ///
  /// Every component pushed below is either a constant or a value
  /// `is_one_filing_component` has passed, and that test refuses both
  /// path separators. No component can therefore be absolute, which matters
  /// because [`PathBuf::push`] *replaces* the path when handed one: an
  /// unchecked builder name would not merely escape the home, it would
  /// discard it.
  fn path_of(&self, key: &HistoryKey) -> Option<PathBuf> {
    let mut path = self.home.path().to_path_buf();
    path.push(key.system().as_str());
    match key.builder() {
      Origin::Local => path.push(LOCAL),
      Origin::Remote(builder) => {
        if !is_one_filing_component(builder) {
          return None;
        }
        path.push(REMOTE);
        path.push(builder);
      },
    }
    path.push(format!("{}{SUFFIX}", key.pname().as_str()));
    Some(path)
  }

  /// What has been recorded against `key`.
  ///
  /// # Why this returns no error
  ///
  /// Every way this can go wrong has one answer. A home that does not
  /// exist, a file that does not exist, a file the process may not
  /// read, a file some other program wrote, a file cut off halfway
  /// through: each of them means the same thing to a caller, which is
  /// that there is no previous duration. An empty [`History`] says
  /// exactly that, and [`History::compared_at`] already turns it into
  /// [`None`], so the failure path and the cold-start path are one path
  /// rather than two that have to be kept agreeing.
  ///
  /// A `Result` here would be the defect dressed as diligence: the
  /// caller would write `?`, and a state directory the operator cannot
  /// read would stop a build that had nothing to do with it.
  #[must_use]
  pub fn load(&self, key: &HistoryKey) -> History {
    self
      .path_of(key)
      .and_then(|path| read_within(&path, MAX_BYTES))
      .and_then(|text| parse(&text))
      .unwrap_or_else(History::empty)
  }

  /// Add what this run took to `key`'s history.
  ///
  /// Reads what is there, appends, and renames a scratch file into
  /// place. A corrupt file on the way in is an empty history, so
  /// recording over one *repairs* it: the samples it held are gone,
  /// which they were anyway, and the next run has a file it can read.
  ///
  /// # Why this returns no error
  ///
  /// See the module documentation. [`Filing`] is not a `Result`, so the
  /// one-character way to turn a failed write into a failed build does
  /// not compile; and discarding the value entirely is a correct thing
  /// for a caller to do, because the requirement caps the consequence
  /// of a failed write at a debug-level note.
  pub fn record(&self, key: &HistoryKey, sample: Sample) -> Filing {
    let Some(path) = self.path_of(key) else {
      return Filing::Dropped(Unwritten::Unfilable);
    };
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
      return Filing::Dropped(Unwritten::Unfilable);
    };

    let mut history = self.load(key);
    history.record(sample);
    let Some(body) = render(&history) else {
      return Filing::Dropped(Unwritten::Unmeasurable);
    };

    if let Err(error) = fs::create_dir_all(parent) {
      return Filing::Dropped(Unwritten::NoDirectory(error.kind()));
    }

    let scratch =
      parent.join(format!("{}.{}", name.to_string_lossy(), process::id()));
    if let Err(error) = fs::write(&scratch, body) {
      return Filing::Dropped(Unwritten::NotWritten(error.kind()));
    }
    if let Err(error) = fs::rename(&scratch, &path) {
      drop(fs::remove_file(&scratch));
      return Filing::Dropped(Unwritten::NotWritten(error.kind()));
    }
    Filing::Kept
  }
}

/// What became of a sample handed to [`HistoryStore::record`].
///
/// # Why this is not a `Result`
///
/// Because `Result` has a `?`, and the requirement is that a history
/// that cannot be written leaves the build's exit code alone. A caller
/// writing `store.record(key, sample)?` inside a `main` that returns
/// `Result` is one keystroke, reads as diligence and is the exact
/// defect; it does not compile against this type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a filing says whether the sample is in the history; discarding \
              it is correct, and `let _ =` says so out loud"]
pub enum Filing {
  /// The sample is in the history.
  Kept,
  /// It is not, and this is why.
  Dropped(Unwritten),
}

impl Filing {
  /// Whether the sample made it.
  #[must_use]
  pub const fn is_kept(self) -> bool {
    matches!(self, Self::Kept)
  }

  /// Why it did not, when it did not.
  #[must_use]
  pub const fn dropped(self) -> Option<Unwritten> {
    match self {
      Self::Kept => None,
      Self::Dropped(why) => Some(why),
    }
  }
}

/// Why a sample is not in the history.
///
/// # Why this carries an [`ErrorKind`] and not an `io::Error`
///
/// [`std::io::Error`] implements [`Error`](std::error::Error), and an
/// `Error` converts into whatever
/// error type the composition root's `main` returns. Carrying one here
/// would put a working `?` one `From` away from the call site, and a
/// state directory the operator cannot write to would end a build that
/// had already succeeded.
///
/// [`ErrorKind`] implements no such trait and, by the orphan rule,
/// cannot be given one by any crate downstream of this one. Neither can
/// this type. That is the construction behind "history is never the
/// reason a build fails": not a convention, and not a review note.
///
/// The cost is the `errno` detail, which is real and is the right thing
/// to lose. The kind is what a debug note needs to say
/// (`PermissionDenied`, `ReadOnlyFilesystem`), and this crate is a
/// consumer that hands a value back rather than a line it wrote itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwritten {
  /// The key has no path: a builder name that is not one filing
  /// component.
  Unfilable,
  /// The directory the file lives in could not be made.
  NoDirectory(ErrorKind),
  /// The file could not be written, or could not be renamed into place.
  NotWritten(ErrorKind),
  /// A duration too large for the format, which no build has measured.
  ///
  /// Reachable only through a [`Sample`] built from a [`Duration`] past
  /// 584 years. It is a variant rather than a clamp because a clamped
  /// duration is a number no run took, filed as though it had been.
  Unmeasurable,
}

impl fmt::Display for Unwritten {
  /// The prose for a debug-level note.
  ///
  /// No severity word and no glyph: which of those this becomes is the
  /// renderer's, and the requirement already caps it below the quietest
  /// severity the facade has.
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unfilable => f.write_str("the builder name cannot be a file name"),
      Self::NoDirectory(kind) => {
        write!(f, "the history directory could not be made: {kind:?}")
      },
      Self::NotWritten(kind) => {
        write!(f, "the history file could not be written: {kind:?}")
      },
      Self::Unmeasurable => {
        f.write_str("the duration is too large for the history format")
      },
    }
  }
}

/// Read `path`, refusing anything past `limit` bytes.
///
/// The size is taken from the metadata before the read, so an
/// implausible file costs a `stat` rather than its own length in memory.
/// Everything that can go wrong is [`None`], because this is the read
/// whose only answer is silence.
fn read_within(path: &Path, limit: u64) -> Option<String> {
  if fs::metadata(path).ok()?.len() > limit {
    return None;
  }
  fs::read_to_string(path).ok()
}

/// The history a file's text holds, or nothing if it is not one.
///
/// All or nothing by construction: the loop is a `?` per line, so one
/// malformed line discards the file rather than the line. See the
/// module's note on why salvage is the wrong instinct here.
fn parse(text: &str) -> Option<History> {
  let body = text.strip_prefix(HEADER)?.strip_prefix('\n')?;
  if body.is_empty() {
    // A key that has been filed and has no samples yet. Not corrupt,
    // and the same answer either way.
    return Some(History::empty());
  }

  // The trailing newline is the truncation guard: without it the last
  // line is a prefix of the line that was written, which parses.
  let mut history = History::empty();
  for line in body.strip_suffix('\n')?.split('\n') {
    history.record(parse_sample(line)?);
  }
  Some(history)
}

/// One `<nanos> <jobs>` line, or nothing.
fn parse_sample(line: &str) -> Option<Sample> {
  let (nanos, jobs) = line.split_once(' ')?;
  let taken = Duration::from_nanos(parse_number(nanos)?);
  let concurrency = if jobs == UNKNOWN_JOBS {
    Concurrency::Unknown
  } else {
    Concurrency::Jobs(usize::try_from(parse_number(jobs)?).ok()?)
  };
  Some(Sample::recorded(taken, concurrency))
}

/// A decimal number written in ASCII digits and nothing else.
///
/// [`u64::from_str`](core::str::FromStr) accepts a leading `+`, which
/// is a second spelling of a number the writer only ever writes one way.
/// A format with two spellings per value is a format whose round trip
/// can pass while the bytes differ, so the second one is refused here
/// rather than accepted quietly.
fn parse_number(text: &str) -> Option<u64> {
  if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
    return None;
  }
  text.parse().ok()
}

/// The text a history is written as, or nothing if a duration does not
/// fit it.
fn render(history: &History) -> Option<String> {
  let mut out = String::from(HEADER);
  out.push('\n');
  for sample in history.samples() {
    let nanos = u64::try_from(sample.taken().as_nanos()).ok()?;
    out.push_str(&nanos.to_string());
    out.push(' ');
    match sample.concurrency().jobs() {
      Some(jobs) => out.push_str(&jobs.to_string()),
      None => out.push_str(UNKNOWN_JOBS),
    }
    out.push('\n');
  }
  Some(out)
}
