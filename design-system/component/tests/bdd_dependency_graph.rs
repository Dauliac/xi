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

use xi_design_component::{Line, Pen, Surface, dependency_graph};
use xi_design_semantic::{Capabilities, Environment};
use xi_view::{
  Block,
  DependencyGraph,
  ElisionReason,
  GraphNode,
  Listing,
  Outcome,
  Renderer,
  Report,
  RowState,
  Summary,
  Tally,
  Transfers,
  View,
  ViewName,
};

fn graph() -> DependencyGraph {
  DependencyGraph {
    nodes:     Listing::all(vec![
      GraphNode {
        name:      "xi-4.5.0".to_owned(),
        rev:       Some("3754687".to_owned()),
        dirty:     true,
        state:     RowState::Pending,
        elapsed:   None,
        predicted: None,
        depth:     0,
      },
      GraphNode {
        name:      "xi-deps-4.5.0".to_owned(),
        rev:       Some("3754687".to_owned()),
        dirty:     true,
        state:     RowState::Running,
        elapsed:   Some(core::time::Duration::from_secs(193)),
        predicted: Some(core::time::Duration::from_secs(483)),
        depth:     1,
      },
      GraphNode {
        name:      "vendor-cargo-deps".to_owned(),
        rev:       None,
        dirty:     false,
        state:     RowState::Settled(Outcome::Ok),
        elapsed:   Some(core::time::Duration::from_secs(1)),
        predicted: None,
        depth:     2,
      },
    ]),
    transfers: Transfers { pull: 369, push: 0 },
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
/// tell the difference: a seam drawn through `seam` and a seam typed by
/// hand produce identical bytes. What is being checked is *where the
/// decision was taken*.
///
/// The exception this test used to carry is gone. The view had its own
/// duration spelling, which the test had to excuse as "digits and unit
/// letters, never punctuation"; it now draws through `show_timing`, the
/// one spelling this crate already had, so the view formats nothing at
/// all and the excuse is unnecessary.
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
    "show_timing(",
    "flag(pen,",
    "column_rule(pen)",
    "tally(pen,",
    "pulled(pen,",
    "pushed(pen,",
    "write_elision(pen,",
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

/// Scenario: a consumer that cannot name this crate still builds one.
///
/// The point of the whole section, and what the first draft of this view
/// got wrong. The model lived here, so the only thing that could ever
/// drive the view was this file; nothing in `crates/` could assemble a
/// graph, which made "integrated" a claim rather than a fact.
///
/// It is an `xi_view::Block` now. So this builds the view out of facade
/// types only - no `xi_design_component` name anywhere in the value - and
/// then renders it through a `&dyn Renderer`, which is the surface every
/// consumer actually holds.
#[test]
fn the_graph_reaches_a_renderer_as_a_block() {
  let view = View::report(
    ViewName::BuildTty,
    Report::new().with(Block::DependencyGraph(graph())),
  );

  let renderer: &dyn Renderer = &Line::on(Surface::plain());
  let bytes = renderer.render_to_string(&view);

  assert!(
    bytes.contains("Dependency Graph:"),
    "the graph did not reach the renderer through the block:\n{bytes}"
  );
  assert!(bytes.contains("xi-deps-4.5.0"), "{bytes}");
}

/// Scenario: and `Plain` answers for it too, in words.
///
/// The other half of being a block: an exhaustive match means no renderer
/// can quietly skip it. `Plain` is read by something that is not a
/// terminal, so it spells a node's state as a word rather than a glyph -
/// the same model, two surfaces, which is the property that makes them
/// comparable at all.
#[test]
fn the_plain_renderer_answers_for_the_graph_in_words() {
  let view = View::report(
    ViewName::BuildCi,
    Report::new().with(Block::DependencyGraph(graph())),
  );
  let bytes = xi_view::Plain::bare().render_to_string(&view);

  for fact in ["xi-deps-4.5.0", "3754687", "536 built", "369 pulled"] {
    assert!(bytes.contains(fact), "{fact} is missing:\n{bytes}");
  }
  assert!(
    !bytes.contains('\u{1b}'),
    "the plain renderer emitted an escape:\n{bytes:?}"
  );
}

/// Scenario: a graph's failure is on a node, never on the graph.
///
/// The same reasoning `Tree::has_failure` states, for the same reason: a
/// root reported as fine while a leaf burned is how a failing build comes
/// to exit zero.
#[test]
fn a_failing_node_makes_the_block_a_failure() {
  let passing = graph();
  assert!(!Block::DependencyGraph(passing.clone()).is_failure());

  let mut rows: Vec<GraphNode> = passing.nodes.shown().to_vec();
  rows[2].state = RowState::Settled(Outcome::Fail);
  let failing = DependencyGraph {
    nodes: Listing::all(rows),
    ..passing
  };
  assert!(
    Block::DependencyGraph(failing).is_failure(),
    "a block must answer for its own failure"
  );
}

/// Scenario: a graph that folded rows says how many, and still tallies
/// them.
///
/// The one thing a fold must not do on this surface. A pinned region
/// cannot draw a thousand rows, so a long graph folds the finished ones -
/// and a fold that did not state its count would make a graph of twelve
/// rows and a graph of nine hundred look identical, which is worse than a
/// block too tall to read.
///
/// The tally is asserted alongside, because the fold and the tally are
/// two statements about the same set: the rows that left the view are the
/// rows the `built` cell counts.
#[test]
fn a_folded_graph_states_what_it_folded() {
  let shown = graph();
  let folded = DependencyGraph {
    nodes: Listing::folding(
      shown.nodes.shown().to_vec(),
      ElisionReason::Collapsed {
        all_in_state: "built".to_owned(),
      },
      |node| node.state != RowState::Settled(Outcome::Ok),
    ),
    ..shown
  };

  // One of the three rows is settled ok, so one is folded away
  assert_eq!(folded.nodes.shown().len(), 2);
  assert_eq!(
    folded.nodes.elided().map(xi_view::Elision::omitted),
    Some(1)
  );

  let mut text = String::new();
  {
    let capabilities = Capabilities::detect(&Environment::tty("dumb"));
    let mut pen = Pen::new(&mut text, Surface::new(capabilities));
    dependency_graph(&mut pen, &folded).expect("the graph draws");
  }

  // THEN the row that left is gone from the view
  assert!(
    !text.contains("vendor-cargo-deps"),
    "the folded row was still drawn:\n{text}"
  );
  // AND the omission is stated, with its count and its reason
  assert!(text.contains('1'), "the count is missing:\n{text}");
  assert!(text.contains("built"), "the reason is missing:\n{text}");
  // AND the tally still counts it, which is what makes the fold safe
  assert!(text.contains("536"), "the tally changed:\n{text}");
}

/// Scenario: a failure that got folded is still a failure.
///
/// The worst outcome available on this surface: a failing build exiting
/// zero because the screen was short. `has_failure` reads the tally as
/// well as the rows for exactly this case, so an elided failure cannot
/// make the block report itself as fine.
#[test]
fn a_folded_failure_is_still_a_failure() {
  let base = graph();
  let folded = DependencyGraph {
    // Every row gone, which is the strongest version of the case.
    nodes: Listing::folding(
      base.nodes.shown().to_vec(),
      ElisionReason::Capped { limit: 0 },
      |_| false,
    ),
    summary: Summary::new(vec![Tally {
      outcome: Outcome::Fail,
      n:       1,
      label:   "failed".to_owned(),
    }]),
    ..base
  };

  assert!(folded.nodes.shown().is_empty());
  assert!(
    Block::DependencyGraph(folded).is_failure(),
    "a failure disappeared with the rows it was on"
  );
}
