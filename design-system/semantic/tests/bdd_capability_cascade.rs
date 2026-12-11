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
          // `XI_LIVE` joined this cross product with bead xi-9o4y. It is
          // a redraw-only input, so it belongs on exactly the same
          // footing as the colour-only ones: the assertions below say
          // that no input crosses from its own axis to the other, and a
          // new input exempted from the product would be a new way to
          // cross without anything noticing.
          for live in [None, Some(false), Some(true)] {
            let base = Environment {
              stderr_is_tty: is_tty,
              term: term.map(str::to_owned),
              term_program: None,
              no_color,
              clicolor_force,
              live,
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
               {term:?}/tty={is_tty}/live={live:?}"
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

            // And `XI_LIVE` moves neither the colour answer nor the
            // tier. It is an override on one axis, not a mode.
            for forced in [None, Some(false), Some(true)] {
              let live_flipped = Environment {
                live: forced,
                ..base.clone()
              };
              let there = Capabilities::detect(&live_flipped);
              assert_eq!(
                there.colour(),
                here.colour(),
                "XI_LIVE moved the colour answer for {term:?}"
              );
              assert_eq!(
                there.tier(),
                here.tier(),
                "XI_LIVE moved the tier for {term:?}"
              );
            }
          }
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
    Redraw::AppendOnly(AppendOnly::TerminalCannotAddressCursor),
    "there is a terminal; nothing can be asked to move its cursor"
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

// ---------------------------------------------------------------------
// Requirement: the redraw axis depends on a cursor, not on synchronised
// output (bead xi-9o4y, `openspec/changes/xi-live-redraw-gate`)
// ---------------------------------------------------------------------

/// Scenario: a plain tty gets a region.
///
/// The measured starting point of the whole change, stated as an
/// assertion. `TERM=xterm-256color` with `TERM_PROGRAM=herdr` on a real
/// tty resolved to `Redraw::AppendOnly(TerminalCannotSynchronise)`, so
/// `Driver::open` returned `None` and the animated build tree - fully
/// implemented, end to end - never rendered. Not for this machine only:
/// the same held for every xterm, every `gnome-terminal`, every `tmux`
/// and `screen` session, every `konsole` and Terminal.app.
#[test]
fn a_plain_tty_gets_a_region() {
  let env = Environment {
    term_program: Some("herdr".to_owned()),
    ..Environment::tty("xterm-256color")
  };
  let caps = Capabilities::detect(&env);

  assert!(
    caps.redraw().is_allowed(),
    "a plain tty was refused a region"
  );

  // AND the tier is unmoved. This is the half that makes the change
  // narrow: the allowlist keeps gating styled underlines and OSC 8
  // hyperlinks, which genuinely are not universal, and stops deciding
  // whether a cursor exists, which is universal outside `dumb`.
  assert_eq!(caps.tier(), Tier::Sgr);
  assert!(
    !caps.may_synchronise(),
    "a Tier 1 terminal was promised synchronised output"
  );
}

/// Scenario: a dumb terminal gets no region.
///
/// The one terminal still refused on its own description, and the reason
/// names the capability that is missing rather than the one that is
/// merely unadvertised.
#[test]
fn a_dumb_terminal_gets_no_region() {
  assert_eq!(
    Capabilities::detect(&Environment::tty("dumb")).redraw(),
    Redraw::AppendOnly(AppendOnly::TerminalCannotAddressCursor)
  );
}

/// Scenario: a pipe gets no region.
///
/// Named "not a terminal", which is a different refusal from the one
/// above and has to stay different: a pipe has no cursor at all, and a
/// `dumb` tty has one that nothing may be asked to move.
#[test]
fn a_pipe_gets_no_region_naming_the_reason() {
  assert_eq!(
    Capabilities::detect(&Environment::piped()).redraw(),
    Redraw::AppendOnly(AppendOnly::NotATerminal)
  );
}

/// Scenario: the allowlist still gates the higher tiers.
///
/// Stated over the whole allowlist in both directions, because the risk
/// this change carries is in exactly this pair: a terminal that gets a
/// region it should not, or a terminal that gets a marker it never
/// advertised.
#[test]
fn the_allowlist_still_gates_the_higher_tiers() {
  for listed in ["xterm-kitty", "wezterm", "ghostty", "foot", "alacritty"] {
    let caps = Capabilities::detect(&Environment::tty(listed));
    assert!(caps.tier() >= Tier::Synchronised, "{listed}");
    assert!(caps.may_synchronise(), "{listed}");
    assert!(caps.redraw().is_allowed(), "{listed}");
  }
  for unlisted in ["xterm-256color", "screen", "tmux-256color", "konsole"] {
    let caps = Capabilities::detect(&Environment::tty(unlisted));
    assert_eq!(caps.tier(), Tier::Sgr, "{unlisted}");
    assert!(!caps.may_synchronise(), "{unlisted}");
    // AND redraw is still allowed, which is the whole change.
    assert!(caps.redraw().is_allowed(), "{unlisted}");
  }
}

// ---------------------------------------------------------------------
// Requirement: the region can be forced on or off
// ---------------------------------------------------------------------

/// Scenario: forcing the region off on a capable terminal.
#[test]
fn forcing_the_region_off_on_a_capable_terminal() {
  let env = Environment {
    live: Some(false),
    ..Environment::tty("xterm-kitty")
  };
  let caps = Capabilities::detect(&env);
  assert_eq!(caps.redraw(), Redraw::AppendOnly(AppendOnly::Requested));

  // AND the markers go with it. `may_synchronise` reads both axes
  // precisely so that "Tier 2" cannot be mistaken for "a bracketed
  // frame" once a region can be absent from a Tier 2 terminal.
  assert!(!caps.may_synchronise());
  assert_eq!(caps.tier(), Tier::Hyperlinks, "the override moved the tier");
}

/// Scenario: forcing the region on.
///
/// Above the tier test, so it also overrides `TERM=dumb`. That is the
/// same shape `CLICOLOR_FORCE` already has for colour: an operator who
/// names a variable has said something the `TERM` entry cannot. The
/// cost if they are wrong is a garbled frame, which is cosmetic and
/// recoverable.
#[test]
fn forcing_the_region_on() {
  for term in ["xterm-256color", "dumb", "vt100"] {
    let env = Environment {
      live: Some(true),
      ..Environment::tty(term)
    };
    let caps = Capabilities::detect(&env);
    assert_eq!(caps.redraw(), Redraw::Allowed, "{term}");
    // AND the tier is still the tier, so a forced region on a `dumb`
    // terminal is a region with no markers and no colour rather than a
    // terminal promoted by an environment variable.
    assert!(!caps.may_synchronise(), "{term}");
  }
  assert_eq!(
    Capabilities::detect(&Environment {
      live: Some(true),
      ..Environment::tty("dumb")
    })
    .tier(),
    Tier::Bytes
  );
}

/// Scenario: forcing the region on cannot override a pipe.
///
/// The one refusal in this cascade that is not cosmetic. `CSI A` and
/// `CSI 2K` written into a pipe are bytes in a log somebody reads
/// afterwards, so this is the case where honouring the operator would
/// corrupt the thing they are trying to read. Every other refusal here
/// costs a redraw; this one costs the evidence.
#[test]
fn forcing_the_region_on_cannot_override_a_pipe() {
  let env = Environment {
    live: Some(true),
    ..Environment::piped()
  };
  assert_eq!(
    Capabilities::detect(&env).redraw(),
    Redraw::AppendOnly(AppendOnly::NotATerminal),
    "XI_LIVE=1 reached past isatty"
  );

  // And the positive control, in the same test, so this cannot pass
  // against an override that is ignored everywhere.
  assert!(
    Capabilities::detect(&Environment {
      live: Some(true),
      ..Environment::tty("xterm-256color")
    })
    .redraw()
    .is_allowed()
  );
}

/// Scenario: no reason variant reports a state the cascade cannot reach.
///
/// `AppendOnly` has three variants and the enum's own doc says a reason
/// that can report an unreachable state is worse than no reason. This is
/// the measurement behind that claim: every variant is produced by some
/// environment, over the same cross product the independence proof uses.
/// `TerminalCannotSynchronise` failed this once it stopped being
/// reachable, which is why it was removed rather than renamed.
#[test]
fn every_append_only_reason_is_reachable() {
  let mut seen = Vec::new();
  for term in [
    None,
    Some("dumb"),
    Some("xterm-256color"),
    Some("xterm-kitty"),
  ] {
    for stderr_is_tty in [false, true] {
      for live in [None, Some(false), Some(true)] {
        let env = Environment {
          stderr_is_tty,
          term: term.map(str::to_owned),
          live,
          ..Environment::default()
        };
        if let Redraw::AppendOnly(why) = Capabilities::detect(&env).redraw() {
          if !seen.contains(&why) {
            seen.push(why);
          }
        }
      }
    }
  }
  for reason in [
    AppendOnly::NotATerminal,
    AppendOnly::TerminalCannotAddressCursor,
    AppendOnly::Requested,
  ] {
    assert!(
      seen.contains(&reason),
      "{reason:?} is a reason no environment produces"
    );
  }
  assert_eq!(seen.len(), 3, "an unexpected reason appeared: {seen:?}");
}
