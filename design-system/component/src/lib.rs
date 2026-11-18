//! `xi-design-component` is where a view model becomes a shape: six layout
//! primitives, eight components, and one [`Renderer`] that assembles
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
//!                   ^            ^
//!                   |            |
//!              xi-design-semantic  <--  xi-design-component      (and xi-live, section 6)
//!                 meaning       shape
//!               -> ink,       -> alignment, wrapping,
//!                  glyph,        elision, tier fallback
//!                  space
//! ```
//!
//! `xi-view` says **what happened**. `xi-design-semantic` says **how a meaning
//! resolves**. This crate says **what shape it takes on a terminal**,
//! and it is the first crate in the ladder allowed to write a byte.
//!
//! # The three things this crate owns, and nothing else does
//!
//! A component owns its **alignment**, its **elision** and its **tier
//! fallback**, "because a threshold rounded differently at six call
//! sites is six behaviours". Each is structural here rather than
//! conventional:
//!
//! * **Alignment.** Every column is computed from *one block's own rows*, in
//!   display columns, by [`Surface::columns`]. There is no shared-width field
//!   anywhere in the facade and no handle on a sibling block anywhere here, so
//!   "pad these two blocks to a common column" has nothing to say it with.
//! * **Elision.** No primitive in this crate takes a slice. They take
//!   [`Drawn`], whose only public constructor takes a `Listing` whole, so a
//!   capped sequence arrives with its omission attached or it does not arrive.
//!   The in-line half is [`Fitted`], whose fields are private and whose single
//!   constructor measures the drop itself, reached through
//!   [`Pen::fitted`](crate::Pen::fitted) - the only way anything in this crate
//!   puts caller-supplied text into a column, so a description too wide for the
//!   surface is cut to fit *and says so*.
//! * **Tier fallback.** One place, [`sgr`](crate::sgr), gated by
//!   [`Capabilities::may_emit_sgr`](xi_design_semantic::Capabilities::may_emit_sgr)
//!   and by [`Tier::Hyperlinks`](xi_design_semantic::Tier). Colour and redraw
//!   are separate outputs of the cascade and this crate never conflates them;
//!   it also never redraws, because a settled report does not move a cursor.
//!
//! # What is unrepresentable on purpose
//!
//! * **A fill drawn from a prediction.** [`Fill::of`] takes a
//!   [`DeterminateBar`](xi_view::DeterminateBar). A
//!   [`DurationPredicted`](xi_design_semantic::DurationPredicted) and an
//!   [`IndeterminateBar`](xi_view::IndeterminateBar) are both type errors at
//!   that call, not runtime checks inside it. The indeterminate case is
//!   [`Sweep`], which has no method that returns a proportion. For that type
//!   error to be worth anything it has to be on the **only** path, so the two
//!   bar cells are `pub(crate)`: this crate exports no way to spell one, and
//!   therefore no way to draw a bar that did not come through `Fill::of`.
//!
//!   This used to end "what it cannot stop is a consumer typing the
//!   character itself into `Pen::plain`", and conclude that the claim was
//!   "no path through this crate's API" rather than "no bytes in that
//!   shape can ever be emitted". The stronger claim holds now. `plain` is
//!   `pub(crate)`, measured against its call sites first: it had none
//!   outside this crate, because the tier split already put `Pen` beyond
//!   every consumer's reach. A `Prose` newtype was planned for this and
//!   turned out to be weaker than simply not exporting the method.
//! * **A silent cap.** See [`Drawn`] and [`Fitted`] above.
//! * **A colour chosen at a call site.** [`Pen`] has no method taking a colour,
//!   because there is no colour to pass: a caller names a
//!   [`ComponentToken`](xi_design_semantic::ComponentToken) or a
//!   [`GlyphRole`](xi_design_semantic::GlyphRole), and the ink is resolved from
//!   it. `xi-design-semantic` makes an `Intention` unnameable; this makes an
//!   `Ink` unconstructable one layer further out.
//! * **An envelope that reads the terminal.** [`write_envelope`] takes a
//!   [`core::fmt::Write`] and nothing else. There is no argument a tier could
//!   arrive on.
//!
//! # Rendering, with no terminal
//!
//! ```
//! use xi_design_component::Line;
//! use xi_view::{
//!   Block,
//!   KeyVal,
//!   Outcome,
//!   Renderer,
//!   Report,
//!   Value,
//!   View,
//!   ViewName,
//! };
//!
//! let report = Report::new().with(Block::KeyVal(
//!   KeyVal::new()
//!     .with("session", Value::State {
//!       outcome: Outcome::Warn,
//!       text:    "not active".to_owned(),
//!     })
//!     .with("watched", Value::Count {
//!       n:    7,
//!       unit: "files".to_owned(),
//!     }),
//! ));
//!
//! let bytes = Line::plain()
//!   .render_to_string(&View::report(ViewName::StatusReport, report));
//!
//! // Tier 0: no escape byte anywhere, and the severity still arrives,
//! // on the glyph channel and on the word channel both.
//! assert!(!bytes.contains('\u{1b}'));
//! assert!(bytes.contains("not active (warn)"));
//! ```
//!
//! # What this crate asked for and did not get
//!
//! Recorded here rather than worked around silently, because each one
//! is a hole in a layer below and a workaround that is not written down
//! becomes the design.
//!
//! * **`Outcome::Info` cannot resolve the accent hue.** `xi-view` documents
//!   `Info` as "Accent", but the only accent-bearing
//!   [`GlyphRole`](xi_design_semantic::GlyphRole)s mean *in flight*, *pulling*
//!   and *pushing*, and `Intention::ACCENT` is `pub(crate)`. So an
//!   informational value takes the `state-stated` row, which resolves `ink-2`.
//!   The severity word is unaffected, which is why this is a shade and not a
//!   defect.
//! * **No capability axis distinguishes 16-colour, 256-colour and 24-bit.**
//!   [`Ink`](xi_design_semantic::Ink) offers all three and
//!   [`Capabilities`](xi_design_semantic::Capabilities) answers for none, so
//!   this crate emits the 256-colour form wherever SGR is permitted and
//!   `Ink::rgb` and `Ink::ansi_16` are unreachable from here.
//! * **The vocabulary has no row for a stated absence.** `Value::Absent` is a
//!   fact that is not there, and the nearest roles mean *work not started*
//!   (which claims it is coming) and *a state with no verdict* (which claims
//!   there is one). So an absence is drawn with the word `absent` and no glyph,
//!   which costs it the Tier 0 glyph channel every other value has.
//! * **The glyph *characters* live in a crate this one may not name.** See
//!   [`glyphs`] for the whole argument and for the check that keeps the two
//!   tables in step until the table can move down into `xi-design-semantic`.

