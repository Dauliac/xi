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
//!         xi-tokens <- xi-ui    xi-live
//!           meaning     shape    time
//!         -> ink,     -> align, -> when a frame
//!            glyph,      wrap,     is written, and
//!            space,      elide     where the cursor
//!            motion                was left
//! ```
//!
//! `xi-ui` answers "what shape does this take on a terminal". This crate
//! answers the question `xi-ui` deliberately refuses: **when, and over
//! what**. A settled report never moves the cursor, so `xi-ui` owns no
//! cursor movement, no erase and no synchronised-update bracket. All
//! three are here, and nowhere else in the workspace.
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
//! * **A region on a pipe.** [`Region::new`] returns `None` under
//!   [`Redraw::AppendOnly`](xi_tokens::Redraw). There is no constructor that
//!   skips the cascade, so the CI case cannot be reached by forgetting a branch
//!   - it is reached by the type not existing.
//! * **An escape sequence at a call site.** `csi` is a private module and
//!   nothing in it is re-exported. A caller cannot hide the cursor without the
//!   protocol that shows it again, which is the failure mode that leaves an
//!   operator's terminal cursorless after a crash. This is the lesson `xi-ui`
//!   paid for once: it made a fabricated progress fill unrepresentable through
//!   `Fill::of` and then exported the bar cells, so a caller could draw one
//!   anyway.
//! * **A frame rate set by the producer.** The `frame.interval` floor is inside
//!   [`Region::commit`], not in a `Cadence` beside it that a caller is trusted
//!   to consult. A rule nothing enforces is a preference, which is the finding
//!   this whole change started from.
//!
//! # Committing a frame, with no terminal
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_live::{Pending, Pinned, Region, Repaint};
//! use xi_tokens::{Capabilities, Environment};
//! use xi_view::{Block, KeyVal, Plain, Report, Value, View, ViewName};
//!
//! // A terminal that can synchronise an update, so a region may exist.
//! let caps = Capabilities::detect(&Environment::tty("xterm-kitty"));
//! let mut region = Region::new(caps).expect("a tty at Tier 2 redraws");
//!
//! // The producer wrote one whole line and started a second.
//! let mut pending = Pending::new();
//! pending.feed("building derivation\nhalf a li");
//!
//! let view = View::report(
//!   ViewName::StatusReport,
//!   Report::new().with(Block::KeyVal(KeyVal::new().with(
//!     "built",
//!     Value::Count {
//!       n:    3,
//!       unit: "derivations".to_owned(),
//!     },
//!   ))),
//! );
//! let block = Pinned::rendered(&Plain::new(), &view);
//!
//! let mut out = String::new();
//! let painted = region
//!   .commit(&mut out, Duration::ZERO, &mut pending, &block)
//!   .expect("a String accepts writes");
//!
//! assert_eq!(painted, Repaint::Written);
//! assert!(out.contains("building derivation\n"));
//! // The half-written line stayed behind, where task 6.2's grace timer
//! // can find it.
//! assert!(!out.contains("half a li"));
//! assert_eq!(pending.partial(), "half a li");
//!
//! // Immediately afterwards the floor refuses, and refusing costs the
//! // caller nothing: the queue is still there to be written later.
//! pending.feed("more\n");
//! let mut again = String::new();
//! let second = region
//!   .commit(&mut again, Duration::from_millis(1), &mut pending, &block)
//!   .expect("a String accepts writes");
//! assert_eq!(second, Repaint::Floored);
//! assert!(again.is_empty());
//! assert_eq!(pending.queued().len(), 1);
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
//! # What this crate asked for and did not get
//!
//! Recorded rather than worked around silently, for the reason `xi-ui`
//! records its own: a workaround nobody wrote down becomes the design.
//!
//! * **No terminal size anywhere in the ladder.**
//!   [`Capabilities`](xi_tokens::Capabilities) answers for the tier, the colour
//!   and the redraw axis and for no width at all. So this crate cannot re-check
//!   a frame against the terminal size, which is half of task 6.2, and cannot
//!   decide that a block is too large to draw, which is the other half. Both
//!   wait on a width reaching the cascade.
//! * **`str`, not bytes.** Every renderer below the facade writes into a
//!   [`core::fmt::Write`], so producer output arrives already decoded.
//!   Passthrough is byte-exact over a decoded line - control codes and carriage
//!   returns included, because nothing here looks at them - and not over a
//!   stream of invalid UTF-8. Task 6.3 owns the distinction and the corpus
//!   behind it.
//! * **The region cannot tell what the terminal did with a marker.** The
//!   synchronised-output capability is a list of terminal names, stated in
//!   `xi-tokens` as a list and not a probe because probing means blocking on a
//!   reply that may not come. A terminal on the list that ignores `CSI ? 2026
//!   h` is therefore indistinguishable from one that honours it, and the design
//!   answer is that the markers carry no content, so the difference is flicker
//!   and nothing else.

mod csi;
pub mod pending;
pub mod pinned;
pub mod region;

pub use pending::{LogLine, Pending};
pub use pinned::Pinned;
pub use region::{Region, Repaint};
