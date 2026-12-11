//! Running `nix` as a process xi can *read*, instead of one it forwards.
//!
//! Bead xi-w0ie. Section 3 of
//! `openspec/changes/xi-output-design-system/tasks.md` built `xi-nixlog`,
//! a typed model of `nix --log-format internal-json`; section 10 removed
//! the `nom` pipe; and nothing connected the two. Four call sites were
//! left streaming raw nix straight at the terminal, so the workspace held
//! a fully tested log model that no invocation ran. This module is the
//! connection, and it is the only place in the workspace that turns a
//! `nix` process into a [`Session`].
//!
//! # Why xi has to be the reader
//!
//! `decision-nom.md`, Finding 1: "One process can be the reader. There is
//! no arrangement in which both xi and nom read the same pipe." The cost
//! of not being the reader was measured in that file and is visible in
//! this crate's own history - `xi-remote` ran a second `ssh` round trip
//! to ask nix for an out path nix had already printed, because nom had
//! eaten it. A process whose output xi parses is a process xi does not
//! have to ask twice.
//!
//! # What this module is not
//!
//! **It is not a renderer, and it draws nothing.** Rendering the model is
//! `xi-live`'s job, and `xi-live` is a renderer: only the composition root
//! may name one, and the edge rule has no role for the root today. So the
//! live region is not wired here and the bead that wires it is separate.
//! What this module does is strictly the reading half:
//!
//! * nix's own message blocks are **re-emitted verbatim as text, and
//!   monochrome**. `Message::rendered` is nix's already-written block, so this
//!   module chooses *which* blocks are shown and never what they say - no
//!   presentation decision is taken at a call site. What it does not do is
//!   forward nix's escapes: on a structured stream nix paints unconditionally,
//!   `NO_COLOR` included (measured), so passing the bytes on would be xi adding
//!   colour the operator did not have before and asked not to have. The ink
//!   belongs to the capability cascade at the composition root. See
//!   [`show_message`], and `design.md`'s "Output is deliberately monochrome in
//!   between".
//! * everything else - the activity graph, the per-id progress ledger, the
//!   expectations, the diagnostics - is folded into the [`Session`] and handed
//!   back to the caller. Today most callers drop it. That is the half-finished
//!   state being recorded honestly rather than faked: the facts are now in a
//!   value with a type, where before they were bytes on their way to a
//!   terminal.
//!
//! # Two deliberate differences from what the four sites did before
//!
//! **The log lands on stderr.** Each site spelled it
//! `.stderr(Redirection::Merge).stdout(Redirection::None)`, which merges
//! nix's stderr *into xi's stdout*. nix writes its log to stderr; xi was
//! moving it to stdout and leaving it there. `sink::Stream` exists because
//! "something downstream of `xi` is reading stdout as the answer to a
//! question", so the log goes to [`Stream::Err`] here. This is a
//! behavioural change and belongs in task 10.5's migration note beside the
//! stdout break it is part of.
//!
//! **No `--verbose`.** The old nom pipeline passed
//! `--log-format internal-json --verbose` because nom wanted the extra
//! detail for its table. Nothing draws a table now, and SC-ODS-001 is "not
//! more lines than stock nix", so asking nix for more lines than stock nix
//! emits would be starting the measurement in debt. The structured events
//! a live region needs - activity starts, stops and progress - arrive at
//! nix's default verbosity; what `--verbose` adds is talkative and chatty
//! *messages*, which are lines.
//!
//! # What is not swallowed
//!
//! Every line of nix's stderr reaches the operator or the session, and the
//! two classes that are neither an event nor a message are passed through
//! verbatim rather than dropped:
//!
//! * a **foreign** line, with no `@nix ` prefix, is something that wrote to the
//!   same stderr without going through nix's logger.
//! * an **unreadable** line *is* prefixed and did not decode. It is re-emitted
//!   with its prefix restored, so a decoder gap shows up as nix output an
//!   operator can read rather than as silence. `xi-nixlog` counts these too,
//!   which is how the gap stays measurable.

