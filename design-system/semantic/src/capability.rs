//! The capability cascade, in one place, with two independent outputs.
//!
//! > "Whether the renderer may redraw is decided by `isatty(stderr)` and
//! > the tier. Whether it may use colour is decided by `NO_COLOR`,
//! > `CLICOLOR_FORCE` and `TERM`. Neither MUST gate the other."
//!
//! This is the trap the task names, and it is worth being precise about
//! why it is a trap rather than a nicety. A single tier number gating
//! both produces two wrong answers at once, and they are the two cases
//! that actually occur:
//!
//! * **CI.** `isatty(stderr)` is false, `NO_COLOR` is unset. The output must be
//!   append-only, because there is no cursor to move, **and** coloured, because
//!   the log viewer renders SGR. A tier number that dropped to 0 because the
//!   stream is not a tty throws the colour away for no reason.
//! * **A tty with `NO_COLOR`.** The pinned region must still redraw. Someone
//!   who turned colour off did not ask for a different layout.
//!
//! So [`Capabilities`] has three fields and they are computed from
//! overlapping inputs by separate rules. `TERM` appears in both, which is
//! fine: independent axes may share an input, they may not share an
//! answer.
//!
//! # Where this gets called
//!
//! Once, at the composition root (`crates/xi/src/lib.rs`, task 15.3),
//! and nowhere else. A library that detected capabilities for itself
//! would be the composition root smuggled downward, which is the thing
//! `xi-output-architecture` forbids. Everything here takes an
//! [`Environment`] by value and touches no process state, so a test owns
//! the inputs completely.

/// What the terminal can be asked to do.
///
/// Tier 0 is not a degraded mode: "Tier 0 carries the whole message", and
/// a component may get plainer as the tier drops but may never become
/// ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
  /// Bytes. No escape sequence of any kind.
  Bytes,
  /// SGR colour and weight.
  Sgr,
  /// Styled underlines and synchronised output.
  Synchronised,
  /// OSC 8 hyperlinks.
  Hyperlinks,
}

impl Tier {
  /// The tier as the number the specification uses.
  #[must_use]
  pub const fn number(self) -> u8 {
    match self {
      Self::Bytes => 0,
      Self::Sgr => 1,
      Self::Synchronised => 2,
      Self::Hyperlinks => 3,
    }
  }
}

/// Whether colour may be emitted. An axis of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Colour {
  /// Emit SGR colour.
  Allowed,
  /// Emit none, and say why, because "no colour" has four different
  /// causes and an operator debugging one wants to know which.
  Suppressed(ColourSuppressed),
}

impl Colour {
  /// Whether colour may be emitted.
  #[must_use]
  pub const fn is_allowed(self) -> bool {
    matches!(self, Self::Allowed)
  }
}

/// Why colour is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColourSuppressed {
  /// `NO_COLOR` is set.
  NoColorRequested,
  /// `TERM=dumb`, which describes a terminal with no SGR at all.
  TerminalIsDumb,
}

/// Whether the renderer may move the cursor. The other axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Redraw {
  /// A pinned region may be erased and rewritten.
  Allowed,
  /// Append only, and why.
  AppendOnly(AppendOnly),
}

impl Redraw {
  /// Whether the renderer may redraw.
  #[must_use]
  pub const fn is_allowed(self) -> bool {
    matches!(self, Self::Allowed)
  }
}

/// Why output is append-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppendOnly {
  /// There is no terminal on the error stream: a pipe, a file, a CI log.
  NotATerminal,
  /// There is a terminal, but it cannot synchronise an update, so a
  /// redraw would tear.
  TerminalCannotSynchronise,
}

