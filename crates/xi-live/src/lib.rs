//! `xi-live` is the pinned region: the few rows at the bottom of a
//! terminal that are rewritten in place while the build log scrolls past
//! them.
//!
//! # Where this sits
//!
//! ```text
//!   consumers:  xi-core  xi-deploy  xi-flake  xi-nixos  xi-home  ...
//!                   |
//!                   | depend on, and on nothing else in the UI
//!                   v
//!            +----------------------+
//!            |  xi-view  (facade)   |   view models + the Renderer trait
//!            +----------------------+
//!              ^         ^         ^
//!              |         |         |
//!         xi-design-semantic <- xi-design-component    xi-live
//!           meaning     shape    time
//!         -> ink,     -> align, -> when a frame
//!            glyph,      wrap,     is written, and
//!            space,      elide     where the cursor
//!            motion                was left
//! ```
//!
//! `xi-design-component` answers "what shape does this take on a terminal".
//! This crate answers the question `xi-design-component` deliberately refuses:
//! **when, and over what**. A settled report never moves the cursor, so
//! `xi-design-component` owns no cursor movement, no erase and no
//! synchronised-update bracket. All three are here, and nowhere else in the
//! workspace.
//!
//! # The one thing this crate owns
//!
//! The **commit protocol**. One frame is one transaction:
//!
//! ```text
//!   CSI ? 2026 h      begin synchronised update
//!   CSI ? 25 l        hide cursor
//!   \r CSI 2K         erase the row the cursor is on
//!   (CSI A CSI 2K)*   ...and every row of the block above it
//!   <log lines>       complete lines only, each with its terminator,
//!                     so they scroll into the terminal's own history
//!   <block rows>      redrawn at the bottom, no trailing newline
//!   CSI ? 25 h        show cursor
//!   CSI ? 2026 l      end synchronised update
//! ```
//!
//! Erase-and-rewrite, not a DECSTBM scroll region. [`region`] carries
//! that argument; the short version is that a scroll region is global
//! terminal state a crashed process leaves behind, and that the rows
//! outside it never reach scrollback.
//!
//! # What is unrepresentable on purpose
//!
//! * **A half-written line in a frame.** [`LogLine`] has no public constructor.
//!   The only way to obtain one is to feed terminated text to [`Pending`], and
//!   [`Region::commit`] accepts nothing else - so "write this string into the
//!   frame" is not a sentence the API can say, rather than a check inside a
//!   function that can say it.
//! * **A block row containing a newline.** [`Pinned::rendered`] is the only
//!   constructor and it splits on `\n` itself, so a row that occupied two
//!   screen rows while claiming one cannot be built. That defect is invisible
//!   per frame and walks the block up the screen over a minute of building,
//!   which is the hardest kind to find from the symptom.
//! * **A region on a pipe.** [`Unopened::new`] returns `None` under
//!   [`Redraw::AppendOnly`](xi_design_semantic::Redraw). There is no
//!   constructor that skips the cascade, so the CI case cannot be reached by
//!   forgetting a branch
//!   - it is reached by the type not existing.
//! * **A frame drawn before the plan is known.** [`Unopened`] has no `commit`,
//!   and [`Unopened::open`] is the only way to obtain a [`Region`]. "Do not
//!   open early" is not a rule a caller follows, it is a method that is not
//!   there; and because `open` takes the block the plan draws, the height the
//!   region holds for the run is read off that drawing rather than asserted
//!   beside it. [`opening`] carries the argument.
//! * **A frame committed after the run ended.** [`Region::settle`] consumes the
//!   region. A commit afterwards would erase rows the region has already given
//!   back to the terminal - on the failure path, the frozen crash frame itself
//!   - so that call is a borrow error rather than a sentence in a doc comment.
//! * **An escape sequence at a call site.** `csi` is a private module and
//!   nothing in it is re-exported. A caller cannot hide the cursor without the
//!   protocol that shows it again, which is the failure mode that leaves an
//!   operator's terminal cursorless after a crash. This is the lesson
//!   `xi-design-component` paid for once: it made a fabricated progress fill
//!   unrepresentable through `Fill::of` and then exported the bar cells, so a
//!   caller could draw one anyway.
//! * **A frame rate set by the producer.** The `frame.interval` floor is inside
//!   [`Region::commit`], not in a `Cadence` beside it that a caller is trusted
//!   to consult. A rule nothing enforces is a preference, which is the finding
//!   this whole change started from.
//! * **A stall a caller invented, and a stall that names nothing.** [`Stall`]
//!   has one constructor, it is crate-private, and it requires a [`LogLine`] -
//!   which has no public constructor either. So a marker cannot be drawn onto a
//!   build that is talking, and cannot be drawn without the one fact an
//!   operator needs from it, which is what the producer was doing when it went
//!   quiet. [`stall`] carries the argument and states what that costs.
//! * **A stall that reaches the exit code.** [`Stall::severity`] takes no
//!   arguments, so no condition selects a failure; [`Stall`] is not an
//!   [`Error`](core::error::Error), so no `?` promotes one; and
//!   [`Closing::close`] has no parameter by which a stall could arrive at the
//!   place the outcome is decided. Three refusals rather than one assertion,
//!   because "a warning that exits non-zero" is the failure an operator cannot
//!   work around.
//!
//! # Committing a frame, with no terminal
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_live::{
//!   Composer,
//!   Pending,
//!   Pinned,
//!   Repaint,
//!   Stall,
//!   Terminal,
//!   Unopened,
//! };
//! use xi_view::{Block, KeyVal, Plain, Report, Value, View, ViewName};
//!
//! // The composition root's half: it reads the size and draws the block.
//! // There is no such type in `xi-live` on purpose - see [`terminal`].
//! struct Root(View);
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     Pinned::rendered(&Plain::new(), &self.0)
//!   }
//! }
//!
//! let root = Root(View::report(
//!   ViewName::StatusReport,
//!   Report::new().with(Block::KeyVal(KeyVal::new().with(
//!     "built",
//!     Value::Count {
//!       n:    3,
//!       unit: "derivations".to_owned(),
//!     },
//!   ))),
//! ));
//!
//! // A terminal that can synchronise an update, so a region may exist.
//! // It opens on the block the resolved plan draws, and holds that many
//! // rows for the rest of the run.
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let plan = root.compose(root.terminal(), None);
//! let mut region = Unopened::new(caps)
//!   .expect("a tty at Tier 2 redraws")
//!   .open(&plan);
//! assert_eq!(region.reserved(), plan.height());
//!
//! // The producer wrote one whole line and started a second.
//! let mut pending = Pending::new();
//! pending.feed("building derivation\nhalf a li");
//!
//! let mut out = String::new();
//! let painted = region
//!   .commit(&mut out, Duration::ZERO, &mut pending, &root)
//!   .expect("a String accepts writes");
//!
//! assert_eq!(painted, Repaint::Written);
//! assert!(out.contains("building derivation\n"));
//! // The half-written line stayed behind, where the grace timer can
//! // find it.
//! assert!(!out.contains("half a li"));
//! assert_eq!(pending.partial(), "half a li");
//!
//! // The producer finishes that line, writes another, and starts a
//! // third. Immediately afterwards the floor refuses, and refusing
//! // costs the caller nothing: the queue is still there to be written
//! // later.
//! pending.feed("ne\nmore\nstill wr");
//! let mut again = String::new();
//! let second = region
//!   .commit(&mut again, Duration::from_millis(1), &mut pending, &root)
//!   .expect("a String accepts writes");
//! assert_eq!(second, Repaint::Floored);
//! assert!(again.is_empty());
//! assert_eq!(pending.queued().len(), 2);
//!
//! // A quarter of a second on, that third line is still half a line, so
//! // the region clears and is append-only for the rest of the run.
//! let mut retiring = String::new();
//! let third = region
//!   .commit(
//!     &mut retiring,
//!     Duration::from_millis(400),
//!     &mut pending,
//!     &root,
//!   )
//!   .expect("a String accepts writes");
//! assert_eq!(third, Repaint::Appended);
//! assert!(region.is_retired());
//! assert!(retiring.contains("half a line\nmore\n"));
//! assert_eq!(pending.partial(), "still wr");
//! ```
//!
//! # The protocol is not nameable in pieces
//!
//! `csi` is a private module, so a caller cannot hide the cursor without
//! the protocol that shows it again:
//!
//! ```compile_fail
//! use xi_live::csi;
//! let _ = csi::HIDE_CURSOR;
//! ```
//!
//! A `compile_fail` test passes when the code fails to compile for *any*
//! reason, a misspelled crate name included, so it proves nothing on its
//! own. This is its control: the same two lines against a module that
//! **is** public, which must compile.
//!
//! ```
//! use xi_live::region;
//! let _ = region::Repaint::Written;
//! ```
//!
//! A [`LogLine`] cannot be made out of text either, which is the other
//! half: there is no constructor, public or otherwise, outside
//! [`Pending::feed`].
//!
//! ```compile_fail
//! let _ = xi_live::LogLine("not a complete line".to_owned());
//! ```
//!
//! Its control, naming the crate the same way against something that is
//! constructible:
//!
//! ```
//! let _ = xi_live::Pending::new();
//! ```
//!
//! # A frame cannot be committed without the means to re-check it
//!
//! [`Region::commit`] takes a [`Composer`] and not a [`Pinned`]. A
//! caller holding a block it composed itself has composed it at a size
//! the region cannot ask about again, so "re-check the size and retry"
//! would have nothing to re-check; the type refuses the call rather than
//! the region silently skipping the safeguard.
//!
//! ```compile_fail
//! use core::time::Duration;
//!
//! use xi_live::{Pending, Pinned, Unopened};
//! use xi_design_semantic::{Capabilities, Environment};
//! use xi_view::{Plain, Report, View, ViewName};
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let view = View::report(ViewName::StatusReport, Report::new());
//! let block = Pinned::rendered(&Plain::new(), &view);
//! let mut region = Unopened::new(caps).unwrap().open(&block);
//! let mut out = String::new();
//! // A `&Pinned` is not a `&dyn Composer`, and there is no impl that
//! // makes one.
//! let _ = region.commit(&mut out, Duration::ZERO, &mut Pending::new(), &block);
//! ```
//!
//! Its control, identical but for the one argument, which must compile
//! and must commit: a `compile_fail` whose control is not also exercised
//! passes against a typo in the `use` list above it.
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_live::{
//!   Composer,
//!   Pending,
//!   Pinned,
//!   Repaint,
//!   Stall,
//!   Terminal,
//!   Unopened,
//! };
//! use xi_view::{Plain, Report, View, ViewName};
//!
//! struct Root;
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     let view = View::report(ViewName::StatusReport, Report::new());
//!     Pinned::rendered(&Plain::new(), &view)
//!   }
//! }
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let plan = Root.compose(Root.terminal(), None);
//! let mut region = Unopened::new(caps).unwrap().open(&plan);
//! let mut out = String::new();
//! let painted = region
//!   .commit(&mut out, Duration::ZERO, &mut Pending::new(), &Root)
//!   .unwrap();
//! assert_eq!(painted, Repaint::Written);
//! ```
//!
//! # A region cannot draw before its plan or after its run
//!
//! > "The region MUST NOT open before the plan is known ... and on
//! > failure MUST freeze its last frame into scrollback rather than
//! > erasing it."
//!
//! Both halves are the same move twice. [`Unopened`] has no `commit`,
//! so the first frame cannot be drawn before the caller has a plan to
//! open on:
//!
//! ```compile_fail
//! use core::time::Duration;
//!
//! use xi_live::{Composer, Pending, Pinned, Stall, Terminal, Unopened};
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_view::{Plain, Report, View, ViewName};
//!
//! struct Root;
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     Pinned::rendered(&Plain::new(), &View::report(
//!       ViewName::StatusReport,
//!       Report::new(),
//!     ))
//!   }
//! }
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let waiting = Unopened::new(caps).unwrap();
//! let mut out = String::new();
//! // `Unopened` has no `commit`. The plan is not known yet, so there is
//! // nothing to draw and no method that pretends otherwise.
//! let _ = waiting.commit(&mut out, Duration::ZERO, &mut Pending::new(), &Root);
//! ```
//!
//! Its control, identical but for the one call, which must compile and
//! must draw a frame. The probe above fails to compile for exactly one
//! reason and this is how that is known: everything else about the two
//! blocks is the same text.
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_live::{
//!   Composer,
//!   Pending,
//!   Pinned,
//!   Repaint,
//!   Stall,
//!   Terminal,
//!   Unopened,
//! };
//! use xi_view::{Plain, Report, View, ViewName};
//!
//! struct Root;
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     Pinned::rendered(
//!       &Plain::new(),
//!       &View::report(ViewName::StatusReport, Report::new()),
//!     )
//!   }
//! }
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let waiting = Unopened::new(caps).unwrap();
//! let mut region = waiting.open(&Root.compose(Root.terminal(), None));
//! let mut out = String::new();
//! let painted = region
//!   .commit(&mut out, Duration::ZERO, &mut Pending::new(), &Root)
//!   .unwrap();
//! assert_eq!(painted, Repaint::Written);
//! ```
//!
//! And [`Region::close`] takes the region by value, so the frame it
//! froze into the operator's scrollback cannot be erased by a commit
//! that came afterwards:
//!
//! ```compile_fail
//! use core::time::Duration;
//!
//! use xi_live::{Composer, Pending, Pinned, Stall, Terminal, Unopened};
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_view::{Outcome, Plain, Report, View, ViewName};
//!
//! struct Root;
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     Pinned::rendered(&Plain::new(), &View::report(
//!       ViewName::StatusReport,
//!       Report::new(),
//!     ))
//!   }
//! }
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let mut region = Unopened::new(caps)
//!   .unwrap()
//!   .open(&Root.compose(Root.terminal(), None));
//! let mut out = String::new();
//! let mut pending = Pending::new();
//! region
//!   .settle(&mut out, Duration::ZERO, &mut pending, &Root, Outcome::Fail)
//!   .unwrap()
//!   .close(&mut out, &mut pending)
//!   .unwrap();
//! // The region was consumed by `settle`. This one is a borrow error.
//! let _ = region.commit(&mut out, Duration::ZERO, &mut pending, &Root);
//! ```
//!
//! Its control, the same text with the two calls in the other order,
//! which must compile:
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_design_semantic::{Capabilities, Environment, Measure};
//! use xi_live::{Composer, Pending, Pinned, Stall, Terminal, Unopened};
//! use xi_view::{Outcome, Plain, Report, View, ViewName};
//!
//! struct Root;
//!
//! impl Composer for Root {
//!   fn terminal(&self) -> Terminal {
//!     Terminal::of(Measure::FALLBACK, 24)
//!   }
//!
//!   fn compose(&self, _terminal: Terminal, _stall: Option<Stall>) -> Pinned {
//!     Pinned::rendered(
//!       &Plain::new(),
//!       &View::report(ViewName::StatusReport, Report::new()),
//!     )
//!   }
//! }
//!
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let mut region = Unopened::new(caps)
//!   .unwrap()
//!   .open(&Root.compose(Root.terminal(), None));
//! let mut out = String::new();
//! let mut pending = Pending::new();
//! let _ = region
//!   .commit(&mut out, Duration::ZERO, &mut pending, &Root)
//!   .unwrap();
//! region
//!   .settle(&mut out, Duration::ZERO, &mut pending, &Root, Outcome::Fail)
//!   .unwrap()
//!   .close(&mut out, &mut pending)
//!   .unwrap();
//! ```
//!
//! # A stall is a warning that cannot become a verdict
//!
//! > "After `stall.hint` with no output, a stall marker MUST appear
//! > naming the last thing seen. A stall is a warning and MUST NOT
//! > change the exit code."
//!
//! The second half is the one worth making structural, because the way
//! it fails is a build that goes red for being slow. [`Stall`] is
//! therefore not an [`Error`](core::error::Error), so a `?` on the path
//! that computes an exit status cannot promote it:
//!
//! ```compile_fail
//! fn only_errors<E: core::error::Error>() {}
//! only_errors::<xi_live::Stall>();
//! ```
//!
//! Its control, the same two lines against a type that **is** an
//! `Error` and therefore must compile. [`Refusal`](xi_design_semantic::Refusal)
//! is the deliberate contrast `retirement` draws: a string that cannot
//! be aligned is a question with a right answer the caller must handle,
//! and silence is not.
//!
//! ```
//! fn only_errors<E: core::error::Error>() {}
//! only_errors::<xi_design_semantic::Refusal>();
//! ```
//!
//! And the other half, the marker that cannot be fabricated: the only
//! constructor is crate-private, so a caller cannot put a stall on a
//! build that is talking.
//!
//! ```compile_fail
//! let _ = xi_live::Stall::new;
//! ```
//!
//! Its control, naming the same type the same way against an
//! associated function that is public, which must compile. Without it
//! the probe above would pass just as happily against `Stal::new`.
//!
//! ```
//! let _ = xi_live::Stall::severity;
//! ```
//!
//! # What this crate asked for and did not get
//!
//! Recorded rather than worked around silently, for the reason
//! `xi-design-component` records its own: a workaround nobody wrote down
//! becomes the design.
//!
//! * **`str`, not bytes.** Every renderer below the facade writes into a
//!   [`core::fmt::Write`], so producer output arrives already decoded.
//!   Passthrough is byte-exact over a decoded line - control codes and carriage
//!   returns included, because nothing here looks at them - and not over a
//!   stream of invalid UTF-8. See "What passing through costs" below for what
//!   that distinction turned out to be worth.
//! * **The region cannot tell what the terminal did with a marker.** The
//!   synchronised-output capability is a list of terminal names, stated in
//!   `xi-design-semantic` as a list and not a probe because probing means
//!   blocking on a reply that may not come. A terminal on the list that ignores
//!   `CSI ? 2026 h` is therefore indistinguishable from one that honours it,
//!   and the design answer is that the markers carry no content, so the
//!   difference is flicker and nothing else.
//! * **No width in the capability cascade, and that turned out to be right.**
//!   Task 6.1 recorded the terminal size as owed by
//!   [`Capabilities`](xi_design_semantic::Capabilities) and therefore as a
//!   thing this crate was waiting for. It is not owed and the wait was
//!   mistaken: a cascade value is detected once from an
//!   [`Environment`](xi_design_semantic::Environment), and a size that is read
//!   once cannot be re-checked, which is the entire content of the resize
//!   requirement. The size arrives through [`Composer`] instead, on the same
//!   terms as the clock. [`terminal`] carries the argument.
//!
//! # What passing through costs
//!
//! > "Producer bytes pass through unchanged, because xi never reinterprets
//! > another program's control codes."
//!
//! That is a guarantee with two consequences, and both are asserted in
//! `tests/bdd_passthrough.rs` rather than left to be met in the field.
//!
//! * **A line's screen height is unknowable.** [`Region::commit`] counts a
//!   queued line as one row. A line that wraps occupies more, which a terminal
//!   clamps harmlessly; a line carrying `CSI A`, `CSI H` or `ESC M` occupies
//!   fewer, and the block ends up above the bottom of the screen and stays
//!   there. Detecting it means scanning the producer's bytes to classify them,
//!   which is the thing the requirement forbids in as many words, so this is a
//!   cost and not a defect. [`region`] carries the arithmetic.
//! * **Terminal state the producer leaves open is inherited.** A line ending
//!   with SGR still set bleeds its ink into the block drawn after it. Nothing
//!   here resets it, for the same reason: emitting `CSI 0 m` would be this
//!   crate taking a position on what the producer's bytes meant. Measured
//!   rather than assumed - across all six real captures in `tests/corpus`, nix
//!   closes every sequence it opens, and not one line ends with SGR open.
//!
//! The honest summary is that this crate guarantees it does not touch the
//! bytes, and guarantees nothing about what a terminal does with them. Those
//! are different promises and only the first one is keepable by a renderer
//! that never reads its input.

mod csi;
pub mod opening;
pub mod pending;
pub mod pinned;
pub mod region;
pub mod retirement;
pub mod stall;
pub mod terminal;

pub use opening::Unopened;
pub use pending::{LogLine, Pending};
pub use pinned::Pinned;
pub use region::{Closing, Region, Repaint};
pub use retirement::Retirement;
pub use stall::Stall;
pub use terminal::{Composer, Terminal};