use std::io::{BufRead, BufReader};

use color_eyre::eyre::{Result, bail};
use subprocess::{Exec, Redirection};
use tracing::debug;
use xi_nixlog::{Event, Line, Message, PREFIX, Session, Verbosity, graph_view};
use xi_view::DependencyGraph;

use crate::{
  command::ExitError,
  sink::{Sink, Stream},
};

/// The flags that make nix's log readable.
///
/// Appended rather than prepended, which is how the `nom` pipeline spelled
/// it too: nix accepts its global flags after the subcommand.
const READABLE_LOG: [&str; 2] = ["--log-format", "internal-json"];

/// Is this message loud enough to show?
///
/// nix's own default shows `lvlInfo` and above, and this is that rule
/// stated rather than inherited, because the process is being asked for a
/// structured stream and a structured stream is not filtered by the
/// terminal the way the human format is. Quieter levels still reach the
/// [`Session`]; what they do not do is take a row.
const fn is_loud_enough(level: Verbosity) -> bool {
  // Spelled out rather than `level <= Verbosity::Info`, which the `Ord`
  // derive would also accept. `Verbosity::Other(n)` is a level this model
  // does not name, and it sorts after `Vomit`; a comparison would be
  // deciding its loudness by where the variant happens to sit in the
  // enum, which is not a fact about nix.
  matches!(
    level,
    Verbosity::Error | Verbosity::Warn | Verbosity::Notice | Verbosity::Info
  )
}

/// Run `base` as a readable nix invocation, passing its output through to
/// `sink`, drawing through `monitor` when the composition root supplied
/// one, and returning everything the stream said.
///
/// stdout is left alone: it is inherited, so an invocation that asked nix
/// a question (`--print-out-paths`) still gets its answer on the stream
/// the caller is reading.
///
/// `None` appends through the sink and opens no region. It is the same
/// function rather than a second one, and bead xi-amyk is why: a mute
/// `run` and a mute `run_filtered` stood here, and a caller reaching
/// either one submitted a build whose signature never mentioned a region,
/// so forgetting to draw and deciding not to draw read identically in
/// review. Both are deleted, having no caller left outside this module,
/// and a caller that does not draw now types the `None` that says so,
/// where a reviewer reads it.
///
/// # Errors
///
/// Fails if the process cannot be started, and returns [`ExitError`] when
/// nix exits non-zero. The [`Session`] is built either way and is
/// discarded on the failure path only because there is nowhere to put it
/// in a `Result`'s error arm that a caller could use today.
pub fn run_live(
  base: Exec,
  sink: &Sink,
  monitor: Option<&mut dyn Monitor>,
) -> Result<Session> {
  run_live_filtered(base, sink, monitor, |_| false)
}

/// [`run_live`] with a suppression predicate: a live region AND a filter.
///
/// Until this existed the two were exclusive, and `xi-flake` carried a
/// doc comment saying so: "`run_live` takes no predicate, so a monitor
/// and a filter cannot be had at once today". That was true of the
/// public surface and overstated the cost. [`drive`] has always taken
/// its [`Target`] and its predicate as independent parameters; the entry
/// points above it each threw one of them away.
///
/// The predicate suppresses a message block by its text, as the operator
/// would read it: escapes interpreted, not as nix wrote it. Two callers
/// need it. `nix flake check` emits two lines about incompatible systems
/// that `xi-flake` has suppressed since long before the parsed stream,
/// and the suppression had to survive the cutover or it would have been a
/// visible regression wearing an architecture improvement's name. The
/// aggregate build is the other: it is the one `nix build` xi runs whose
/// *wrapper* flake is read-only by construction, so it is the one that
/// must suppress nix's "not writing modified lock file" warning; and it
/// is also the one building every output of a flake, so it is the one
/// with the most to draw. Before this it had to choose, and it chose the
/// filter, which meant `xi build --all` opened a live region and then
/// built with no way to feed it.
///
/// The predicate sees the message, never the event, so it cannot suppress
/// a fact - only a row. It is also not consulted at
/// [`Verbosity::Error`]: see [`show_message`] for why a filter that could
/// hide a failure is not a filter worth having.
///
/// # Errors
///
/// As [`run_live`].
pub fn run_live_filtered(
  base: Exec,
  sink: &Sink,
  monitor: Option<&mut dyn Monitor>,
  suppress: impl Fn(&str) -> bool,
) -> Result<Session> {
  match monitor {
    Some(monitor) => drive(base, Target::Live(monitor), suppress),
    None => drive(base, Target::Appending(sink), suppress),
  }
}