/// Everything the cascade reads, as a value.
///
/// No `std::env`, no `isatty`, no global: the composition root collects
/// these once and hands them over. That is what makes every scenario
/// below a plain unit test with no environment to restore and no
/// `serial_test`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environment {
  /// `isatty(2)`.
  pub stderr_is_tty:  bool,
  /// `TERM`, absent when the variable is not set.
  pub term:           Option<String>,
  /// `TERM_PROGRAM`, which is how several terminals identify themselves
  /// when `TERM` says only `xterm-256color`.
  pub term_program:   Option<String>,
  /// `NO_COLOR`, set when the variable is present and **not empty**,
  /// whatever its value.
  ///
  /// So `NO_COLOR=0` suppresses colour and `NO_COLOR=` does not, which
  /// reads backwards until you know the convention is about presence
  /// rather than truth. This is <https://no-color.org>'s rule verbatim:
  /// "when present and not an empty string (regardless of its value)".
  ///
  /// This doc said "counts as set at any value including empty" until
  /// bead xi-jejm, which is the opposite rule for the empty case. The
  /// specs under `openspec/changes/xi-output-design-system/specs/` say
  /// only "set" and "unset" and never address an empty value, so there
  /// was nothing to contradict and the published convention decides.
  /// Nothing implemented either rule at the time, because the cascade
  /// had no producer: this field was only ever filled in by hand, in
  /// tests. The composition root's `environment()` is the first caller
  /// that has to choose, and it chooses here.
  pub no_color:       bool,
  /// `CLICOLOR_FORCE`, set when the variable is present and is neither
  /// empty nor `0`.
  ///
  /// The empty case is not in <https://bixense.com/clicolors/>, which
  /// says only `!= 0`. It is resolved the same way as [`no_color`]'s
  /// for consistency: an empty variable is not an instruction.
  ///
  /// [`no_color`]: Self::no_color
  pub clicolor_force: bool,
}

impl Environment {
  /// The environment a pipe or a file presents: no tty, nothing set.
  #[must_use]
  pub fn piped() -> Self {
    Self::default()
  }

  /// A terminal identifying itself as `term`.
  #[must_use]
  pub fn tty(term: &str) -> Self {
    Self {
      stderr_is_tty: true,
      term: Some(term.to_owned()),
      ..Self::default()
    }
  }

  /// `TERM`, lowercased, or the empty string when unset.
  fn term_name(&self) -> String {
    self.term.as_deref().unwrap_or_default().to_lowercase()
  }

  /// Whether `TERM` is literally `dumb`, which is the one value that
  /// describes a terminal with no SGR at all.
  fn terminal_is_dumb(&self) -> bool {
    self.term_name() == "dumb"
  }
}

/// Terminals known to implement the synchronised-output private mode
/// (`CSI ? 2026 h`) and styled underlines, which is what Tier 2 is.
///
/// A list and not a probe, deliberately. Probing means writing a query
/// and waiting for an answer on a stream that may not come back, and a
/// renderer that blocks on startup is worse than one that is plain.
const SYNCHRONISED: &[&str] = &[
  "kitty",
  "wezterm",
  "ghostty",
  "alacritty",
  "foot",
  "contour",
  "rio",
];

/// Terminals known to implement OSC 8 hyperlinks, which is Tier 3.
const HYPERLINKS: &[&str] = &[
  "kitty", "wezterm", "ghostty", "foot", "contour", "rio", "iterm",
];

fn advertises(env: &Environment, known: &[&str]) -> bool {
  let term = env.term_name();
  let program = env
    .term_program
    .as_deref()
    .unwrap_or_default()
    .to_lowercase();
  known
    .iter()
    .any(|name| term.contains(name) || program.contains(name))
}

/// The three answers, decided once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
  tier:   Tier,
  colour: Colour,
  redraw: Redraw,
}

impl Capabilities {
  /// Run the cascade.
  #[must_use]
  pub fn detect(env: &Environment) -> Self {
    Self {
      tier:   Self::tier_of(env),
      colour: Self::colour_of(env),
      redraw: Self::redraw_of(env),
    }
  }

  /// Tier 0 with no colour and no redraw, which is what `Envelope` and
  /// every machine-readable surface wants.
  #[must_use]
  pub const fn plain() -> Self {
    Self {
      tier:   Tier::Bytes,
      colour: Colour::Suppressed(ColourSuppressed::TerminalIsDumb),
      redraw: Redraw::AppendOnly(AppendOnly::NotATerminal),
    }
  }

  /// What the terminal can be asked to do.
  #[must_use]
  pub const fn tier(self) -> Tier {
    self.tier
  }

  /// Whether colour may be emitted.
  #[must_use]
  pub const fn colour(self) -> Colour {
    self.colour
  }

  /// Whether the cursor may be moved.
  #[must_use]
  pub const fn redraw(self) -> Redraw {
    self.redraw
  }

