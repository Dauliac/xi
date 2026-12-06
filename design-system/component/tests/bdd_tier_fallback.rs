//! Tier fallback: a component gets plainer as the tier drops and never
//! becomes ambiguous.
//!
//! > "Tier 0 carries the whole message."
//!
//! The thing worth being precise about is what a tier actually gates.
//! [`Tier`] is about **escape sequences** - "Tier 0: bytes, no escape
//! sequence of any kind", Tier 2 synchronised output, Tier 3 OSC 8 -
//! and colour is a *separate* axis of the same cascade. So a tier
//! fallback in this crate drops SGR and drops hyperlinks; it does not
//! swap glyph characters, because no capability in `xi-design-semantic` answers
//! "can this terminal render U+2713" and inventing one here would be a
//! renderer inventing an axis.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_design_component::{Line, Surface};
use xi_design_semantic::{Capabilities, Environment, Redraw, Tier};
use xi_view::{
  Block,
  Frame,
  Listing,
  Outcome,
  Renderer,
  Report,
  RowState,
  SourceLine,
  Span,
  StatusList,
  StatusRow,
  StoreRewrite,
  View,
  ViewName,
};

fn frame() -> Frame {
  // Through the rewrite, which is the only thing holding both the store
  // path and the root it was copied from.
  Frame::at(StoreRewrite::local_tree("/home/op/host").locate(
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/modules/base.nix",
    12,
    Some(5),
  ))
  .showing(Listing::all(vec![SourceLine {
    number: 12,
    text:   "  services.foo.enable = true;".to_owned(),
  }]))
  .underlining(Span {
    line:    12,
    start:   11,
    width:   3,
    message: "attribute `foo` missing".to_owned(),
  })
  .noting("defined in nixpkgs")
}

fn render(environment: &Environment, block: Block) -> String {
  let capabilities = Capabilities::detect(environment);
  Line::on(Surface::new(capabilities)).render_to_string(&View::report(
    ViewName::ReportFailure,
    Report::new().with(block),
  ))
}

/// Scenario: Tier 0 carries the whole message.
///
/// No escape byte at all, and every fact still present: the glyph, the
/// severity word, the openable path, the store path it was rewritten
/// from, and the span's message.
#[test]
fn tier_zero_carries_the_whole_message() {
  let bytes = render(&Environment::tty("dumb"), Block::Frame(frame()));
  assert!(
    !bytes.contains('\u{1b}'),
    "Tier 0 emits no escape: {bytes:?}"
  );
  for fact in [
    "./modules/base.nix:12:5",
    "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source",
    "attribute `foo` missing",
    "defined in nixpkgs",
  ] {
    assert!(
      bytes.contains(fact),
      "{fact} is missing at Tier 0:\n{bytes}"
    );
  }
}

/// Scenario: a severity survives having colour stripped.
///
/// Two channels, the glyph and the word, and neither is the colour.
#[test]
fn a_severity_survives_at_tier_zero() {
  let list = StatusList::all(vec![
    StatusRow::new("build", RowState::Settled(Outcome::Fail)),
    StatusRow::new("lint", RowState::Settled(Outcome::Ok)),
  ]);
  let bytes = render(&Environment::tty("dumb"), Block::StatusList(list));
  assert!(bytes.contains('\u{2717}'), "the failure glyph: {bytes}");
  assert!(bytes.contains('\u{2713}'), "the success glyph: {bytes}");
  assert!(bytes.contains("fail"), "{bytes}");
  assert!(bytes.contains("ok"), "{bytes}");
}

/// Scenario: moving a hue changes nothing at Tier 0.
///
/// Task 4.4. `in-flight` took amber and `warning` moved to a measured
/// violet, which is a change to one channel only. Tier 0 emits no hue at
/// all, so the bytes an operator on a `dumb` terminal reads must be
/// **identical** either side of that decision.
///
/// "No escape appears" is the weak half of that, because a render which
/// silently dropped the severity word would also contain no escape. So
/// this asserts the facts are present as well, and then the part that
/// actually matters: the two rows the decision touched carry *different
/// glyphs*. Once colour is gone the glyph is the only channel left, and
/// two rows sharing one would be indistinguishable here however well
/// their hues measured.
///
/// It is the test that makes a future repaint safe. If a later section
/// moves a hue and this fails, the repaint reached a channel it was not
/// supposed to touch.
#[test]
fn a_hue_decision_does_not_reach_tier_zero() {
  let list = StatusList::all(vec![
    StatusRow::new("deps", RowState::Running),
    StatusRow::new("lint", RowState::Settled(Outcome::Warn)),
  ]);
  let bytes = render(&Environment::tty("dumb"), Block::StatusList(list));

  // The in-flight row and the warning row are the two the hue decision
  // touched, and at Tier 0 they are distinguished by glyph and word.
  assert!(
    !bytes.contains('\u{1b}'),
    "Tier 0 emits no escape, so no hue reaches it: {bytes:?}"
  );
  assert!(bytes.contains("deps"), "{bytes}");
  assert!(bytes.contains("lint"), "{bytes}");
  assert!(
    bytes.contains("warn"),
    "the severity word survives: {bytes}"
  );

  // AND the two carry DIFFERENT glyphs, which is the channel that has to
  // do the work once the colour channel is gone. Two rows sharing a
  // glyph at Tier 0 would be indistinguishable there however well their
  // hues measured.
  let running = xi_design_semantic::GlyphRole::OutcomeInFlight.text();
  let warning = xi_design_semantic::GlyphRole::NeedsAttention.text();
  assert_ne!(
    running, warning,
    "in-flight and warning must differ on the glyph channel, because at Tier \
     0 it is the only channel left"
  );
  assert!(bytes.contains(running), "the in-flight glyph: {bytes}");
}