/// The body of [`run_live_filtered`], over whichever [`Target`] was
/// chosen.
///
/// # Errors
///
/// As [`run_live`].
fn drive(
  base: Exec,
  mut target: Target<'_>,
  suppress: impl Fn(&str) -> bool,
) -> Result<Session> {
  let command = base
    .args(READABLE_LOG)
    .stdout(Redirection::None)
    .stderr(Redirection::Pipe);

  debug!(?command);

  let mut popen = command.start()?;

  // Taken rather than borrowed so the reader owns the handle: `wait()`
  // below needs `popen` back.
  let session = popen.stderr.take().map_or_else(Session::new, |stderr| {
    drain_into(BufReader::new(stderr), &mut target, suppress)
  });

  // Not `wait()?`: by here the drain above has drawn frames, so the
  // region holds rows on the screen and only `finish` gives them back.
  // A `wait` that fails is the one path in this function that really can
  // leave a block and a displaced cursor behind, and it counts as a
  // failure - the run produced no exit status, so it did not answer the
  // question it was asked.
  let waited = popen.wait();
  // The outcome before the error, so a frozen crash frame exists by the
  // time the failure travels up. `xi-output-live`: "on failure MUST
  // freeze its last frame into scrollback rather than erasing it".
  if let Target::Live(monitor) = &mut target {
    monitor.finish(!matches!(&waited, Ok(status) if status.success()));
  }
  let status = waited?;
  if !status.success() {
    bail!(ExitError::new(status));
  }

  Ok(session)
}

/// Fold `reader` to its end, passing nix's message blocks through to
/// `sink`, and return everything the stream said.
///
/// Separated from [`run_live_filtered`] because one caller cannot use
/// it: a remote build's log arrives down an `ssh` pipe that `xi-remote`
/// opened itself, beside an interrupt poll it cannot give up. That caller
/// drains here from its own thread. The alternative was a second copy of
/// this loop, which is the shape bead xi-w0ie exists to stop repeating -
/// three crates had each written their own.
///
/// This is therefore the one append-only door bead xi-amyk could not
/// delete: it takes no `monitor` and cannot grow one, because
/// `&mut dyn Monitor` is not `Send` and the caller drains off-thread. The
/// remote build is consequently mute, bead xi-yghl owns making it draw,
/// and `xtask arch`'s `build-submission-without-monitor` class allowlists
/// the submission site naming that bead.
///
/// **Drain it from somewhere that keeps draining.** A piped stream nobody
/// reads fills, and a producer blocked writing into a full pipe never
/// exits, so a caller that waits for the process before calling this
/// deadlocks instead of logging. `--log-format internal-json` is thousands
/// of lines on a real build, which is well past any pipe buffer.
pub fn drain<R: BufRead>(reader: R, sink: &Sink) -> Session {
  drain_filtered(reader, sink, |_| false)
}

/// [`drain`], with [`run_live_filtered`]'s suppression predicate.
pub fn drain_filtered<R: BufRead>(
  reader: R,
  sink: &Sink,
  suppress: impl Fn(&str) -> bool,
) -> Session {
  drain_into(reader, &mut Target::Appending(sink), suppress)
}

