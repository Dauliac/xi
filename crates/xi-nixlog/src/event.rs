//! One line of the stream, as a value whose meaning is already decided.
//!
//! # The two numbering spaces
//!
//! `internal-json` numbers `type` twice. On `action: "start"` the number
//! names an **activity kind**; on `action: "result"` it names a **result
//! kind**. The spaces overlap, and the overlap is not academic:
//!
//! | `type` | on `start`           | on `result`              |
//! | ------ | -------------------- | ------------------------ |
//! | 100    | copy a path          | a file was linked        |
//! | 101    | transfer a file      | a line of build log      |
//! | 104    | the builds aggregate | the build's phase        |
//! | 105    | **a build began**    | **a progress report**    |
//! | 106    | optimise the store   | an expected total        |
//!
//! In the 44-capture corpus `type=105` appears 10 times as a build start
//! and 1014 times as a progress report. A parser that switched on `type`
//! alone would read a thousand progress reports as builds.
//!
//! This module makes that unrepresentable rather than merely discouraged.
//! [`ActivityKind`] and [`ResultKind`] are two different Rust types, each
//! with exactly one constructor, and each constructor is named for the
//! action whose space it decodes:
//! [`ActivityKind::from_start_type`] and [`ResultKind::from_result_type`].
//! There is no `From<u64>` for either, so there is no way to write the
//! mistake down.
//!
//! ```
//! use xi_nixlog::{ActivityKind, ResultKind};
//!
//! // The same integer, two meanings, two types.
//! assert_eq!(ActivityKind::from_start_type(105), ActivityKind::Build);
//! assert_eq!(ResultKind::from_result_type(105), ResultKind::Progress);
//! ```
//!
//! ```compile_fail
//! use xi_nixlog::ActivityKind;
//! // There is no action-free decoder, and never will be.
//! let _ = ActivityKind::from(105_u64);
//! ```
//!
//! ```compile_fail
//! use xi_nixlog::{ActivityKind, ResultKind};
//! // The two spaces do not compare, because they are not one type.
//! let _ = ActivityKind::Build == ResultKind::Progress;
//! ```

use serde::Deserialize;

use crate::{
  activity::{ActivityDetail, ActivityId},
  message::{Message, Position, Verbosity},
  progress::{Expectation, Progress},
};

/// Every `internal-json` line is prefixed with this on stderr.
pub const PREFIX: &str = "@nix ";

// ---------------------------------------------------------------------
// the action, which selects the numbering space
// ---------------------------------------------------------------------

/// The `action` field: the half of the key that selects which numbering
/// space `type` is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
  /// An activity began.
  Start,
  /// An activity ended.
  Stop,
  /// Something was reported against a running activity.
  Result,
  /// A log message, which belongs to no activity.
  Message,
}

impl Action {
  /// The wire spelling.
  #[must_use]
  pub const fn word(self) -> &'static str {
    match self {
      Self::Start => "start",
      Self::Stop => "stop",
      Self::Result => "result",
      Self::Message => "msg",
    }
  }

  /// Decode the wire spelling.
  #[must_use]
  pub fn from_word(word: &str) -> Option<Self> {
    match word {
      "start" => Some(Self::Start),
      "stop" => Some(Self::Stop),
      "result" => Some(Self::Result),
      "msg" => Some(Self::Message),
      _ => None,
    }
  }
}

// ---------------------------------------------------------------------
// the start numbering space
// ---------------------------------------------------------------------

/// What kind of thing an activity is, decoded **within the `start`
/// numbering space**.
///
/// The three aggregates - [`Realise`](Self::Realise),
/// [`CopyPaths`](Self::CopyPaths) and [`Builds`](Self::Builds) - carry no
/// text of their own and exist to parent other activities and to report
/// totals. [`Build`](Self::Build) is the only one that names a derivation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivityKind {
  /// `actUnknown`: a named step with no structure of its own.
  Unknown,
  /// `actCopyPath`: one path moving between two stores.
  CopyPath,
  /// `actFileTransfer`: bytes moving over a network.
  FileTransfer,
  /// `actRealise`: the aggregate over a whole realisation.
  Realise,
  /// `actCopyPaths`: the aggregate over every path being copied.
  CopyPaths,
  /// `actBuilds`: the aggregate over every build.
  Builds,
  /// `actBuild`: one derivation being built.
  Build,
  /// `actOptimiseStore`.
  OptimiseStore,
  /// `actVerifyPaths`.
  VerifyPaths,
  /// `actSubstitute`: one path being fetched from a cache.
  Substitute,
  /// `actQueryPathInfo`: asking a store whether it has a path.
  QueryPathInfo,
  /// `actPostBuildHook`.
  PostBuildHook,
  /// `actBuildWaiting`: a build queued behind the build slot limit.
  BuildWaiting,
  /// `actFetchTree`.
  FetchTree,
  /// A kind this version of the model does not name.
  Other(u64),
}

