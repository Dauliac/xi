//! The composition root's half of the live region.
//!
//! Beads xi-jejm and xi-pxlh. Three things live here and nowhere else,
//! because each one is a fact about the host and every layer below this
//! is forbidden to read it:
//!
//! * [`environment`] turns the process into an [`Environment`].
//!   `xi-design-semantic` refuses to do this itself, and says so in a test
//!   named "the cascade reads its inputs from a value, never from the process":
//!   if `Capabilities::detect` read `std::env` or `isatty`, "every test of it
//!   would need a serialised global and the composition root would have been
//!   smuggled downward".
//! * [`Host`] implements [`Composer`], which `xi-live` declares and
//!   deliberately never implements. Its doc comment names this crate:
//!   "Implemented by the composition root, which is the only layer that may
//!   read an `ioctl`."
//! * [`Driver`] owns the [`Region`], so the crates that spawn `nix` can hand
//!   over lines without naming a renderer.
//!
//! # Why `rustix` and not `terminal_size`
//!
//! The size needs a syscall and the obvious crate for it is banned.
//! `terminal_size` is in the architecture gate's presentation set, so it
//! may live only in `xi-design-semantic`, `xi-design-component` or `xi-live`,
//! and all three refuse it: `xi-design-semantic` by an allow-list of exactly
//! one dependency, `xi-live` because its own module doc says "the manifest
//! still names no `terminal_size`, which was the part of task 6.1's note that
//! was about the dependency rather than about the shape".
//!
//! `rustix` is not a presentation crate. It wraps a syscall and has no
//! opinion about layout, colour or width, which is what the banned set is
//! actually about. The gate agrees: with `rustix` here, the presentation
//! class reports zero violations.
//!
//! The distinction is worth keeping in view, because getting it wrong once
//! cost this bead a round. `xi-live` is *permitted* a terminal crate by
//! the gate, and is *refused* one by its own design. Permitted is not
//! intended, and the gate is a floor rather than the design.

use std::{env, io::IsTerminal as _, time::Instant};

use xi_core::{
  nixlog::Monitor,
  sink::{Sink, Stream},
  steps::StepBoard,
};
use xi_design_component::{Line, Surface};
use xi_design_semantic::{
  AppendOnly,
  Capabilities,
  Colour,
  ColourSuppressed,
  Environment,
  Ground,
  GroundUnknown,
  Measure,
  Redraw,
  Tier,
};
use xi_live::{Composer, Pending, Pinned, Region, Stall, Terminal, Unopened};
use xi_view::{
  Absence,
  Band,
  Block,
  Board,
  DependencyGraph,
  KeyVal,
  Listing,
  Outcome,
  Remedy,
  Report,
  Subject,
  SubjectKind,
  Summary,
  Transfers,
  Value,
  View,
  ViewName,
};

/// Read this process and answer the six questions the cascade asks.
///
/// Separated from [`read`] so the part that touches the host is one line
/// and the part with rules in it is testable without one.
///
/// The sixth is `XI_LIVE`, added by bead xi-9o4y. It is read here and
/// applied in the cascade rather than consulted at
/// [`Driver::open`](Driver::open), which is the whole of task 4.2: one
/// rule decides whether a region may exist, `Driver::open` stays the
/// single gate, and `xi ci` and `xi test` get the override for free
/// because they go through the same cascade rather than through a copy
/// of its conditions.
#[must_use]
pub fn environment() -> Environment {
  read(std::io::stderr().is_terminal(), |name| env::var(name).ok())
}

/// The rules, over answers somebody else obtained.
///
/// `stderr` rather than stdout, because the pinned region and every
/// diagnostic go to stderr; a build whose stdout is piped into a file is
/// still a build an operator is watching.
fn read(
  stderr_is_tty: bool,
  var: impl Fn(&str) -> Option<String>,
) -> Environment {
  Environment {
    stderr_is_tty,
    term: var("TERM"),
    term_program: var("TERM_PROGRAM"),
    // Present and non-empty, whatever the value. `NO_COLOR=0` suppresses
    // and `NO_COLOR=` does not: the convention is about presence, not
    // truth. See the field's own doc in `xi-design-semantic`.
    no_color: var("NO_COLOR").is_some_and(|value| !value.is_empty()),
    // The same presence rule, minus the one value the convention calls
    // out as meaning "no".
    clicolor_force: var("CLICOLOR_FORCE")
      .is_some_and(|value| !value.is_empty() && value != "0"),
    // The one tri-state, and the one that reads its value. `NO_COLOR`
    // and `CLICOLOR_FORCE` each say one thing, so presence is their
    // whole message; `XI_LIVE` says two opposite things, so presence
    // alone would say nothing. An unrecognised value falls through to
    // `None` rather than erroring, because there is no channel to
    // report an error on here and guessing which direction `XI_LIVE=yes`
    // meant would be worse than letting the cascade's own rule decide.
    live: var("XI_LIVE").and_then(|value| {
      match value.as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
      }
    }),
    // Raw, both of them, and that is the division of labour this
    // function exists for. `XI_LIVE` above is interpreted here because
    // its three states are a property of the variable rather than of the
    // cascade; a ground is a property of the cascade, and
    // `Capabilities::ground_of` owns reading `light` out of one and a
    // background index out of the other. A pre-parsed field would put
    // the precedence rule in the one function no test can control.
    xi_theme: var("XI_THEME"),
    colorfgbg: var("COLORFGBG"),
  }
}

/// The terminal's size, read now.
///
/// `None` when stderr is not a terminal, or when the `ioctl` fails, which
/// is the same answer for the caller: there is no size to lay out to.
///
/// One line, so that the part which touches the host holds no rules and
/// the parts which hold rules ([`winsize_of`], [`sized`]) touch no host.
fn winsize() -> Option<(u16, u16)> {
  winsize_of(
    rustix::termios::tcgetwinsize(std::io::stderr())
      .ok()
      .map(|size| (size.ws_col, size.ws_row)),
  )
}

/// Reject a size no layout can use.
///
/// A terminal that does not know its own size reports zero, and laying
/// out to zero columns is worse than laying out to the fallback.
const fn winsize_of(raw: Option<(u16, u16)>) -> Option<(u16, u16)> {
  match raw {
    Some((columns, rows)) if columns > 0 && rows > 0 => Some((columns, rows)),
    _ => None,
  }
}

/// Turn a size, or the absence of one, into the value `xi-live` asks for.
fn sized(raw: Option<(u16, u16)>) -> Terminal {
  raw.map_or_else(
    || Terminal::of(Measure::FALLBACK, 24),
    |(columns, rows)| Terminal::of(Measure::columns(columns), rows),
  )
}

/// The resolved capability axes, their reasons, and the inputs that
/// produced them, as a settled report.
///
/// # Why this exists at all
///
/// [`Driver::open`] returning `None` is indistinguishable from a region
/// that opened and drew nothing, and until this existed the only way to
/// answer "why is there no tree" was to read five files across three
/// crates - which is literally what bead xi-9o4y's investigation had to
/// do. [`ColourSuppressed`](xi_design_semantic::ColourSuppressed) and
/// [`AppendOnly`](xi_design_semantic::AppendOnly) already carry their
/// reasons as enum variants precisely so that an operator can be told
/// which one applied; nothing told them.
///
/// # Why the inputs are rows and not a footnote
///
/// The question an operator actually asks is not "what did xi decide",
/// it is "which input made it decide that", and the two have different
/// answers: `Tier::Sgr` on a `kitty` means `TERM` and `TERM_PROGRAM`
/// between them failed to say "kitty", which is a fact about the
/// terminal's configuration and not about xi. So `TERM`, `TERM_PROGRAM`,
/// `XI_LIVE` and `isatty` are reported beside the answers, each exactly
/// as it was read.
///
/// An unset variable is [`Value::Absent`] and not an empty string.
/// `xi-view`'s own rule: "a dropped row and an unsupported one are
/// indistinguishable to a reader who does not know the schema", and
/// `TERM=` and no `TERM` at all are two different diagnoses.
///
/// # Why it takes an `Environment` rather than reading one
///
/// Pure, so the scenarios below are unit tests with no environment to
/// restore - the same reason `Capabilities::detect` takes a value, and
/// the reason it is this crate that reads the host and hands the value
/// down.
#[must_use]
pub fn capability_report(env: &Environment) -> View {
  let caps = Capabilities::detect(env);
  let named = |value: Option<&String>, absent: &str| {
    value.map_or_else(
      || Value::Absent(Absence::new(absent.to_owned())),
      |text| Value::Text(text.clone()),
    )
  };
  let record = KeyVal::new()
    .with("TERM", named(env.term.as_ref(), "unset"))
    .with("TERM_PROGRAM", named(env.term_program.as_ref(), "unset"))
    .with("XI_THEME", named(env.xi_theme.as_ref(), "unset"))
    .with("COLORFGBG", named(env.colorfgbg.as_ref(), "unset"))
    .with("XI_LIVE", match env.live {
      Some(true) => Value::Text("1, forcing a region".to_owned()),
      Some(false) => Value::Text("0, forcing append-only".to_owned()),
      None => Value::Absent(Absence::new("unset, so the cascade decides")),
    })
    .with(
      "stderr",
      Value::Text(
        if env.stderr_is_tty {
          "a terminal"
        } else {
          "not a terminal"
        }
        .to_owned(),
      ),
    )
    .with("tier", Value::Text(tier_said(caps.tier()).to_owned()))
    .with("colour", colour_said(caps.colour()))
    .with("redraw", redraw_said(caps.redraw()))
    .with("ground", ground_said(caps.ground()));

  let report = Report::new()
    .about(Subject::new(SubjectKind::Command, "xi"))
    .with(Block::KeyVal(record));
  // One remedy, and only where it would change the answer. `XI_LIVE=1`
  // on a pipe is refused by the cascade on purpose, so suggesting it
  // there would be advice xi does not stand behind.
  let report = if caps.redraw().is_allowed() || !env.stderr_is_tty {
    report
  } else {
    report.remedying(Remedy::when(
      "XI_LIVE=1 xi build",
      "force the live region on anyway",
      "the terminal can address its cursor despite what TERM says",
    ))
  };
  View::report(ViewName::StatusReport, report)
}