/// [`drain_filtered`], over a [`Target`].
fn drain_into<R: BufRead>(
  reader: R,
  target: &mut Target<'_>,
  suppress: impl Fn(&str) -> bool,
) -> Session {
  let mut session = Session::new();
  for read in reader.lines() {
    // A line that is not UTF-8 is the one thing this loop cannot pass
    // through, because `Sink` takes a `Display`. It is dropped from the
    // display and absent from the session, which is the stated cost of
    // `xi-live`'s "str, not bytes" note. Skipping is deliberate: the
    // alternative is aborting a build over a byte.
    let Ok(line) = read else { continue };
    let classified = session.observe_line(&line);
    let moved = graph_changed(&classified);
    show(target, &classified, &suppress);
    // After `show`, so the line has already scrolled past the region by
    // the time the region is told what it now contains.
    if let Target::Live(monitor) = target
      && moved
    {
      monitor.graph(graph_view::of(&session));
    }
  }
  session
}

/// Whether this line could have changed the activity graph.
///
/// Only `start` and `stop` can: the projection reads a node's kind, its
/// parent, its typed detail and whether it has stopped, and those are set
/// by exactly those two actions. A `msg` is a thing nix said and a
/// `result` is progress or a phase, and neither adds, removes or settles a
/// node.
///
/// Wildcard-free over [`Event`], so an action added to the wire has to be
/// classified here rather than silently defaulting to "nothing moved" -
/// which would be the kind of omission that makes a live surface stop
/// updating for one case and look like a frame-rate problem.
const fn graph_changed(line: &Line) -> bool {
  match line {
    Line::Event(Event::ActivityStarted(_) | Event::ActivityStopped { .. }) => {
      true
    },
    Line::Event(Event::Message(_) | Event::Result { .. })
    | Line::Foreign(_)
    | Line::Unreadable { .. } => false,
  }
}

/// Where a line goes once this module has decided to show it.
///
/// Two targets, and the difference is who owns the cursor. A [`Sink`]
/// appends and never moves it. A live region erases its block, writes the
/// line so it scrolls into scrollback, and redraws, all inside one
/// synchronised update, so a line written past the region by anyone else
/// would land inside the block it is about to redraw.
///
/// That is why this is a choice of target rather than an extra writer:
/// when a region is open it must be the only thing writing.
pub enum Target<'a> {
  /// Append through the sink. What every invocation did before bead
  /// xi-pxlh, and still does wherever no region opened.
  Appending(&'a Sink),
  /// Hand the line to whatever owns the region.
  Live(&'a mut dyn Monitor),
}

/// The surface a live build draws on, named from the consumers' side.
///
/// `xi-live` is a renderer and only the composition root may name one, so
/// the crates that spawn `nix` cannot hold a `Region`. They hold this,
/// and the root hands down something that implements it.
///
/// It is deliberately about *lines and time*, not about frames: a caller
/// must not be able to ask for a repaint at a moment of its choosing,
/// because the frame interval is the region's to enforce. [`Monitor::line`]
/// offers a line and [`Monitor::finish`] says the run ended; when a frame
/// is drawn is not a sentence this trait can say.
pub trait Monitor {
  /// One complete line the producer wrote.
  fn line(&mut self, text: &str);

  /// The build's dependency graph, as it stands.
  ///
  /// Offered when the graph has actually changed and not once per line,
  /// which is [`graph_changed`]'s job. A projection is a walk over every
  /// activity, and a build writing fifty thousand log lines changes its
  /// graph a few hundred times; handing one over per line would spend the
  /// whole budget rebuilding a value nothing had asked for.
  ///
  /// Still not a repaint request. This trait's own rule is that "when a
  /// frame is drawn is not a sentence this trait can say", and this says
  /// what is true rather than when to show it.
  fn graph(&mut self, graph: DependencyGraph);

  /// The run ended, successfully or not.
  ///
  /// The outcome decides whether the last frame is frozen into
  /// scrollback or erased, which is `xi-output-live`'s "the crash frame
  /// is evidence".
  fn finish(&mut self, failed: bool);
}

impl Target<'_> {
  /// Offer one line to whichever target this is.
  fn line(&mut self, text: &str) {
    match self {
      Self::Appending(sink) => sink.line(Stream::Err, text),
      Self::Live(monitor) => monitor.line(text),
    }
  }
}

