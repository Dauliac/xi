//! Task 4.3: the capability cascade, with redraw and colour as two
//! outputs rather than one tier number gating both.
//!
//! The trap is worth restating as a test file rather than a comment,
//! because it is the kind of thing that is obviously right once written
//! and obviously wrong once someone adds a `if tier == 0 { no colour }`
//! six months later. The two cases below are real and they pull in
//! opposite directions: CI wants colour without a cursor, and a reader
//! with `NO_COLOR` wants a cursor without colour.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use xi_design_semantic::{
  AppendOnly,
  Capabilities,
  Colour,
  ColourSuppressed,
  Environment,
  Redraw,
  Tier,
};

/// Scenario: CI is coloured and append-only.
#[test]
fn ci_is_coloured_and_append_only() {
  // GIVEN isatty(stderr) is false and NO_COLOR is unset
  let env = Environment::piped();

  // WHEN output is produced
  let caps = Capabilities::detect(&env);

  // THEN it is append-only AND coloured, which is Tier 1 rather than
  // Tier 0
  assert_eq!(caps.tier().number(), 1);
  assert!(caps.colour().is_allowed());
  assert_eq!(caps.redraw(), Redraw::AppendOnly(AppendOnly::NotATerminal));
}

/// Scenario: a tty with `NO_COLOR` still redraws.
#[test]
fn a_tty_with_no_color_still_redraws() {
  // GIVEN a tty at Tier 2 with NO_COLOR set
  let env = Environment {
    no_color: true,
    ..Environment::tty("xterm-kitty")
  };

  // WHEN output is produced
  let caps = Capabilities::detect(&env);

  // THEN the pinned region is still redrawn, with no colour
  assert!(caps.tier() >= Tier::Synchronised);
  assert!(caps.redraw().is_allowed());
  assert_eq!(
    caps.colour(),
    Colour::Suppressed(ColourSuppressed::NoColorRequested)
  );
}

/// Scenario: neither axis gates the other, over every input combination.
///
/// The two scenarios above are the two cases that occur. This is the
/// proof that they are not the only two that work: across the whole
/// cross product of inputs, flipping a colour input never changes the
/// redraw answer and flipping the tty flag never changes the colour
/// answer. A tier number gating both fails this immediately.
#[test]
fn flipping_one_axis_never_moves_the_other() {
  let terms = [
    None,
    Some("dumb"),
    Some("xterm-256color"),
    Some("xterm-kitty"),
  ];
  for term in terms {
    for is_tty in [false, true] {
      for no_color in [false, true] {
        for clicolor_force in [false, true] {
          let base = Environment {
            stderr_is_tty: is_tty,
            term: term.map(str::to_owned),
            term_program: None,
            no_color,
            clicolor_force,
          };
          let here = Capabilities::detect(&base);

          // Flipping a colour-only input leaves redraw alone.
          let colour_flipped = Environment {
            no_color: !no_color,
            clicolor_force: !clicolor_force,
            ..base.clone()
          };
          assert_eq!(
            Capabilities::detect(&colour_flipped).redraw(),
            here.redraw(),
            "NO_COLOR/CLICOLOR_FORCE moved the redraw answer for \
             {term:?}/tty={is_tty}"
          );

          // And flipping the tty flag leaves colour alone.
          let tty_flipped = Environment {
            stderr_is_tty: !is_tty,
            ..base.clone()
          };
          assert_eq!(
            Capabilities::detect(&tty_flipped).colour(),
            here.colour(),
            "isatty moved the colour answer for {term:?}"
          );
        }
      }
    }
  }
}

/// Scenario: `TERM=dumb` is the one input that reaches both axes.
///
/// Independent axes may share an input; they may not share an answer.
/// `dumb` describes a terminal with no SGR at all, so it is genuinely a
/// fact about both, and saying so explicitly is what stops the next
/// reader "fixing" the duplication by reintroducing a single tier.
#[test]
fn a_dumb_terminal_is_tier_zero_and_uncoloured() {
  let env = Environment::tty("dumb");
  let caps = Capabilities::detect(&env);
  assert_eq!(caps.tier(), Tier::Bytes);
  assert_eq!(
    caps.colour(),
    Colour::Suppressed(ColourSuppressed::TerminalIsDumb)
  );
  assert_eq!(
    caps.redraw(),
    Redraw::AppendOnly(AppendOnly::TerminalCannotSynchronise),
    "there is a terminal; it just cannot synchronise an update"
  );
}

