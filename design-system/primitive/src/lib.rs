//! `xi-design-primitive` is tier one of the design system: raw values
//! with no meaning, and the only place any of them is written.
//!
//! # The pyramid, and which tier this is
//!
//! ```text
//!   view        a named invocation's whole output    (the consumer's)
//!     |
//!   component   a shape that owns alignment or wrapping
//!     |                                 (xi-design-component)
//!   semantic    a meaning, its one resolution, and the values that
//!     |         carry it                  (xi-design-semantic)
//!   primitive   a value with no meaning  (HERE)
//! ```
//!
//! A tier names the tier directly below it and nothing further down.
//! This is the bottom, so it names nothing at all: the manifest has an
//! empty `[dependencies]`, including no `xi-view`.
//!
//! # Why zero dependencies is load-bearing
//!
//! `xi-design-semantic`, which this crate is half of, had exactly one edge, at
//! the facade, because its atoms wrap `xi-view`'s value types. This crate
//! holds no atom and wraps nothing, so it needs no edge, and the absence
//! is worth protecting rather than merely noting.
//!
//! A crate that names nothing cannot smuggle anything. That is what makes
//! this the right home for the glyph character table, which today is
//! split across three crates with two copies of the same column.
//! `xi-design-component/src/glyphs.rs` records the deadlock:
//!
//! > `xi-core` is a **consumer**, and the architecture gate's
//! > `renderer-names-consumer` class fails the build on an edge from here
//! > to there. `xi-design-semantic` carries no glyph character at all, on
//! > purpose,
//! > so there is nothing to import.
//!
//! There was no crate low enough to hold a character. This is one: a
//! consumer's vocabulary and a renderer's can both resolve against a
//! single copy here without either naming the other. The move itself is
//! task 3.1 and has not happened yet; the crate it needs exists now.
//!
//! # What is here
//!
//! | module | what it owns |
//! | ------ | ------------ |
//! | [`glyph`] | the character for every meaning, and its width class |
//! | [`palette`] | sixteen colour entries, each a name and three forms |
//! | [`scale`] | the cell, measure and motion scales, named for magnitude |
//! | [`width_table`] | the Unicode width data, and `UNICODE_VERSION` |
//!
//! # What is unrepresentable here
//!
//! A meaning. There is no type in this crate that pairs a value with a
//! role: no `Intention`, no `Ink`, no `Indent`, no `Motion`. Those are
//! semantic types and they live one tier up, wrapping these values. A
//! constant here is named for its magnitude ([`scale::STEP_2`],
//! [`palette::AMBER_D`]) and a reader cannot tell from this crate what
//! either is for, which is the property that lets the tier above retune
//! one role without touching another that happens to share a value.
//!
//! ```
//! use xi_design_primitive::scale;
//!
//! // Two semantic roles resolve this one step: an entry indent and the
//! // gap between two facts on a line. This tier does not know that, and
//! // that is why the day they diverge is an edit rather than a hunt.
//! assert_eq!(scale::STEP_2, 2);
//! ```
//!
//! # What a dependency here would cost
//!
//! `yansi`, `owo-colors`, `colored`, `console`, `crossterm`, `ratatui`,
//! `indicatif`, `comfy-table`, `tabled`, `textwrap`, `unicode-width`,
//! `terminal_size`, `dialoguer`, `inquire` and `nu-ansi-term` must not
//! appear in this manifest, for the reason `xi-design-semantic` gives: a crate
//! that already has an opinion about colour or width would be deciding the
//! thing this tier exists to state. Neither may `xi-view`, which is the
//! stricter rule this crate adds, because the zero-edge property above is
//! what the glyph table needs.

pub mod glyph;
pub mod palette;
pub mod scale;
pub mod width_table;

pub use palette::{
  AMBER_D,
  AMBER_L,
  ASH_100,
  ASH_300,
  ASH_500,
  ASH_700,
  CYAN_D,
  CYAN_L,
  GREEN_D,
  GREEN_L,
  GREY_400,
  GREY_500,
  GREY_700,
  GREY_900,
  Primitive,
  RED_D,
  RED_L,
  Rgb,
  VIOLET_D,
  VIOLET_L,
};
pub use width_table::UNICODE_VERSION;
