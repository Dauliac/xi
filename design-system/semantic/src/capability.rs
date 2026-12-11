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
//! # What the redraw axis actually asks, which is not what it used to
//!
//! The quoted rule says "`isatty(stderr)` and the tier" and it is still
//! the rule; the worked example under it used to be *"the tier must be
//! at least [`Tier::Synchronised`], because a frame brackets itself in
//! `CSI ? 2026`"*, and that is the part bead xi-9o4y removed. Two
//! capabilities were being conflated:
//!
//! * **Redrawing a pinned region** needs a cursor to address - `CSI A` to go up
//!   and `CSI 2K` to clear a line. Those are ANSI X3.64 and universal in
//!   anything that is not `TERM=dumb`.
//! * **Synchronised output** (`CSI ? 2026 h` / `l`) is an anti-flicker hint. It
//!   carries no content, so a terminal that ignores it loses nothing but the
//!   absence of flicker.
//!
//! Gating the first on the second meant the seven terminals of the
//! `SYNCHRONISED` list below were the only ones that ever got a live
//! region: every `xterm`, every `gnome-terminal`, every `tmux` and
//! `screen` session,
//! every `konsole` and Terminal.app got raw append-only text while the
//! animated build tree sat fully implemented and unreachable. The
//! allowlist keeps the job it is good at - gating Tier 2 and Tier 3,
//! which are styled underlines and OSC 8 hyperlinks, features that
//! genuinely are not universal - and stops deciding whether a cursor
//! exists.
//!
//! The consequence is in `crates/xi-live/src/region.rs`: the
//! synchronised-update markers had been emitted unconditionally, which
//! was sound only while a region could not exist below Tier 2. They are
//! now conditional on the tier, and `xi-live`'s
//! `tests/bdd_commit_protocol.rs` pins that as an *if and only if* over
//! the whole environment space.
//!
//! # Where this gets called
//!
//! Once, at the composition root (`crates/xi/src/lib.rs`, task 15.3),
//! and nowhere else. A library that detected capabilities for itself
//! would be the composition root smuggled downward, which is the thing
//! `xi-output-architecture` forbids. Everything here takes an
//! [`Environment`] by value and touches no process state, so a test owns
//! the inputs completely.

use crate::scheme::Scheme;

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
///
/// Three reachable states and no fourth. `TerminalCannotSynchronise`
/// used to be the second one and is gone rather than renamed: after bead
/// xi-9o4y the cascade never produces it, and a reason enum that can
/// report a state the cascade never reaches is worse than no reason,
/// because an operator shown it would go looking for a synchronisation
/// problem that was never the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppendOnly {
  /// There is no terminal on the error stream: a pipe, a file, a CI log.
  NotATerminal,
  /// There is a terminal, but nothing can be asked to move its cursor,
  /// which is what `TERM=dumb` names. `CSI A` and `CSI 2K` are the whole
  /// of what a region needs and `dumb` is the entry that says a terminal
  /// has neither.
  TerminalCannotAddressCursor,
  /// The operator asked for append-only output with `XI_LIVE=0`.
  ///
  /// The escape hatch for a terminal that is a tty, is not `dumb`, and
  /// still redraws badly. The honest position stated in the proposal is
  /// that such a terminal is hypothetical - cursor addressing is what
  /// `TERM` entries exist to describe - so this is a mitigation held in
  /// reserve rather than one anybody is expected to need.
  Requested,
}

/// Which way round the surface the ink lands on is. The fourth axis.
///
/// Three answers and not two, because "I do not know" is a different
/// statement from "it is dark" and the whole of this axis is the
/// difference. Every other renderer in the workspace's banned set
/// resolves the two into one by assuming the common case; the measured
/// consequence is in `xi-output-scheme-axis`'s proposal, which is that a
/// light-themed CI log viewer has been receiving `#3DDC97` on white
/// since the design system shipped.
///
/// # Why this is not a third `Scheme` variant
///
/// Because [`Intention::ink`](crate::Intention::ink) is total over
/// [`Scheme`] and must stay total.
/// [`intention.rs`](crate::Intention)'s resolution matches nine meanings
/// against two schemes with no wildcard, which is the property that makes
/// the intention layer a *resolution* rather than a lookup with holes.
/// A third variant would force one of three things, and all three are
/// worse than a second type:
///
/// * nine new arms resolving a palette entry for a ground the type has just
///   said it cannot know, which is inventing pigment for the unknown case;
/// * a wildcard arm aliasing the unknown case onto [`Scheme::Dark`], which is
///   the guess this axis exists to remove, hidden one layer below where anyone
///   looks for it;
/// * `ink` returning an `Option`, which pushes a `None` every renderer must
///   handle into the one call the layering rule guarantees cannot fail.
///
/// So `Scheme` keeps its two values and its total resolution, and this
/// type carries the third answer and is the only thing that has to know
/// what to do with it. [`Ground::resolution`] is where it does.
///
/// The decision and the rejected option are recorded in
/// `openspec/changes/xi-output-scheme-axis/design.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ground {
  /// A dark ground, declared by something this cascade trusts.
  Dark,
  /// A light ground, likewise.
  Light,
  /// Nothing trustworthy says which, and why - because "nothing was
  /// declared" and "something was declared and could not be read" are
  /// two different diagnoses and an operator chasing one wants to know
  /// which applied.
  Unknown(GroundUnknown),
}

