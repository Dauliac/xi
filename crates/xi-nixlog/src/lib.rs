//! `xi-nixlog` is a typed model of `nix --log-format internal-json`.
//!
//! # The one rule
//!
//! **Nothing live can be built on text.**
//!
//! Every surface that streams - a progress block, a per-derivation log
//! pane, a "waiting on `builder-01`" line - needs to know which
//! derivation a line belongs to, which phase it is in, how far along a
//! transfer is and in what unit. None of that is recoverable from the
//! rendered output, and all of it is on the wire. This crate is the gate:
//! it turns the wire into values, and it holds no renderer, no terminal,
//! no colour and no width.
//!
//! ```text
//!   nix --log-format internal-json
//!            |
//!            v
//!      +-------------+
//!      |  xi-nixlog  |   events, activities, progress, diagnostics
//!      +-------------+
//!            |  depends on
//!            v
//!      +-------------+
//!      |   xi-view   |   Origin, Unit, Outcome: the shared vocabulary
//!      +-------------+
//!            ^
//!            |  implement it
//!    xi-design-component   xi-design-semantic   xi-live
//! ```
//!
//! The edge points at `xi-view` and never back. `xi-view`'s own
//! `bdd_manifest_discipline.rs` asserts the facade does not name
//! `xi-nixlog`, and `tests/bdd_manifest_discipline.rs` here asserts this
//! crate names no terminal, colour, width, prompt or progress crate.
//!
//! # The four traps this crate exists to make unrepresentable
//!
//! ## 1. One integer, two meanings
//!
//! `type` is numbered twice: once for activity kinds on `action:
//! "start"`, once for result kinds on `action: "result"`. `105` is a
//! build start in the first space and a progress report in the second,
//! and in the corpus it appears 10 times as the former and 1001 times as
//! the latter. [`ActivityKind`] and [`ResultKind`] are two types, each
//! with one constructor named for its action, so the confusion has no
//! spelling. See [`event`].
//!
//! ## 2. A proportion merged across ids
//!
//! One substitution reports compressed wire bytes, uncompressed store
//! bytes and a path count simultaneously on three ids. Added together
//! the compressed total exceeds the uncompressed one and a bar overflows
//! its own end. [`ProgressLedger`] has no totalling method and
//! [`Completion`] does not implement `Add`. See [`progress`].
//!
//! ## 3. A total hung off the wrong activity
//!
//! `resSetExpected` names an activity *kind* in its payload and arrives
//! on the id of the **aggregate** reporting it. In both cache captures
//! the copy-path total arrives on a copy-paths activity.
//! [`ReportedExpectation`] carries the reporter and the subject as two
//! separate fields, and the ledger is keyed by the reporter.
//!
//! ## 4. A boolean where an origin belongs
//!
//! `fields[1]` of a build start is the machine the build was delegated
//! to, empty for a local build. The model holds [`xi_view::Origin`], so
//! "local" and "on `builder-01`" are two values of one column rather
//! than the presence and absence of a flag, and the builder's name
//! survives. See [`activity`].
//!
//! # And one that is about bytes rather than types
//!
//! ANSI is removed by **interpreting** the sequences, never by deleting
//! the escape bytes. Deleting them leaves nix's overdrawn progress line
//! in the buffer and produces `error:g "/home/...`, which the lab
//! measured. [`ansi`] runs a small terminal instead, and all 43 captures'
//! `human.ansi` / `human.txt` pairs are its oracle.
//!
//! # Using it
//!
//! ```
//! use xi_nixlog::{ActivityKind, Session};
//!
//! let capture = concat!(
//!   r#"@nix {"action":"start","id":7,"level":0,"parent":0,"text":"","type":103}"#,
//!   "\n",
//!   r#"@nix {"action":"result","fields":[100,288],"id":7,"type":106}"#,
//!   "\n",
//!   r#"@nix {"action":"result","fields":[1,1,0,0],"id":7,"type":105}"#,
//!   "\n",
//! );
//!
//! let session = Session::read(capture);
//!
//! // The aggregate reported a total ABOUT copy-path, while being a
//! // copy-paths activity itself.
//! let Some(total) = session.expectations().in_stream_order().next() else {
//!   panic!("the stream reported one total");
//! };
//! assert_eq!(total.about, ActivityKind::CopyPath);
//! assert_eq!(total.reporter_kind, Some(ActivityKind::CopyPaths));
//! assert_eq!(total.expected, 288);
//! assert_eq!(total.unit(), xi_view::Unit::StoreBytes);
//!
//! // Its own progress is counted in paths, not in those bytes.
//! let Some(tracked) = session.progress().get(total.reporter) else {
//!   panic!("the aggregate reported its own progress");
//! };
//! assert_eq!(tracked.unit(), Some(xi_view::Unit::Paths));
//! assert_eq!(tracked.latest().done(), 1);
//! ```
#![forbid(unsafe_code)]

pub mod activity;
pub mod ansi;
pub mod event;
pub mod graph_view;
pub mod message;
pub mod progress;
pub mod session;

pub use activity::{
  ActivityDetail,
  ActivityGraph,
  ActivityId,
  ActivityNode,
  Attribution,
  BuildDetail,
  CopyDetail,
  StoreRef,
};
pub use event::{
  Action,
  ActivityKind,
  ActivityStart,
  Discriminant,
  Event,
  Field,
  Fields,
  PREFIX,
  ResultKind,
  ResultPayload,
  Unreadable,
  decode,
};
pub use message::{ExcerptLine, Frame, Message, Position, Trace, Verbosity};
pub use progress::{
  Completion,
  Expectation,
  ExpectationLedger,
  Progress,
  ProgressLedger,
  ReportedExpectation,
  Tracked,
};
pub use session::{ForeignLine, Line, Session, UnreadableLine, classify};