impl ActivityKind {
  /// Decode `type` as it is numbered on `action: "start"`.
  ///
  /// This is the **only** constructor, and its name carries the action,
  /// so a call site cannot forget which space it is reading.
  #[must_use]
  pub const fn from_start_type(code: u64) -> Self {
    match code {
      0 => Self::Unknown,
      100 => Self::CopyPath,
      101 => Self::FileTransfer,
      102 => Self::Realise,
      103 => Self::CopyPaths,
      104 => Self::Builds,
      105 => Self::Build,
      106 => Self::OptimiseStore,
      107 => Self::VerifyPaths,
      108 => Self::Substitute,
      109 => Self::QueryPathInfo,
      110 => Self::PostBuildHook,
      111 => Self::BuildWaiting,
      112 => Self::FetchTree,
      other => Self::Other(other),
    }
  }

  /// The number this kind is written as on `action: "start"`.
  #[must_use]
  pub const fn start_type(self) -> u64 {
    match self {
      Self::Unknown => 0,
      Self::CopyPath => 100,
      Self::FileTransfer => 101,
      Self::Realise => 102,
      Self::CopyPaths => 103,
      Self::Builds => 104,
      Self::Build => 105,
      Self::OptimiseStore => 106,
      Self::VerifyPaths => 107,
      Self::Substitute => 108,
      Self::QueryPathInfo => 109,
      Self::PostBuildHook => 110,
      Self::BuildWaiting => 111,
      Self::FetchTree => 112,
      Self::Other(code) => code,
    }
  }

  /// A stable word for this kind, used by the golden digests.
  #[must_use]
  pub fn word(self) -> String {
    match self {
      Self::Unknown => "unknown".to_owned(),
      Self::CopyPath => "copy-path".to_owned(),
      Self::FileTransfer => "file-transfer".to_owned(),
      Self::Realise => "realise".to_owned(),
      Self::CopyPaths => "copy-paths".to_owned(),
      Self::Builds => "builds".to_owned(),
      Self::Build => "build".to_owned(),
      Self::OptimiseStore => "optimise-store".to_owned(),
      Self::VerifyPaths => "verify-paths".to_owned(),
      Self::Substitute => "substitute".to_owned(),
      Self::QueryPathInfo => "query-path-info".to_owned(),
      Self::PostBuildHook => "post-build-hook".to_owned(),
      Self::BuildWaiting => "build-waiting".to_owned(),
      Self::FetchTree => "fetch-tree".to_owned(),
      Self::Other(code) => format!("other({code})"),
    }
  }

  /// Whether this kind is an aggregate: it carries no text of its own,
  /// parents other activities, and reports their totals.
  ///
  /// An aggregate is never a derivation build, which is the distinction
  /// that stops three empty-text `start` events per invocation from being
  /// counted as three builds.
  #[must_use]
  pub const fn is_aggregate(self) -> bool {
    matches!(self, Self::Realise | Self::CopyPaths | Self::Builds)
  }

  /// Whether this kind names a derivation being built.
  #[must_use]
  pub const fn is_build(self) -> bool {
    matches!(self, Self::Build)
  }

  /// What a progress report against an activity of this kind counts.
  ///
  /// This is why progress may never be merged across ids: a file transfer
  /// counts compressed bytes on the wire and the copy it feeds counts
  /// uncompressed bytes in the store, and the first number is larger.
  #[must_use]
  pub const fn progress_unit(self) -> xi_view::Unit {
    match self {
      Self::CopyPath => xi_view::Unit::StoreBytes,
      Self::FileTransfer => xi_view::Unit::CompressedBytes,
      Self::Realise
      | Self::CopyPaths
      | Self::OptimiseStore
      | Self::VerifyPaths
      | Self::Substitute
      | Self::QueryPathInfo => xi_view::Unit::Paths,
      Self::Builds | Self::Build | Self::BuildWaiting | Self::PostBuildHook => {
        xi_view::Unit::Derivations
      },
      Self::Unknown | Self::FetchTree | Self::Other(_) => xi_view::Unit::Items,
    }
  }
}