/// Why the ground is unknown.
///
/// The same shape [`ColourSuppressed`] and [`AppendOnly`] have, and for
/// the same reason: an axis that degrades silently is an axis nobody can
/// debug. Two variants and no third, because detection reads exactly two
/// variables and the only two outcomes that are not an answer are
/// "neither said anything" and "one of them said something unreadable".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroundUnknown {
  /// Neither `XI_THEME` nor `COLORFGBG` is set, which is the ordinary
  /// case: almost no terminal declares its background.
  NothingDeclared,
  /// One of them is set and does not read as a ground.
  ///
  /// The case that matters more than its rarity suggests. `COLORFGBG` is
  /// inherited into multiplexers and survives a theme change, so a value
  /// that cannot be trusted must degrade to the honest answer rather than
  /// to the confident one.
  DeclarationUnparsable,
}

/// How much colour depth the ground permits.
///
/// Not a tier and not a second tier. The tier answers *what escape
/// sequences can this terminal receive*; this answers *which
/// representation of a palette entry is still correct when the ground is
/// unknown*, and the two compose rather than overriding one another -
/// the tier decides whether any SGR is written at all, and this decides
/// which SGR it is. The matrix is in
/// [`Capabilities::may_emit_sgr`]'s neighbour, `sgr::inked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Depth {
  /// The entry's own value, as the 256-colour cube approximates it.
  ///
  /// What a known ground gets, and what every surface got
  /// unconditionally before this axis existed.
  Ansi256,
  /// The 16 indices the reader's own theme resolves.
  ///
  /// Ground-correct by construction rather than by guess: index 1 means
  /// "whatever this reader calls red", which is a question their
  /// configuration has already answered against their own background.
  Ansi16,
}

impl Ground {
  /// The ground a caller has declared outright.
  ///
  /// The inverse of [`resolution`](Self::resolution) for the two known
  /// cases, and what `xi-design-component`'s `Surface::on` is built from:
  /// naming a scheme *is* declaring a ground, so an override produces a
  /// known one and gets full depth with it.
  #[must_use]
  pub const fn declared(scheme: Scheme) -> Self {
    match scheme {
      Scheme::Dark => Self::Dark,
      Scheme::Light => Self::Light,
    }
  }

  /// Whether the ground was determined.
  #[must_use]
  pub const fn is_known(self) -> bool {
    !matches!(self, Self::Unknown(_))
  }

  /// The scheme this ground resolves its palette entries through, and
  /// the depth those entries may be emitted at.
  ///
  /// # Why `Unknown` resolves [`Scheme::Light`], which is not a guess
  ///
  /// It is paired with [`Depth::Ansi16`], and under that cap the scheme
  /// stops selecting a colour *value*. Every entry's `ansi_16` field is
  /// an index in 0-15, and an index is a *name* whose value the reader's
  /// own theme supplies. What the scheme still selects is which family
  /// of names: the light half lands the five hues on 1, 5, 2, 6 and 3,
  /// which is the normal family, and the dark half lands them on 9, 13,
  /// 10, 6 and 11, which is the bright family. Both are five distinct
  /// indices, so the hues stay separable either way.
  ///
  /// The normal family is chosen because the bright family has a known
  /// failure on a light ground - bright yellow (11) and bright green
  /// (10) on white - and the normal family has no matching failure on a
  /// dark ground, because the normal family *is* what a terminal's
  /// default palette is tuned to render against its own background in
  /// either direction.
  ///
  /// The recession levels are not covered by that argument and are not
  /// emitted as indices at all: see `Ink::is_hue` and `sgr::inked`.
  #[must_use]
  pub const fn resolution(self) -> (Scheme, Depth) {
    match self {
      Self::Dark => (Scheme::Dark, Depth::Ansi256),
      Self::Light => (Scheme::Light, Depth::Ansi256),
      Self::Unknown(_) => (Scheme::Light, Depth::Ansi16),
    }
  }