/// Put one classified line on the operator's stream, or not.
fn show(sink: &mut Target<'_>, line: &Line, suppress: &impl Fn(&str) -> bool) {
  match line {
    Line::Event(Event::Message(message)) => {
      show_message(sink, message, suppress);
    },
    // Every other event is a fact about the run rather than a thing nix
    // said. It is in the session; a surface that draws it is `xi-live`'s
    // and is not wired yet.
    Line::Event(_) => {},
    Line::Foreign(text) => sink.line(text),
    Line::Unreadable { payload, .. } => {
      // The prefix is restored, so what the operator sees is the line nix
      // actually wrote. Dropping it would turn a decoder gap into silence,
      // which is the one failure mode a log cannot have.
      sink.line(&format!("{PREFIX}{payload}"));
    },
  }
}

/// One message block, byte-exact, if it is loud enough and not suppressed.
///
/// **An error is never suppressible.** The predicate is not consulted at
/// [`Verbosity::Error`], and that is a refusal rather than a convention a
/// caller is trusted to honour. This module spends its whole length making
/// sure nothing is swallowed - a foreign line passes through, an
/// undecodable line passes through with its prefix restored - and then
/// used to hand every caller a `Fn(&str) -> bool` that could drop the one
/// message an operator cannot do without. That is the shape `xi-live`'s
/// crate doc names as the mistake to avoid: an invariant with a
/// convenience beside it that opts out of the invariant is a comment.
///
/// It costs the one real caller nothing. `nix flake check`'s noise is two
/// `warning:` lines, and a filter that wanted to hide an error would be a
/// bug whichever way it was spelled.
fn show_message(
  sink: &mut Target<'_>,
  message: &Message,
  suppress: &impl Fn(&str) -> bool,
) {
  if !is_loud_enough(message.level) {
    return;
  }

  // `rendered_plain`, not `rendered`. Measured, because the obvious
  // reading of "pass the producer's bytes through unchanged" gets this
  // backwards and the result is invisible until someone pipes xi.
  //
  // `msg` is "the fully rendered terminal block, escapes intact", and on
  // a structured stream nix paints it unconditionally: there is no tty
  // for it to defer to. Measured on this machine, `nix build
  // --log-format internal-json` into a pipe emits
  // `\e[31;1merror:\e[0m ...` with NO_COLOR set and with it unset alike.
  // The human format, which is what these four sites used to forward,
  // emits that same message plain into a pipe.
  //
  // So byte-exact here is not passthrough, it is xi *adding* colour that
  // the operator did not get before and asked not to have. The colour
  // decision belongs to the capability cascade at the composition root -
  // which a consumer cannot reach, and that is the point of the rule, not
  // a gap in it. `design.md` already calls this interval right:
  // "Output is deliberately monochrome in between. That reads like a
  // regression and is not one."
  //
  // The byte-exactness requirement `xi-output-live` states is about the
  // *producer's log lines* scrolling past a live region - lines xi relays
  // without having a model of - and that surface is `xi-live`'s. These
  // are message blocks xi decided to re-emit, from a model it holds.
  //
  // The escapes are not lost, only not printed: `Session` keeps every
  // message with `rendered` intact, so the renderer that eventually draws
  // this can ink it from the model rather than from nix's guess.
  let plain = message.rendered_plain();

  // The predicate matches on the same text the operator sees. The filter
  // this path inherited is `starts_with("warning: The check omitted")`,
  // written when it read raw stderr off a pipe nix had left plain; handed
  // the painted block it would never fire again, and `xi check` would
  // quietly regain the two lines it has suppressed for years with nothing
  // going red.
  let suppressible = !matches!(message.level, Verbosity::Error);
  if suppressible && suppress(&plain) {
    return;
  }

  sink.line(&plain);
}

