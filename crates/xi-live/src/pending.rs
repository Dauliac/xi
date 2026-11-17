//! Complete lines, and the tail that is not one yet.
//!
//! > "An unterminated line MUST NOT be written into a frame."
//!
//! A producer writes whenever it likes and a frame is committed on a
//! clock, so the two cuts never line up: at the instant a frame is
//! composed, the last thing the producer wrote is as likely as not to be
//! half a line. Writing it anyway corrupts both - the half line gets a
//! block drawn into it, and the other half arrives after the block and
//! reads as a new line of its own.
//!
//! The rule is therefore structural rather than checked. [`LogLine`] has
//! **no public constructor at all**: the only way to obtain one is to
//! feed terminated text to [`Pending`], and
//! [`Region::commit`](crate::Region::commit) accepts nothing else. There
//! is no spelling of "commit this string" to get wrong, because there is
//! no such spelling.
//!
//! [`Pending::take`] is crate-private for a second reason, and it is a
//! hazard rather than an invariant: a frame can be refused by the
//! repaint floor, and a caller that had already drained its queue to
//! hand it over would have dropped those lines on the floor with it. The
//! region drains the queue if and only if it writes.
//!
//! # What this is not
//!
//! The tail is **kept**, not dropped: [`Pending::partial`] hands it back
//! so the grace timer that retires it can be built on top without this
//! type growing a clock. Deciding what to do about a tail that outlives
//! `partial.grace` belongs to
//! [`Region::commit`](crate::Region::commit), which is the only thing
//! here that is told the time.
//!
//! # Why a counter, and not the tail's text
//!
//! The grace timer has to tell "the same half-written line, still
//! half-written" from "that one finished and another began", and it
//! only gets to look once per frame. The text cannot answer: a tail
//! grows as the producer writes more of it, so `"half a li"` becoming
//! `"half a line"` is the first case, while `"half a li"` becoming
//! `"other"` is the second and both are just a different string. Two
//! frames apart, a tail that completed and a fresh one that started can
//! also leave the text unchanged outright.
//!
//! So [`Pending::partial_starts`] counts tails rather than describing
//! one. A counter that only ever goes up is the smallest thing that
//! makes "is this the tail I was timing?" answerable, and getting it
//! wrong retires a healthy region a quarter of a second early.
//!
//! # The limit of "byte-exact", stated here rather than discovered
//!
//! This crate is `str`-shaped end to end, because the ladder is: every
//! renderer below the facade writes into a [`core::fmt::Write`]. So a
//! producer that emits invalid UTF-8 has already been lossily decoded
//! before it reaches [`Pending::feed`], and the passthrough claim is
//! "every byte of a decoded line, including its control codes and its
//! carriage return, survives unexamined" rather than "every byte the
//! producer wrote".
//!
//! The difference is visible rather than theoretical, which is why the
//! corpus carries it: the C1 CSI introducer is one byte, `0x9B`, on the
//! wire and two bytes of UTF-8 by the time it arrives here. The decode
//! above this crate has already changed the stream; this crate's promise
//! is that it changes it no further. `tests/bdd_passthrough.rs` asserts
//! it in `the_byte_claim_is_about_a_decoded_line`.
//!
//! [`feed`](Pending::feed) is therefore the whole of the entry point, it
//! takes a `&str`, and there is no byte-shaped sibling beside it. That
//! is not an omission: a `feed_bytes` would have to decide what to do
//! about an invalid sequence, and every answer to that question -
//! replace, drop, defer - is a reinterpretation of another program's
//! output made one layer too low to be seen.

/// One line that is known to be whole.
///
/// Holds its terminator. A frame is a sequence of writes with no cursor
/// movement between them, so the newline that ends a line is what makes
/// the next one start in column zero; stripping it here would mean
/// putting it back at the one call site that can least afford to forget.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LogLine(String);

impl LogLine {
  /// The line, terminator included.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// A producer's output, split into the lines that are finished and the
/// tail that is not.
///
/// Fed as often as the producer writes, drained once per frame.
#[derive(Debug, Clone, Default)]
pub struct Pending {
  ready:  Vec<LogLine>,
  tail:   String,
  starts: u64,
  fed:    u64,
}

impl Pending {
  /// Nothing fed yet.
  #[must_use]
  pub const fn new() -> Self {
    Self {
      ready:  Vec::new(),
      tail:   String::new(),
      starts: 0,
      fed:    0,
    }
  }