  /// The scheme half of [`resolution`](Self::resolution).
  #[must_use]
  pub const fn scheme(self) -> Scheme {
    self.resolution().0
  }

  /// The depth half of [`resolution`](Self::resolution).
  #[must_use]
  pub const fn depth(self) -> Depth {
    self.resolution().1
  }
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
  /// `XI_LIVE`, as an instruction and not as a flag: `Some(true)` for
  /// `1`, `Some(false)` for `0`, `None` for unset, empty or anything
  /// else.
  ///
  /// The one tri-state field here, and the exception to the
  /// presence-not-truth convention [`no_color`] documents. That
  /// convention exists because `NO_COLOR` and `CLICOLOR_FORCE` each say
  /// one thing, so presence is the whole message. `XI_LIVE` says two
  /// opposite things, so its value is the message and presence alone
  /// would be meaningless - `XI_LIVE=` is therefore not an instruction
  /// and reads as `None`, exactly as an empty `NO_COLOR` is not one.
  ///
  /// An unrecognised value is `None` rather than an error. The cascade
  /// has no channel to report one on and guessing which direction
  /// `XI_LIVE=yes` meant would be worse than falling through to the
  /// rule that was going to decide anyway.
  ///
  /// [`no_color`]: Self::no_color
  pub live:           Option<bool>,
  /// `XI_THEME`, raw, and raw is the whole point.
  ///
  /// The two fields above it are the two ends of this crate's
  /// presence-versus-truth convention: [`no_color`] is a `bool` because
  /// the variable says one thing and presence is its whole message, and
  /// [`live`] is a tri-state because the variable says two opposite
  /// things so its *value* is the message. This field is neither, and
  /// that is a third case rather than an inconsistency.
  ///
  /// `XI_THEME` says one of two things, so its value is the message -
  /// but unlike `XI_LIVE` it is one of several inputs to a *precedence
  /// rule*, and whether an unreadable value falls through to the next
  /// input or stops the rule is a decision about the cascade and not
  /// about the variable. Interpreting it here would put that decision in
  /// the one function no test can control, which is whichever composition
  /// root happened to collect it. So the string arrives untouched and
  /// `ground_of` reads `light` or `dark` out of it. The same argument is
  /// why `TERM` is a `String` here and not a tier.
  ///
  /// Presence alone is still meaningful, and it is what tells the two
  /// unknown grounds apart: `XI_THEME=purple` is not an instruction, but
  /// it *is* a declaration that could not be read, which is
  /// [`GroundUnknown::DeclarationUnparsable`] and not
  /// [`GroundUnknown::NothingDeclared`]. `XI_THEME=` is neither, for the
  /// same reason an empty `NO_COLOR` is not an instruction.
  ///
  /// [`no_color`]: Self::no_color
  /// [`live`]: Self::live
  pub xi_theme:       Option<String>,
  /// `COLORFGBG`, raw, for the reason [`xi_theme`] gives, and with one of
  /// its own.
  ///
  /// This variable has no convention to follow. It is `fg;bg`, or the
  /// three-field `fg;?;bg` some terminals emit, and rxvt writes the word
  /// `default` in a field where a number is expected. There is no
  /// presence-versus-truth answer because there is no single thing it
  /// says: what it carries is *evidence*, and reading evidence is
  /// `ground_of`'s job rather than the collector's.
  ///
  /// It is also the variable most likely to be stale. It is inherited
  /// into every multiplexer and every subshell and it survives a theme
  /// change, so a value that cannot be read must degrade to the honest
  /// answer rather than to the confident one - which is exactly what
  /// keeping it raw makes testable, because a scenario can hand over the
  /// bytes a real urxvt set in 2019.
  ///
  /// [`xi_theme`]: Self::xi_theme
  pub colorfgbg:      Option<String>,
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

/// The background index `COLORFGBG` declares, when it declares one.
///
/// `fg;bg`, and the three-field `fg;?;bg` variant some terminals emit -
/// the middle field is a bold or underline colour and is not a
/// background. The last field is the background in both shapes, which is
/// why this reads the last and not the second: a parser keyed on index 1
/// returns the bold colour on a three-field value and calls it a ground.
///
/// `None` for anything that is not one or two separators, for a field
/// that is not a number (rxvt writes `default;15`, and `default` is a
/// field this cannot read), and for an index above 15. The last of those
/// is the case worth stating: 0-15 are the indices a terminal's own
/// theme resolves, and a value outside that range is either a
/// 256-colour index this rule has no mapping for or a value from a
/// terminal that means something else by the variable. Either way it is
/// not evidence, and guessing from it is what
/// [`GroundUnknown::DeclarationUnparsable`] exists to refuse.
fn background_index(value: &str) -> Option<u8> {
  let fields: Vec<&str> = value.trim().split(';').collect();
  let background = match fields.as_slice() {
    [_, background] | [_, _, background] => *background,
    _ => return None,
  };
  background
    .trim()
    .parse::<u8>()
    .ok()
    .filter(|index| *index <= 15)
}

/// Whether a background index names a light ground.
///
/// `7` and `9..=15` are light, `0..=6` and `8` are dark. The split is
/// not the obvious "low is dark, high is light": `7` is white and `8` is
/// bright black, so the boundary runs *between* them in one direction
/// and the bright half starts one index later than the arithmetic
/// middle. A rule written as `index >= 8` gets bright black exactly
/// wrong, and bright black is the commonest dark-terminal background
/// after black itself.
const fn index_is_light(index: u8) -> bool {
  matches!(index, 7 | 9..=15)
}

/// Whether either variable was present and said something.
///
/// Presence and not truth, the convention
/// [`Environment::no_color`] establishes: this is the question "was
/// there a declaration to fail to read", which is what separates
/// [`GroundUnknown::DeclarationUnparsable`] from
/// [`GroundUnknown::NothingDeclared`]. An empty variable is not a
/// declaration, for the same reason `NO_COLOR=` is not an instruction.
fn declares_a_ground(env: &Environment) -> bool {
  [env.xi_theme.as_deref(), env.colorfgbg.as_deref()]
    .into_iter()
    .flatten()
    .any(|value| !value.trim().is_empty())
}

/// The four answers, decided once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
  tier:   Tier,
  colour: Colour,
  redraw: Redraw,
  ground: Ground,
}