/// The tier, named the way the specification numbers it.
const fn tier_said(tier: Tier) -> &'static str {
  match tier {
    Tier::Bytes => "0, bytes only",
    Tier::Sgr => "1, SGR colour and weight",
    Tier::Synchronised => "2, styled underlines and synchronised output",
    Tier::Hyperlinks => "3, OSC 8 hyperlinks",
  }
}

/// The colour answer with its reason variant spelled out.
///
/// The reason and not a paraphrase of it: "for each suppression it names
/// the specific reason variant that applied" is the scenario, and a
/// renderer that printed "no colour" would be the state this report
/// exists to replace.
fn colour_said(colour: Colour) -> Value {
  match colour {
    Colour::Allowed => Value::Text("allowed".to_owned()),
    Colour::Suppressed(ColourSuppressed::NoColorRequested) => {
      Value::Absent(Absence::new("NoColorRequested: NO_COLOR is set"))
    },
    Colour::Suppressed(ColourSuppressed::TerminalIsDumb) => {
      Value::Absent(Absence::new(
        "TerminalIsDumb: TERM=dumb describes no SGR at all",
      ))
    },
  }
}

/// The redraw answer, likewise.
fn redraw_said(redraw: Redraw) -> Value {
  match redraw {
    Redraw::Allowed => Value::Text("allowed, so a region may open".to_owned()),
    Redraw::AppendOnly(AppendOnly::NotATerminal) => {
      Value::Absent(Absence::new(
        "NotATerminal: stderr is a pipe, a file or a CI log",
      ))
    },
    Redraw::AppendOnly(AppendOnly::TerminalCannotAddressCursor) => {
      Value::Absent(Absence::new(
        "TerminalCannotAddressCursor: TERM=dumb, so there is no cursor to move",
      ))
    },
    Redraw::AppendOnly(AppendOnly::Requested) => {
      Value::Absent(Absence::new("Requested: XI_LIVE=0 asked for append-only"))
    },
  }
}

/// The ground answer, with its reason variant spelled out when there is
/// one.
///
/// The reason and not a paraphrase, for [`colour_said`]'s stated reason:
/// `NothingDeclared` and `DeclarationUnparsable` are two different
/// diagnoses and they have two different remedies. The first means "set
/// `XI_THEME` if you want full-depth colour"; the second means "something
/// in your environment is lying, and here is the value it said", which an
/// operator cannot act on at all if both render as "unknown".
///
/// The unknown cases are [`Value::Absent`] rather than text, which is the
/// same choice [`colour_said`] and [`redraw_said`] make: an axis that did
/// not resolve has no value to report, and saying so through the absence
/// type keeps it visibly different from one that resolved to something
/// quiet.
fn ground_said(ground: Ground) -> Value {
  match ground {
    Ground::Dark => Value::Text("dark, at full depth".to_owned()),
    Ground::Light => Value::Text("light, at full depth".to_owned()),
    Ground::Unknown(GroundUnknown::NothingDeclared) => {
      Value::Absent(Absence::new(
        "NothingDeclared: neither XI_THEME nor COLORFGBG is set, so colour is \
         capped to the 16 indices your own theme resolves",
      ))
    },
    Ground::Unknown(GroundUnknown::DeclarationUnparsable) => {
      Value::Absent(Absence::new(
        "DeclarationUnparsable: a ground was declared and could not be read, \
         so colour is capped to the 16 indices your own theme resolves",
      ))
    },
  }
}

/// The renderer for a settled surface, built from this process.
///
/// The composition root's one answer to "how should output look", and the
/// only place in the workspace that may decide it: `xi-design-component`
/// is a renderer and no other crate may name one. Consumers take a
/// `&dyn Renderer` and cannot tell which implementation they were handed.
///
/// `Line` and not `Plain`, which is bead xi-dqc4's whole finding: `Plain`
/// is the conformance renderer - zero dependencies, byte-identical for
/// fixed input, which is what the golden tests and `Envelope` want - and
/// using it for an operator's terminal produces a monochrome block on a
/// terminal that has just been measured as able to do more.
///
/// Built per call rather than held, for the reason `Host::compose` gives:
/// the terminal's width is read now, and a surface cached at an earlier
/// width would outlive the width it was built for.
#[must_use]
pub fn renderer() -> Line {
  let terminal = sized(winsize());
  Line::on(
    Surface::new(Capabilities::detect(&environment()))
      .measuring(terminal.columns())
      .under(terminal.ambiguity()),
  )
}

/// Say one line about a region that has just become append-only, once.
///
/// `xi-live`'s `retirement` module asks for exactly this and nothing
/// more: a region that silently went append-only and a region that was
/// never allowed to exist "look identical from the outside, and the two
/// want different things said about them: the first is worth one line of
/// explanation to an operator wondering where the block went, the second
/// is the CI case and wants nothing said at all". This is the first. The
/// second never constructs a driver, so it cannot reach here.
///
/// `tracing::info!` rather than a write through the [`Sink`], because
/// that is the vocabulary every other informational line in xi already
/// uses and `logging.rs` is what renders the `> ` prefix. A second
/// spelling for one intention is the thing this change keeps refusing to
/// introduce.
///
/// `said` makes it once per run rather than once per frame. Retirement is
/// permanent, so every later commit would otherwise restate it.
fn report_retirement(region: Option<&Region>, said: &mut bool) {
  if *said {
    return;
  }
  if let Some(why) = region.and_then(Region::retirement) {
    *said = true;
    tracing::info!("{why}");
  }
}

/// The host, as [`xi-live`](xi_live) asks to see it.
///
/// Holds no size. That is the whole point: [`Composer::terminal`] is
/// "called twice per attempt, once before composing and once after, so an
/// implementation that caches a size across the two calls defeats the
/// re-check". There is no field here to cache one in, so the re-check
/// cannot be defeated by a later edit either.
pub struct Host {
  /// The cascade's answer, resolved once from the process.
  ///
  /// Held whole rather than reduced to a flag. [`Surface`] takes a
  /// `Capabilities`, so the tier, the colour decision and the redraw
  /// decision travel together and this crate never has to pick one
  /// number to stand for all three. That is task 4.3's requirement made
  /// structural: "Redraw and colour are separate outputs of it, not one
  /// tier number gating both." A `bool` here, or a `Tier` here, would be
  /// the collapse the requirement forbids.
  capabilities: Capabilities,
  /// What the build has said so far, as a drawable summary.
  ///
  /// A `String` and not a model, because this type's job is to hold the
  /// *latest* thing worth showing rather than to own the parse. The
  /// caller replaces it; this never accumulates.
  headline:     String,
  /// How many lines of producer output have gone past, which is the one
  /// number an operator uses to tell a stuck build from a quiet one.
  seen:         u64,
  /// What is being built, as the facade models it.
  ///
  /// The whole point of the block, and absent until this bead.
  /// `Session::graph` has held an activity graph since the parse was
  /// written and nothing read it: `xi-core`'s pump still carries the comment
  /// that says so, "a surface that draws it is `xi-live`'s and is not wired
  /// yet". `xi_nixlog::graph_view` projects it and
  /// [`Monitor::graph`](xi_core::nixlog::Monitor::graph) delivers it, so
  /// this field is the only state the surface needs.
  ///
  /// Replaced wholesale rather than merged, for the reason `headline` is:
  /// the latest projection *is* the answer, and merging would make this type
  /// own a model the layer below already owns.
  graph:        DependencyGraph,
}

