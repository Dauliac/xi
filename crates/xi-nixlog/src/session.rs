//! One invocation's stream, folded into a model.
//!
//! # What a line can be
//!
//! Three things, and the model says which:
//!
//! * an **event**, which is a `@nix ` line whose JSON decoded;
//! * a **foreign** line, which is the command's own stdout arriving on the same
//!   pipe. `nix flake show` writes its tree there, so a reader that assumed
//!   every line was JSON would throw away the answer;
//! * an **unreadable** line, which carried the prefix but did not decode. It is
//!   kept with the reason, never silently dropped: a stream the model cannot
//!   read is a fact about the model.
//!
//! # What the fold does
//!
//! It is the only place where a result's id is joined to the activity
//! graph, and therefore the only place that knows a progress report's
//! unit. Everything downstream reads [`Session`] and never the raw lines.

use std::collections::BTreeMap;

use crate::{
  activity::{ActivityGraph, ActivityId, ActivityNode},
  ansi,
  event::{
    ActivityKind,
    Discriminant,
    Event,
    PREFIX,
    ResultPayload,
    Unreadable,
    decode,
  },
  message::Message,
  progress::{ExpectationLedger, ProgressLedger},
};

/// One line of a captured stream, classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
  /// A `@nix ` line that decoded.
  Event(Event),
  /// A line with no `@nix ` prefix: the command's own output.
  Foreign(String),
  /// A `@nix ` line that did not decode, kept with the reason.
  Unreadable {
    /// The payload after the prefix.
    payload: String,
    /// Why it did not decode.
    because: Unreadable,
  },
}

/// Classify one line of a captured stream.
#[must_use]
pub fn classify(line: &str) -> Line {
  line.strip_prefix(PREFIX).map_or_else(
    || Line::Foreign(line.to_owned()),
    |payload| {
      match decode(payload) {
        Ok(event) => Line::Event(event),
        Err(because) => {
          Line::Unreadable {
            payload: payload.to_owned(),
            because,
          }
        },
      }
    },
  )
}

/// A line the model could not read, kept so the gap is countable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableLine {
  /// Which line of the capture, one-based.
  pub number:  usize,
  /// The payload after the prefix.
  pub payload: String,
  /// Why it did not decode.
  pub because: Unreadable,
}

/// A line the command wrote to its own stdout, kept in stream order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignLine {
  /// Which line of the capture, one-based.
  pub number: usize,
  /// The line, escapes intact.
  pub text:   String,
}

impl ForeignLine {
  /// The line as plain text, by interpreting its escapes.
  #[must_use]
  pub fn plain(&self) -> String {
    ansi::render(&self.text)
  }
}

/// Everything one invocation's stream said.
#[derive(Debug, Clone, Default)]
pub struct Session {
  graph:        ActivityGraph,
  progress:     ProgressLedger,
  expectations: ExpectationLedger,
  messages:     Vec<Message>,
  foreign:      Vec<ForeignLine>,
  unreadable:   Vec<UnreadableLine>,
  shapes:       BTreeMap<Discriminant, usize>,
  events:       usize,
  lines:        usize,
  untyped:      usize,
}

impl Session {
  /// An empty session.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Fold a whole capture.
  ///
  /// Every line of the capture is folded, blank ones included, because
  /// [`ForeignLine::number`] and [`UnreadableLine::number`] are the
  /// numbers an operator counts down a 7 000-line file with. Skipping a
  /// blank line would silently shift every number after it.
  ///
  /// The *one* element that is not a line is the empty tail a trailing
  /// newline produces, and it is dropped by position rather than by
  /// being empty.
  #[must_use]
  pub fn read(input: &str) -> Self {
    let mut session = Self::new();
    let mut parts: Vec<&str> = input.split('\n').collect();
    if parts.last().is_some_and(|tail| tail.is_empty()) {
      parts.pop();
    }
    for line in parts {
      session.observe_line(line.trim_end_matches('\r'));
    }
    session
  }

  /// Fold one line, returning how it was classified.
  pub fn observe_line(&mut self, line: &str) -> Line {
    self.lines += 1;
    let classified = classify(line);
    match &classified {
      Line::Event(event) => self.observe(event.clone()),
      Line::Foreign(text) => {
        self.foreign.push(ForeignLine {
          number: self.lines,
          text:   text.clone(),
        });
      },
      Line::Unreadable { payload, because } => {
        self.unreadable.push(UnreadableLine {
          number:  self.lines,
          payload: payload.clone(),
          because: because.clone(),
        });
      },
    }
    classified
  }

