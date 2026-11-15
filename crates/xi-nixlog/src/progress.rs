//! Proportions, bound to exactly one activity id, and totals, bound to
//! exactly the activity that reported them.
//!
//! # Why ids are never merged
//!
//! One substitution of a single path reports three progress streams, on
//! three ids, in three different units, at the same time. From
//! `tests/corpus/s02-substitute-remote`:
//!
//! | activity        | unit                     | reaches     |
//! | --------------- | ------------------------ | ----------- |
//! | `file-transfer` | compressed bytes, wire   | 1 189 356   |
//! | `copy-path`     | uncompressed bytes, store| 1 189 320   |
//! | `copy-paths`    | paths                    | 1           |
//!
//! Within each id `done` never exceeds `expected`. Add the `done` columns
//! and add the `expected` columns and the sums disagree by the thirty-six
//! bytes the compressor saved, which a renderer reads as 100.003% and
//! draws as a bar past its own end. The overflow is not in the data; it
//! is created by the merge.
//!
//! So [`ProgressLedger`] has no totalling method. Not a discouraged one,
//! not a `#[deprecated]` one: there is no `total`, no `overall`, no `sum`
//! and no `IntoIterator<Item = Progress>` to fold over. The only route to
//! a *unit-carrying* proportion is [`Tracked::completion`], which is a
//! method on one id's record and which carries that id's [`Unit`] with
//! it.
//!
//! # What is sealed, exactly
//!
//! Precisely this: **no merged proportion can be given a unit.**
//! [`Completion`]'s four fields are private, it has no public
//! constructor and no `Add`, so the only values of that type in
//! existence came from one id's record.
//!
//! What is *not* sealed, and could not be without making the model
//! useless, is arithmetic on the integers themselves.
//! [`Progress::done`] and [`Progress::expected`] are public `u64`, and
//! [`ProgressLedger::of_unit`] hands out a list - so a caller who wants
//! to divide one activity's `done` by another's `expected` can, and will
//! get the 1.000030 overflow above. `of_unit` exists so a renderer can
//! draw the byte channel as *several bars*, not so it can be folded into
//! one; `tests/bdd_progress_per_id.rs::merging_ids_fabricates_an_overflow`
//! performs that merge deliberately, to keep the measurement of what it
//! costs in the suite rather than in a comment.
//!
//! ```compile_fail
//! use xi_nixlog::ProgressLedger;
//! let ledger = ProgressLedger::default();
//! // There is no way to ask the ledger for one number.
//! let _ = ledger.total();
//! ```
//!
//! ```compile_fail
//! use xi_nixlog::{Completion, ProgressLedger};
//! let ledger = ProgressLedger::default();
//! let mut each = ledger.in_stream_order();
//! let (a, b) = (each.next().unwrap(), each.next().unwrap());
//! // Completions do not add, because adding them is the defect.
//! let _ = a.completion().unwrap() + b.completion().unwrap();
//! ```
//!
//! # Why an expectation belongs to its reporter
//!
//! `resSetExpected` carries an activity *kind* in `fields[0]` and arrives
//! on the id of the aggregate reporting it. In both cache captures the
//! expectation naming kind 100 (`copy-path`) arrives on an activity whose
//! own kind is 103 (`copy-paths`). A consumer that attached the total to
//! "the activity whose kind this is" would hang a byte count off the
//! wrong activity, and in a multi-path copy off an arbitrary one of
//! several.
//!
//! [`ReportedExpectation`] therefore has a `reporter` and an `about`, and
//! [`ExpectationLedger`] is keyed by the reporter. There is deliberately
//! no `ExpectationLedger::for_kind` returning an activity.

use core::num::NonZeroU64;
use std::collections::BTreeMap;

use xi_view::Unit;

use crate::{activity::ActivityId, event::ActivityKind};

/// One `resProgress` report: `[done, expected, running, failed]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Progress {
  done:     u64,
  expected: u64,
  running:  u64,
  failed:   u64,
}

impl Progress {
  /// Build a report from the four wire fields.
  #[must_use]
  pub const fn new(
    done: u64,
    expected: u64,
    running: u64,
    failed: u64,
  ) -> Self {
    Self {
      done,
      expected,
      running,
      failed,
    }
  }

  /// How much is finished, in the reporting activity's unit.
  #[must_use]
  pub const fn done(self) -> u64 {
    self.done
  }