impl Host {
  /// A composer with nothing to say yet, drawing for `capabilities`.
  ///
  /// There is deliberately no `Default`, and there was one until this
  /// bead. A defaulted host would have to default its capabilities, and
  /// the only defensible default is [`Capabilities::plain`], which is
  /// precisely the monochrome block on a capable terminal that bead
  /// xi-dqc4 exists to remove. Taking the cascade's answer by argument
  /// means a caller cannot arrive back in that state by accident.
  #[must_use]
  pub fn new(capabilities: Capabilities) -> Self {
    Self {
      capabilities,
      headline: "starting".to_owned(),
      seen: 0,
      // Empty rather than absent. An empty graph is a real answer - a
      // build that has not opened a derivation yet - and `view` leaves
      // the block out while it stays empty, so the region opens at the
      // height of the rows that exist.
      graph: DependencyGraph {
        nodes:     Listing::all(Vec::new()),
        transfers: Transfers::default(),
        summary:   Summary::new(Vec::new()),
      },
    }
  }

  /// Replace the headline and count one more line.
  ///
  /// Keeps the **first line** of what it is given, and bead xi-8ni9 is
  /// why. A `nix` `internal-json` message is not one line: its error
  /// carries the builder's last log lines inside the same message, so
  /// `observed` was handed roughly
  ///
  /// ```text
  /// error: builder for '<store path>' failed with exit code 1;
  ///        last 4 log lines:
  ///        > preparing workspace
  /// ```
  ///
  /// as a single `&str`. That went into a `Value::Text` whole, and
  /// `Pinned::rendered` splits a drawn block on `\n`, so one key-value
  /// row became ten rows: the fitted text, six blanks, a row holding
  /// only the elision glyph, and the key column lost.
  ///
  /// The design already names this as the defect it is. `xi-design-semantic`
  /// spells it out on `Refusal::ControlCharacter`: "a newline or a tab
  /// inside a row is a layout defect", and `AlignedSurface` refuses one.
  /// Nothing refused it here because this field reaches a renderer
  /// without passing an aligned surface on the way.
  ///
  /// Taking the first line rather than flattening to spaces, because
  /// this field's own doc already says it holds "the *latest* thing
  /// worth showing rather than the parse": the first line is the
  /// summary, the rest is detail, and the whole message has already
  /// scrolled past in the log above the block.
  pub fn observed(&mut self, headline: &str) {
    self.seen += 1;
    let first = headline.lines().next().unwrap_or("").trim_end();
    if !first.is_empty() {
      self.headline.clear();
      self.headline.push_str(first);
    }
  }

  /// Replace the graph with the projection just handed over.
  ///
  /// Does not count a line and does not touch the headline. A graph arrives
  /// on the `start` and `stop` events only - see `graph_changed` in
  /// `xi-core` - so counting here would count activities as lines and make
  /// `lines seen` disagree with the log above the block.
  pub fn drew(&mut self, graph: DependencyGraph) {
    self.graph = graph;
  }

  /// The view the pinned block draws.
  fn view(&self, stall: Option<&Stall>) -> View {
    let mut rows = KeyVal::new()
      .with("doing", Value::Text(self.headline.clone()))
      .with("lines", Value::Count {
        n:    self.seen,
        unit: "seen".to_owned(),
      });

    // The marker is the region's to notice and this type's to place,
    // which is the division `Composer::compose` describes: `xi-live`
    // "can say the producer went quiet and what it last said, and
    // cannot say which derivation that was".
    if let Some(stall) = stall {
      rows = rows.with(
        "quiet",
        Value::Text(format!("{}s", stall.silence().as_secs())),
      );
    }

    let mut blocks = vec![Block::KeyVal(rows)];
    // Only once there is something in it. An empty graph still draws a
    // heading, a seam and a transfer line, which is four rows saying
    // nothing on the surface where rows are scarcest - and it would set
    // the region's reserved height to include them, so they would be
    // held for the whole run.
    if !self.graph.nodes.shown().is_empty() {
      blocks.push(Block::DependencyGraph(self.graph.clone()));
    }

    View::board(ViewName::StatusReport, Board {
      bands: vec![Band {
        label: "building".to_owned(),
        blocks,
      }],
    })
  }
}

impl Composer for Host {
  fn terminal(&self) -> Terminal {
    // Read the host each time. The cost is one `ioctl` per frame against
    // a 100ms repaint floor, which is what `Composer::terminal`'s own doc
    // budgets for.
    sized(winsize())
  }

  fn compose(&self, terminal: Terminal, stall: Option<Stall>) -> Pinned {
    // `Line`, not `Plain`. Bead xi-dqc4: the block rendered through
    // `Plain::bare()` on every tier, so it was monochrome even on a
    // terminal that had just been measured as able to do more, and it
    // rendered identically at Tier 0 and Tier 3, which SC-ODS-006
    // forbids. `Plain` stays what it was built to be: the conformance
    // renderer, zero dependencies, byte-identical for fixed input, which
    // is what the golden tests want and what `Envelope` wants.
    //
    // The surface is built HERE, per frame, from the terminal this
    // method was handed, and is not a field, for the same reason the
    // size is not a field: `Composer::terminal` is called twice per
    // attempt so a resize lands between them, and a surface cached at
    // the width of the first call would outlive the width it was built
    // for.
    //
    // The measure and the policy are passed because they are what a
    // surface is for - `Surface::fitted` clamps to the measure and
    // `prose::wrap` wraps to it - and they make no difference to *this*
    // view, whose rows are a label and two short values. That was
    // measured rather than assumed: composing this block at 120, 60, 40
    // and 24 columns, and under both ambiguity policies, gives
    // byte-identical rows. A narrow pane is handled one layer out, by
    // `Terminal::admits` retiring the region, which is the documented
    // behaviour and not a wrap. So no test here asserts a width effect;
    // there is none to assert yet, and a test that pretended otherwise
    // would pass for the wrong reason.
    //
    // Note what is NOT being decided here. The tier floor, "a component
    // MAY get plainer as the tier drops and MUST NOT become ambiguous",
    // is `Line`'s to honour and it does: it writes `outcome.word()`
    // beside the role, so stripping the ink costs the colour and not the
    // severity. Selecting between renderers by tier would have moved
    // that rule up here, where it would be enforced by a branch instead
    // of by a type.
    let surface = Surface::new(self.capabilities)
      .measuring(terminal.columns())
      .under(terminal.ambiguity());
    Pinned::rendered(&Line::on(surface), &self.view(stall.as_ref()))
  }
}

/// Owns the region, and is what the consumers see through
/// [`xi_core::nixlog::Monitor`].
///
/// Constructed here and nowhere else: a `Region` is `xi-live`'s and only
/// the composition root may name that crate.
pub struct Driver {
  region:  Option<Region>,
  pending: Pending,
  host:    Host,
  out:     Sink,
  started: Instant,
  /// Whether the retirement has already been reported. See
  /// [`report_retirement`].
  said:    bool,
}

impl Driver {
  /// A driver for this process, or `None` when no region may open.
  ///
  /// `None` is the pipe, the file and the CI log, and it is not a
  /// degraded mode: the caller falls back to appending through the sink,
  /// which is byte-for-byte what every invocation did before.
  #[must_use]
  pub fn open(out: &Sink) -> Option<Self> {
    Self::with(out, Capabilities::detect(&environment()))
  }