// ---------------------------------------------------------------------
// the result numbering space
// ---------------------------------------------------------------------

/// What kind of thing a result is, decoded **within the `result`
/// numbering space**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResultKind {
  /// `resFileLinked`.
  FileLinked,
  /// `resBuildLogLine`: one line the builder wrote.
  BuildLogLine,
  /// `resUntrustedPath`.
  UntrustedPath,
  /// `resCorruptedPath`.
  CorruptedPath,
  /// `resSetPhase`: the build moved to a named phase.
  SetPhase,
  /// `resProgress`: done, expected, running, failed.
  Progress,
  /// `resSetExpected`: a total, for an activity kind, on the reporter.
  SetExpected,
  /// `resPostBuildLogLine`.
  PostBuildLogLine,
  /// `resFetchStatus`.
  FetchStatus,
  /// A kind this version of the model does not name.
  Other(u64),
}

impl ResultKind {
  /// Decode `type` as it is numbered on `action: "result"`.
  ///
  /// The **only** constructor, named for its action for the same reason
  /// [`ActivityKind::from_start_type`] is.
  #[must_use]
  pub const fn from_result_type(code: u64) -> Self {
    match code {
      100 => Self::FileLinked,
      101 => Self::BuildLogLine,
      102 => Self::UntrustedPath,
      103 => Self::CorruptedPath,
      104 => Self::SetPhase,
      105 => Self::Progress,
      106 => Self::SetExpected,
      107 => Self::PostBuildLogLine,
      108 => Self::FetchStatus,
      other => Self::Other(other),
    }
  }

  /// The number this kind is written as on `action: "result"`.
  #[must_use]
  pub const fn result_type(self) -> u64 {
    match self {
      Self::FileLinked => 100,
      Self::BuildLogLine => 101,
      Self::UntrustedPath => 102,
      Self::CorruptedPath => 103,
      Self::SetPhase => 104,
      Self::Progress => 105,
      Self::SetExpected => 106,
      Self::PostBuildLogLine => 107,
      Self::FetchStatus => 108,
      Self::Other(code) => code,
    }
  }

  /// A stable word for this kind, used by the golden digests.
  #[must_use]
  pub fn word(self) -> String {
    match self {
      Self::FileLinked => "file-linked".to_owned(),
      Self::BuildLogLine => "build-log-line".to_owned(),
      Self::UntrustedPath => "untrusted-path".to_owned(),
      Self::CorruptedPath => "corrupted-path".to_owned(),
      Self::SetPhase => "set-phase".to_owned(),
      Self::Progress => "progress".to_owned(),
      Self::SetExpected => "set-expected".to_owned(),
      Self::PostBuildLogLine => "post-build-log-line".to_owned(),
      Self::FetchStatus => "fetch-status".to_owned(),
      Self::Other(code) => format!("other({code})"),
    }
  }
}

// ---------------------------------------------------------------------
// fields
// ---------------------------------------------------------------------

/// One element of a `fields` array. The wire mixes strings and integers
/// in one array, so the model does too, and reading a field as the wrong
/// shape returns `None` instead of a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
  /// A string field.
  Text(String),
  /// A non-negative integer field.
  Int(u64),
  /// Something else: a float, a negative number, a null, a nested value.
  Opaque,
}

impl Field {
  /// The field as text, when it is text.
  #[must_use]
  pub fn as_text(&self) -> Option<&str> {
    match self {
      Self::Text(text) => Some(text),
      _ => None,
    }
  }

  /// The field as an integer, when it is one.
  #[must_use]
  pub const fn as_int(&self) -> Option<u64> {
    match self {
      Self::Int(value) => Some(*value),
      _ => None,
    }
  }
}

/// The `fields` array, with accessors that say which shape they want.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields(Vec<Field>);

impl Fields {
  /// Wrap a vector of fields.
  #[must_use]
  pub const fn new(fields: Vec<Field>) -> Self {
    Self(fields)
  }

  /// The field at `index`, if the array is that long.
  #[must_use]
  pub fn get(&self, index: usize) -> Option<&Field> {
    self.0.get(index)
  }