/// Scenario: `NO_COLOR` wins over `CLICOLOR_FORCE`.
///
/// An operator who set `NO_COLOR` asked for no colour. A variable that
/// overrode an explicit request would make the request worthless, and
/// `NO_COLOR`'s own specification says a program should honour it when
/// it is present at any value including empty.
#[test]
fn an_explicit_request_for_no_colour_is_honoured() {
  let env = Environment {
    no_color: true,
    clicolor_force: true,
    ..Environment::tty("xterm-kitty")
  };
  assert_eq!(
    Capabilities::detect(&env).colour(),
    Colour::Suppressed(ColourSuppressed::NoColorRequested)
  );
}

/// Scenario: `CLICOLOR_FORCE` restores colour a dumb terminal removed.
#[test]
fn forcing_colour_overrides_the_terminal_description() {
  let env = Environment {
    clicolor_force: true,
    ..Environment::tty("dumb")
  };
  let caps = Capabilities::detect(&env);
  assert!(caps.colour().is_allowed());
  // ...and the tier is untouched, which is the whole point.
  assert_eq!(caps.tier(), Tier::Bytes);

  // AND the one combination where the two independent answers
  // contradict each other has a stated resolution rather than a
  // per-renderer one: `Colour::Allowed` is permission, `Tier::Bytes` is
  // "no escape sequence of any kind", and an SGR sequence is an escape
  // sequence. The tier wins, said once, on `Capabilities`.
  assert!(
    !caps.may_emit_sgr(),
    "permission to colour a terminal that cannot receive an escape is still \
     nothing on the screen"
  );

  // AND everywhere the axes agree, the reconciliation is the obvious
  // conjunction and adds nothing.
  for env in [Environment::piped(), Environment::tty("xterm-kitty")] {
    let caps = Capabilities::detect(&env);
    assert_eq!(caps.may_emit_sgr(), caps.colour().is_allowed());
    assert!(caps.may_emit_sgr());
  }
  let dumb = Capabilities::detect(&Environment::tty("dumb"));
  assert!(!dumb.colour().is_allowed() && !dumb.may_emit_sgr());
}

/// Scenario: a tier above 1 needs a terminal on the other end.
///
/// Synchronised output and hyperlinks are both answers to a cursor that
/// exists. A pipe gets Tier 1: coloured, append-only, and not pretending
/// it can redraw.
#[test]
fn a_pipe_never_reaches_tier_two_however_capable_term_says_it_is() {
  let env = Environment {
    term: Some("xterm-kitty".to_owned()),
    ..Environment::piped()
  };
  let caps = Capabilities::detect(&env);
  assert_eq!(caps.tier(), Tier::Sgr);
  assert!(!caps.redraw().is_allowed());
  assert!(caps.colour().is_allowed());
}

/// Scenario: an unidentifiable terminal still gets SGR.
///
/// Tier 0 is for `dumb` and nothing else. A `TERM` nobody recognises, or
/// none at all, is the commonest case xi actually runs in - a CI runner -
/// and dropping colour there for want of a terminfo entry would throw
/// information away for no reason.
#[test]
fn an_unknown_term_is_tier_one_rather_than_tier_zero() {
  for term in [None, Some("screen"), Some("vt100"), Some("eterm-color")] {
    let env = Environment {
      stderr_is_tty: true,
      term: term.map(str::to_owned),
      ..Environment::default()
    };
    let caps = Capabilities::detect(&env);
    assert_eq!(caps.tier(), Tier::Sgr, "{term:?}");
    assert!(caps.colour().is_allowed(), "{term:?}");
  }
}

/// Scenario: `plain()` is Tier 0 on every axis.
///
/// What `Envelope` and every machine-readable surface wants, and the
/// reason it is a constructor rather than four fields set by hand: a
/// surface that must be byte-identical across tty, pipe, file, `NO_COLOR`
/// set and unset needs one value it can name, not five it has to agree
/// about.
#[test]
fn plain_is_tier_zero_on_every_axis() {
  let caps = Capabilities::plain();
  assert_eq!(caps.tier(), Tier::Bytes);
  assert!(!caps.colour().is_allowed());
  assert!(!caps.redraw().is_allowed());
}
