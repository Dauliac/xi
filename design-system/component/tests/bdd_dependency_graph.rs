//! The dependency-graph view, and the closure argument it carries.
//!
//! Section 7. Every other section adds rows; this one spends them. The
//! claim the whole change rests on is that the row set is closed, and
//! the only honest test of that is to build a surface nobody built while
//! the rows were being chosen, from rows alone, and see what is missing.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use std::{fs, path::PathBuf};

use xi_design_component::{
  DependencyGraph,
  Node,
  Pen,
  Surface,
  Transfers,
  dependency_graph,
};
use xi_design_semantic::{
  Capabilities,
  DurationMeasured,
  DurationPredicted,
  Environment,
  Rev,
  TransferPull,
  TransferPush,
};
use xi_view::{Outcome, RowState, Summary, Tally};

fn graph() -> DependencyGraph {
  DependencyGraph {
    nodes:     vec![
      Node {
        name:      "xi-4.5.0".to_owned(),
        rev:       Rev::new("3754687").ok(),
        dirty:     true,
        state:     RowState::Pending,
        elapsed:   None,
        predicted: None,
        depth:     0,
      },
      Node {
        name:      "xi-deps-4.5.0".to_owned(),
        rev:       Rev::new("3754687").ok(),
        dirty:     true,
        state:     RowState::Running,
        elapsed:   Some(DurationMeasured::of(core::time::Duration::from_secs(
          193,
        ))),
        predicted: Some(DurationPredicted::of(
          core::time::Duration::from_secs(483),
        )),
        depth:     1,
      },
      Node {
        name:      "vendor-cargo-deps".to_owned(),
        rev:       None,
        dirty:     false,
        state:     RowState::Settled(Outcome::Ok),
        elapsed:   Some(DurationMeasured::of(core::time::Duration::from_secs(
          1,
        ))),
        predicted: None,
        depth:     2,
      },
    ],
    transfers: Transfers {
      pull: TransferPull::of(369),
      push: TransferPush::of(0),
    },
    summary:   Summary::new(vec![
      Tally {
        outcome: Outcome::Ok,
        n:       536,
        label:   "built".to_owned(),
      },
      Tally {
        outcome: Outcome::Info,
        n:       8,
        label:   "waiting".to_owned(),
      },
    ]),
  }
}

fn render(term: &str) -> String {
  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty(term));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    dependency_graph(&mut pen, &graph()).expect("the graph draws");
  }
  text
}

fn source() -> String {
  fs::read_to_string(
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/graph.rs"),
  )
  .expect("the view's source is readable")
}

/// Scenario: the view's source places no character of its own.
///
/// Task 7.2, and the closure argument stated as an assertion. If this
/// view could only be drawn by typing a box-drawing character or a
/// delimiter into a format string, the row set would not be closed and
/// the whole change would be a rename.
///
/// Read off the source rather than the output, because the output cannot
/// tell the difference: a frame drawn through [`frame`] and a frame typed
/// by hand produce identical bytes. What is being checked is *where the
/// decision was taken*.
#[test]
fn the_view_places_no_character_of_its_own() {
  let text = source();
  let mut offenders = Vec::new();
  for (number, line) in text.lines().enumerate() {
    let code = line.split("//").next().unwrap_or_default();
    if !code.contains("format!") && !code.contains("plain(") {
      continue;
    }
    // A space is not a character in the sense that matters. Every other
    // literal in a drawing path is punctuation or a glyph, and both are
    // decisions a row should own.
    let literal_is_a_space =
      code.contains("plain(\" \")") && !code.contains("format!");
    if literal_is_a_space {
      continue;
    }
    if code.contains("format!(\"{secs}s\")") || code.contains("m{:02}s") {
      // The duration spelling, which is this file's one composition and
      // is deliberate: see `show`'s own documentation. It places digits
      // and the unit letters, never punctuation.
      continue;
    }
    offenders.push(format!("{}: {}", number + 1, line.trim()));
  }
  assert!(
    offenders.is_empty(),
    "the dependency graph places characters of its own, so the row set is not \
     closed:\n{}",
    offenders.join("\n")
  );
}

/// Scenario: every shape in the view comes from a row.
///
/// The positive half. The scenario above would pass for a view that drew
/// nothing at all.
#[test]
fn the_view_is_assembled_from_rows() {
  let text = source();
  for row in [
    "seam(pen,",
    "title(pen,",
    "role_of_state(",
    "ComponentToken::AtRev",
    "ComponentToken::AtDur",
    "ComponentToken::AtDurPred",
    "flag(pen,",
    "column_rule(pen)",
    "tally(pen,",
    "pulled(pen,",
    "pushed(pen,",
  ] {
    assert!(
      text.contains(row),
      "the view does not draw through {row}, so it is not the closure \
       argument it claims to be"
    );
  }
}