#[cfg(test)]
mod tests {
  #![allow(clippy::expect_used, reason = "Fine in tests")]
  use super::*;

  /// A message event, as one line of the wire.
  fn msg(level: u64, text: &str) -> String {
    format!(
      r#"{PREFIX}{{"action":"msg","level":{level},"msg":{}}}"#,
      serde_json::to_string(text).expect("a string encodes")
    )
  }

  /// Drive `lines` through the real [`drain_filtered`], into a capturing
  /// sink.
  ///
  /// Through the real one on purpose. The first version of this helper
  /// re-walked the lines and called `show` itself, which meant every
  /// scenario below asserted on a copy of the loop rather than on the
  /// loop - `drain_filtered` could have been deleted and the suite would
  /// have stayed green.
  fn drive(
    lines: &[String],
    suppress: impl Fn(&str) -> bool,
  ) -> (Sink, Session) {
    let sink = Sink::capture();
    let joined = format!("{}\n", lines.join("\n"));
    let session = drain_filtered(std::io::Cursor::new(joined), &sink, suppress);
    (sink, session)
  }

  #[test]
  fn a_message_is_re_emitted_verbatim() {
    let (sink, _) = drive(&[msg(0, "error: boom")], |_| false);
    assert_eq!(sink.captured(Stream::Err), "error: boom\n");
    // And nothing reached stdout, which is the half of the stream split
    // that the old `Redirection::Merge` collapsed.
    assert_eq!(sink.captured(Stream::Out), "");
  }

  #[test]
  fn nix_colour_does_not_reach_the_operator_through_a_consumer() {
    // The regression this pins is one a terminal hides: nix paints `msg`
    // on a structured stream whether or not anything is a tty and whether
    // or not NO_COLOR is set, so forwarding the bytes would put escapes
    // into `xi build 2>log` where the old human format put none.
    let painted = "\u{1b}[31;1merror:\u{1b}[0m boom";
    let (sink, session) = drive(&[msg(0, painted)], |_| false);

    assert_eq!(sink.captured(Stream::Err), "error: boom\n");

    // And the escapes are not lost, only not printed. A renderer reached
    // through the composition root can still ink this from the model,
    // which is the whole reason the model is returned.
    assert_eq!(
      session.messages().first().map(|m| m.rendered.as_str()),
      Some(painted),
      "the session keeps what nix wrote"
    );
  }

  #[test]
  fn a_quiet_message_is_modelled_but_not_shown() {
    // Verbosity::Debug is 6 on the wire.
    let (sink, session) = drive(&[msg(6, "chatter")], |_| false);
    assert_eq!(sink.captured(Stream::Err), "");
    assert_eq!(session.messages().len(), 1, "it is still a fact");
  }

  #[test]
  fn a_suppressed_message_is_modelled_but_not_shown() {
    let noise = "warning: The check omitted these incompatible systems: x";
    let lines = [msg(1, noise), msg(1, "warning: something real")];
    let (sink, session) = drive(&lines, |text| {
      text.starts_with("warning: The check omitted")
    });

    assert_eq!(sink.captured(Stream::Err), "warning: something real\n");
    assert_eq!(
      session.messages().len(),
      2,
      "the predicate suppresses a row, never a fact"
    );
  }

  #[test]
  fn a_predicate_matches_what_the_message_says_not_how_it_looks() {
    // The regression this pins: `xi check`'s noise filter is
    // `starts_with("warning: The check omitted")`, and on a structured
    // stream nix paints `warning:` regardless of any terminal. A predicate
    // handed the painted bytes never fires again, and nothing goes red -
    // the suite would pass while `xi check` quietly regained two lines.
    let painted =
      "\u{1b}[35;1mwarning:\u{1b}[0m The check omitted these systems: x";
    let plain_seen = std::cell::RefCell::new(String::new());
    let (sink, _) = drive(&[msg(1, painted)], |text| {
      plain_seen.borrow_mut().push_str(text);
      text.starts_with("warning: The check omitted")
    });

    assert_eq!(
      sink.captured(Stream::Err),
      "",
      "the real filter matched, so the painted warning was suppressed"
    );
    assert_eq!(
      plain_seen.into_inner(),
      "warning: The check omitted these systems: x",
      "the predicate is shown the interpreted text, escapes resolved"
    );
  }

