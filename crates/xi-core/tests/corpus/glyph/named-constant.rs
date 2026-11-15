// The shape the port is meant to produce.
//
// No character is typed: the meaning is named, and the table decides what
// gets printed.
use xi_core::glyph::{OUTCOME_OK, TRANSITION};

fn report(from: &str, to: &str) -> String {
  format!("{OUTCOME_OK} {from} {TRANSITION} {to}")
}