  /// Take `text` from the producer.
  ///
  /// Every `\n` closes a line. What follows the last one is kept as the
  /// tail and is not a line until a later `feed` terminates it, which is
  /// the case this type exists for: a producer writing `"a\nb"` has
  /// finished one line and started another, and nothing here can tell
  /// which.
  pub fn feed(&mut self, text: &str) {
    let written = u64::try_from(text.len()).unwrap_or(u64::MAX);
    self.fed = self.fed.saturating_add(written);
    for part in text.split_inclusive('\n') {
      if part.ends_with('\n') {
        let mut line = core::mem::take(&mut self.tail);
        line.push_str(part);
        self.ready.push(LogLine(line));
      } else {
        if self.tail.is_empty() {
          // A tail begins. `split_inclusive` never yields an empty
          // segment, so reaching this arm with an empty tail is exactly
          // the empty-to-occupied transition and nothing else.
          self.starts = self.starts.saturating_add(1);
        }
        self.tail.push_str(part);
      }
    }
  }

  /// Every complete line waiting to be written, oldest first.
  ///
  /// Read-only. Draining is [`Region::commit`](crate::Region::commit)'s,
  /// so that a frame refused by the repaint floor cannot cost the
  /// caller its queue.
  #[must_use]
  pub fn queued(&self) -> &[LogLine] {
    &self.ready
  }

  /// Hand over every complete line, leaving the tail behind.
  pub(crate) fn take(&mut self) -> Vec<LogLine> {
    core::mem::take(&mut self.ready)
  }

  /// The unterminated tail, empty when the producer stopped on a line
  /// boundary.
  ///
  /// Exposed for task 6.2's grace timer, which needs to know *what* is
  /// half-written in order to say so, not only that something is.
  #[must_use]
  pub fn partial(&self) -> &str {
    &self.tail
  }

  /// Whether a line is half-written.
  #[must_use]
  pub const fn is_partial(&self) -> bool {
    !self.tail.is_empty()
  }

  /// How many unterminated tails have begun over this producer's life.
  ///
  /// Rises by one each time the tail goes from empty to occupied, and
  /// never falls. Two observations of a non-empty tail belong to the
  /// same half-written line if and only if this number is the same at
  /// both, which is the question the grace timer in
  /// [`Region::commit`](crate::Region::commit) asks and the one
  /// [`partial`](Self::partial) cannot answer. See this module's
  /// documentation for why the text does not serve.
  ///
  /// The limit, stated rather than discovered: this number identifies a
  /// tail *within one `Pending`*. A caller that swaps in a different
  /// `Pending` under a live region has swapped producers, and the
  /// region's timer is then comparing two counters that were never the
  /// same sequence. Nothing here can detect that, and nothing should
  /// try: a region and the producer it is drawing for are one pairing
  /// for the length of a run.
  ///
  /// Saturating at `u64::MAX`, which a producer reaches after writing
  /// eighteen quintillion unterminated lines and which would then stop
  /// the grace timer from ever restarting. Wrapping would instead stop
  /// it from firing once, and a wrong answer that stays wrong is easier
  /// to find than one that comes back.
  #[must_use]
  pub const fn partial_starts(&self) -> u64 {
    self.starts
  }

  /// How many bytes the producer has written over its life.
  ///
  /// Rises by the length of every [`feed`](Self::feed) and never falls.
  /// Silence is this number holding still between two commits, and that
  /// is the whole of why it exists: the stall timer in
  /// [`Region::commit`](crate::Region::commit) gets to look once per
  /// frame, and none of the other observables here can answer it.
  /// [`queued`](Self::queued) empties when a frame drains it, so a quiet
  /// producer and a busy one both show an empty queue the commit after
  /// a draw. [`partial_starts`](Self::partial_starts) counts tails
  /// beginning, so a producer writing one enormous unterminated line for
  /// a minute never moves it, and a build that is talking would be
  /// reported as stalled.
  ///
  /// **Bytes rather than feeds.** A `feed("")` is not output and must not
  /// reset the clock, and counting calls would let a caller polling an
  /// empty pipe hold a stall off forever. Counting bytes makes "the
  /// producer wrote something" the exact condition, which is the
  /// condition the requirement names.
  ///
  /// **A length rather than the text.** The same argument
  /// [`partial_starts`](Self::partial_starts) makes: two observations of
  /// the same bytes are indistinguishable from a producer that wrote the
  /// same line twice, and the second one is not silence.
  ///
  /// The same limit [`partial_starts`](Self::partial_starts) states
  /// applies: this counts *this* `Pending`'s life. A caller that swaps
  /// a different one in under a live region has swapped producers, and
  /// the region is then comparing two counters that were never the same
  /// sequence. Nothing here can detect it and nothing should try.
  ///
  /// Saturating at `u64::MAX`, where a producer arrives after writing
  /// sixteen exabytes, and where the counter would then stop moving and
  /// every later frame would read as a stall. Stated rather than hidden,
  /// on the same terms as the other counter here: the failure is a
  /// warning that is wrong and stays wrong, which is the kind that gets
  /// found.
  #[must_use]
  pub const fn fed(&self) -> u64 {
    self.fed
  }
}