  #[test]
  fn an_unsuppressed_message_is_shown_with_its_text_intact() {
    // The other half: only the ink goes. Every character nix chose to say
    // is still said, in nix's order, on one line per block.
    let painted = "\u{1b}[35;1mwarning:\u{1b}[0m something real";
    let (sink, _) = drive(&[msg(1, painted)], |text| {
      text.starts_with("warning: The check omitted")
    });
    assert_eq!(sink.captured(Stream::Err), "warning: something real\n");
  }

  #[test]
  fn a_predicate_cannot_suppress_an_error() {
    // The predicate suppresses everything it is shown, and it is not
    // shown the error. A filter that could hide a failure would undo the
    // reason this module exists: SC-ODS-002 is "no failure prints its
    // error text more than once", not "fewer times than once".
    let lines = [
      msg(0, "error: build failed"),
      msg(1, "warning: something minor"),
    ];
    let (sink, _) = drive(&lines, |_| true);

    assert_eq!(
      sink.captured(Stream::Err),
      "error: build failed\n",
      "the error survived a predicate that suppresses everything, and the \
       warning did not"
    );
  }

  #[test]
  fn a_foreign_line_is_passed_through() {
    let (sink, _) = drive(&["not from nix".to_owned()], |_| false);
    assert_eq!(sink.captured(Stream::Err), "not from nix\n");
  }

  #[test]
  fn an_unreadable_line_keeps_its_prefix_and_is_never_swallowed() {
    // A prefixed line that does not decode. The operator sees exactly what
    // nix wrote, prefix included, rather than a gap.
    let broken = format!("{PREFIX}{{not json");
    let (sink, session) = drive(core::slice::from_ref(&broken), |_| false);
    assert_eq!(sink.captured(Stream::Err), format!("{broken}\n"));
    assert_eq!(session.unreadable().len(), 1, "and the gap stays countable");
  }

  #[test]
  fn an_activity_is_folded_and_draws_nothing() {
    // The half this bead does not ship: the facts are in the session, and
    // the surface that draws them is `xi-live`, which only the composition
    // root may name. If this ever starts writing, something has grown a
    // renderer inside a consumer.
    let start = format!(
      r#"{PREFIX}{{"action":"start","id":7,"level":0,"parent":0,"text":"","type":105,"fields":["/nix/store/x.drv","",1,1]}}"#
    );
    let (sink, session) = drive(&[start], |_| false);
    assert_eq!(sink.captured(Stream::Err), "");
    assert_eq!(sink.captured(Stream::Out), "");
    assert_eq!(session.graph().len(), 1, "the activity is modelled");
  }

  /// A shell that writes `script` and exits `code`, as `run_live` would
  /// be handed a nix invocation.
  fn fake_nix(script: &str, code: i32) -> Exec {
    Exec::cmd("sh")
      .arg("-c")
      .arg(format!("{script}\nexit {code}"))
  }