  /// How much is expected, in the reporting activity's unit.
  #[must_use]
  pub const fn expected(self) -> u64 {
    self.expected
  }

  /// How many sub-items are in flight.
  #[must_use]
  pub const fn running(self) -> u64 {
    self.running
  }

  /// How many have failed.
  #[must_use]
  pub const fn failed(self) -> u64 {
    self.failed
  }
}

/// A proportion that knows which activity and which unit it belongs to.
///
/// Deliberately not `Add`, not `Sum`, not `AddAssign`: adding two of
/// these is the defect this module exists to prevent, so the operation
/// has no spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Completion {
  activity: ActivityId,
  unit:     Unit,
  done:     u64,
  expected: NonZeroU64,
}

impl Completion {
  /// The activity this proportion is about.
  #[must_use]
  pub const fn activity(self) -> ActivityId {
    self.activity
  }

  /// What the two numbers count.
  #[must_use]
  pub const fn unit(self) -> Unit {
    self.unit
  }

  /// The numerator.
  #[must_use]
  pub const fn done(self) -> u64 {
    self.done
  }

  /// The denominator, which is never zero.
  #[must_use]
  pub const fn expected(self) -> NonZeroU64 {
    self.expected
  }

  /// The proportion, in `0.0 ..= 1.0` for any report nix actually emits.
  ///
  /// The exact numbers stay available as [`done`](Self::done) and
  /// [`expected`](Self::expected); this is the convenience, not the
  /// record.
  #[must_use]
  #[expect(
    clippy::cast_precision_loss,
    reason = "a proportion is approximate by nature, and the exact integers \
              remain readable on the same value"
  )]
  pub fn fraction(self) -> f64 {
    self.done as f64 / self.expected.get() as f64
  }
}

/// Everything known about one activity's progress.
///
/// # Why the kind is an `Option`
///
/// A `resProgress` can arrive before the `start` that says what its
/// activity *is*: the stream is incremental, a live surface can be
/// attached to the middle of one, and `xi-deploy` already reattaches to
/// a run in flight. Until the start is seen the kind is genuinely not
/// known, and `ActivityKind::Unknown` cannot say so - `actUnknown` is
/// `0` on the wire and a real kind an activity can have. So the absence
/// is an absence, exactly as [`Tracked::completion`] makes a missing
/// total `None` rather than nought per cent.
///
/// The record is repaired the moment the start arrives, so this is
/// `None` only for an activity whose start this stream never carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
  activity: ActivityId,
  kind:     Option<ActivityKind>,
  latest:   Progress,
  peak:     Progress,
  reports:  usize,
}

impl Tracked {
  /// The activity this record is about.
  #[must_use]
  pub const fn activity(&self) -> ActivityId {
    self.activity
  }

  /// The kind of activity reporting, which is what fixes the unit, or
  /// `None` when no `start` for this id has been seen.
  #[must_use]
  pub const fn kind(&self) -> Option<ActivityKind> {
    self.kind
  }

  /// What this activity's numbers count, or `None` while the kind is
  /// unknown.
  ///
  /// Not `Unit::Items`: a renderer handed `items` for a 1.1 MiB
  /// download draws "3/10 items" with total conviction, and nothing in
  /// the value says it was a guess.
  #[must_use]
  pub const fn unit(&self) -> Option<Unit> {
    match self.kind {
      Some(kind) => Some(kind.progress_unit()),
      None => None,
    }
  }

  /// The most recent report.
  #[must_use]
  pub const fn latest(&self) -> Progress {
    self.latest
  }

  /// The highest `done` and `expected` seen, which is what a finished
  /// activity's summary should quote: the final report of a completed
  /// copy is sometimes a reset to zero.
  #[must_use]
  pub const fn peak(&self) -> Progress {
    self.peak
  }

  /// How many reports arrived.
  #[must_use]
  pub const fn reports(&self) -> usize {
    self.reports
  }

  /// The latest proportion, or `None` when no total has arrived yet or
  /// the unit is still unknown.
  ///
  /// An activity whose `expected` is still zero is *indeterminate*, not
  /// zero per cent. Returning `None` is how that stays a different
  /// thing - and a [`Completion`] carries a [`Unit`], so an activity
  /// whose kind has not been seen has no completion to offer either.
  #[must_use]
  pub fn completion(&self) -> Option<Completion> {
    let unit = self.unit()?;
    NonZeroU64::new(self.latest.expected()).map(|expected| {
      Completion {
        activity: self.activity,
        unit,
        done: self.latest.done(),
        expected,
      }
    })
  }