  /// Whether an SGR sequence may actually be written.
  ///
  /// # Why this exists
  ///
  /// The two axes are independent and they share inputs, which is
  /// deliberate - but one combination makes them *contradict*, and a
  /// contradiction with no stated resolution is a decision each renderer
  /// takes for itself, which is the per-call-site choice this crate
  /// exists to abolish.
  ///
  /// `CLICOLOR_FORCE=1` with `TERM=dumb` is that combination:
  /// [`colour`](Self::colour) answers `Allowed` because the operator
  /// asked explicitly, and [`tier`](Self::tier) answers [`Tier::Bytes`],
  /// documented as "no escape sequence of any kind". SGR colour is an
  /// escape sequence.
  ///
  /// The precedence is stated once, here: **the tier wins.** Colour is
  /// permission and the tier is capability, and permission to do
  /// something the terminal cannot receive is still nothing on the
  /// screen. Neither axis is bent to agree - forcing colour genuinely
  /// does not raise the tier, and that remains the point - but a
  /// renderer asks this one question instead of reconciling two answers.
  #[must_use]
  pub const fn may_emit_sgr(self) -> bool {
    self.colour.is_allowed() && self.tier.number() >= Tier::Sgr.number()
  }

  /// The tier axis.
  ///
  /// `TERM=dumb` is the only thing that forces Tier 0. An unidentifiable
  /// `TERM`, or none at all, still gets Tier 1: SGR colour and weight
  /// are universal in anything that is not `dumb`, and a CI log with no
  /// `TERM` set is the single commonest case xi runs in. Nothing about
  /// colour being suppressed appears here.
  fn tier_of(env: &Environment) -> Tier {
    if env.terminal_is_dumb() {
      return Tier::Bytes;
    }
    // Tier 2 and above need a terminal on the other end: synchronised
    // output and hyperlinks are both answers to a cursor that exists.
    if !env.stderr_is_tty {
      return Tier::Sgr;
    }
    if !advertises(env, SYNCHRONISED) {
      return Tier::Sgr;
    }
    if advertises(env, HYPERLINKS) {
      Tier::Hyperlinks
    } else {
      Tier::Synchronised
    }
  }

  /// The colour axis.
  ///
  /// `NO_COLOR` wins over `CLICOLOR_FORCE`: an operator who set the
  /// first asked for no colour, and a variable that overrode an explicit
  /// request would make the request worthless. `isatty` is deliberately
  /// absent: a pipe that is not a tty is still read by something that
  /// renders SGR, and the CI scenario turns on exactly that.
  fn colour_of(env: &Environment) -> Colour {
    if env.no_color {
      return Colour::Suppressed(ColourSuppressed::NoColorRequested);
    }
    if env.clicolor_force {
      return Colour::Allowed;
    }
    if env.terminal_is_dumb() {
      return Colour::Suppressed(ColourSuppressed::TerminalIsDumb);
    }
    Colour::Allowed
  }

  /// The redraw axis.
  ///
  /// `isatty(stderr)` and the tier, and nothing else. `NO_COLOR` is
  /// deliberately absent.
  fn redraw_of(env: &Environment) -> Redraw {
    if !env.stderr_is_tty {
      return Redraw::AppendOnly(AppendOnly::NotATerminal);
    }
    if Self::tier_of(env) < Tier::Synchronised {
      return Redraw::AppendOnly(AppendOnly::TerminalCannotSynchronise);
    }
    Redraw::Allowed
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn ci_is_coloured_and_append_only() {
    // GIVEN isatty(stderr) is false and NO_COLOR is unset
    let env = Environment::piped();

    // WHEN output is produced
    let caps = Capabilities::detect(&env);

    // THEN it is append-only AND coloured, which is Tier 1, not Tier 0
    assert_eq!(caps.tier(), Tier::Sgr);
    assert_eq!(caps.tier().number(), 1);
    assert!(caps.colour().is_allowed());
    assert_eq!(caps.redraw(), Redraw::AppendOnly(AppendOnly::NotATerminal));
  }

  #[test]
  fn a_tty_with_no_color_still_redraws() {
    // GIVEN a tty at Tier 2 with NO_COLOR set
    let mut env = Environment::tty("xterm-kitty");
    env.no_color = true;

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
}
