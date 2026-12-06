//! `xi-design-semantic` is tier two of the design system: where meaning
//! becomes ink, glyph, space and measure, and the only place that decision
//! is taken.
//!
//! # The one rule
//!
//! **A value names the level directly below it, and never further down.**
//!
//! ```text
//!   view        a named invocation's whole output      (the consumer's)
//!     |
//!   component   a shape that owns alignment or wrapping
//!     |                                    (xi-design-component)
//!   molecule    several atoms in a fixed order              (HERE)
//!     |
//!   atom        one value a console prints                  (HERE)
//!     |
//!   intention   a meaning with one resolution per scheme    (HERE)
//!     |
//!   primitive   a value with no meaning        (xi-design-primitive)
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
//! * The palette is **a crate this one names and does not re-export**, so only
//!   the intention layer can resolve an entry. A renderer is handed an [`Ink`],
//!   which is an answer and offers no way back to a question.
//! * Every atom in [`atoms`] has one field and it holds the value. There is no
//!   ink field, no glyph field and no style field for a renderer to put
//!   anything in.
//! * Every molecule in [`molecules`] owns its parts as a **constant**, so a
//!   call site cannot reorder, respell or recolour one.
//!
//! ```compile_fail,E0624
//! // A meaning cannot be named at a call site. The constant exists and
//! // is spelled exactly this way; it is `pub(crate)`, so this is E0624
//! // and not a typo that would fail whatever the visibility was.
//! let _ = xi_design_semantic::Intention::ACCENT;
//! ```
//!
//! ```compile_fail,E0432
//! // And the palette is not re-exported from this crate, so a renderer
//! // that names only this tier cannot reach an entry through it. (E0432:
//! // unresolved import.)
//! use xi_design_semantic::palette::Primitive;
//! ```
//!
//! # The tier boundary, and the one move a crate graph cannot see
//!
//! `xi-design-component` does not list `xi-design-primitive` in its
//! manifest, so naming a palette entry from a renderer is `E0433`, an
//! unresolved crate. That is stronger than the `pub(crate)` this rule used
//! to rest on, because a visibility error is a property of one crate's
//! source and an unresolved crate is a property of the build graph.
//!
//! A **re-export** is what would defeat it. If this crate wrote
//! `pub use xi_design_primitive::Rgb;` then a renderer would reach a
//! primitive type through a path cargo permits, and the rule would be back
//! to being a paragraph. So the rule has a second half that lives here:
//!
//! > This crate's public API MUST NOT mention an `xi-design-primitive`
//! > type.
//!
//! Absolutely, with no allowlist, because an allowlist is the thing that
//! rots. [`Ink::rgb`] therefore returns **this tier's** [`Rgb`], built
//! from the entry rather than borrowed from it:
//!
//! ```compile_fail,E0308
//! use xi_design_semantic::{ComponentToken, Scheme};
//!
//! let ink = ComponentToken::AtDur.intention().ink(Scheme::Dark);
//! // The two `Rgb` types are deliberately distinct. (E0308: mismatched
//! // types.)
//! let _: xi_design_primitive::Rgb = ink.rgb();
//! ```
//!
//! The ten duplicated lines in [`ink`] are what that boundary costs. The
//! `layer-reexport-leak` gate class (task 2.1) is what keeps anyone from
//! spending them again.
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
//!                   | implement it, or resolve against it
//!    xi-design-component   xi-design-semantic   xi-live
//! ```
//!
//! `xi-view` carries *what happened* and has no field an ink could go in.
//! This crate carries *how it resolves* and nothing about what happened.
//! That is why the facade edge is sideways and permitted: naming it cannot
//! smuggle a presentation decision. The other edge points at
//! `xi-design-primitive`, the tier below.
//!
//! Nothing else. `yansi`, `owo-colors`, `colored`, `console`,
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
//! | [`scheme`]        | 1.3  | which resolution applies                   |
//! | [`space`]         | 4.2  | `Indent`, `Gap`, `VerticalSpace`, `Measure`|
//! | [`motion`]        | 4.2  | durations, and the four that collapse them |
//! | [`glyph`]         | 4.4  | meaning to intention, keyed to `xi-core`   |
//! | [`width`]         | 4.5  | display columns, with no `unicode-width`   |
//! | [`capability`]    | 4.3  | the cascade, with redraw and colour apart  |
//! | [`atoms`]         | 4.6  | the eleven                                 |
//! | [`molecules`]     | 4.6  | the five                                   |
//!
//! Every constant in [`space`] and [`motion`] resolves a step of
//! `xi_design_primitive::scale` rather than restating a literal, which is
//! what makes `Indent::ENTRY` and `Gap::FACT` visibly share one value
//! while staying two types that cannot be swapped.
//!
//! # Resolving one value, end to end
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_design_semantic::{Atom, DurationMeasured, DurationPredicted, Scheme};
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
pub mod scheme;
pub mod space;
pub mod width;
pub mod wrap;

pub use atoms::{
  Atom,
  DurationAtom,
  DurationMeasured,
  DurationPredicted,
  EmptyMarker,
  FlagDefault,
  FlagDirty,
  Installable,
  Kind,
  NotARev,
  OriginAtom,
  OriginLocal,
  OriginRemote,
  PathAtom,
  PathInput,
  PathStore,
  PathWorktree,
  Prose,
  Rate,
  Remote,
  Rev,
  Title,
  TransferPull,
  TransferPush,
};
pub use capability::{
  AppendOnly,
  Capabilities,
  Colour,
  ColourSuppressed,
  Depth,
  Environment,
  Ground,
  GroundUnknown,
  Redraw,
  Tier,
};
pub use component::{ComponentToken, Gating, Level};
pub use glyph::GlyphRole;
pub use ink::{Ink, Rgb};
pub use intention::{Intention, IntentionRow};
pub use molecules::{
  Delta,
  DeltaOver,
  DeltaUnder,
  Direction,
  ElidedCount,
  FlagLabel,
  InFlight,
  Molecule,
  Part,
  Qualifier,
  Remaining,
};
pub use motion::{Conditions, Motion};
pub use scheme::Scheme;
pub use space::{Gap, Indent, Measure, VerticalSpace};
pub use width::{
  AlignedSurface,
  AmbiguousPolicy,
  Refusal,
  WidthClass,
  classify,
  columns,
};
// A `&'static str`, not a type, and the distinction is the whole reason
// this one line is permitted where `pub use xi_design_primitive::Rgb`
// is not. A renderer has to be able to state which Unicode version its
// widths came from; it must not be able to reach the table they came out
// of. `UNICODE_VERSION` answers the first and offers no route to the
// second.
pub use wrap::wrap;
pub use xi_design_primitive::UNICODE_VERSION;