  /// Whether `done` ever exceeded `expected` on this id.
  ///
  /// Across the whole 43-capture corpus this is false everywhere, which
  /// is the measurement behind "the overflow is created by the merge".
  #[must_use]
  pub const fn ever_overflowed(&self) -> bool {
    self.peak.done() > self.peak.expected()
  }
}

/// Progress, kept per activity id and never combined.
#[derive(Debug, Clone, Default)]
pub struct ProgressLedger {
  per_activity: BTreeMap<ActivityId, Tracked>,
  order:        Vec<ActivityId>,
}

impl ProgressLedger {
  /// An empty ledger.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Record one report against one activity.
  ///
  /// `kind` is `None` when the graph has not seen this id's `start`
  /// yet. A later report, or [`learn_kind`](Self::learn_kind), fills it
  /// in; a kind once known is never replaced, because an activity does
  /// not change what it is.
  pub fn observe(
    &mut self,
    activity: ActivityId,
    kind: Option<ActivityKind>,
    progress: Progress,
  ) {
    if !self.per_activity.contains_key(&activity) {
      self.order.push(activity);
      self.per_activity.insert(activity, Tracked {
        activity,
        kind,
        latest: progress,
        peak: progress,
        reports: 0,
      });
    }
    let Some(entry) = self.per_activity.get_mut(&activity) else {
      return;
    };
    if entry.kind.is_none() {
      entry.kind = kind;
    }
    entry.latest = progress;
    entry.peak = Progress::new(
      entry.peak.done().max(progress.done()),
      entry.peak.expected().max(progress.expected()),
      entry.peak.running().max(progress.running()),
      entry.peak.failed().max(progress.failed()),
    );
    entry.reports += 1;
  }

  /// Tell the ledger what an id's activity is, now that its `start` has
  /// been seen.
  ///
  /// This is the repair half of the `None` above: a record opened by a
  /// report that overtook its start stops reading "kind not known" the
  /// moment the start arrives, rather than waiting for a further report
  /// that may never come.
  pub fn learn_kind(&mut self, activity: ActivityId, kind: ActivityKind) {
    if let Some(entry) = self.per_activity.get_mut(&activity)
      && entry.kind.is_none()
    {
      entry.kind = Some(kind);
    }
  }

  /// One activity's record.
  #[must_use]
  pub fn get(&self, activity: ActivityId) -> Option<&Tracked> {
    self.per_activity.get(&activity)
  }

  /// Every record, in the order its activity first reported.
  pub fn in_stream_order(&self) -> impl Iterator<Item = &Tracked> {
    self.order.iter().filter_map(|id| self.per_activity.get(id))
  }

  /// Every record whose numbers are in one unit.
  ///
  /// This exists so a renderer can draw "the byte channel" without ever
  /// being handed two units in one list; it still returns one record per
  /// activity, because two activities in the same unit are still two
  /// activities.
  pub fn of_unit(&self, unit: Unit) -> impl Iterator<Item = &Tracked> {
    self
      .in_stream_order()
      .filter(move |t| t.unit() == Some(unit))
  }

  /// How many activities reported progress.
  #[must_use]
  pub fn len(&self) -> usize {
    self.per_activity.len()
  }

  /// Whether none did.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.per_activity.is_empty()
  }
}

/// A total, as the payload spelled it: a kind and a number, with no
/// activity attached.
///
/// An [`Expectation`] on its own cannot be placed. It becomes placeable
/// only once the reporting activity is known, which is what
/// [`ReportedExpectation`] carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Expectation {
  about:    ActivityKind,
  expected: u64,
}

impl Expectation {
  /// Build a total from the payload's two fields.
  #[must_use]
  pub const fn new(about: ActivityKind, expected: u64) -> Self {
    Self { about, expected }
  }

  /// The activity *kind* the total is about. Not an activity: the
  /// payload names a kind, and a kind is not a thing a number can hang
  /// off.
  #[must_use]
  pub const fn about(self) -> ActivityKind {
    self.about
  }

