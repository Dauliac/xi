//! The composition root's half of the live region.
//!
//! Beads xi-jejm and xi-pxlh. Three things live here and nowhere else,
//! because each one is a fact about the host and every layer below this
//! is forbidden to read it:
//!
//! * [`environment`] turns the process into an [`Environment`]. `xi-tokens`
//!   refuses to do this itself, and says so in a test named "the cascade reads
//!   its inputs from a value, never from the process": if
//!   `Capabilities::detect` read `std::env` or `isatty`, "every test of it
//!   would need a serialised global and the composition root would have been
//!   smuggled downward".
//! * [`Host`] implements [`Composer`], which `xi-live` declares and
//!   deliberately never implements. Its doc comment names this crate:
//!   "Implemented by the composition root, which is the only layer that may
//!   read an `ioctl`."
//! * [`Driver`] owns the [`Region`], so the crates that spawn `nix` can hand
//!   over lines without naming a renderer.
//!
//! # Why `rustix` and not `terminal_size`
//!
//! The size needs a syscall and the obvious crate for it is banned.
//! `terminal_size` is in the architecture gate's presentation set, so it
//! may live only in `xi-tokens`, `xi-ui` or `xi-live`, and all three
//! refuse it: `xi-tokens` by an allow-list of exactly one dependency,
//! `xi-live` because its own module doc says "the manifest still names no
//! `terminal_size`, which was the part of task 6.1's note that was about
//! the dependency rather than about the shape".
//!
//! `rustix` is not a presentation crate. It wraps a syscall and has no
//! opinion about layout, colour or width, which is what the banned set is
//! actually about. The gate agrees: with `rustix` here, the presentation
//! class reports zero violations.
//!
//! The distinction is worth keeping in view, because getting it wrong once
//! cost this bead a round. `xi-live` is *permitted* a terminal crate by
//! the gate, and is *refused* one by its own design. Permitted is not
//! intended, and the gate is a floor rather than the design.

use std::{env, io::IsTerminal as _, time::Instant};

use xi_core::{
  nixlog::Monitor,
  sink::{Sink, Stream},
  steps::StepBoard,
};
use xi_live::{Composer, Pending, Pinned, Region, Stall, Terminal, Unopened};
use xi_tokens::{Capabilities, Environment, Measure};
use xi_view::{
  Band,
  Block,
  Board,
  KeyVal,
  Outcome,
  Plain,
  Value,
  View,
  ViewName,
};

/// Read this process and answer the five questions the cascade asks.
///
/// Separated from [`read`] so the part that touches the host is one line
/// and the part with rules in it is testable without one.
#[must_use]
pub fn environment() -> Environment {
  read(std::io::stderr().is_terminal(), |name| env::var(name).ok())
}

/// The rules, over answers somebody else obtained.
///
/// `stderr` rather than stdout, because the pinned region and every
/// diagnostic go to stderr; a build whose stdout is piped into a file is
/// still a build an operator is watching.
fn read(
  stderr_is_tty: bool,
  var: impl Fn(&str) -> Option<String>,
) -> Environment {
  Environment {
    stderr_is_tty,
    term: var("TERM"),
    term_program: var("TERM_PROGRAM"),
    // Present and non-empty, whatever the value. `NO_COLOR=0` suppresses
    // and `NO_COLOR=` does not: the convention is about presence, not
    // truth. See the field's own doc in `xi-tokens`.
    no_color: var("NO_COLOR").is_some_and(|value| !value.is_empty()),
    // The same presence rule, minus the one value the convention calls
    // out as meaning "no".
    clicolor_force: var("CLICOLOR_FORCE")
      .is_some_and(|value| !value.is_empty() && value != "0"),
  }
}

/// The terminal's size, read now.
///
/// `None` when stderr is not a terminal, or when the `ioctl` fails, which
/// is the same answer for the caller: there is no size to lay out to.
///
/// One line, so that the part which touches the host holds no rules and
/// the parts which hold rules ([`winsize_of`], [`sized`]) touch no host.
fn winsize() -> Option<(u16, u16)> {
  winsize_of(
    rustix::termios::tcgetwinsize(std::io::stderr())
      .ok()
      .map(|size| (size.ws_col, size.ws_row)),
  )
}