  /// [`Driver::open`], over capabilities somebody else decided.
  ///
  /// The seam exists so the `Some` arm is reachable from a test. Without
  /// it every test run takes the `None` arm by construction, because
  /// `cargo test` is piped and [`environment`] reads the real process, so
  /// the half of this type that actually paints would never execute under
  /// any gate. `a_terminal_opens_a_region_and_paints_a_frame` is what
  /// this is for.
  ///
  /// This is **not** the fabricated environment refused earlier in this
  /// change. The distinction is which direction the value flows:
  /// production still calls [`environment`] and reads the host, and a
  /// `Capabilities` handed in is precisely the unit `xi-design-semantic` says
  /// the root collects and passes down, which is what makes "every scenario
  /// below a plain unit test with no environment to restore". What would
  /// be dishonest is a path that lets the *binary* skip the cascade, and
  /// there is none: [`Driver::open`] is the only caller outside tests.
  fn with(out: &Sink, caps: Capabilities) -> Option<Self> {
    let waiting = Unopened::new(caps)?;
    let host = Host::new(caps);
    // The region opens on the block the plan draws and holds that height
    // for the run, which is why `open` takes the drawing rather than a
    // number.
    let plan = host.compose(host.terminal(), None);
    Some(Self {
      region: Some(waiting.open(&plan)),
      pending: Pending::new(),
      host,
      out: out.clone(),
      started: Instant::now(),
      said: false,
    })
  }

  /// Write one frame's worth, if the floor allows it.
  ///
  /// Named `commit_frame` and deliberately **not** `paint`. `paint` is
  /// yansi's own builder spelling, and the inventory gate counts
  /// `.paint(` as a styling decision taken at a call site, by source scan
  /// with no knowledge of the receiver. This method draws a frame and
  /// chooses no colour, so that name would have the gate measuring the
  /// opposite of what happened here. `crates/xi-repl/src/theme.rs`
  /// records the same convention twice, for `inked` and for `value`.
  ///
  /// It *was* called `paint`, and the cost was an integration failure
  /// rather than a branch one. Every lane was green: this worktree still
  /// carried the old ceiling of 40 yansi call sites, where one occurrence
  /// passed comfortably, and another lane had correctly blessed that
  /// ceiling to zero once the demolition removed every real site. Only
  /// "blessed zero" merged with "a new `.paint(`" is over the line. That
  /// is the branch-level version of the rule that a per-crate gate cannot
  /// see a workspace violation.
  ///
  /// `commit` is the word `xi-live` itself uses for one synchronised
  /// update, so the name now says what the method does.
  fn commit_frame(&mut self) {
    let Some(region) = self.region.as_mut() else {
      return;
    };
    let mut frame = String::new();
    // The elapsed clock is the root's to supply: `Region::commit` takes
    // `at: Duration` because "nothing below the composition root reads a
    // clock".
    let painted = region.commit(
      &mut frame,
      self.started.elapsed(),
      &mut self.pending,
      &self.host,
    );
    if painted.is_ok() && !frame.is_empty() {
      self.out.fragment(Stream::Err, &frame);
    }
    // After the frame, not before: a commit that retires writes the
    // erase into `frame`, and the explanation belongs under the rows it
    // explains the disappearance of.
    report_retirement(self.region.as_ref(), &mut self.said);
  }
}

impl Monitor for Driver {
  fn graph(&mut self, graph: DependencyGraph) {
    // No frame here. `Monitor`'s own rule is that "when a frame is drawn
    // is not a sentence this trait can say", and a `start` event arrives
    // without a line of its own: the next `line` commits what this
    // recorded, under the same interval floor as everything else.
    self.host.drew(graph);
  }

  fn line(&mut self, text: &str) {
    // Terminated, because `Pending` accepts nothing else and a frame
    // containing half a line corrupts both.
    self.pending.feed(&format!("{text}\n"));
    self.host.observed(text);
    self.commit_frame();
  }

  fn finish(&mut self, failed: bool) {
    let Some(region) = self.region.take() else {
      return;
    };
    let mut last = String::new();
    let outcome = if failed { Outcome::Fail } else { Outcome::Ok };
    // `close` consumes the region, so nothing can commit afterwards and
    // erase the frame this just froze.
    // `settle` first, and it is not optional: it is the only thing
    // that yields a `Closing`, which is the only thing with a
    // `close`. Bead xi-uv6i: the frame the floor deferred is drawn
    // here, so what freezes is the state at the moment the producer
    // stopped rather than the state one `frame.interval` earlier.
    let _ = region
      .settle(
        &mut last,
        self.started.elapsed(),
        &mut self.pending,
        &self.host,
        outcome,
      )
      .and_then(|closing| closing.close(&mut last, &mut self.pending));
    if !last.is_empty() {
      self.out.fragment(Stream::Err, &last);
    }
  }
}

/// The composer a pipeline's board draws through.
///
/// Holds the board and nothing else. The view it composes is built by
/// `xi_flake::pipeline_view`, the same function the append-only surface
/// calls, so there is one board construction rather than a pinned copy
/// and a printed copy that can drift.
pub struct Steps {
  /// The cascade's answer, held for the same reason [`Host`] holds it:
  /// a surface is built per frame from it, and there is no defensible
  /// default. See `Host::new`.
  capabilities: Capabilities,
  steps:        Vec<xi_view::Step>,
}

impl Steps {
  /// A board with no steps declared yet, drawing for `capabilities`.
  ///
  /// No `Default`, deliberately, and for the reason `Host::new` gives:
  /// the only defensible default would be `Capabilities::plain`, which
  /// is the monochrome block bead xi-dqc4 exists to remove.
  #[must_use]
  pub const fn new(capabilities: Capabilities) -> Self {
    Self {
      capabilities,
      steps: Vec::new(),
    }
  }
}

impl Composer for Steps {
  fn terminal(&self) -> Terminal {
    sized(winsize())
  }

  fn compose(&self, terminal: Terminal, _stall: Option<Stall>) -> Pinned {
    // `pipeline_view::Surface::Tty` because this composer only exists
    // when a region opened, and a region only opens where redraw is
    // allowed. The append-only path never reaches here, so it cannot
    // mislabel itself.
    let view = xi_flake::pipeline_view::view(
      self.steps.clone(),
      xi_flake::pipeline_view::Surface::Tty,
    );
    // `Line`, not `Plain`, and the same per-frame surface `Host::compose`
    // builds. This board was written against `Plain::bare()` before bead
    // xi-dqc4 landed; keeping it would have left the step board
    // monochrome on a terminal where the build tree beneath it had just
    // gained colour, which is the exact inconsistency that bead removed.
    // Built here per frame rather than held, because `Composer::terminal`
    // is called twice per attempt and a surface cached at the first
    // width would outlive it.
    let surface = xi_design_component::Surface::new(self.capabilities)
      .measuring(terminal.columns())
      .under(terminal.ambiguity());
    Pinned::rendered(&Line::on(surface), &view)
  }
}

/// Owns the region a pipeline's board is pinned in, and is what the
/// consumers see through [`xi_core::steps::StepBoard`].
///
/// A sibling of [`Driver`] rather than a reuse of it: `Driver` is driven
/// by log lines through [`Monitor`], and a pipeline is driven by step
/// transitions. The two share the region plumbing and nothing else, and
/// collapsing them would mean one type whose update method means two
/// different things.
pub struct StepDriver {
  region:  Option<Region>,
  pending: Pending,
  steps:   Steps,
  out:     Sink,
  started: Instant,
  /// Whether the retirement has already been reported. See
  /// [`report_retirement`].
  said:    bool,
}

impl StepDriver {
  /// A board for this process, or `None` when no region may open.
  ///
  /// `None` is the pipe, the file and the CI log. The caller then renders
  /// `pipeline.ci` through the sink, which is what `xi ci` and `xi test`
  /// already do.
  #[must_use]
  pub fn open(out: &Sink) -> Option<Self> {
    Self::with(out, Capabilities::detect(&environment()))
  }

  /// [`StepDriver::open`], over capabilities somebody else decided.
  ///
  /// The same seam [`Driver::with`] documents, and for the same reason:
  /// without it the `Some` arm is unreachable under `cargo test`, because
  /// a test run is piped.
  fn with(out: &Sink, caps: Capabilities) -> Option<Self> {
    let waiting = Unopened::new(caps)?;
    let steps = Steps::new(caps);
    let plan = steps.compose(steps.terminal(), None);
    Some(Self {
      region: Some(waiting.open(&plan)),
      pending: Pending::new(),
      steps,
      out: out.clone(),
      started: Instant::now(),
      said: false,
    })
  }

  /// Write one frame's worth, if the floor allows it.
  ///
  /// Private, and that is the contract `xi_core::steps::StepBoard`
  /// describes: a consumer reports a transition and never asks for a
  /// frame, because the frame interval is the region's to enforce.
  fn commit_frame(&mut self) {
    let Some(region) = self.region.as_mut() else {
      return;
    };
    let mut frame = String::new();
    let painted = region.commit(
      &mut frame,
      self.started.elapsed(),
      &mut self.pending,
      &self.steps,
    );
    if painted.is_ok() && !frame.is_empty() {
      self.out.fragment(Stream::Err, &frame);
    }
    // The same reporting the build path does. Two drivers, one helper:
    // an operator wondering where the pipeline board went is asking the
    // same question as one wondering where the build block went.
    report_retirement(self.region.as_ref(), &mut self.said);
  }
}