  /// The field at `index` as text.
  #[must_use]
  pub fn text(&self, index: usize) -> Option<&str> {
    self.get(index).and_then(Field::as_text)
  }

  /// The field at `index` as an integer.
  #[must_use]
  pub fn int(&self, index: usize) -> Option<u64> {
    self.get(index).and_then(Field::as_int)
  }

  /// How many fields there are.
  #[must_use]
  pub const fn len(&self) -> usize {
    self.0.len()
  }

  /// Whether there are none.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.0.is_empty()
  }

  /// The fields, in order.
  #[must_use]
  pub const fn all(&self) -> &[Field] {
    self.0.as_slice()
  }
}

// ---------------------------------------------------------------------
// the event
// ---------------------------------------------------------------------

/// An activity began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityStart {
  /// This activity's id.
  pub id:     ActivityId,
  /// Its parent, or `None` when it hangs off the root. The wire writes a
  /// parent of `0`; that is the absence of a parent, not an activity.
  pub parent: Option<ActivityId>,
  /// How loud this activity is.
  pub level:  Verbosity,
  /// The sentence nix would print for it. Empty on the aggregates.
  pub text:   String,
  /// Its kind, decoded in the `start` space.
  pub kind:   ActivityKind,
  /// Whatever `fields` said, typed by kind.
  pub detail: ActivityDetail,
  /// The raw fields, kept so nothing is lost when `detail` is
  /// [`ActivityDetail::Untyped`].
  pub fields: Fields,
}

/// What a `result` carried, decoded in the `result` space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultPayload {
  /// One line the builder wrote to its log.
  BuildLogLine(String),
  /// One line a post-build hook wrote.
  PostBuildLogLine(String),
  /// The build moved to a named phase (`unpackPhase`, `checkPhase`, ...).
  SetPhase(String),
  /// How far along the reporting activity is.
  Progress(Progress),
  /// A total, for an activity kind, reported **by this activity**.
  SetExpected(Expectation),
  /// A path was hard-linked during optimisation.
  FileLinked {
    /// Its size.
    size:   u64,
    /// Its block count.
    blocks: u64,
  },
  /// A path arrived from an untrusted source.
  UntrustedPath(String),
  /// A path failed its hash check.
  CorruptedPath(String),
  /// A fetch reported its status.
  FetchStatus(String),
  /// A result whose fields did not have the shape its kind implies, kept
  /// verbatim rather than guessed at.
  Untyped {
    /// The kind, which was decoded even though the fields were not.
    kind:   ResultKind,
    /// The fields, untouched.
    fields: Fields,
  },
}

impl ResultPayload {
  /// The kind this payload was decoded from.
  #[must_use]
  pub const fn kind(&self) -> ResultKind {
    match self {
      Self::BuildLogLine(_) => ResultKind::BuildLogLine,
      Self::PostBuildLogLine(_) => ResultKind::PostBuildLogLine,
      Self::SetPhase(_) => ResultKind::SetPhase,
      Self::Progress(_) => ResultKind::Progress,
      Self::SetExpected(_) => ResultKind::SetExpected,
      Self::FileLinked { .. } => ResultKind::FileLinked,
      Self::UntrustedPath(_) => ResultKind::UntrustedPath,
      Self::CorruptedPath(_) => ResultKind::CorruptedPath,
      Self::FetchStatus(_) => ResultKind::FetchStatus,
      Self::Untyped { kind, .. } => *kind,
    }
  }

