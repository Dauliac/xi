//! `xi-tokens` is where meaning becomes ink, glyph, space and measure -
//! and the only place that decision is taken.
//!
//! # The one rule
//!
//! **A value names the level directly below it, and never further down.**
//!
//! ```text
//!   view        a named invocation's whole output      (the consumer's)
//!     |
//!   component   a shape that owns alignment or wrapping        (xi-ui)
//!     |
//!   molecule    several atoms in a fixed order              (xi-tokens)
//!     |
//!   atom        one value a console prints                  (xi-tokens)
//!     |
//!   intention   a meaning with one resolution per scheme    (xi-tokens)
//!     |
//!   primitive   a colour with no meaning      (xi-tokens, crate-private)
//! ```
//!
//! That rule has been in this design from the first draft, it was prose
//! for three passes, and the reference document broke it in **166
//! places** - every one of them by writing the ink straight into the line
//! instead of naming what the value was. The cost was measured rather
//! than guessed:
//!
//! | atom                 | occurrences | distinct inks |
//! | -------------------- | ----------- | ------------- |
//! | a measured duration  | 145         | **7**         |
//! | an origin            | 52          | 4             |
//! | a predicted duration | 16          | **2**         |
//! | a git rev            | 10          | **5**         |
//!
//! Some of those splits were meaning. The rest was drift, which is what
//! happens when every call site picks for itself. A git rev wore the
//! success intention in three places, quietly claiming a clean tree.
//!
//! So here the rule is not checked. It does not compile:
//!
//! * [`Intention`] is an opaque struct with **no public variant, no public
//!   constructor, no public enumeration and no public name**, so a call site
//!   cannot write down a meaning *or* look one up. The only way to get one is
//!   to name a [`ComponentToken`] and ask it. A checker that needs to reason
//!   about the layer gets [`Intention::inventory`], whose rows are text and
//!   cannot be turned back into a meaning.
//! * The palette type is **crate-private**, so only the intention layer can
//!   resolve one. A renderer is handed an [`Ink`], which is an answer and
//!   offers no way back to a question.
//! * Every atom in [`atoms`] has one field and it holds the value. There is no
//!   ink field, no glyph field and no style field for a renderer to put
//!   anything in.
//! * Every molecule in [`molecules`] owns its parts as a **constant**, so a
//!   call site cannot reorder, respell or recolour one.
//!
//! ```compile_fail
//! // A meaning cannot be named at a call site. The constant exists and
//! // is spelled exactly this way; it is `pub(crate)`, so this is E0624
//! // and not a typo that would fail whatever the visibility was.
//! let _ = xi_tokens::Intention::ACCENT;
//! ```
//!
//! ```compile_fail
//! // And the palette is not reachable from outside this crate at all.
//! use xi_tokens::palette::Primitive;
//! ```
//!
//! # Where this sits
//!
//! Below the facade, pointing up at it:
//!
//! ```text
//!   consumers:  xi-core  xi-deploy  xi-flake  xi-nixos  xi-home  ...
//!                   |
//!                   | depend on, and on nothing else in the UI
//!                   v
//!            +----------------------+
//!            |  xi-view  (facade)   |   view models + the Renderer trait
//!            +----------------------+
//!                   ^
//!                   | implement it
//!         xi-ui   xi-tokens   xi-live
//! ```
//!
//! `xi-view` carries *what happened* and has no field an ink could go in.
//! This crate carries *how it resolves* and nothing about what happened.
//! That is why the single dependency points at the facade and why there
//! is no second one: `yansi`, `owo-colors`, `colored`, `console`,
//! `crossterm`, `ratatui`, `indicatif`, `comfy-table`, `tabled`,
//! `textwrap`, `unicode-width`, `terminal_size`, `dialoguer`, `inquire`
//! and `nu-ansi-term` MUST NOT appear in this manifest. A crate that
//! already has an opinion about colour or width would be deciding the
//! thing this crate exists to decide.
//! `tests/bdd_manifest_discipline.rs` asserts it, so the rule is a
//! regression rather than a review opinion.
//!
//! # What is here, briefly
//!
//! | module            | task | what it owns                               |
//! | ----------------- | ---- | ------------------------------------------ |
//! | [`intention`]     | 4.1  | the four hues and four ink levels          |
//! | [`component`]     | 4.1  | the sixteen rows, each naming one intention|
//! | [`ink`]           | 4.2  | a resolved colour, and nothing else        |
//! | [`space`]         | 4.2  | `Indent`, `Gap`, `VerticalSpace`, `Measure`|
//! | [`motion`]        | 4.2  | durations, and the four that collapse them |
//! | [`glyph`]         | 4.4  | meaning to intention, keyed to `xi-core`   |
//! | [`width`]         | 4.5  | display columns, with no `unicode-width`   |
//! | [`capability`]    | 4.3  | the cascade, with redraw and colour apart  |
//! | [`atoms`]         | 4.6  | the eleven                                 |
//! | [`molecules`]     | 4.6  | the five                                   |
//!
//! # Resolving one value, end to end
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_tokens::{Atom, DurationMeasured, DurationPredicted, Scheme};
//!
//! let measured = DurationMeasured::of(Duration::from_secs(64));
//! let predicted = DurationPredicted::of(Duration::from_secs(130));
//!
//! // Two rows, so a reader can look either spelling up...
//! assert_eq!(measured.token().class(), "at-dur");
//! assert_eq!(predicted.token().class(), "at-dur-pred");
//!
//! // ...and one intention, because the `~` already carries the
//! // distinction and a second channel repeating it breaks when either
//! // is stripped.
//! assert_eq!(measured.token().intention(), predicted.token().intention());
//!
//! let ink = measured.token().intention().ink(Scheme::Dark);
//! assert_eq!(ink.palette_name(), "p-ash-500");
//! ```

pub mod atoms;
pub mod capability;
pub mod component;
pub mod glyph;
pub mod ink;
pub mod intention;
pub mod molecules;
pub mod motion;
mod palette;
pub mod space;
pub mod width;
mod width_table;

pub use atoms::{
  Atom,
  DurationAtom,
  DurationMeasured,
  DurationPredicted,
  Installable,
  NotARev,
  OriginAtom,
  OriginLocal,
  OriginRemote,
  PathAtom,
  PathInput,
  PathStore,
  PathWorktree,
  Rate,
  Remote,
  Rev,
};
pub use capability::{
  AppendOnly,
  Capabilities,
  Colour,
  ColourSuppressed,
  Environment,
  Redraw,
  Tier,
};
pub use component::{ComponentToken, Gating, Level};
pub use glyph::{AWAITING_A_ROW, GlyphRole};
pub use ink::Ink;
pub use intention::{Intention, IntentionRow};
pub use molecules::{
  Delta,
  DeltaOver,
  DeltaUnder,
  Direction,
  ElidedCount,
  InFlight,
  Molecule,
  Part,
  Remaining,
};
pub use motion::{Conditions, Motion};
pub use palette::{Rgb, Scheme};
pub use space::{Gap, Indent, Measure, VerticalSpace};
pub use width::{
  AlignedSurface,
  AmbiguousPolicy,
  Refusal,
  WidthClass,
  classify,
  columns,
};
pub use width_table::UNICODE_VERSION;