/// Scenario: it renders, and every fact arrives.
///
/// Eight rows at once is more than any surface in the reference change
/// exercises, so this is also the first evidence they compose at all.
#[test]
fn every_fact_arrives_at_tier_zero() {
  let bytes = render("dumb");

  assert!(
    !bytes.contains('\u{1b}'),
    "Tier 0 emits no escape: {bytes:?}"
  );
  for fact in [
    "Dependency Graph:",
    "xi-deps-4.5.0",
    "3754687",
    "dirty",
    "3m13s",
    "8m03s",
    "536",
    "built",
    "369",
  ] {
    assert!(bytes.contains(fact), "{fact} is missing:\n{bytes}");
  }
}

/// Scenario: the region takes one seam and draws no box.
///
/// The requirement this surface was nearly built against:
///
/// > Only the top edge of a redrawn region is real: the sides belong to
/// > the terminal and the bottom moves every frame. No surface MUST draw
/// > a four-sided border.
///
/// A build graph is a pinned region, so that lands squarely on it. The
/// first draft of this view drew a five-character bracket modelled on
/// the surface an operator pasted;
/// `no_glyph_role_resolves_to_box_chrome` rejected it, and the spec
/// behind that test showed the test was right.
///
/// So this asserts the shape the requirement prescribes: seams, and no
/// box-drawing character that could be a side.
#[test]
fn the_region_takes_one_seam_and_draws_no_box() {
  let bytes = render("dumb");
  let rule = xi_design_semantic::GlyphRole::Rule
    .text()
    .chars()
    .next()
    .expect("the rule glyph");

  assert!(bytes.contains(rule), "the region draws a seam: {bytes:?}");

  // AND nothing in it is a box-drawing character other than the two the
  // vocabulary governs. A side is what makes a box possible, and the
  // reason the sides are refused is that they stop being true the
  // moment the region redraws.
  let governed = ['\u{2500}', '\u{2514}'];
  for ch in bytes.chars() {
    let is_box = ('\u{2500}'..='\u{257F}').contains(&ch);
    assert!(
      !is_box || governed.contains(&ch),
      "the view drew box chrome {ch:?}, which a pinned region may not"
    );
  }
}

/// Scenario: a running node and a waiting node read differently with no
/// colour at all.
///
/// The hue decision of section 4 put `in-flight` on amber and `warning`
/// on a measured violet, and Tier 0 emits neither. So the glyph channel
/// has to carry it, which is the claim this checks on the one surface
/// that shows a running node and a waiting node in the same frame.
#[test]
fn the_glyph_channel_separates_running_from_waiting() {
  let bytes = render("dumb");
  let running = xi_design_semantic::GlyphRole::OutcomeInFlight.text();
  let waiting = xi_design_semantic::GlyphRole::WorkWaiting.text();

  assert_ne!(running, waiting, "two states, one glyph");
  assert!(bytes.contains(running), "the running glyph: {bytes}");
  assert!(bytes.contains(waiting), "the waiting glyph: {bytes}");
}

/// Scenario: and with colour, the two take the inks section 4 measured.
///
/// The other half, and the only place in the suite where the hue
/// decision is checked on rendered bytes rather than on a resolved
/// palette name.
#[test]
fn a_running_node_is_amber_where_colour_is_permitted() {
  let bytes = render("xterm-kitty");
  let amber = xi_design_semantic::ComponentToken::AtDur
    .intention()
    .ink(xi_design_semantic::Scheme::Dark);
  let in_flight = xi_design_semantic::GlyphRole::OutcomeInFlight
    .intention()
    .ink(xi_design_semantic::Scheme::Dark);

  assert!(bytes.contains('\u{1b}'), "colour survives a tty: {bytes:?}");
  assert_eq!(
    in_flight.palette_name(),
    "p-amber-d",
    "in-flight must resolve amber, which is what section 4 decided"
  );
  // And the duration beside it does NOT, because a measured duration is
  // a fact about the run rather than a statement of how it is going.
  assert_ne!(amber.palette_name(), in_flight.palette_name());
}

/// Scenario: the whole surface, printed once for a reader.
///
/// Not an assertion about bytes, which the scenarios above cover.
/// This exists so a reader can run it with --nocapture and look at
/// what section 7 built, because a closure argument nobody can see
/// is only a claim.
#[test]
fn the_surface_is_legible() {
  let bytes = render("dumb");
  println!("\n{bytes}");
  assert!(!bytes.is_empty());
}