  #[test]
  fn run_live_reads_the_stream_and_appends_the_readable_log_flags() {
    // End to end through `run_live`, not through `drain_filtered`: the
    // parts only this path owns are the two flags, the stdout/stderr split
    // and the exit status, and none of them is visible to a `Cursor`.
    // `None` is the append-only arm - the arm the deleted `run` was a
    // separate function for, so this is still the same code under test.
    //
    // `--log-format internal-json` is appended AFTER the script, so `sh`
    // takes the two words as positional parameters. Echoing them back is
    // how the appending is observed from inside the process that received
    // it, rather than asserted against the constant that produced it.
    let sink = Sink::capture();
    let session = run_live(
      fake_nix(
        r#"printf 'flags: %s %s\n' "$0" "$1" >&2
printf '@nix {"action":"msg","level":0,"msg":"error: from the child"}\n' >&2
printf 'the answer\n'"#,
        0,
      ),
      &sink,
      None,
    )
    .expect("the child exited zero");

    let err = sink.captured(Stream::Err);
    assert!(
      err.contains("flags: --log-format internal-json"),
      "the readable-log flags did not reach the child: {err:?}"
    );
    assert!(err.contains("error: from the child"), "{err:?}");
    assert_eq!(session.messages().len(), 1);

    // The child's stdout was inherited, so it went to the real process
    // stream and never near the sink. That is the half of the split that
    // the old `Redirection::Merge` collapsed: a caller reading nix's
    // answer still gets it, and the log is not mixed into it.
    assert_eq!(sink.captured(Stream::Out), "");
  }

  #[test]
  fn run_live_fails_on_a_non_zero_exit_and_still_shows_what_was_said() {
    let sink = Sink::capture();
    let outcome = run_live(
      fake_nix(
        r#"printf '@nix {"action":"msg","level":0,"msg":"error: boom"}\n' >&2"#,
        1,
      ),
      &sink,
      None,
    );

    assert!(outcome.is_err(), "a non-zero exit is an error");
    // And the output written before the failure is not lost to it, which
    // is the whole point of streaming rather than buffering until exit.
    assert_eq!(sink.captured(Stream::Err), "error: boom\n");
  }

  #[test]
  fn the_readable_log_flags_do_not_ask_for_more_lines_than_stock_nix() {
    // SC-ODS-001 is a line budget, and `--verbose` spends it before the
    // measurement starts. Pinned as a constant rather than left to a
    // reviewer noticing its absence, because adding it back is a one-word
    // edit that looks like an improvement.
    assert_eq!(READABLE_LOG, ["--log-format", "internal-json"]);
    assert!(!READABLE_LOG.contains(&"--verbose"));
  }

  /// A monitor that records the outcome it was told and draws nothing.
  #[derive(Default)]
  struct Watched {
    lines:  usize,
    closed: Option<bool>,
  }

  impl Monitor for Watched {
    fn line(&mut self, _text: &str) {
      self.lines += 1;
    }

    fn graph(&mut self, _graph: DependencyGraph) {}

    fn finish(&mut self, failed: bool) {
      self.closed = Some(failed);
    }
  }

  #[test]
  fn a_live_run_is_finished_with_the_exit_it_had() {
    // Both outcomes, asserted against each other: a `finish` hardcoded
    // either way would pass one of these alone, and which one it is
    // decides whether the crash frame survives into scrollback.
    //
    // This is the coverage the region threading never had. The scenario
    // it still cannot reach is a `wait` that itself fails - see `drive`
    // for why that is the path that can really leave rows behind, and
    // `fake_nix` spawns a real child whose `wait` succeeds.
    let mut failed = Watched::default();
    let outcome = run_live(
      fake_nix(
        r#"printf '@nix {"action":"msg","level":0,"msg":"error: boom"}\n' >&2"#,
        1,
      ),
      &Sink::capture(),
      Some(&mut failed),
    );

    assert!(outcome.is_err(), "a non-zero exit is an error");
    assert_eq!(
      failed.closed,
      Some(true),
      "a failed run must finish the region as a failure, or the last frame is \
       erased instead of frozen"
    );
    assert_eq!(
      failed.lines, 1,
      "the control: the message reached the region, so `closed` is not \
       `Some(true)` on a region nothing was ever drawn into"
    );

    let mut passed = Watched::default();
    run_live(fake_nix("", 0), &Sink::capture(), Some(&mut passed))
      .expect("the child exited zero");

    assert_eq!(
      passed.closed,
      Some(false),
      "a successful run must finish the region as a success, or every build \
       leaves a stale frame above its summary"
    );
  }
}