/// Scenario: a located diagnostic becomes a link only at Tier 3.
///
/// The one place in this crate where the tier changes the *bytes*
/// rather than only the ink, which is what makes "a component owns its
/// own tier fallback" a claim with output behind it.
#[test]
fn a_location_is_a_hyperlink_only_where_one_is_supported() {
  let mut tier_three = Environment::tty("xterm-ghostty");
  tier_three.term_program = Some("ghostty".to_owned());
  assert_eq!(Capabilities::detect(&tier_three).tier(), Tier::Hyperlinks);

  let linked = render(&tier_three, Block::Frame(frame()));
  assert!(
    linked.contains("\u{1b}]8;;file:///home/op/host/modules/base.nix"),
    "Tier 3 links the location: {linked:?}"
  );
  // And it links the *absolute* path. The printed spelling is relative
  // on purpose; a `file://` built from it resolves against whatever
  // working directory the terminal emulator holds, which opens the
  // wrong file or nothing at all.
  assert!(
    !linked.contains("\u{1b}]8;;file://modules/"),
    "a link built from the printed spelling: {linked:?}"
  );

  // Tier 2 is a capable terminal that does not advertise OSC 8.
  let tier_two = Environment::tty("alacritty");
  assert_eq!(Capabilities::detect(&tier_two).tier(), Tier::Synchronised);
  let plain = render(&tier_two, Block::Frame(frame()));
  assert!(!plain.contains("\u{1b}]8"), "{plain:?}");
  // AND the text is still there: a fallback makes a surface plainer,
  // never quieter.
  assert!(plain.contains("./modules/base.nix:12:5"), "{plain}");
}

/// Scenario: CI is coloured and append-only.
///
/// The trap task 4.3 names. A single tier number gating both would
/// throw CI's colour away because the stream is not a tty, and that is
/// a wrong answer in the single commonest case `xi` runs in.
#[test]
fn ci_is_coloured_and_append_only() {
  let capabilities = Capabilities::detect(&Environment::piped());
  assert_eq!(capabilities.tier(), Tier::Sgr);
  assert!(capabilities.may_emit_sgr(), "a CI log renders SGR");
  assert!(!capabilities.redraw().is_allowed());
  assert!(matches!(
    capabilities.redraw(),
    Redraw::AppendOnly(xi_design_semantic::AppendOnly::NotATerminal)
  ));

  let bytes = render(&Environment::piped(), Block::Frame(frame()));
  assert!(
    bytes.contains('\u{1b}'),
    "colour survives a pipe: {bytes:?}"
  );
  // And nothing in this crate ever moves a cursor, at any tier: a
  // settled report is append-only by construction, so the redraw axis
  // has nothing here to gate.
  for sequence in ["\u{1b}[2K", "\u{1b}[A", "\u{1b}[?2026", "\u{1b}[J"] {
    assert!(
      !bytes.contains(sequence),
      "a report moved the cursor: {bytes:?}"
    );
  }
}

/// Scenario: a tty with `NO_COLOR` loses its ink and keeps its shape.
///
/// "Someone who turned colour off did not ask for a different layout."
/// The two axes are independent, and this is the case that proves it
/// from the renderer's side: the SGR runs vanish and the OSC 8 link,
/// which is a tier fact rather than a colour one, does not.
#[test]
fn no_color_changes_the_ink_and_not_the_shape() {
  // Both environments declare a ground, which is what makes the
  // assertion below about the COLOUR axis. Without it the pair would
  // differ on the ground axis too: an undeclared ground caps the depth,
  // and `38;5;` is then absent from the coloured rendering for a reason
  // that has nothing to do with `NO_COLOR`. That the cap behaves that
  // way is `bdd_ground_depth.rs`; what this scenario pins is that
  // `NO_COLOR` takes the ink and leaves the layout and the hyperlink.
  let lit = Environment {
    xi_theme: Some("dark".to_owned()),
    ..Environment::tty("xterm-kitty")
  };
  let quiet = Environment {
    no_color: true,
    ..lit.clone()
  };
  let coloured = render(&lit, Block::Frame(frame()));
  let plain = render(&quiet, Block::Frame(frame()));

  assert!(coloured.contains("\u{1b}[38;5;"), "{coloured:?}");
  assert!(
    !plain.contains("\u{1b}[38;5;"),
    "NO_COLOR still inked: {plain:?}"
  );
  assert!(
    plain.contains("\u{1b}]8;;"),
    "NO_COLOR is not a tier: the hyperlink survives: {plain:?}"
  );
  // Strip the SGR runs from the coloured rendering and the two agree,
  // byte for byte: colour was the only difference.
  assert_eq!(strip_sgr(&coloured), plain, "NO_COLOR changed the layout");
}

/// Remove every `CSI ... m` run, and nothing else.
fn strip_sgr(text: &str) -> String {
  let mut out = String::new();
  let mut chars = text.chars().peekable();
  while let Some(ch) = chars.next() {
    if ch == '\u{1b}' && chars.peek() == Some(&'[') {
      for next in chars.by_ref() {
        if next == 'm' {
          break;
        }
      }
    } else {
      out.push(ch);
    }
  }
  out
}
