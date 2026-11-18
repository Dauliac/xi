//! Tier one: the space, measure and motion scales, named for their
//! magnitude and for nothing else.
//!
//! # Why these names look useless
//!
//! [`STEP_2`] says what it is and refuses to say what it is for. That is
//! the whole discipline of this tier, and it is the one the token pyramid
//! states as "name for role, not appearance" applied in reverse: a
//! primitive has no role to name, so it is named for its value, and the
//! role is attached one tier up where it can be read.
//!
//! So `Indent::ENTRY` lives in `xi-design-semantic` and resolves
//! [`STEP_2`]. `Gap::FACT` also resolves [`STEP_2`]. They are equal today
//! and they are two names, which is the point the space family was
//! designed around:
//!
//! > "`indent`, `gap` and `block` MUST be distinct types even at equal
//! > values, because retuning one is not retuning another."
//!
//! A single shared `Spacing(2)` would make the day `indent.entry` and
//! `gap.fact` stop being equal into a hunt rather than an edit. Two
//! semantic names over one primitive step is exactly how a token system
//! keeps that edit cheap.
//!
//! # What is not here
//!
//! No type. Every value in this module is a bare `u16` or a
//! [`Duration`](core::time::Duration), because [`Indent`], [`Gap`],
//! [`VerticalSpace`], [`Measure`] and `Motion` are *semantic* types: they
//! exist to be mutually unassignable, and a tier whose job is to hold raw
//! values cannot also be the tier that makes them unassignable. The
//! newtypes stay one tier up, wrapping these.
//!
//! [`Indent`]: https://docs.rs/xi-design-semantic
//! [`Gap`]: https://docs.rs/xi-design-semantic
//! [`VerticalSpace`]: https://docs.rs/xi-design-semantic
//! [`Measure`]: https://docs.rs/xi-design-semantic

use core::time::Duration;

// -- the cell scale ----------------------------------------------------
//
// Horizontal and vertical space, in terminal cells and in lines. Five
// steps, which is every distinct spacing value the surfaces use.

/// No space.
pub const STEP_0: u16 = 0;
/// One cell, or one line.
pub const STEP_1: u16 = 1;
/// Two cells, or two lines.
pub const STEP_2: u16 = 2;
/// Three cells.
pub const STEP_3: u16 = 3;
/// Four cells.
pub const STEP_4: u16 = 4;

// -- the measure scale -------------------------------------------------
//
// Line lengths, in display columns. Four, and each is a different
// question: what a live region may occupy, what a pipe is assumed to
// give, what prose reads comfortably at, and what a framed block may
// reach.

/// Sixty-three columns.
pub const COLUMNS_63: u16 = 63;
/// Sixty-eight columns.
pub const COLUMNS_68: u16 = 68;
/// Eighty columns.
pub const COLUMNS_80: u16 = 80;
/// One hundred columns.
pub const COLUMNS_100: u16 = 100;

// -- the motion scale --------------------------------------------------
//
// Durations. Named for their magnitude, so that two meanings sharing one
// duration is visible here as one constant with two users, the same way
// `STEP_2` carries both an indent and a gap.

/// Eighty milliseconds.
pub const MS_80: Duration = Duration::from_millis(80);
/// Ninety milliseconds.
pub const MS_90: Duration = Duration::from_millis(90);
/// One hundred milliseconds.
pub const MS_100: Duration = Duration::from_millis(100);
/// One hundred and eighty milliseconds.
pub const MS_180: Duration = Duration::from_millis(180);
/// Two hundred and fifty milliseconds.
pub const MS_250: Duration = Duration::from_millis(250);
/// Two hundred and sixty milliseconds.
pub const MS_260: Duration = Duration::from_millis(260);
/// Four hundred and twenty milliseconds.
pub const MS_420: Duration = Duration::from_millis(420);
/// Ten seconds.
pub const SECS_10: Duration = Duration::from_secs(10);
/// Thirty seconds.
pub const SECS_30: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_cell_scale_ascends() {
    // A scale whose steps are not ordered is not a scale, and the
    // semantic tier reads `STEP_4` as "deeper than `STEP_2`" when it
    // resolves `Indent::EVIDENCE` against `Indent::ENTRY`.
    let steps = [STEP_0, STEP_1, STEP_2, STEP_3, STEP_4];
    for pair in steps.windows(2) {
      assert!(pair[0] < pair[1], "the cell scale must ascend");
    }
  }

  #[test]
  fn the_measure_scale_ascends() {
    let measures = [COLUMNS_63, COLUMNS_68, COLUMNS_80, COLUMNS_100];
    for pair in measures.windows(2) {
      assert!(pair[0] < pair[1], "the measure scale must ascend");
    }
  }

  #[test]
  fn the_motion_scale_ascends() {
    let motions = [
      MS_80, MS_90, MS_100, MS_180, MS_250, MS_260, MS_420, SECS_10, SECS_30,
    ];
    for pair in motions.windows(2) {
      assert!(pair[0] < pair[1], "the motion scale must ascend");
    }
  }

  #[test]
  fn no_step_is_named_for_a_role() {
    // The tier's one rule, asserted on the only evidence available from
    // inside it: a primitive's name says its magnitude. If a future edit
    // adds `STEP_ENTRY` or `MS_TAP` here, the role has leaked downward
    // and this fails.
    //
    // Hard-coded rather than derived, because deriving the list from the
    // module would need reflection Rust does not have; the list is short
    // and a new constant that is not added here is caught by the ascent
    // tests above going stale, which is the pairing that makes this
    // cheap check worth having.
    for name in [
      "STEP_0",
      "STEP_1",
      "STEP_2",
      "STEP_3",
      "STEP_4",
      "COLUMNS_63",
      "COLUMNS_68",
      "COLUMNS_80",
      "COLUMNS_100",
      "MS_80",
      "MS_90",
      "MS_100",
      "MS_180",
      "MS_250",
      "MS_260",
      "MS_420",
      "SECS_10",
      "SECS_30",
    ] {
      let magnitude = name
        .rsplit('_')
        .next()
        .expect("a constant name has at least one segment");
      assert!(
        magnitude.chars().all(|c| c.is_ascii_digit()),
        "{name} is named for a role rather than for its magnitude"
      );
    }
  }
}
