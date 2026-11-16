//! Every fact the failure model carries reaches the operator.
//!
//! Task 8.1 of `xi-output-design-system`, bead `xi-l5pq.9.1`. The model
//! lives in `xi-view` and is tested there; this is the other half, and
//! it exists because of what the verify pass found. A model fact that
//! only one renderer prints is a fact that appears or disappears
//! depending on where the output is read, and the first draft of this
//! change shipped exactly that: `Plain` printed the layer and the kind
//! and `Line` did not.
//!
//! So this is a census rather than a layout test. It asserts presence,
//! never position: the gutter grammar is task 8.4's, and a test that
//! pinned the spelling here would have to be rewritten by the task that
//! chooses it.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::time::Duration;

use xi_ui::Line;
use xi_view::{
  BuildContext,
  Failure,
  FailureKind,
  Frame,
  Layer,
  Listing,
  Location,
  Origin,
  PathKind,
  PathRef,
  Plain,
  Remedy,
  Renderer,
  SourceLine,
  Span,
  Timing,
  VerbatimOutput,
  View,
};

/// A frame in a flake input: somebody else's code.
fn foreign(path: &str, line: u32) -> Frame {
  Frame {
    location: Location {
      path: PathRef {
        kind: PathKind::Input {
          input: "nixpkgs".to_owned(),
        },
        path: path.to_owned(),
      },
      line,
      column: None,
      store: None,
    },
    lines:    Listing::all(Vec::new()),
    span:     None,
    notes:    Vec::new(),
  }
}

/// A failure with every field of the model populated.
fn fully_populated() -> Failure {
  Failure::new(
    Layer::Build,
    FailureKind::Rejected,
    "builder for b07-long-log failed with exit code 1",
  )
  .at(Frame {
    location: Location {
      path:   PathRef::worktree("cases/build/b07-long-log.nix"),
      line:   11,
      column: Some(7),
      store:  Some(PathRef::store(
        "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/b07.nix",
      )),
    },
    lines:    Listing::all(vec![SourceLine {
      number: 11,
      text:   "  doCheck = true;".to_owned(),
    }]),
    span:     Some(Span {
      line:    11,
      start:   2,
      width:   10,
      message: "the phase that failed".to_owned(),
    }),
    notes:    vec!["declared by the operator".to_owned()],
  })
  .tracing(
    vec![
      Frame {
        location: Location {
          path:   PathRef::worktree("flake.nix"),
          line:   4,
          column: None,
          store:  None,
        },
        lines:    Listing::all(vec![SourceLine {
          number: 4,
          text:   "packages.b07 = import ./cases;".to_owned(),
        }]),
        span:     None,
        notes:    Vec::new(),
      },
      foreign("pkgs/stdenv/generic/make-derivation.nix", 340),
      foreign("lib/customisation.nix", 416),
    ],
    "--show-trace",
  )
  .building(
    BuildContext::new(
      "/nix/store/qkw8m01vjz8gd8vvbl263c43k0vpbyyq-b07-long-log.drv",
      Origin::Remote("builder-01".to_owned()),
    )
    .in_phase("buildPhase")
    .after(Timing::Measured(Duration::from_millis(1200))),
  )
  .printing(VerbatimOutput::window("build", 2002, vec![SourceLine {
    number: 1961,
    text:   "error: ld returned 1 exit status".to_owned(),
  }]))
  .remedying(Remedy::always("xi build --show-trace", "see every frame"))
}

/// Every fact the model holds, as the substring that proves it arrived.
fn census() -> Vec<(&'static str, &'static str)> {
  vec![
    (
      "the cause",
      "builder for b07-long-log failed with exit code 1",
    ),
    // One coupled spelling, deliberately: `build` on its own appears in
    // the phase and the producer too, so a needle that short would pass
    // with the layer row deleted.
    ("the layer and the kind", "in: build (rejected)"),
    ("the site", "cases/build/b07-long-log.nix"),
    (
      "the store path beneath it",
      "0rw4gdh428adakpd9lj18b7jcpx7cq3n",
    ),
    ("the site's source", "doCheck = true;"),
    ("the span's message", "the phase that failed"),
    ("the site's note", "declared by the operator"),
    ("the trail", "flake.nix"),
    ("the flag that unfolds it", "--show-trace"),
    (
      "the derivation",
      "qkw8m01vjz8gd8vvbl263c43k0vpbyyq-b07-long-log.drv",
    ),
    ("the phase", "buildPhase"),
    ("the origin", "builder-01"),
    ("the duration", "1.2"),
    ("the log line that matched", "ld returned 1 exit status"),
    ("the lines before it", "1960"),
    ("the lines after it", "41"),
    ("the remedy", "xi build --show-trace"),
  ]
}

#[test]
fn every_fact_the_model_carries_reaches_the_line_renderer() {
  let rendered =
    Line::plain().render_to_string(&View::failure(fully_populated()));
  for (what, needle) in census() {
    assert!(
      rendered.contains(needle),
      "{what} is missing from the Line rendering:\n{rendered}"
    );
  }
}

#[test]
fn the_two_renderers_carry_the_same_facts() {
  // Not the same bytes: `Plain` is ASCII and consults nothing, `Line`
  // has glyphs and ink. The same *facts*, which is the property that
  // makes a renderer swappable at the composition root.
  let view = View::failure(fully_populated());
  let line = Line::plain().render_to_string(&view);
  let plain = Plain::bare().render_to_string(&view);
  for (what, needle) in census() {
    assert!(
      plain.contains(needle),
      "{what} is missing from the Plain rendering:\n{plain}"
    );
    assert_eq!(
      line.contains(needle),
      plain.contains(needle),
      "{what} reaches one renderer and not the other"
    );
  }
}

#[test]
fn a_foreign_frame_is_counted_rather_than_drawn() {
  let view = View::failure(fully_populated());
  for (who, rendered) in [
    ("Line", Line::plain().render_to_string(&view)),
    ("Plain", Plain::bare().render_to_string(&view)),
  ] {
    assert!(
      !rendered.contains("make-derivation.nix"),
      "{who} must not draw a nixpkgs frame:\n{rendered}"
    );
    assert!(
      !rendered.contains("customisation.nix"),
      "{who} must not draw a nixpkgs frame:\n{rendered}"
    );

    // The count, read off the line that states the omission rather than
    // from anywhere on the page: a bare `2` would be satisfied by a line
    // number.
    let stated = rendered
      .lines()
      .find(|line| line.contains("shows them"))
      .unwrap_or_else(|| panic!("{who} states the omission:\n{rendered}"));
    assert!(
      stated.contains('2'),
      "{who} must state how many frames were folded: {stated}"
    );
    assert!(
      stated.contains("--show-trace"),
      "{who} must name the flag that shows them: {stated}"
    );
  }
}