impl Capabilities {
  /// Run the cascade.
  #[must_use]
  pub fn detect(env: &Environment) -> Self {
    Self {
      tier:   Self::tier_of(env),
      colour: Self::colour_of(env),
      redraw: Self::redraw_of(env),
      ground: Self::ground_of(env),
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
      // Nothing was declared, because nothing was read. The honest
      // answer and not a convenient one: `plain` emits no SGR at all,
      // so the ground it reports changes no byte here - but a caller
      // that asked it would be told the truth rather than `Dark`.
      ground: Ground::Unknown(GroundUnknown::NothingDeclared),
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

  /// Which way round the ground is.
  #[must_use]
  pub const fn ground(self) -> Ground {
    self.ground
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
  /// `isatty(stderr)`, `XI_LIVE` and the tier, and nothing else.
  /// `NO_COLOR` is deliberately absent.
  ///
  /// # The order of the four tests, which is the whole rule
  ///
  /// **`!stderr_is_tty` is first and `XI_LIVE` cannot reach past it.**
  /// This is the one case where honouring the override would corrupt
  /// something: a pipe has no cursor, so `CSI A` and `CSI 2K` go into
  /// the log as bytes and the log is what somebody reads afterwards.
  /// Every other refusal here is cosmetic and recoverable; this one is
  /// not, so it is not overridable. `xi-live`'s
  /// `tests/bdd_commit_protocol.rs` pins it.
  ///
  /// **`XI_LIVE=0` is second**, above the tier, so the escape hatch
  /// works on every terminal rather than only on the ones that would
  /// have been refused anyway.
  ///
  /// **`XI_LIVE=1` is third**, above the tier, so it also overrides
  /// `TERM=dumb`. That is deliberate and it is the same shape
  /// [`colour_of`](Self::colour_of) already has: `CLICOLOR_FORCE`
  /// restores colour a `dumb` terminal removed, because an operator who
  /// names a variable has said something the `TERM` entry cannot. The
  /// markers stay off there regardless - the tier is untouched by the
  /// override, exactly as forcing colour does not raise it.
  ///
  /// **The tier decides the rest**, and it asks only whether a cursor
  /// can be addressed at all. [`Tier::Bytes`] is the one tier that
  /// cannot, and `TERM=dumb` is the one input that produces it, so
  /// `tier_of(env) == Tier::Bytes` and "the terminal is dumb" are the
  /// same test written through the axis that already answers it. Writing
  /// it against the tier rather than against
  /// `Environment::terminal_is_dumb` keeps the redraw axis a function of
  /// the tier, which is what the module's quoted rule says it is.
  fn redraw_of(env: &Environment) -> Redraw {
    if !env.stderr_is_tty {
      return Redraw::AppendOnly(AppendOnly::NotATerminal);
    }
    match env.live {
      Some(false) => return Redraw::AppendOnly(AppendOnly::Requested),
      Some(true) => return Redraw::Allowed,
      None => {},
    }
    if Self::tier_of(env) == Tier::Bytes {
      return Redraw::AppendOnly(AppendOnly::TerminalCannotAddressCursor);
    }
    Redraw::Allowed
  }

  /// The ground axis.
  ///
  /// Two variables, in precedence order, and no probe. Notably **not**
  /// OSC 11: the `SYNCHRONISED` list above is a list and not a probe
  /// because "a query may never be answered and a renderer that blocks
  /// on startup is worse than one that is plain", and that argument
  /// holds for a background query exactly as it holds for a feature
  /// query. Nothing here writes a byte to any stream.
  ///
  /// 1. **`XI_THEME=light|dark`**, which wins over everything, because an
  ///    operator who named a variable has said something no heuristic can.
  /// 2. **`COLORFGBG`**, as `fg;bg` or the three-field `fg;?;bg` some terminals
  ///    emit. Set by rxvt, urxvt and konsole.
  /// 3. **Anything else is unknown**, with the reason attached.
  ///
  /// # Why an unreadable `XI_THEME` falls through instead of stopping here
  ///
  /// `XI_THEME=purple` is not an instruction, and detection carries on to
  /// `COLORFGBG` as though the variable were unset. That is
  /// [`Environment::live`]'s convention verbatim - "an unrecognised value
  /// is `None` rather than an error ... guessing which direction
  /// `XI_LIVE=yes` meant would be worse than falling through to the rule
  /// that was going to decide anyway" - and the alternative would throw
  /// away a perfectly readable `COLORFGBG` because a second variable was
  /// misspelt.
  ///
  /// The reason enum still tells the two unknowns apart:
  /// [`GroundUnknown::DeclarationUnparsable`] is reported whenever
  /// **either** variable was present and non-empty and nothing resolved,
  /// so `XI_THEME=purple` alone is reported as declared-and-unreadable
  /// rather than as nothing-declared.
  ///
  /// # What is deliberately absent
  ///
  /// `isatty`, `NO_COLOR`, `CLICOLOR_FORCE` and `TERM`. The ground is
  /// what colour the surface is, and none of those four is evidence
  /// about it. A piped stream has a ground - it is the log viewer's -
  /// and `NO_COLOR` changes whether ink is emitted, never what it would
  /// have landed on. The three scenarios in
  /// `tests/bdd_capability_cascade.rs` pin all of that as independence
  /// rather than as a comment.
  fn ground_of(env: &Environment) -> Ground {
    if let Some(ground) = Self::theme_requested(env) {
      return ground;
    }
    match env.colorfgbg.as_deref().and_then(background_index) {
      Some(index) => {
        if index_is_light(index) {
          Ground::Light
        } else {
          Ground::Dark
        }
      },
      None if declares_a_ground(env) => {
        Ground::Unknown(GroundUnknown::DeclarationUnparsable)
      },
      None => Ground::Unknown(GroundUnknown::NothingDeclared),
    }
  }

  /// `XI_THEME`, when it says one of the two things it may say.
  ///
  /// Trimmed and lowercased, because a variable set from a shell profile
  /// picks up whitespace and case the operator did not intend to be
  /// load-bearing. `None` for unset, empty, and anything that is not one
  /// of the two words.
  fn theme_requested(env: &Environment) -> Option<Ground> {
    match env.xi_theme.as_deref()?.trim().to_lowercase().as_str() {
      "light" => Some(Ground::Light),
      "dark" => Some(Ground::Dark),
      _ => None,
    }
  }

  /// Whether a frame may bracket itself in `CSI ? 2026 h` / `l`.
  ///
  /// The synchronised-update markers, as one question, for the same
  /// reason [`may_emit_sgr`](Self::may_emit_sgr) is one question: two
  /// axes meet here and a renderer that reconciled them itself would be
  /// taking the per-call-site decision this crate exists to abolish.
  ///
  /// Both halves are needed and neither implies the other any more.
  /// [`redraw`](Self::redraw) being allowed no longer implies Tier 2 -
  /// that implication is exactly what bead xi-9o4y removed - and a tier
  /// of 2 does not imply a region exists, because `XI_LIVE=0` and a pipe
  /// both refuse one on a `kitty`.
  ///
  /// `>=` and not `==`: [`Tier::Hyperlinks`] is Tier 2 plus OSC 8, so
  /// every terminal that advertises hyperlinks advertises synchronised
  /// output too.
  #[must_use]
  pub const fn may_synchronise(self) -> bool {
    self.redraw.is_allowed()
      && self.tier.number() >= Tier::Synchronised.number()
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