impl StepBoard for StepDriver {
  fn declared(&mut self, names: &[&str]) {
    self.steps.steps = xi_flake::pipeline_view::declared(names);
    self.commit_frame();
  }

  fn settled(&mut self, name: &str, state: xi_view::RowState) {
    // Ignores a name the board does not carry, deliberately. `settle`
    // reports the miss to its own caller inside `xi-flake`, where the
    // step names are declared; the root is not the place to decide what
    // a mismatch means.
    let _ = xi_flake::pipeline_view::settle(&mut self.steps.steps, name, state);
    self.commit_frame();
  }

  fn finish(&mut self, failed: bool) {
    let Some(region) = self.region.take() else {
      return;
    };
    let mut last = String::new();
    let outcome = if failed { Outcome::Fail } else { Outcome::Ok };
    // `settle` first, and it is not optional: it is the only thing
    // that yields a `Closing`, which is the only thing with a
    // `close`. Bead xi-uv6i: the frame the floor deferred is drawn
    // here, so what freezes is the state at the moment the producer
    // stopped rather than the state one `frame.interval` earlier.
    let _ = region
      .settle(
        &mut last,
        self.started.elapsed(),
        &mut self.pending,
        &self.steps,
        outcome,
      )
      .and_then(|closing| closing.close(&mut last, &mut self.pending));
    if !last.is_empty() {
      self.out.fragment(Stream::Err, &last);
    }
  }
}

#[cfg(test)]
mod tests {
  #![allow(clippy::expect_used, reason = "Fine in tests")]
  // `Plain` is named here rather than at module scope: it is used
  // only by these conformance assertions, and a non-test build that
  // imported it would carry an unused import that the Justfile's
  // clippy recipe denies.
  use xi_design_semantic::{AppendOnly, Redraw, Tier};
  use xi_view::Plain;

  use super::*;

  /// The store prefix, for the scenario that asserts a row is named
  /// for its derivation rather than for the path it lives at.
  const STORE_PREFIX: &str = "/nix/store/";