  /// Decode a payload from its kind and fields.
  fn decode(kind: ResultKind, fields: &Fields) -> Self {
    let untyped = || {
      Self::Untyped {
        kind,
        fields: fields.clone(),
      }
    };
    match kind {
      ResultKind::BuildLogLine => {
        fields
          .text(0)
          .map_or_else(untyped, |line| Self::BuildLogLine(line.to_owned()))
      },
      ResultKind::PostBuildLogLine => {
        fields
          .text(0)
          .map_or_else(untyped, |line| Self::PostBuildLogLine(line.to_owned()))
      },
      ResultKind::SetPhase => {
        fields
          .text(0)
          .map_or_else(untyped, |phase| Self::SetPhase(phase.to_owned()))
      },
      ResultKind::UntrustedPath => {
        fields
          .text(0)
          .map_or_else(untyped, |path| Self::UntrustedPath(path.to_owned()))
      },
      ResultKind::CorruptedPath => {
        fields
          .text(0)
          .map_or_else(untyped, |path| Self::CorruptedPath(path.to_owned()))
      },
      ResultKind::FetchStatus => {
        fields
          .text(0)
          .map_or_else(untyped, |status| Self::FetchStatus(status.to_owned()))
      },
      ResultKind::Progress => {
        match (fields.int(0), fields.int(1), fields.int(2), fields.int(3)) {
          (Some(done), Some(expected), Some(running), Some(failed)) => {
            Self::Progress(Progress::new(done, expected, running, failed))
          },
          _ => untyped(),
        }
      },
      ResultKind::SetExpected => {
        match (fields.int(0), fields.int(1)) {
          // `fields[0]` is an **activity** kind, so it is decoded in the
          // `start` space even though it arrives on a `result`. The two
          // spaces meeting inside one payload is exactly why the decoders
          // are named for their action.
          (Some(code), Some(expected)) => {
            Self::SetExpected(Expectation::new(
              ActivityKind::from_start_type(code),
              expected,
            ))
          },
          _ => untyped(),
        }
      },
      ResultKind::FileLinked => {
        match (fields.int(0), fields.int(1)) {
          (Some(size), Some(blocks)) => Self::FileLinked { size, blocks },
          _ => untyped(),
        }
      },
      ResultKind::Other(_) => untyped(),
    }
  }
}

/// One `internal-json` event, with its meaning already decided by the
/// pair `(action, type)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
  /// `action: "msg"`.
  Message(Message),
  /// `action: "start"`.
  ActivityStarted(ActivityStart),
  /// `action: "stop"`.
  ActivityStopped {
    /// The activity that ended.
    id: ActivityId,
  },
  /// `action: "result"`.
  Result {
    /// The activity the result is **about**, which for
    /// [`ResultPayload::SetExpected`] is the aggregate reporting the
    /// total and not the activity whose kind the payload names.
    id:      ActivityId,
    /// What was reported.
    payload: ResultPayload,
  },
}

/// The pair `(action, type)` that decided an event's meaning, as one
/// value.
///
/// Two events are the same *shape* when their discriminants are equal.
/// Because `Start` carries an [`ActivityKind`] and `Result` carries a
/// [`ResultKind`], a build start and a progress report can never compare
/// equal even though both are written `105` on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Discriminant {
  /// `("start", <activity kind>)`.
  Start(ActivityKind),
  /// `("stop", -)`.
  Stop,
  /// `("result", <result kind>)`.
  Result(ResultKind),
  /// `("msg", -)`.
  Message,
}

impl Discriminant {
  /// The action half of the pair.
  #[must_use]
  pub const fn action(self) -> Action {
    match self {
      Self::Start(_) => Action::Start,
      Self::Stop => Action::Stop,
      Self::Result(_) => Action::Result,
      Self::Message => Action::Message,
    }
  }

  /// The `type` half of the pair, when the action has one.
  #[must_use]
  pub const fn type_code(self) -> Option<u64> {
    match self {
      Self::Start(kind) => Some(kind.start_type()),
      Self::Result(kind) => Some(kind.result_type()),
      Self::Stop | Self::Message => None,
    }
  }

  /// A stable word for golden digests, always naming the action first so
  /// the two spaces can never be read as one.
  #[must_use]
  pub fn word(self) -> String {
    match self {
      Self::Start(kind) => format!("start/{}", kind.word()),
      Self::Stop => "stop".to_owned(),
      Self::Result(kind) => format!("result/{}", kind.word()),
      Self::Message => "msg".to_owned(),
    }
  }
}

impl Event {
  /// The pair that decided this event's meaning.
  #[must_use]
  pub const fn discriminant(&self) -> Discriminant {
    match self {
      Self::Message(_) => Discriminant::Message,
      Self::ActivityStarted(start) => Discriminant::Start(start.kind),
      Self::ActivityStopped { .. } => Discriminant::Stop,
      Self::Result { payload, .. } => Discriminant::Result(payload.kind()),
    }
  }

  /// The activity this event concerns, when it concerns one.
  #[must_use]
  pub const fn activity(&self) -> Option<ActivityId> {
    match self {
      Self::Message(_) => None,
      Self::ActivityStarted(start) => Some(start.id),
      Self::ActivityStopped { id } | Self::Result { id, .. } => Some(*id),
    }
  }
}

// ---------------------------------------------------------------------
// the wire
// ---------------------------------------------------------------------