/// Reject a size no layout can use.
///
/// A terminal that does not know its own size reports zero, and laying
/// out to zero columns is worse than laying out to the fallback.
const fn winsize_of(raw: Option<(u16, u16)>) -> Option<(u16, u16)> {
  match raw {
    Some((columns, rows)) if columns > 0 && rows > 0 => Some((columns, rows)),
    _ => None,
  }
}

/// Turn a size, or the absence of one, into the value `xi-live` asks for.
fn sized(raw: Option<(u16, u16)>) -> Terminal {
  raw.map_or_else(
    || Terminal::of(Measure::FALLBACK, 24),
    |(columns, rows)| Terminal::of(Measure::columns(columns), rows),
  )
}

/// The host, as [`xi-live`](xi_live) asks to see it.
///
/// Holds no size. That is the whole point: [`Composer::terminal`] is
/// "called twice per attempt, once before composing and once after, so an
/// implementation that caches a size across the two calls defeats the
/// re-check". There is no field here to cache one in, so the re-check
/// cannot be defeated by a later edit either.
pub struct Host {
  /// What the build has said so far, as a drawable summary.
  ///
  /// A `String` and not a model, because this type's job is to hold the
  /// *latest* thing worth showing rather than to own the parse. The
  /// caller replaces it; this never accumulates.
  headline: String,
  /// How many lines of producer output have gone past, which is the one
  /// number an operator uses to tell a stuck build from a quiet one.
  seen:     u64,
}

impl Host {
  /// A composer with nothing to say yet.
  #[must_use]
  pub fn new() -> Self {
    Self {
      headline: "starting".to_owned(),
      seen:     0,
    }
  }

  /// Replace the headline and count one more line.
  pub fn observed(&mut self, headline: &str) {
    self.seen += 1;
    if !headline.is_empty() {
      self.headline.clear();
      self.headline.push_str(headline);
    }
  }

  /// The view the pinned block draws.
  fn view(&self, stall: Option<&Stall>) -> View {
    let mut rows = KeyVal::new()
      .with("doing", Value::Text(self.headline.clone()))
      .with("lines", Value::Count {
        n:    self.seen,
        unit: "seen".to_owned(),
      });

    // The marker is the region's to notice and this type's to place,
    // which is the division `Composer::compose` describes: `xi-live`
    // "can say the producer went quiet and what it last said, and
    // cannot say which derivation that was".
    if let Some(stall) = stall {
      rows = rows.with(
        "quiet",
        Value::Text(format!("{}s", stall.silence().as_secs())),
      );
    }

    View::board(ViewName::StatusReport, Board {
      bands: vec![Band {
        label:  "building".to_owned(),
        blocks: vec![Block::KeyVal(rows)],
      }],
    })
  }
}

impl Default for Host {
  fn default() -> Self {
    Self::new()
  }
}

impl Composer for Host {
  fn terminal(&self) -> Terminal {
    // Read the host each time. The cost is one `ioctl` per frame against
    // a 100ms repaint floor, which is what `Composer::terminal`'s own doc
    // budgets for.
    sized(winsize())
  }

  fn compose(&self, _terminal: Terminal, stall: Option<Stall>) -> Pinned {
    // `bare`, not `new`: `Plain::new` prefixes each view with its own
    // name, which is what makes a snapshot self-identifying in a golden
    // test. Inside a pinned block that header is a wasted row and reads
    // as debug output, and the block is already labelled by its band.
    Pinned::rendered(&Plain::bare(), &self.view(stall.as_ref()))
  }
}

/// Owns the region, and is what the consumers see through
/// [`xi_core::nixlog::Monitor`].
///
/// Constructed here and nowhere else: a `Region` is `xi-live`'s and only
/// the composition root may name that crate.
pub struct Driver {
  region:  Option<Region>,
  pending: Pending,
  host:    Host,
  out:     Sink,
  started: Instant,
}

impl Driver {
  /// A driver for this process, or `None` when no region may open.
  ///
  /// `None` is the pipe, the file and the CI log, and it is not a
  /// degraded mode: the caller falls back to appending through the sink,
  /// which is byte-for-byte what every invocation did before.
  #[must_use]
  pub fn open(out: &Sink) -> Option<Self> {
    Self::with(out, Capabilities::detect(&environment()))
  }