  /// Build an environment from a fixed table, the way `read` would from
  /// the real process.
  fn with(vars: &[(&str, &str)], tty: bool) -> Environment {
    read(tty, |name| {
      vars
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| (*value).to_owned())
    })
  }

  #[test]
  fn no_color_is_about_presence_not_truth() {
    // The two cases a test that only sets "1" cannot tell apart, and the
    // reason this is worth a test at all: the rule reads backwards.
    assert!(
      with(&[("NO_COLOR", "0")], true).no_color,
      "`NO_COLOR=0` is present and non-empty, so it suppresses"
    );
    assert!(
      !with(&[("NO_COLOR", "")], true).no_color,
      "`NO_COLOR=` is present and empty, so it does not"
    );

    // The controls on either side, so the assertions above cannot both
    // pass against a function that ignores the variable.
    assert!(with(&[("NO_COLOR", "1")], true).no_color);
    assert!(!with(&[], true).no_color);
  }

  #[test]
  fn clicolor_force_excludes_zero_and_empty() {
    assert!(with(&[("CLICOLOR_FORCE", "1")], false).clicolor_force);
    assert!(!with(&[("CLICOLOR_FORCE", "0")], false).clicolor_force);
    assert!(!with(&[("CLICOLOR_FORCE", "")], false).clicolor_force);
    assert!(!with(&[], false).clicolor_force);
  }

  #[test]
  fn xi_live_is_about_truth_not_presence() {
    // The exception to the convention the two tests above pin, and the
    // reason it is an exception: `NO_COLOR` and `CLICOLOR_FORCE` each
    // say one thing, so presence is the whole message. `XI_LIVE` says
    // two opposite things, so presence alone would say nothing and the
    // value has to be read.
    assert_eq!(with(&[("XI_LIVE", "1")], true).live, Some(true));
    assert_eq!(with(&[("XI_LIVE", "0")], true).live, Some(false));

    // Unset, empty and unrecognised are all "no instruction", which is
    // the one thing this shares with the presence convention: an empty
    // variable is not an instruction. `0` is, which is exactly the case
    // `NO_COLOR` resolves the other way, and that asymmetry is why both
    // rules are written down rather than inferred from each other.
    assert_eq!(with(&[], true).live, None);
    assert_eq!(with(&[("XI_LIVE", "")], true).live, None);
    assert_eq!(with(&[("XI_LIVE", "yes")], true).live, None);
    assert_eq!(with(&[("XI_LIVE", "true")], true).live, None);
  }

  /// The report, rendered, so the assertions are about what an operator
  /// reads rather than about the view model's shape.
  ///
  /// `Plain::bare()` and not the real renderer: this is a test about
  /// which words reach the page, and the conformance renderer is the one
  /// that puts them there byte-identically on every machine.
  fn reported(env: &Environment) -> String {
    xi_view::Renderer::render_to_string(&Plain::bare(), &capability_report(env))
  }

  #[test]
  fn an_operator_asks_why_there_is_no_live_view() {
    // GIVEN a terminal where redraw is append-only. `TERM=dumb` is the
    // one terminal that still gets refused after bead xi-9o4y, which
    // makes it the only environment that can exercise this scenario
    // through the terminal-describing branch at all.
    let said = reported(&with(&[("TERM", "dumb")], true));

    // THEN the three axes are named, each with the reason variant that
    // applied - the variant and not a paraphrase of it, because
    // "TerminalIsDumb" is a thing an operator can grep this source for
    // and "no colour" is not.
    for named in [
      "tier",
      "colour",
      "redraw",
      "TerminalIsDumb",
      "TerminalCannotAddressCursor",
    ] {
      assert!(said.contains(named), "{named:?} is absent from {said:?}");
    }

    // AND the remedy is offered, because this terminal is a tty and
    // `XI_LIVE=1` would in fact change the answer.
    assert!(said.contains("XI_LIVE=1"), "{said:?}");
  }

  #[test]
  fn the_remedy_is_withheld_where_it_would_not_work() {
    // A pipe is also append-only, and `XI_LIVE=1` is refused there on
    // purpose. Suggesting it anyway would be advice xi does not stand
    // behind, which is the one thing `Remedy` exists to avoid.
    let piped = reported(&with(&[], false));
    assert!(piped.contains("NotATerminal"), "{piped:?}");
    assert!(
      !piped.contains("XI_LIVE=1"),
      "a pipe was told to force a region: {piped:?}"
    );

    // And a terminal that already redraws is not told how to make it
    // redraw.
    let listed = reported(&with(&[("TERM", "xterm-ghostty")], true));
    assert!(!listed.contains("XI_LIVE=1"), "{listed:?}");
  }

  #[test]
  fn the_report_names_the_inputs_that_produced_the_answer() {
    // The common question is which input produced the answer, not what
    // the answer was: `Tier::Sgr` under TERM_PROGRAM=herdr is a fact
    // about the terminal's configuration, and an operator cannot see
    // that from the tier alone.
    let said = reported(&with(
      &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")],
      true,
    ));
    for named in ["TERM", "TERM_PROGRAM", "XI_LIVE", "xterm-256color", "herdr"]
    {
      assert!(said.contains(named), "{named:?} is absent from {said:?}");
    }

    // An unset variable is reported as absent and not as an empty
    // string: `TERM=` and no `TERM` at all are two different diagnoses,
    // and a row that renders as nothing is indistinguishable from a row
    // that was dropped.
    let bare = reported(&with(&[], true));
    assert!(
      bare.contains("TERM_PROGRAM"),
      "the row was dropped: {bare:?}"
    );
    assert!(bare.contains("unset"), "{bare:?}");
  }

  #[test]
  fn the_report_says_which_unknown_ground_applied() {
    // The scenario bead xi-1kf8.2.3 exists for: two unknowns with two
    // different remedies, which are indistinguishable to a reader who is
    // only told "unknown".

    // GIVEN nothing declared at all, which is the ordinary case
    let nothing = reported(&with(&[("TERM", "xterm-ghostty")], true));
    assert!(
      nothing.contains("NothingDeclared"),
      "the ordinary unknown did not name itself: {nothing:?}"
    );

    // AND the inputs are reported beside the answer, absent rather than
    // empty, for the reason the TERM_PROGRAM row already establishes.
    for named in ["XI_THEME", "COLORFGBG", "ground"] {
      assert!(
        nothing.contains(named),
        "{named:?} is absent from {nothing:?}"
      );
    }

    // GIVEN a ground declared and unreadable - the stale inherited
    // `COLORFGBG` a multiplexer carries across a theme change
    let stale = reported(&with(
      &[
        ("TERM", "xterm-ghostty"),
        ("COLORFGBG", "default;rebeccapurple"),
      ],
      true,
    ));
    assert!(
      stale.contains("DeclarationUnparsable"),
      "a declared-and-unreadable ground reported the wrong reason: {stale:?}"
    );
    assert!(
      !stale.contains("NothingDeclared"),
      "both reasons were reported at once: {stale:?}"
    );
    // AND the value it could not read is on the page, because that is
    // the half an operator can act on.
    assert!(stale.contains("rebeccapurple"), "{stale:?}");

    // GIVEN a ground that resolves, the row says so and names no reason
    let known = reported(&with(
      &[("TERM", "xterm-ghostty"), ("XI_THEME", "light")],
      true,
    ));
    assert!(known.contains("light"), "{known:?}");
    for absent in ["NothingDeclared", "DeclarationUnparsable"] {
      assert!(
        !known.contains(absent),
        "a resolved ground reported a reason: {known:?}"
      );
    }
  }

  #[test]
  fn forcing_the_region_off_is_honoured_and_on_cannot_beat_a_pipe() {
    // The override applied through the cascade, over environments the
    // root actually builds, which is what distinguishes this from the
    // cascade's own unit tests: those own the `Environment` value, this
    // owns the variable table it was read from.
    let listed = &[("TERM", "xterm-ghostty")];

    // A terminal that would get a region, told not to.
    let off = Capabilities::detect(&with(
      &[("TERM", "xterm-ghostty"), ("XI_LIVE", "0")],
      true,
    ));
    assert_eq!(off.redraw(), Redraw::AppendOnly(AppendOnly::Requested));
    assert!(Unopened::new(off).is_none(), "XI_LIVE=0 left a region open");
    // ...and the control, so the assertion above is about the variable.
    assert!(
      Capabilities::detect(&with(listed, true))
        .redraw()
        .is_allowed()
    );

    // A plain tty that would NOT have got a region before this change,
    // and gets one now without any variable at all. This is the
    // measured starting point of bead xi-9o4y stated as an assertion.
    let plain = Capabilities::detect(&with(
      &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "herdr")],
      true,
    ));
    assert_eq!(plain.tier(), Tier::Sgr);
    assert!(plain.redraw().is_allowed(), "a plain tty got no region");
    assert!(
      !plain.may_synchronise(),
      "a Tier 1 terminal was promised synchronised output"
    );

    // And the one override that is refused: a pipe has no cursor, so
    // forcing a region there would write `CSI A` into a log somebody
    // reads afterwards. Every other refusal in the cascade is cosmetic;
    // this one is not.
    let piped = Capabilities::detect(&with(&[("XI_LIVE", "1")], false));
    assert_eq!(piped.redraw(), Redraw::AppendOnly(AppendOnly::NotATerminal));
    assert!(
      Unopened::new(piped).is_none(),
      "XI_LIVE=1 forced a region onto a pipe"
    );
  }

  #[test]
  fn the_two_axes_move_independently() {
    // Task 4.3: "Redraw and colour are separate outputs of it, not one
    // tier number gating both." Asserted from the root, over the
    // environments the root actually builds, because the cascade's own
    // unit tests cannot see how its inputs are collected.
    let tty = with(&[("TERM", "xterm-ghostty")], true);
    let tty_no_colour =
      with(&[("TERM", "xterm-ghostty"), ("NO_COLOR", "1")], true);

    // Colour moved.
    assert_ne!(
      Capabilities::detect(&tty).colour(),
      Capabilities::detect(&tty_no_colour).colour()
    );
    // Redraw did not.
    assert_eq!(
      Capabilities::detect(&tty).redraw(),
      Capabilities::detect(&tty_no_colour).redraw(),
      "NO_COLOR must not reach the redraw axis"
    );

    // And the mirror: turn the tty off and redraw moves while colour
    // stays, which is the CI case and the half a single tier number
    // would collapse.
    let piped = with(&[("TERM", "xterm-ghostty")], false);
    assert_ne!(
      Capabilities::detect(&tty).redraw(),
      Capabilities::detect(&piped).redraw()
    );
    assert_eq!(
      Capabilities::detect(&tty).colour(),
      Capabilities::detect(&piped).colour(),
      "isatty must not reach the colour axis"
    );
  }

  /// Capabilities for a terminal that can synchronise an update, which
  /// is the only kind a region may open on.
  fn on_a_terminal() -> Capabilities {
    Capabilities::detect(&with(&[("TERM", "xterm-kitty")], true))
  }

  #[test]
  fn a_terminal_opens_a_region_and_paints_a_frame() {
    // THE POSITIVE CONTROL for `a_pipe_opens_no_region`, and the only
    // test in this crate that reaches the half of `Driver` which draws.
    //
    // It needs the seam because `Driver::open` reads the real process and
    // `cargo test` is piped, so without it the `Some` arm never executes
    // under any gate, here or in CI, and "the region opens and paints"
    // would rest on an absence assertion plus an inference.
    let sink = Sink::capture();
    // A declared ground, because the assertion below spells exact
    // 256-colour bytes: under an unknown ground the rule's recession ink
    // is legally bare (xi-output-scheme-axis), which would turn this test
    // about `Line` into a test about ground detection.
    let grounded = Capabilities::detect(&with(
      &[("TERM", "xterm-kitty"), ("XI_THEME", "dark")],
      true,
    ));
    let mut driver = Driver::with(&sink, grounded)
      .expect("a tty that can synchronise opens a region");

    driver.line("building derivation hello");

    let painted = sink.captured(Stream::Err);

    // The commit protocol, in the order `xi-live` documents it: one
    // frame is one transaction.
    let begin = painted.find("\u{1b}[?2026h").expect("begin sync");
    let hide = painted.find("\u{1b}[?25l").expect("hide cursor");
    let show = painted.find("\u{1b}[?25h").expect("show cursor");
    let end = painted.find("\u{1b}[?2026l").expect("end sync");
    assert!(
      begin < hide && hide < show && show < end,
      "the frame is not a well formed transaction: {painted:?}"
    );

    // The producer's line scrolled past, and the block was drawn.
    assert!(painted.contains("building derivation hello"), "{painted:?}");
    assert!(painted.contains("1 seen"), "{painted:?}");

    // Through the design system, end to end. This read `band: building`
    // until bead xi-dqc4, which is `Plain` naming its own structure; the
    // band is now a rule. Asserted here and not only over `compose`
    // because this is the one test that goes through the real `Driver`
    // and the real commit protocol, so it is the only place the claim
    // "what an operator sees came from `Line`" is actually tested.
    // The whole styled rule in one assertion, ink included. `on_a_terminal`
    // is a capable tty with no `NO_COLOR`, so the cascade permits colour
    // and the frame carries it; the old block could not have, because
    // `Plain` writes no escape and every escape in a frame used to belong
    // to the commit protocol.
    //
    // Spelled with the reset in the middle because that is where it is.
    // Asserting `"\u{2500} building"` fails on this frame, which is the
    // ink separating the glyph from the label and not a defect, and it is
    // worth having found here rather than against a real terminal.
    assert!(
      painted.contains("\u{1b}[38;5;240m\u{2500}\u{1b}[0m building"),
      "the block did not reach the operator through `Line`: {painted:?}"
    );
    assert!(!painted.contains("band:"), "{painted:?}");
  }

  /// Scenario: a build's graph reaches the operator through the region.
  ///
  /// The end of the chain this bead exists to close, asserted in one test
  /// because every link in it was previously either absent or unread:
  ///
  /// 1. `nix` writes `@nix {"action":"start",...,"type":105}`.
  /// 2. `xi_nixlog::Session` folds it into an `ActivityGraph`. This part worked
  ///    and had no reader at all.
  /// 3. `xi_nixlog::graph_view` projects it onto `xi_view::DependencyGraph`.
  /// 4. `xi-core`'s pump hands it over through `Monitor::graph`.
  /// 5. `Host::view` puts it in the board as `Block::DependencyGraph`.
  /// 6. `Line` draws it, and `Region::commit` paints the frame.
  ///
  /// The input is nix's real wire format rather than a constructed model,
  /// because a test that built the view model itself would skip steps 1
  /// through 4 - which is exactly the shape the first draft of this view
  /// had, and why it was integrated in name only.
  #[test]
  fn a_nix_build_start_reaches_the_region_as_a_graph() {
    // The line nix writes for one derivation being built. Apostrophes
    // where nix writes quotes, because rustfmt will wrap a line of
    // escaped quotes in the middle of one and leave a literal that no
    // longer parses; an apostrophe means nothing inside a Rust string,
    // so the bytes the decoder sees are the same either way.
    let drv =
      format!("{STORE_PREFIX}7mr4hs0kwfzgrvzha2kl1fnccpfcg20d-hello-1.0.drv");
    let wire = format!(
      "{}{{{}}}",
      xi_nixlog::PREFIX,
      format!(
        "'action':'start','id':7,'level':3,'parent':0,'text':'building','type'\
         :105,'fields':['{drv}','',1,1]"
      )
      .replace('\'', "\"")
    );
    let sink = Sink::capture();
    let mut driver = Driver::with(&sink, on_a_terminal())
      .expect("a tty that can synchronise opens a region");

    // One line of real nix output, offered the way the pump offers it.
    let mut session = xi_nixlog::Session::new();
    let classified = session.observe_line(&wire);
    assert!(
      matches!(classified, xi_nixlog::Line::Event(_)),
      "the fixture is not a nix event: {classified:?}"
    );
    Monitor::graph(&mut driver, xi_nixlog::graph_view::of(&session));
    driver.line(&format!("building '{drv}'"));

    let painted = sink.captured(Stream::Err);
    // Read with the ink taken off for the facts, because the heading and
    // its colon are separately inked rows: they are two tokens on
    // purpose, so they are not one substring of the styled bytes.
    let plain = anstream::adapter::strip_str(&painted).to_string();

    // THEN the graph is on the screen, drawn through the design system
    assert!(
      plain.contains("Dependency Graph:"),
      "the graph never reached the region: {plain}"
    );
    // AND the row is named for the derivation, not for its store path
    let rows = plain
      .split("Dependency Graph:")
      .nth(1)
      .expect("the heading splits the frame");
    assert!(rows.contains("hello-1.0"), "{rows}");
    assert!(
      !rows.contains(STORE_PREFIX),
      "a row carried a store path: {rows}"
    );
    // AND the row is marked as in flight, because it has not stopped
    assert!(
      rows.contains(xi_design_semantic::GlyphRole::OutcomeInFlight.text()),
      "the running row is not marked in flight: {rows}"
    );
    // AND the tally under it counts that one running derivation
    assert!(plain.contains("1 running"), "{plain}");
    // AND the frame is inked, so the graph went through `Line` and not
    // through the conformance renderer
    assert_ne!(painted, plain, "the frame carries no ink at all");
    // AND the key/value rows are still there, because the graph joined
    // the band rather than replacing it
    assert!(painted.contains("1 seen"), "{painted:?}");
  }

  /// Scenario: and no graph is drawn before there is one.
  ///
  /// The region opens at its final height and never lowers it, so four rows
  /// of empty graph drawn into the opening frame would be four rows held for
  /// the whole run. The block is left out while the graph is empty, which is
  /// the one case where "draw nothing" is the right answer rather than a
  /// missing feature.
  #[test]
  fn an_empty_graph_draws_no_block_at_all() {
    let sink = Sink::capture();
    let mut driver = Driver::with(&sink, on_a_terminal())
      .expect("a tty that can synchronise opens a region");

    driver.line("evaluating flake");

    let painted = sink.captured(Stream::Err);
    let plain = anstream::adapter::strip_str(&painted).to_string();
    assert!(
      !plain.contains("Dependency Graph"),
      "an empty graph drew a heading: {plain}"
    );
    // The control: the block that IS there was drawn, so this is not
    // passing because nothing painted.
    assert!(painted.contains("1 seen"), "{painted:?}");
  }

  #[test]
  fn closing_after_a_failure_leaves_the_last_frame_behind() {
    // "The crash frame is evidence": on failure the region freezes its
    // last frame into scrollback rather than erasing it. The two
    // outcomes are asserted against each other, because an assertion
    // about one erase sequence in isolation says nothing.
    let erased = {
      let sink = Sink::capture();
      let mut driver = Driver::with(&sink, on_a_terminal()).expect("a region");
      driver.line("step one");
      driver.finish(false);
      sink.captured(Stream::Err)
    };
    let frozen = {
      let sink = Sink::capture();
      let mut driver = Driver::with(&sink, on_a_terminal()).expect("a region");
      driver.line("step one");
      driver.finish(true);
      sink.captured(Stream::Err)
    };

    // Both saw the same producer line; only the ending differs.
    assert!(erased.contains("step one"), "{erased:?}");
    assert!(frozen.contains("step one"), "{frozen:?}");
    assert_ne!(
      erased, frozen,
      "a failed run must not close the same way a successful one does"
    );
  }

  #[test]
  fn a_pipe_opens_no_region() {
    // The guard that keeps every other test honest: with no terminal
    // there is no region, so nothing below can draw by accident.
    let caps = Capabilities::detect(&with(&[], false));
    assert!(xi_live::Unopened::new(caps).is_none());

    // And the type the binary actually constructs refuses too, so the
    // fallback path is the one a pipe takes. Its counterpart is
    // `a_terminal_opens_a_region_and_paints_a_frame`; neither is worth
    // much without the other.
    let sink = Sink::capture();
    assert!(Driver::with(&sink, caps).is_none());

    // Control: the same call on a terminal that can synchronise does
    // open one. Without this the assertion above would pass against an
    // `Unopened::new` that always refused.
    let caps = Capabilities::detect(&with(&[("TERM", "xterm-kitty")], true));
    assert!(xi_live::Unopened::new(caps).is_some());
  }

  #[test]
  fn a_resize_between_two_reads_is_observed() {
    // `Composer::terminal` is called twice per attempt precisely so a
    // resize lands between them. The mapping must therefore carry the
    // answer through rather than settle on one, and `Host` must hold no
    // field a size could be cached in. The first half is asserted here;
    // the second is structural, because the struct has no such field.
    let before = sized(Some((100, 30)));
    let after = sized(Some((60, 20)));

    assert_ne!(before.columns(), after.columns());
    assert_ne!(before.rows(), after.rows());
    assert_eq!(after.columns(), Measure::columns(60));
    assert_eq!(after.rows(), 20);
  }

  #[test]
  fn an_unreadable_size_falls_back_rather_than_guessing() {
    // `None` is what a pipe and a failed `ioctl` both produce, and the
    // caller needs a width either way. `Measure::FALLBACK` is the one
    // the token layer documents as "what a surface falls back to when
    // the terminal's width is unknown", so it is named rather than
    // invented here.
    let fallen = sized(None);
    assert_eq!(fallen.columns(), Measure::FALLBACK);

    // Control: a readable size does NOT fall back, so the assertion
    // above cannot pass against a function that always falls back.
    assert_ne!(sized(Some((120, 40))).columns(), Measure::FALLBACK);
  }

  #[test]
  fn a_degenerate_size_is_treated_as_unreadable() {
    // A zero column count is what a terminal reports when it does not
    // know either. Laying out to zero columns is worse than laying out
    // to the fallback, so it is refused at the boundary.
    assert_eq!(winsize_of(Some((0, 24))), None);
    assert_eq!(winsize_of(Some((80, 0))), None);
    assert_eq!(winsize_of(Some((80, 24))), Some((80, 24)));
  }

  #[test]
  fn the_block_names_what_the_build_is_doing() {
    // `Plain` here on purpose, and it is not a leftover. This test is
    // about what the *view* says, so it renders the view directly and
    // wants the byte-stable renderer to say it. What `compose` selects
    // is a different question, asserted by the tests below it.
    let mut host = Host::new(Capabilities::plain());
    host.observed("building derivation hello");
    let drawn =
      xi_view::Renderer::render_to_string(&Plain::bare(), &host.view(None));
    assert!(drawn.contains("building derivation hello"), "{drawn}");
    assert!(drawn.contains("1 seen"), "{drawn}");
  }
  // The block, as one string, for `capabilities`.
  fn drawn_for(capabilities: Capabilities) -> String {
    let mut host = Host::new(capabilities);
    host.observed("building derivation hello");
    host
      .compose(Terminal::of(Measure::columns(100), 24), None)
      .rows()
      .join("\n")
  }

  // The four corners of the cascade that differ in what they permit.
  fn corners() -> [(&'static str, Capabilities); 4] {
    let mut no_colour = Environment::tty("xterm-kitty");
    no_colour.no_color = true;
    [
      ("Tier 0", Capabilities::plain()),
      ("piped", Capabilities::detect(&Environment::piped())),
      (
        "tty",
        Capabilities::detect(&Environment::tty("xterm-kitty")),
      ),
      ("tty, NO_COLOR", Capabilities::detect(&no_colour)),
    ]
  }

  #[test]
  fn the_block_draws_through_the_design_system_not_the_conformance_renderer() {
    // Bead xi-dqc4, and the assertion the bead exists for. `Plain` names
    // its own structures, which is what makes a snapshot
    // self-identifying in a golden test, and which made the live block
    // say the word "band:" to an operator watching a build. `Line` draws
    // the band as a rule.
    let drawn = drawn_for(Capabilities::plain());
    assert!(drawn.contains("\u{2500} building"), "{drawn:?}");
    assert!(
      !drawn.contains("band:"),
      "still the conformance renderer: {drawn:?}"
    );

    // The positive control. Without it the assertion above passes for
    // any renderer that happens not to write that word, including one
    // that writes nothing at all, and the test would not notice a
    // revert.
    let mut host = Host::new(Capabilities::plain());
    host.observed("building derivation hello");
    let conformance = Pinned::rendered(&Plain::bare(), &host.view(None))
      .rows()
      .join("\n");
    assert!(
      conformance.contains("band:"),
      "the control must show what was replaced: {conformance:?}"
    );

    // Tier 0 on purpose, because that is the half a selection by tier
    // would get wrong. `Line` is the renderer at every tier; the surface
    // handed to it is what decides how much it may do.
  }

  #[test]
  fn a_nix_line_wider_than_the_terminal_does_not_retire_the_region() {
    // Bead xi-8ni9, and the regression test for it. On a real build the
    // region committed one frame and then retired for the rest of the
    // run. The reason, once it was asked for a reason: `TooNarrow {
    // needed: 116, available: 80 }`. The headline is whatever nix last
    // said, and nothing bounded it, so the block was as wide as the
    // longest line the build happened to emit. 116 is exactly the width
    // of `  doing:  ` plus nix's own `error: builder for
    // '<store path>' failed with exit code 1;`.
    //
    // 106 columns of headline is that line's measured width. A synthetic
    // string rather than the real one, because the assertion is about
    // the arithmetic and not about the sentence.
    let headline = "e".repeat(106);
    let terminal = Terminal::of(Measure::FALLBACK, 24);
    let mut host =
      Host::new(Capabilities::detect(&Environment::tty("xterm-kitty")));
    host.observed(&headline);
    let block = host.compose(terminal, None);

    // THEN the terminal admits it, which is the whole bug.
    assert_eq!(terminal.admits(&block, block.height()), Ok(()));

    // AND the guard that makes the assertion above mean something: the
    // headline really was wider than the room, so this passes because
    // the value was fitted and not because it happened to fit. Without
    // this, shortening the test's headline would leave it green while
    // the defect returned.
    assert!(
      headline.len() > usize::from(Measure::FALLBACK.get()),
      "the headline no longer overflows, so this test proves nothing"
    );

    // AND it was truncated rather than dropped: the elision glyph says
    // "this line was cut short", which is the difference between a row
    // that fits and a row that lost its value.
    let drawn = block.rows().join("\n");
    assert!(drawn.contains('\u{22EE}'), "{drawn:?}");
    assert!(
      drawn.contains("doing:"),
      "the row itself went missing: {drawn:?}"
    );

    // AND the block is still exactly three rows. A `nix` message carries
    // its own detail lines inside one message, and a `Value::Text`
    // holding a newline becomes several rows once `Pinned::rendered`
    // splits the drawn block, which costs the key column and six blank
    // rows. Asserted on the real shape: the summary line, then detail
    // lines indented under it, exactly as nix sends it.
    let mut host = Host::new(Capabilities::plain());
    host.observed(
      "error: builder for 'x.drv' failed with exit code 1;\n       last 4 log \
       lines:\n       > preparing workspace",
    );
    let block = host.compose(terminal, None);
    assert_eq!(block.height(), 3, "{:?}", block.rows());
    assert_eq!(terminal.admits(&block, block.height()), Ok(()));
    // The summary survived; only the detail was left to the log above.
    let drawn = block.rows().join("\n");
    assert!(drawn.contains("error: builder for"), "{drawn:?}");
    assert!(!drawn.contains("preparing workspace"), "{drawn:?}");
  }

  #[test]
  fn the_tier_floor_holds_at_every_corner_of_the_cascade() {
    // The rule is "a component MAY get plainer as the tier drops and
    // MUST NOT become ambiguous", which is a claim about information, so
    // it is asserted over information: the band's label, both keys and
    // both values survive at every corner. What changes between them is
    // only whether the rule glyph is dim.
    for (name, capabilities) in corners() {
      let drawn = drawn_for(capabilities);
      for carried in [
        "building",
        "doing",
        "building derivation hello",
        "lines",
        "1 seen",
      ] {
        assert!(
          drawn.contains(carried),
          "{name} lost {carried:?}: {drawn:?}"
        );
      }
    }
  }

  #[test]
  fn colour_and_redraw_are_separate_axes_in_what_is_drawn() {
    // Task 4.3: "Redraw and colour are separate outputs of it, not one
    // tier number gating both." These two corners are the ones that
    // disagree, and each catches a different collapsed selection.
    let mut dark = Environment::tty("xterm-kitty");
    dark.no_color = true;
    let dark = Capabilities::detect(&dark);
    // The pipe declares its ground: this test is about the colour and
    // redraw axes staying independent, and an undeclared pipe would drag
    // in the ground axis, whose own rule (recession bare under an unknown
    // ground) empties this block of SGR for an unrelated reason.
    let mut piped_env = Environment::piped();
    piped_env.xi_theme = Some("dark".to_owned());
    let piped = Capabilities::detect(&piped_env);

    // A capable terminal whose operator asked for no colour: redraw
    // allowed, colour not. A selection keyed on the tier would emit SGR
    // here, because the tier is the highest there is.
    assert_eq!(dark.redraw(), Redraw::Allowed);
    assert!(!dark.colour().is_allowed());
    assert!(
      !drawn_for(dark).contains('\u{1b}'),
      "colour reached a block the operator asked to be plain"
    );

    // A pipe: colour allowed, redraw not. A selection keyed on redraw
    // would drop this one to plain, and a CI log is read in colour.
    assert_eq!(piped.redraw(), Redraw::AppendOnly(AppendOnly::NotATerminal));
    assert!(piped.colour().is_allowed());
    assert!(
      drawn_for(piped).contains('\u{1b}'),
      "colour was withheld from a pipe that accepts it"
    );

    // And both say the same thing, which is the floor once more: the
    // axes change how the block looks, never what it says.
    for carried in ["building", "doing", "1 seen"] {
      assert!(drawn_for(dark).contains(carried));
      assert!(drawn_for(piped).contains(carried));
    }
  }
  #[test]
  fn the_frozen_frame_is_the_state_at_the_moment_of_failure() {
    // Bead xi-uv6i, and the regression test for it. The repaint floor
    // admits one frame per `frame.interval`, and `Repaint::Floored` says
    // in its own `must_use` what that obliges a caller to do: "a frame
    // the region refused still has to be recommitted later, and a caller
    // that ignores this will not know to". This driver ignored it, so the
    // frame frozen as crash evidence was the last one the floor
    // *admitted* rather than the last one the region was asked for.
    //
    // Three lines in quick succession: the first frame is always
    // admitted, and the next two land inside the floor.
    let sink = Sink::capture();
    let mut driver = Driver::with(&sink, on_a_terminal()).expect("a region");
    driver.line("building derivation one");
    driver.line("building derivation two");
    driver.line("building derivation three");
    driver.finish(true);
    let painted = sink.captured(Stream::Err);

    // THEN the frozen frame names what the build was actually doing when
    // it died, and counts every line it saw.
    assert!(painted.contains("3 seen"), "{painted:?}");
    assert!(
      painted.rfind("derivation three") > painted.rfind("1 seen"),
      "the frozen frame is stale: {painted:?}"
    );

    // AND the guard that makes the above mean something. Before the fix
    // this read `doing: building derivation one` and `lines: 1 seen`
    // directly above log lines saying `two` and `three`, so the evidence
    // contradicted the log printed beneath it. A frame that still said
    // `1 seen` anywhere after the last log line would be that defect
    // returning, and `contains` alone would not notice.
    let frozen = painted
      .rsplit_once("derivation three")
      .expect("the producer's last line reached the stream")
      .1;
    assert!(
      frozen.contains("3 seen"),
      "the last frame on the screen is not the last state: {frozen:?}"
    );
    assert!(!frozen.contains("1 seen"), "{frozen:?}");
  }
}