  /// The total.
  #[must_use]
  pub const fn expected(self) -> u64 {
    self.expected
  }
}

/// A total, attached to the activity that reported it.
///
/// `reporter` is the activity the `result` arrived on - the aggregate.
/// `about` is the kind named in the payload. They are different fields
/// because in the corpus they are different things: the copy-path total
/// is reported by a copy-paths aggregate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedExpectation {
  /// The activity that reported the total.
  pub reporter:      ActivityId,
  /// That activity's own kind, which is usually *not* `about`, or
  /// `None` when this stream has not carried the reporter's `start`.
  pub reporter_kind: Option<ActivityKind>,
  /// The activity kind the total is about.
  pub about:         ActivityKind,
  /// The total itself.
  pub expected:      u64,
}

impl ReportedExpectation {
  /// What the total counts, taken from the kind it is **about**.
  ///
  /// The copy-path total is a byte count, not a path count: 288 for a
  /// 288-byte payload and 1 189 320 for a 1.1 MiB one. Reading it as
  /// paths would claim a million paths were being copied.
  #[must_use]
  pub const fn unit(&self) -> Unit {
    self.about.progress_unit()
  }

  /// Whether the reporting activity's own kind differs from the kind the
  /// payload names, which in this corpus it always does.
  #[must_use]
  pub fn is_reported_by_an_aggregate(&self) -> bool {
    self
      .reporter_kind
      .is_some_and(|kind| kind != self.about && kind.is_aggregate())
  }
}

/// Totals, keyed by the activity that reported them.
#[derive(Debug, Clone, Default)]
pub struct ExpectationLedger {
  entries: BTreeMap<(ActivityId, u64), ReportedExpectation>,
  order:   Vec<(ActivityId, u64)>,
}

impl ExpectationLedger {
  /// An empty ledger.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Record a total against the activity that reported it.
  ///
  /// Later reports replace earlier ones for the same `(reporter, kind)`
  /// pair; nix revises a total as it learns more, and the last word is
  /// the one that was true.
  pub fn observe(
    &mut self,
    reporter: ActivityId,
    reporter_kind: Option<ActivityKind>,
    expectation: Expectation,
  ) {
    let key = (reporter, expectation.about().start_type());
    if !self.entries.contains_key(&key) {
      self.order.push(key);
    }
    let known = reporter_kind
      .or_else(|| self.entries.get(&key).and_then(|entry| entry.reporter_kind));
    self.entries.insert(key, ReportedExpectation {
      reporter,
      reporter_kind: known,
      about: expectation.about(),
      expected: expectation.expected(),
    });
  }

  /// Tell the ledger what a reporter's activity is, now that its
  /// `start` has been seen.
  ///
  /// The mirror of [`ProgressLedger::learn_kind`], and for the same
  /// reason: a total can be reported before the aggregate reporting it
  /// has started.
  pub fn learn_kind(&mut self, reporter: ActivityId, kind: ActivityKind) {
    for entry in self.entries.values_mut() {
      if entry.reporter == reporter && entry.reporter_kind.is_none() {
        entry.reporter_kind = Some(kind);
      }
    }
  }

  /// The totals one activity reported.
  pub fn reported_by(
    &self,
    reporter: ActivityId,
  ) -> impl Iterator<Item = &ReportedExpectation> {
    self
      .in_stream_order()
      .filter(move |entry| entry.reporter == reporter)
  }

  /// The totals about one activity kind, each still naming its reporter.
  ///
  /// Note the return type: an iterator of [`ReportedExpectation`], never
  /// a bare number and never an activity id. A caller that wants "the
  /// copy-path total" is handed the reporter along with it, so the
  /// question "whose total is this" cannot go unanswered.
  pub fn about(
    &self,
    kind: ActivityKind,
  ) -> impl Iterator<Item = &ReportedExpectation> {
    self
      .in_stream_order()
      .filter(move |entry| entry.about == kind)
  }

  /// Every total, in the order it was first reported.
  pub fn in_stream_order(&self) -> impl Iterator<Item = &ReportedExpectation> {
    self.order.iter().filter_map(|key| self.entries.get(key))
  }

  /// How many totals there are.
  #[must_use]
  pub fn len(&self) -> usize {
    self.entries.len()
  }

  /// Whether there are none.
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.entries.is_empty()
  }
}