/// The raw record, exactly as the wire writes it.
#[derive(Debug, Deserialize)]
struct WireRecord {
  action:  String,
  #[serde(default)]
  id:      Option<u64>,
  #[serde(default)]
  parent:  Option<u64>,
  #[serde(default)]
  level:   Option<u64>,
  #[serde(default)]
  text:    Option<String>,
  #[serde(default, rename = "type")]
  type_:   Option<u64>,
  #[serde(default)]
  fields:  Option<Vec<serde_json::Value>>,
  #[serde(default)]
  msg:     Option<String>,
  #[serde(default)]
  raw_msg: Option<String>,
  #[serde(default)]
  file:    Option<String>,
  #[serde(default)]
  line:    Option<u64>,
  #[serde(default)]
  column:  Option<u64>,
}

/// Why a `@nix` line did not become an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
  /// The payload was not JSON.
  NotJson(String),
  /// The payload was JSON but not a record with a known `action`.
  UnknownAction(String),
  /// The record's action needs an `id` and did not carry one.
  MissingId(Action),
}

impl core::fmt::Display for Unreadable {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::NotJson(why) => write!(f, "not JSON: {why}"),
      Self::UnknownAction(action) => write!(f, "unknown action `{action}`"),
      Self::MissingId(action) => {
        write!(f, "`{}` carried no id", action.word())
      },
    }
  }
}

impl std::error::Error for Unreadable {}

fn fields_of(values: Option<Vec<serde_json::Value>>) -> Fields {
  Fields::new(
    values
      .unwrap_or_default()
      .into_iter()
      .map(|value| {
        match value {
          serde_json::Value::String(text) => Field::Text(text),
          serde_json::Value::Number(number) => {
            number.as_u64().map_or(Field::Opaque, Field::Int)
          },
          _ => Field::Opaque,
        }
      })
      .collect(),
  )
}

/// Decode the JSON payload of one `@nix` line into an [`Event`].
///
/// # Errors
///
/// Returns [`Unreadable`] when the payload is not JSON, names an action
/// this model does not know, or omits an id an action requires. Nothing
/// here guesses: an undecodable line stays undecoded.
pub fn decode(payload: &str) -> Result<Event, Unreadable> {
  let record: WireRecord = serde_json::from_str(payload)
    .map_err(|error| Unreadable::NotJson(error.to_string()))?;
  let action = Action::from_word(&record.action)
    .ok_or_else(|| Unreadable::UnknownAction(record.action.clone()))?;

  match action {
    Action::Message => {
      Ok(Event::Message(Message {
        level:    Verbosity::from_level(record.level.unwrap_or(0)),
        rendered: record.msg.unwrap_or_default(),
        raw:      record.raw_msg,
        // 31 of the corpus's 39 diagnostics carry `file` as the empty
        // string. An empty string is an absence, not a location.
        position: record.file.filter(|file| !file.is_empty()).map(|file| {
          Position {
            file,
            line: record.line,
            column: record.column,
          }
        }),
      }))
    },
    Action::Stop => {
      let id = record.id.ok_or(Unreadable::MissingId(Action::Stop))?;
      Ok(Event::ActivityStopped {
        id: ActivityId::new(id),
      })
    },
    Action::Result => {
      let id = record.id.ok_or(Unreadable::MissingId(Action::Result))?;
      // Keyed on `("result", type)`: this is the result space.
      let kind = ResultKind::from_result_type(record.type_.unwrap_or(0));
      let fields = fields_of(record.fields);
      Ok(Event::Result {
        id:      ActivityId::new(id),
        payload: ResultPayload::decode(kind, &fields),
      })
    },
    Action::Start => {
      let id = record.id.ok_or(Unreadable::MissingId(Action::Start))?;
      // Keyed on `("start", type)`: this is the activity space.
      let kind = ActivityKind::from_start_type(record.type_.unwrap_or(0));
      let fields = fields_of(record.fields);
      let detail = ActivityDetail::decode(kind, &fields);
      Ok(Event::ActivityStarted(ActivityStart {
        id: ActivityId::new(id),
        parent: record.parent.filter(|p| *p != 0).map(ActivityId::new),
        level: Verbosity::from_level(record.level.unwrap_or(0)),
        text: record.text.unwrap_or_default(),
        kind,
        detail,
        fields,
      }))
    },
  }
}