  /// [`Driver::open`], over capabilities somebody else decided.
  ///
  /// The seam exists so the `Some` arm is reachable from a test. Without
  /// it every test run takes the `None` arm by construction, because
  /// `cargo test` is piped and [`environment`] reads the real process, so
  /// the half of this type that actually paints would never execute under
  /// any gate. `a_terminal_opens_a_region_and_paints_a_frame` is what
  /// this is for.
  ///
  /// This is **not** the fabricated environment refused earlier in this
  /// change. The distinction is which direction the value flows:
  /// production still calls [`environment`] and reads the host, and a
  /// `Capabilities` handed in is precisely the unit `xi-tokens` says the
  /// root collects and passes down, which is what makes "every scenario
  /// below a plain unit test with no environment to restore". What would
  /// be dishonest is a path that lets the *binary* skip the cascade, and
  /// there is none: [`Driver::open`] is the only caller outside tests.
  fn with(out: &Sink, caps: Capabilities) -> Option<Self> {
    let waiting = Unopened::new(caps)?;
    let host = Host::new();
    // The region opens on the block the plan draws and holds that height
    // for the run, which is why `open` takes the drawing rather than a
    // number.
    let plan = host.compose(host.terminal(), None);
    Some(Self {
      region: Some(waiting.open(&plan)),
      pending: Pending::new(),
      host,
      out: out.clone(),
      started: Instant::now(),
    })
  }

  /// Write one frame's worth, if the floor allows it.
  ///
  /// Named `commit_frame` and deliberately **not** `paint`. `paint` is
  /// yansi's own builder spelling, and the inventory gate counts
  /// `.paint(` as a styling decision taken at a call site, by source scan
  /// with no knowledge of the receiver. This method draws a frame and
  /// chooses no colour, so that name would have the gate measuring the
  /// opposite of what happened here. `crates/xi-repl/src/theme.rs`
  /// records the same convention twice, for `inked` and for `value`.
  ///
  /// It *was* called `paint`, and the cost was an integration failure
  /// rather than a branch one. Every lane was green: this worktree still
  /// carried the old ceiling of 40 yansi call sites, where one occurrence
  /// passed comfortably, and another lane had correctly blessed that
  /// ceiling to zero once the demolition removed every real site. Only
  /// "blessed zero" merged with "a new `.paint(`" is over the line. That
  /// is the branch-level version of the rule that a per-crate gate cannot
  /// see a workspace violation.
  ///
  /// `commit` is the word `xi-live` itself uses for one synchronised
  /// update, so the name now says what the method does.
  fn commit_frame(&mut self) {
    let Some(region) = self.region.as_mut() else {
      return;
    };
    let mut frame = String::new();
    // The elapsed clock is the root's to supply: `Region::commit` takes
    // `at: Duration` because "nothing below the composition root reads a
    // clock".
    let painted = region.commit(
      &mut frame,
      self.started.elapsed(),
      &mut self.pending,
      &self.host,
    );
    if painted.is_ok() && !frame.is_empty() {
      self.out.fragment(Stream::Err, &frame);
    }
  }
}

impl Monitor for Driver {
  fn line(&mut self, text: &str) {
    // Terminated, because `Pending` accepts nothing else and a frame
    // containing half a line corrupts both.
    self.pending.feed(&format!("{text}\n"));
    self.host.observed(text);
    self.commit_frame();
  }

  fn finish(&mut self, failed: bool) {
    let Some(region) = self.region.take() else {
      return;
    };
    let mut last = String::new();
    let outcome = if failed { Outcome::Fail } else { Outcome::Ok };
    // `close` consumes the region, so nothing can commit afterwards and
    // erase the frame this just froze.
    let _ = region.close(&mut last, &mut self.pending, outcome);
    if !last.is_empty() {
      self.out.fragment(Stream::Err, &last);
    }
  }
}

/// The composer a pipeline's board draws through.
///
/// Holds the board and nothing else. The view it composes is built by
/// `xi_flake::pipeline_view`, the same function the append-only surface
/// calls, so there is one board construction rather than a pinned copy
/// and a printed copy that can drift.
pub struct Steps {
  steps: Vec<xi_view::Step>,
}

