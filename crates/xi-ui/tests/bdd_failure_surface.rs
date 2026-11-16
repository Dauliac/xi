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
  LogSelection,
  Origin,
  Plain,
  Remedy,
  Renderer,
  SourceLine,
  Span,
  StoreRewrite,
  Timing,
  View,
};

/// A frame in a flake input: somebody else's code.
fn foreign(path: &str, line: u32) -> Frame {
  Frame::at(Location::in_input("nixpkgs", path, line, None))
}

/// A failure with every field of the model populated.
fn fully_populated() -> Failure {
  Failure::new(
    Layer::Build,
    FailureKind::Rejected,
    "builder for b07-long-log failed with exit code 1",
  )
  .at(
    // One store path in, one openable path out. The hand-built pair
    // this replaces named two different files: `b07-long-log.nix` over
    // a store copy of `b07.nix`.
    Frame::at(StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
      "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/cases/build/\
       b07-long-log.nix",
      11,
      Some(7),
    ))
    .showing(Listing::all(vec![SourceLine {
      number: 11,
      text:   "  doCheck = true;".to_owned(),
    }]))
    .underlining(Span {
      line:    11,
      start:   2,
      width:   10,
      message: "the phase that failed".to_owned(),
    })
    .noting("declared by the operator"),
  )
  .tracing(
    vec![
      Frame::at(Location::on_disk("flake.nix", 4, None)).showing(Listing::all(
        vec![SourceLine {
          number: 4,
          text:   "packages.b07 = import ./cases;".to_owned(),
        }],
      )),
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
  .printing(LogSelection::failures().window("build", long_log()))
  .remedying(Remedy::always("xi build --show-trace", "see every frame"))
}

/// `b07-long-log`'s shape: 2 002 lines of compile steps with the one real
/// error at line 1 961, seventeen lines outside the last-25 window nix
/// keeps. The renderer is handed the log whole and the selection picks;
/// a hand-made list of kept lines would be this test choosing the window
/// the code is supposed to choose.
fn long_log() -> Vec<String> {
  (1..=2002)
    .map(|n| {
      if n == 1961 {
        "error: ld returned 1 exit status".to_owned()
      } else {
        format!("[{n}/2000] CC   src/module_{n}.o")
      }
    })
    .collect()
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
    ("the lines before it", "1958"),
    ("the lines after it", "39"),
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

// ---------------------------------------------------------------------
// Task 8.3: the prefix rule, which is one rule and not one per surface
// ---------------------------------------------------------------------

/// A path's prefix is the model's, so both surfaces print the same one.
///
/// The same defect this file was written for, pointed at spellings
/// instead of facts. `show_path` existed twice, once in `xi-view`'s
/// reference renderer and once here, and the two had already drifted: a
/// span of argv printed `argv:xi buidl` through `Plain` and `xi buidl`
/// through `Line`, so whether a location was the command line at all
/// depended on where the output was read.
#[test]
fn a_path_is_prefixed_the_same_way_on_every_surface() {
  let cases = [
    Location::on_disk("modules/base.nix", 1, None),
    Location::in_input(
      "nixpkgs",
      "/nix/store/1111111111111111111111111111111z-source/lib/x.nix",
      1,
      None,
    ),
    Location::in_argv("xi buidl", Some(4)),
    StoreRewrite::local_tree("/home/op/nix-error-dx").locate(
      "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/flake.nix",
      1,
      None,
    ),
  ];

  for location in cases {
    // The one spelling, from the one place that decides it.
    let spelling = location.path().spelled();
    let view = View::failure(
      Failure::new(Layer::Evaluation, FailureKind::Rejected, "it failed").at(
        Frame::at(location).showing(Listing::all(vec![SourceLine {
          number: 1,
          text:   "{ }".to_owned(),
        }])),
      ),
    );

    for (who, rendered) in [
      ("Line", Line::plain().render_to_string(&view)),
      ("Plain", Plain::bare().render_to_string(&view)),
    ] {
      assert!(
        rendered.contains(&spelling),
        "{who} must print the model's spelling {spelling:?}:\n{rendered}"
      );
      assert!(
        !rendered.contains(".//"),
        "{who} made the relative claim twice:\n{rendered}"
      );
      assert!(
        !rendered.contains(":./"),
        "{who} gave an input path the local tree's claim:\n{rendered}"
      );
    }
  }
}

/// The spelling rule is not re-exported as parts a caller could
/// reassemble.
///
/// `show_path` here is a delegation, and that is the whole of what this
/// crate may do with the rule: the previous round of this change found
/// `xi-ui` re-exporting the bar-cell glyphs so a caller could draw a
/// fabricated progress fill by hand. A second copy of the prefix table
/// is the same shape of leak.
#[test]
fn the_surface_restates_no_part_of_the_prefix_rule() {
  for reference in [
    xi_view::PathRef::worktree("modules/base.nix"),
    xi_view::PathRef::input("nixpkgs", "lib/x.nix"),
    xi_view::PathRef::store("/nix/store/0rw4-source/x.nix"),
    xi_view::PathRef::argv("xi buidl"),
  ] {
    assert_eq!(
      xi_ui::show_path(&reference),
      reference.spelled(),
      "the surface must not spell a path its own way"
    );
  }
}