pub mod components;
pub mod diff;
pub mod elide;
pub mod glyphs;
pub mod graph;
pub mod json;
pub mod line;
pub mod primitives;
pub mod prose;
pub mod rows;
mod sgr;
pub mod surface;

pub use components::{Component, write_envelope};
// `wrap` moved down into the semantic tier in task 5.6, because
// wrapping is a measure decision and that is the tier that counts
// display columns. Not re-exported here: two paths to one wrapper is
// the smell this change exists to remove, and the callers inside this
// crate name the tier below directly.
pub use diff::{Change, Diff, Mode, Row, diff};
pub use elide::{Drawn, write_elision};
pub use graph::{DependencyGraph, Node, Transfers, dependency_graph};
pub use line::{Drawable, Line};
pub use primitives::{BAR_CELLS, Fill, Primitive, Sweep, write_value};
pub use prose::Fitted;
pub use rows::{
  column_rule,
  empty,
  flag,
  kind,
  prose,
  pulled,
  pushed,
  qualified,
  seam,
  tally,
  title,
  title_span,
};
pub use surface::{
  Pen,
  Surface,
  role_of,
  role_of_state,
  show_origin,
  show_path,
  show_rung,
  show_timing,
  token_of_origin,
  token_of_path,
  token_of_timing,
};