  /// Fold one already-decoded event.
  pub fn observe(&mut self, event: Event) {
    self.events += 1;
    *self.shapes.entry(event.discriminant()).or_insert(0) += 1;
    match event {
      Event::Message(message) => self.messages.push(message),
      Event::ActivityStarted(start) => {
        let (id, kind) = (start.id, start.kind);
        self.graph.open(start);
        // A `result` can arrive before the `start` it belongs to - the
        // stream is incremental and a live surface may be attached to
        // the middle of one. The ledgers are told the kind the moment
        // the graph learns it, so a record opened before its start is
        // repaired rather than left reading `unknown` for ever.
        self.progress.learn_kind(id, kind);
        self.expectations.learn_kind(id, kind);
      },
      Event::ActivityStopped { id } => self.graph.close(id),
      Event::Result { id, payload } => self.observe_result(id, payload),
    }
  }

  /// The kind of the activity a result arrived on, or `None` when no
  /// `start` for it has been seen yet.
  ///
  /// The activity graph is the only thing that knows it, which is why
  /// progress cannot be given its unit before this join happens.
  ///
  /// `None` and not [`ActivityKind::Unknown`]: `actUnknown` is `0` on
  /// the wire and a real kind an activity can genuinely have, so using
  /// it as the fallback would make "this activity never started" and
  /// "this activity is of the unknown kind" the same answer.
  fn kind_of(&self, id: ActivityId) -> Option<ActivityKind> {
    self.graph.get(id).map(ActivityNode::kind)
  }

  fn observe_result(&mut self, id: ActivityId, payload: ResultPayload) {
    match payload {
      ResultPayload::Progress(progress) => {
        let kind = self.kind_of(id);
        self.progress.observe(id, kind, progress);
      },
      ResultPayload::SetExpected(expectation) => {
        // The total belongs to `id`, the activity that REPORTED it, not
        // to some activity of `expectation.about()`. That is the whole
        // of requirement 3.5, and it is one line because the ledger's
        // key makes any other arrangement unspellable.
        let kind = self.kind_of(id);
        self.expectations.observe(id, kind, expectation);
      },
      ResultPayload::SetPhase(phase) => self.graph.set_phase(id, phase),
      ResultPayload::BuildLogLine(line)
      | ResultPayload::PostBuildLogLine(line) => self.graph.push_log(id, line),
      // A payload whose fields are the wrong arity decodes as
      // `Untyped`, which keeps the data on the `Event` but places it in
      // no ledger. Counting it here is what stops the shape census and
      // the ledgers disagreeing with nothing recording why: a future
      // nix that adds a fifth field to `resProgress` would otherwise
      // drain `progress()` while `shapes()` stayed flat.
      ResultPayload::Untyped { .. } => self.untyped += 1,
      ResultPayload::FileLinked { .. }
      | ResultPayload::UntrustedPath(_)
      | ResultPayload::CorruptedPath(_)
      | ResultPayload::FetchStatus(_) => {},
    }
  }

  /// The activities and their `parent` edges.
  #[must_use]
  pub const fn graph(&self) -> &ActivityGraph {
    &self.graph
  }

  /// Progress, per activity id.
  #[must_use]
  pub const fn progress(&self) -> &ProgressLedger {
    &self.progress
  }

  /// Totals, per reporting activity.
  #[must_use]
  pub const fn expectations(&self) -> &ExpectationLedger {
    &self.expectations
  }

  /// Every `msg`, in order.
  #[must_use]
  pub const fn messages(&self) -> &[Message] {
    self.messages.as_slice()
  }

  /// The messages that carry a `raw_msg`, which is how the wire marks a
  /// diagnostic.
  pub fn diagnostics(&self) -> impl Iterator<Item = &Message> {
    self.messages.iter().filter(|m| m.is_diagnostic())
  }

  /// The command's own stdout lines, in stream order.
  #[must_use]
  pub const fn foreign(&self) -> &[ForeignLine] {
    self.foreign.as_slice()
  }

  /// The `@nix` lines that did not decode.
  #[must_use]
  pub const fn unreadable(&self) -> &[UnreadableLine] {
    self.unreadable.as_slice()
  }

  /// How many events were folded.
  #[must_use]
  pub const fn events(&self) -> usize {
    self.events
  }

  /// How many `result` payloads decoded but matched no typed shape.
  ///
  /// These are counted in [`shapes`](Self::shapes) - the wire said what
  /// they were - but they are in no ledger, because their fields did
  /// not have the arity the shape requires. A non-zero count here is
  /// the one place that disagreement is visible.
  #[must_use]
  pub const fn untyped_results(&self) -> usize {
    self.untyped
  }

  /// How many lines were read.
  #[must_use]
  pub const fn lines(&self) -> usize {
    self.lines
  }

  /// How many events of each `(action, type)` pair arrived.
  ///
  /// Keyed by [`Discriminant`], so the build starts and the progress
  /// reports that share the number 105 are two entries and can never
  /// collapse into one.
  #[must_use]
  pub const fn shapes(&self) -> &BTreeMap<Discriminant, usize> {
    &self.shapes
  }

  /// How many events carried one particular pair.
  #[must_use]
  pub fn count_of(&self, shape: Discriminant) -> usize {
    self.shapes.get(&shape).copied().unwrap_or(0)
  }
}