impl Steps {
  /// A board with no steps declared yet.
  #[must_use]
  pub const fn new() -> Self {
    Self { steps: Vec::new() }
  }
}

impl Default for Steps {
  fn default() -> Self {
    Self::new()
  }
}

impl Composer for Steps {
  fn terminal(&self) -> Terminal {
    sized(winsize())
  }

  fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    // `Surface::Tty` because this composer only exists when a region
    // opened, and a region only opens where redraw is allowed. The
    // append-only path never reaches here, so it cannot mislabel itself.
    let view = xi_flake::pipeline_view::view(
      self.steps.clone(),
      xi_flake::pipeline_view::Surface::Tty,
    );
    // `bare`, for the same reason `Host::compose` gives: inside a pinned
    // block the view-name header is a wasted row.
    Pinned::rendered(&Plain::bare(), &view)
  }
}

/// Owns the region a pipeline's board is pinned in, and is what the
/// consumers see through [`xi_core::steps::StepBoard`].
///
/// A sibling of [`Driver`] rather than a reuse of it: `Driver` is driven
/// by log lines through [`Monitor`], and a pipeline is driven by step
/// transitions. The two share the region plumbing and nothing else, and
/// collapsing them would mean one type whose update method means two
/// different things.
pub struct StepDriver {
  region:  Option<Region>,
  pending: Pending,
  steps:   Steps,
  out:     Sink,
  started: Instant,
}

impl StepDriver {
  /// A board for this process, or `None` when no region may open.
  ///
  /// `None` is the pipe, the file and the CI log. The caller then renders
  /// `pipeline.ci` through the sink, which is what `xi ci` and `xi test`
  /// already do.
  #[must_use]
  pub fn open(out: &Sink) -> Option<Self> {
    Self::with(out, Capabilities::detect(&environment()))
  }

  /// [`StepDriver::open`], over capabilities somebody else decided.
  ///
  /// The same seam [`Driver::with`] documents, and for the same reason:
  /// without it the `Some` arm is unreachable under `cargo test`, because
  /// a test run is piped.
  fn with(out: &Sink, caps: Capabilities) -> Option<Self> {
    let waiting = Unopened::new(caps)?;
    let steps = Steps::new();
    let plan = steps.compose(steps.terminal(), None);
    Some(Self {
      region: Some(waiting.open(&plan)),
      pending: Pending::new(),
      steps,
      out: out.clone(),
      started: Instant::now(),
    })
  }

  /// Write one frame's worth, if the floor allows it.
  ///
  /// Private, and that is the contract `xi_core::steps::StepBoard`
  /// describes: a consumer reports a transition and never asks for a
  /// frame, because the frame interval is the region's to enforce.
  fn commit_frame(&mut self) {
    let Some(region) = self.region.as_mut() else {
      return;
    };
    let mut frame = String::new();
    let painted = region.commit(
      &mut frame,
      self.started.elapsed(),
      &mut self.pending,
      &self.steps,
    );
    if painted.is_ok() && !frame.is_empty() {
      self.out.fragment(Stream::Err, &frame);
    }
  }
}

impl StepBoard for StepDriver {
  fn declared(&mut self, names: &[&str]) {
    self.steps.steps = xi_flake::pipeline_view::declared(names);
    self.commit_frame();
  }

  fn settled(&mut self, name: &str, state: xi_view::RowState) {
    // Ignores a name the board does not carry, deliberately. `settle`
    // reports the miss to its own caller inside `xi-flake`, where the
    // step names are declared; the root is not the place to decide what
    // a mismatch means.
    let _ = xi_flake::pipeline_view::settle(&mut self.steps.steps, name, state);
    self.commit_frame();
  }

  fn finish(&mut self, failed: bool) {
    let Some(region) = self.region.take() else {
      return;
    };
    let mut last = String::new();
    let outcome = if failed { Outcome::Fail } else { Outcome::Ok };
    let _ = region.close(&mut last, &mut self.pending, outcome);
    if !last.is_empty() {
      self.out.fragment(Stream::Err, &last);
    }
  }
}

#[cfg(test)]
mod tests {
  #![allow(clippy::expect_used, reason = "Fine in tests")]
  use super::*;

