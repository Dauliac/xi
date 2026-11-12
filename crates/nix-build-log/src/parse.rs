//! The one module that knows nix's internal-json wire format.
//!
//! Everything here is an assumption about a protocol nix does not
//! promise to keep, which is exactly why it is one small module with
//! fixture-backed tests rather than a line of JSON poking spread
//! across the codebase.

use serde::Deserialize;

use crate::{BuildEvent, DrvPath};

/// The prefix nix puts in front of every structured line. Lines
/// without it are plain output and carry no events.
const PREFIX: &str = "@nix ";

/// `ActBuild` in nix's activity enum: a derivation began building.
///
/// Only meaningful on an `action: "start"`. The result enum reuses
/// `105` for download progress, which is the trap this module exists
/// to contain.
const ACT_BUILD: u64 = 105;

/// The subset of a line we care about. Unknown fields are ignored, so
/// a nix release that adds keys does not break decoding.
#[derive(Debug, Deserialize)]
struct Line {
  action: String,
  #[serde(default)]
  #[serde(rename = "type")]
  kind:   Option<u64>,
  #[serde(default)]
  fields: Option<Vec<serde_json::Value>>,
}

/// Decode one line of nix output into an event, if it carries one.
///
/// Returns `None` for plain output, for structured lines of a kind we
/// do not decode, and for malformed JSON. A decoder that fails loudly
/// would turn every nix protocol change into a broken build, which is
/// a worse trade than missing an event.
#[must_use]
pub fn decode_line(line: &str) -> Option<BuildEvent> {
  let payload = line.strip_prefix(PREFIX)?;
  let parsed: Line = serde_json::from_str(payload).ok()?;

  if parsed.action != "start" || parsed.kind != Some(ACT_BUILD) {
    return None;
  }

  // An ActBuild start carries [drvPath, machine, curBuild, totalBuilds].
  // Requiring a .drv in the first slot is what keeps a same-numbered
  // event of another kind from being read as a build.
  let drv = parsed.fields?.into_iter().next()?;
  DrvPath::new(drv.as_str()?).map(|drv| BuildEvent::Building { drv })
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "Fine in tests"
  )]

  use super::*;

  /// Recorded from Lix 2.95.2 (`nix build --log-format internal-json
  /// -v`). This is the event the whole crate is built around.
  const BUILD_START: &str = r#"@nix {"action":"start","fields":["/nix/store/mi89dlpw5ijbqyxn7nnyv8c34694jmfd-xi-cache-probe.drv","",1,1],"id":7845101363527684,"level":3,"parent":0,"text":"building '/nix/store/mi89dlpw5ijbqyxn7nnyv8c34694jmfd-xi-cache-probe.drv'","type":105}"#;

  /// Same `type`, different enum: this is download progress on a
  /// narinfo fetch, recorded from the same run.
  const RESULT_105: &str = r#"@nix {"action":"result","fields":[0,0,0,0],"id":7818004414857218,"type":105}"#;

  #[test]
  fn a_build_start_decodes_to_the_derivation_that_started() {
    let event = decode_line(BUILD_START);

    assert_eq!(
      event,
      Some(BuildEvent::Building {
        drv: DrvPath::new(
          "/nix/store/mi89dlpw5ijbqyxn7nnyv8c34694jmfd-xi-cache-probe.drv"
        )
        .expect("the fixture path ends in .drv"),
      })
    );
  }

  #[test]
  fn a_result_line_sharing_the_type_number_is_not_a_build() {
    assert_eq!(decode_line(RESULT_105), None);
  }

  #[test]
  fn plain_output_carries_no_event() {
    assert_eq!(decode_line("building the thing"), None);
    assert_eq!(decode_line(""), None);
  }

  #[test]
  fn malformed_json_is_ignored_rather_than_failing_the_build() {
    assert_eq!(decode_line("@nix {not json"), None);
    assert_eq!(decode_line("@nix "), None);
  }

  #[test]
  fn other_activities_are_ignored() {
    let copy_path = r#"@nix {"action":"start","id":1,"level":0,"parent":0,"text":"","type":102}"#;
    let msg = r#"@nix {"action":"msg","level":3,"msg":"this derivation will be built:"}"#;

    assert_eq!(decode_line(copy_path), None);
    assert_eq!(decode_line(msg), None);
  }

  #[test]
  fn a_build_start_whose_first_field_is_not_a_derivation_is_ignored() {
    let not_a_drv = r#"@nix {"action":"start","fields":["/nix/store/aaa-out","",1,1],"type":105}"#;

    assert_eq!(decode_line(not_a_drv), None);
  }
}