  /// Build an environment from a fixed table, the way `read` would from
  /// the real process.
  fn with(vars: &[(&str, &str)], tty: bool) -> Environment {
    read(tty, |name| {
      vars
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| (*value).to_owned())
    })
  }

  #[test]
  fn no_color_is_about_presence_not_truth() {
    // The two cases a test that only sets "1" cannot tell apart, and the
    // reason this is worth a test at all: the rule reads backwards.
    assert!(
      with(&[("NO_COLOR", "0")], true).no_color,
      "`NO_COLOR=0` is present and non-empty, so it suppresses"
    );
    assert!(
      !with(&[("NO_COLOR", "")], true).no_color,
      "`NO_COLOR=` is present and empty, so it does not"
    );

    // The controls on either side, so the assertions above cannot both
    // pass against a function that ignores the variable.
    assert!(with(&[("NO_COLOR", "1")], true).no_color);
    assert!(!with(&[], true).no_color);
  }

  #[test]
  fn clicolor_force_excludes_zero_and_empty() {
    assert!(with(&[("CLICOLOR_FORCE", "1")], false).clicolor_force);
    assert!(!with(&[("CLICOLOR_FORCE", "0")], false).clicolor_force);
    assert!(!with(&[("CLICOLOR_FORCE", "")], false).clicolor_force);
    assert!(!with(&[], false).clicolor_force);
  }

  #[test]
  fn the_two_axes_move_independently() {
    // Task 4.3: "Redraw and colour are separate outputs of it, not one
    // tier number gating both." Asserted from the root, over the
    // environments the root actually builds, because the cascade's own
    // unit tests cannot see how its inputs are collected.
    let tty = with(&[("TERM", "xterm-ghostty")], true);
    let tty_no_colour =
      with(&[("TERM", "xterm-ghostty"), ("NO_COLOR", "1")], true);

    // Colour moved.
    assert_ne!(
      Capabilities::detect(&tty).colour(),
      Capabilities::detect(&tty_no_colour).colour()
    );
    // Redraw did not.
    assert_eq!(
      Capabilities::detect(&tty).redraw(),
      Capabilities::detect(&tty_no_colour).redraw(),
      "NO_COLOR must not reach the redraw axis"
    );

    // And the mirror: turn the tty off and redraw moves while colour
    // stays, which is the CI case and the half a single tier number
    // would collapse.
    let piped = with(&[("TERM", "xterm-ghostty")], false);
    assert_ne!(
      Capabilities::detect(&tty).redraw(),
      Capabilities::detect(&piped).redraw()
    );
    assert_eq!(
      Capabilities::detect(&tty).colour(),
      Capabilities::detect(&piped).colour(),
      "isatty must not reach the colour axis"
    );
  }

  /// Capabilities for a terminal that can synchronise an update, which
  /// is the only kind a region may open on.
  fn on_a_terminal() -> Capabilities {
    Capabilities::detect(&with(&[("TERM", "xterm-kitty")], true))
  }

  #[test]
  fn a_terminal_opens_a_region_and_paints_a_frame() {
    // THE POSITIVE CONTROL for `a_pipe_opens_no_region`, and the only
    // test in this crate that reaches the half of `Driver` which draws.
    //
    // It needs the seam because `Driver::open` reads the real process and
    // `cargo test` is piped, so without it the `Some` arm never executes
    // under any gate, here or in CI, and "the region opens and paints"
    // would rest on an absence assertion plus an inference.
    let sink = Sink::capture();
    let mut driver = Driver::with(&sink, on_a_terminal())
      .expect("a tty that can synchronise opens a region");

    driver.line("building derivation hello");

    let painted = sink.captured(Stream::Err);

    // The commit protocol, in the order `xi-live` documents it: one
    // frame is one transaction.
    let begin = painted.find("\u{1b}[?2026h").expect("begin sync");
    let hide = painted.find("\u{1b}[?25l").expect("hide cursor");
    let show = painted.find("\u{1b}[?25h").expect("show cursor");
    let end = painted.find("\u{1b}[?2026l").expect("end sync");
    assert!(
      begin < hide && hide < show && show < end,
      "the frame is not a well formed transaction: {painted:?}"
    );

    // The producer's line scrolled past, and the block was drawn.
    assert!(painted.contains("building derivation hello"), "{painted:?}");
    assert!(painted.contains("band: building"), "{painted:?}");
    assert!(painted.contains("1 seen"), "{painted:?}");
  }

  #[test]
  fn closing_after_a_failure_leaves_the_last_frame_behind() {
    // "The crash frame is evidence": on failure the region freezes its
    // last frame into scrollback rather than erasing it. The two
    // outcomes are asserted against each other, because an assertion
    // about one erase sequence in isolation says nothing.
    let erased = {
      let sink = Sink::capture();
      let mut driver = Driver::with(&sink, on_a_terminal()).expect("a region");
      driver.line("step one");
      driver.finish(false);
      sink.captured(Stream::Err)
    };
    let frozen = {
      let sink = Sink::capture();
      let mut driver = Driver::with(&sink, on_a_terminal()).expect("a region");
      driver.line("step one");
      driver.finish(true);
      sink.captured(Stream::Err)
    };

    // Both saw the same producer line; only the ending differs.
    assert!(erased.contains("step one"), "{erased:?}");
    assert!(frozen.contains("step one"), "{frozen:?}");
    assert_ne!(
      erased, frozen,
      "a failed run must not close the same way a successful one does"
    );
  }

  #[test]
  fn a_pipe_opens_no_region() {
    // The guard that keeps every other test honest: with no terminal
    // there is no region, so nothing below can draw by accident.
    let caps = Capabilities::detect(&with(&[], false));
    assert!(xi_live::Unopened::new(caps).is_none());

    // And the type the binary actually constructs refuses too, so the
    // fallback path is the one a pipe takes. Its counterpart is
    // `a_terminal_opens_a_region_and_paints_a_frame`; neither is worth
    // much without the other.
    let sink = Sink::capture();
    assert!(Driver::with(&sink, caps).is_none());

    // Control: the same call on a terminal that can synchronise does
    // open one. Without this the assertion above would pass against an
    // `Unopened::new` that always refused.
    let caps = Capabilities::detect(&with(&[("TERM", "xterm-kitty")], true));
    assert!(xi_live::Unopened::new(caps).is_some());
  }

  #[test]
  fn a_resize_between_two_reads_is_observed() {
    // `Composer::terminal` is called twice per attempt precisely so a
    // resize lands between them. The mapping must therefore carry the
    // answer through rather than settle on one, and `Host` must hold no
    // field a size could be cached in. The first half is asserted here;
    // the second is structural, because the struct has no such field.
    let before = sized(Some((100, 30)));
    let after = sized(Some((60, 20)));

    assert_ne!(before.columns(), after.columns());
    assert_ne!(before.rows(), after.rows());
    assert_eq!(after.columns(), Measure::columns(60));
    assert_eq!(after.rows(), 20);
  }

  #[test]
  fn an_unreadable_size_falls_back_rather_than_guessing() {
    // `None` is what a pipe and a failed `ioctl` both produce, and the
    // caller needs a width either way. `Measure::FALLBACK` is the one
    // the token layer documents as "what a surface falls back to when
    // the terminal's width is unknown", so it is named rather than
    // invented here.
    let fallen = sized(None);
    assert_eq!(fallen.columns(), Measure::FALLBACK);

    // Control: a readable size does NOT fall back, so the assertion
    // above cannot pass against a function that always falls back.
    assert_ne!(sized(Some((120, 40))).columns(), Measure::FALLBACK);
  }

  #[test]
  fn a_degenerate_size_is_treated_as_unreadable() {
    // A zero column count is what a terminal reports when it does not
    // know either. Laying out to zero columns is worse than laying out
    // to the fallback, so it is refused at the boundary.
    assert_eq!(winsize_of(Some((0, 24))), None);
    assert_eq!(winsize_of(Some((80, 0))), None);
    assert_eq!(winsize_of(Some((80, 24))), Some((80, 24)));
  }

  #[test]
  fn the_block_names_what_the_build_is_doing() {
    let mut host = Host::new();
    host.observed("building derivation hello");
    let drawn =
      xi_view::Renderer::render_to_string(&Plain::bare(), &host.view(None));
    assert!(drawn.contains("building derivation hello"), "{drawn}");
    assert!(drawn.contains("1 seen"), "{drawn}");
  }
}
