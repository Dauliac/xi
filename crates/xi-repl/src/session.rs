//! Daemon lifecycle (task 4.3) and the Phase 0 read-eval-print loop
//! (task 4.4).
//!
//! Round-trip latency for a warm `ExprEval` call against a nixpkgs-sized
//! flake is not yet measured  -  see `tests/LATENCY_NOTES.md` (task 4.5) for
//! the methodology and why the number is still pending.

use std::path::{Path, PathBuf};

use color_eyre::Result;
use reedline::{
  DefaultPrompt,
  DefaultPromptSegment,
  DescriptionMode,
  EditCommand,
  Emacs,
  FileBackedHistory,
  HISTORY_SIZE,
  IdeMenu,
  KeyCode,
  KeyModifiers,
  MenuBuilder,
  Reedline,
  ReedlineEvent,
  ReedlineMenu,
  Signal,
};
use xi_core::sink::{Sink, Stream};
use xi_develop::{
  daemon::{
    client_v3::{self, QueryOutcome},
    lifecycle,
    protocol_v3::{Availability, ExprEvalResult, QueryReply},
  },
  dirs,
};

use crate::{
  completion::AttrCompleter,
  doc,
  error::ReplError,
  highlight::NixHighlighter,
  raw,
  render,
  suggest,
  theme::{Palette, Role},
};

/// Name the completion menu is registered under, shared between
/// [`build_line_editor`]'s `with_menu` call and its keybindings.
const COMPLETION_MENU_NAME: &str = "xi_completion_menu";

/// Resolve the daemon socket for `flake_root`.
///
/// `no_daemon: false` (the default) reuses `xi-develop`'s own "connect, else
/// spawn and wait for the socket" lifecycle ([`lifecycle::ensure`])  -  the
/// same path `xi develop`'s shell entry uses, just scoped to this one `xi
/// repl` invocation rather than a long-lived shell session.
///
/// `no_daemon: true` never spawns. It only computes the socket path a
/// daemon for this flake *would* use (the exact derivation `xi-develop`'s
/// daemon lifecycle itself uses: [`dirs::flake_id`] +
/// [`dirs::daemon_socket_path`]), in case one happens to already be
/// reachable from an unrelated session (e.g. you are inside an `xi develop`
/// shell already). Liveness is checked lazily, per evaluation
/// (see [`eval`])  -  the prompt still opens immediately either way, there is
/// nothing to block on until the first expression is typed.
///
/// # Errors
///
/// Returns an error if `flake_root` cannot be used to spawn a daemon (only
/// reachable when `no_daemon` is false).
pub fn resolve_socket(flake_root: &Path, no_daemon: bool) -> Result<PathBuf> {
  if no_daemon {
    let fid = dirs::flake_id(flake_root);
    return Ok(dirs::daemon_socket_path(&fid));
  }
  lifecycle::ensure(flake_root)
}

/// Per-flake-root history file path (task 7.2).
///
/// Mirrors the same derivation `xi-develop`'s own daemon lifecycle already
/// uses to scope its per-flake state - [`dirs::flake_id`] hashing the
/// canonical flake path, then a directory under
/// [`dirs::xi_state_root`] keyed by that id, the same
/// `$XDG_STATE_HOME/xi/<component>/<flake_id>/` shape [`dirs::state_dir`]
/// uses for `develop`'s own state. This crate's history has nothing to do
/// with `xi-develop`'s daemon state, so it gets its own `repl` component
/// rather than reusing `dirs::state_dir` (which is hard-coded to
/// `develop`) - but the same flake, opened twice from different paths (or
/// two different flakes), still never share a history file.
#[must_use]
pub fn history_path(flake_root: &Path) -> PathBuf {
  let fid = dirs::flake_id(flake_root);
  dirs::xi_state_root().join("repl").join(fid).join("history")
}

/// Send one expression to the daemon's `ExprEval` query and decode its
/// typed, classified reply.
///
/// # Errors
///
/// Returns [`ReplError::DaemonUnreachable`] when the socket cannot be
/// connected to at all, and [`ReplError::UnexpectedReply`] when the daemon
/// answers with any shape an `ExprEval` query must never produce (a v2-only
/// daemon, or a `Pending`/`Missing`/`Degraded` availability  -  queries
/// answer synchronously by contract, see
/// `protocol_v3::query::Query::ExprEval`'s doc comment).
pub fn eval(
  socket_path: &Path,
  flake_root: &Path,
  expr: &str,
) -> Result<ExprEvalResult> {
  let outcome =
    client_v3::expr_eval(socket_path, expr, false).map_err(|e| {
      ReplError::DaemonUnreachable {
        socket: socket_path.to_path_buf(),
        flake:  flake_root.to_path_buf(),
        cause:  e.to_string(),
      }
    })?;

  match outcome {
    QueryOutcome::V3(QueryReply::ExprEval(availability)) => {
      match availability {
        Availability::Ready { value } => Ok(value),
        Availability::Pending { job_id } => {
          Err(
            ReplError::UnexpectedReply {
              detail: format!(
                "replied Pending (job {job_id})  -  queries must answer \
                 synchronously"
              ),
            }
            .into(),
          )
        },
        Availability::Missing => {
          Err(
            ReplError::UnexpectedReply {
              detail: "replied Missing".to_owned(),
            }
            .into(),
          )
        },
        Availability::Degraded { reason } => {
          Err(
            ReplError::UnexpectedReply {
              detail: format!("daemon degraded: {reason}"),
            }
            .into(),
          )
        },
      }
    },
    QueryOutcome::V3(other) => {
      Err(
        ReplError::UnexpectedReply {
          detail: format!("{other:?}"),
        }
        .into(),
      )
    },
    QueryOutcome::V2(_) => {
      Err(
        ReplError::UnexpectedReply {
          detail: "daemon speaks v2 only  -  it has no ExprEval query"
            .to_owned(),
        }
        .into(),
      )
    },
  }
}

/// Build the `reedline` editor for `socket_path`/`flake_root`: Phase 0's
/// plain line editing, Phase 1's `.`/Tab-triggered completion
/// ([`AttrCompleter`]) with an `IdeMenu` preview pane, Phase 2's
/// `rnix-parser`-based syntax highlighting ([`NixHighlighter`]), and
/// Phase 3's per-flake-root history ([`history_path`]).
///
/// Pressing `.` both inserts the character and opens the completion menu
/// (task 5.1's "on `.` or Tab"); `Tab` opens it (or advances the selection
/// if it is already open) without inserting anything, matching `reedline`'s
/// own example keybindings for a completion menu.
///
/// # Errors
///
/// Returns an error if the history file's directory cannot be created or
/// the existing history file cannot be read.
fn build_line_editor(
  socket_path: &Path,
  flake_root: &Path,
  palette: Palette,
) -> Result<Reedline> {
  let completer = Box::new(AttrCompleter::new(socket_path.to_path_buf()));

  let completion_menu = Box::new(
    IdeMenu::default()
      .with_name(COMPLETION_MENU_NAME)
      .with_description_mode(DescriptionMode::PreferRight),
  );

  let mut keybindings = reedline::default_emacs_keybindings();
  keybindings.add_binding(
    KeyModifiers::NONE,
    KeyCode::Tab,
    ReedlineEvent::UntilFound(vec![
      ReedlineEvent::Menu(COMPLETION_MENU_NAME.to_owned()),
      ReedlineEvent::MenuNext,
    ]),
  );
  keybindings.add_binding(
    KeyModifiers::NONE,
    KeyCode::Char('.'),
    ReedlineEvent::Multiple(vec![
      ReedlineEvent::Edit(vec![EditCommand::InsertChar('.')]),
      ReedlineEvent::Menu(COMPLETION_MENU_NAME.to_owned()),
    ]),
  );
  let edit_mode = Box::new(Emacs::new(keybindings));

  // `FileBackedHistory::with_file` creates the file's parent directories
  // itself (see its doc comment in `reedline`), so there is nothing to
  // `create_dir_all` here beyond what it already does.
  let history = Box::new(FileBackedHistory::with_file(
    HISTORY_SIZE,
    history_path(flake_root),
  )?);

  Ok(
    Reedline::create()
      .with_completer(completer)
      .with_menu(ReedlineMenu::EngineCompleter(completion_menu))
      .with_edit_mode(edit_mode)
      .with_highlighter(Box::new(NixHighlighter::new(palette)))
      .with_history(history)
      // Without this, a pasted multi-line blob arrives as the same raw
      // keystroke stream as typing it character by character - each
      // embedded newline hits reedline's own Enter handling immediately,
      // submitting (and evaluating) whatever was pasted before it, with
      // no guarantee the rest of the paste is still there to read by the
      // time the next `read_line` call starts polling. `reedline`'s own
      // docs name this exact failure mode and recommend this exact fix:
      // with it enabled, the whole paste lands as one
      // `EditCommand::InsertString` instead, letting the loop see it
      // intact (see `run_loop`'s doc comment for what it does with a
      // multi-line submission once it has one). No `Event::Paste` path
      // exists on Windows (stock crossterm reads console input without
      // an ANSI parser there), hence the `cfg!`.
      .use_bracketed_paste(cfg!(not(target_os = "windows"))),
  )
}

/// Build the right-hand prompt segment identifying which flake this
/// session is open against - just the directory's own name (e.g.
/// `xi(impl-xi-repl)`), folded into the left prompt rather than a right
/// one: a right-side segment sits at a column that moves with the
/// terminal's width, which turned out to be exactly the kind of thing
/// that makes `reedline`'s own layout math (wrapping, the multiline `:::`
/// indicator, the completion menu's positioning) awkward to reason about
/// in practice. The left prompt has no such issue - it is always exactly
/// where the line starts.
///
/// Shown only when `flake_root` actually has a `flake.nix` at all (a bare
/// "no flake detected" session, e.g. against a throwaway fixture
/// directory, just gets the plain `"xi"` it always had).
///
/// This is deliberately minimal: a quick "which of several open sessions/
/// worktrees is this one" glance, not a dashboard. `flake_root`'s own
/// basename is always available with no extra eval round-trip, unlike
/// e.g. the flake's own `description` (would need an `ExprEval` call) or
/// git-dirty status (would need a `git` invocation) - either could be a
/// reasonable follow-up if a session identifier alone isn't enough.
fn flake_left_prompt_segment(flake_root: &Path) -> DefaultPromptSegment {
  if !flake_root.join("flake.nix").is_file() {
    return DefaultPromptSegment::Basic("xi".to_owned());
  }
  let name = flake_root.file_name().map_or_else(
    || flake_root.display().to_string(),
    |n| n.to_string_lossy().into_owned(),
  );
  DefaultPromptSegment::Basic(format!("xi({name})"))
}

/// Run the reedline read-eval-print loop against `socket_path`.
///
/// Usually one expression per line. A submission can still legitimately
/// span multiple lines two different ways, and they need opposite
/// handling:
///
/// - The user typed an intentionally multi-line expression (e.g. a big
///   attrset), relying on `reedline`'s own multiline handling (quote/paren
///   balancing) to keep inserting newlines instead of submitting until the
///   brackets/quotes close. By the time `Signal::Success` fires for that, the
///   whole buffer is one syntactically complete expression, and at least one of
///   its *lines* is not (that is exactly why reedline kept waiting rather than
///   submitting earlier) - evaluate the buffer whole.
/// - The user pasted several already-complete, independent one-liners at once
///   (what motivated enabling `use_bracketed_paste` on the editor above) -
///   evaluate each one separately.
///
/// Both land in [`Signal::Success`] as the same plain `String` - nothing
/// tags *why* it has embedded newlines, and asking the *daemon* whether
/// the whole buffer parses is not a reliable way to tell them apart
/// either: Nix's grammar allows bare juxtaposition as function
/// application, so independent one-liners pasted back to back (e.g.
/// `"hello"` then `1 + 1`) often parse as one one nonsensical application
/// expression (`"hello" (1 + 1)`, a *runtime* type error, not a syntax
/// error) rather than failing to parse at all - confirmed by hitting
/// exactly this case live. What's reliable instead: parsing each
/// non-empty line *on its own*, locally, with `rnix_parser` (already a
/// dependency, used for syntax highlighting) and zero daemon round-trips.
/// A deliberately-continued expression is guaranteed to have at least one
/// line that fails to parse by itself (e.g. `"{ a = 1;"`, the unclosed
/// brace that made reedline keep waiting); N independent pasted
/// expressions are not. So: if every non-empty line parses cleanly on
/// its own, evaluate them as N separate expressions; otherwise, evaluate
/// the whole buffer as the one expression it was always going to be.
///
/// # Errors
///
/// Returns an error only if the terminal itself cannot be read from (raw
/// mode setup failure, etc)  -  a failed evaluation is printed in red and the
/// loop continues.
pub fn run_loop(
  socket_path: &Path,
  flake_root: &Path,
  palette: Palette,
  sink: &Sink,
) -> Result<()> {
  let mut line_editor = build_line_editor(socket_path, flake_root, palette)?;
  let prompt = DefaultPrompt::new(
    flake_left_prompt_segment(flake_root),
    DefaultPromptSegment::Empty,
  );

  loop {
    match line_editor.read_line(&prompt) {
      Ok(Signal::Success(line)) => {
        let input = line.trim();
        if input.is_empty() {
          continue;
        }

        if let Some(rest) = strip_meta_command(input, ":doc") {
          handle_doc(socket_path, flake_root, palette, sink, rest);
          continue;
        }

        if let Some(rest) = strip_meta_command(input, ":raw") {
          handle_raw(flake_root, palette, sink, rest);
          continue;
        }

        if input.contains('\n') && looks_like_independent_lines(input) {
          for sub in input.lines().map(str::trim).filter(|s| !s.is_empty()) {
            report_eval_outcome(
              socket_path,
              palette,
              sink,
              sub,
              eval(socket_path, flake_root, sub),
            );
          }
        } else {
          report_eval_outcome(
            socket_path,
            palette,
            sink,
            input,
            eval(socket_path, flake_root, input),
          );
        }
      },
      Ok(Signal::CtrlC | Signal::CtrlD) => break,
      // `Signal` is `#[non_exhaustive]` (its `CustomPayload` variant is
      // only ever produced by a `ReedlineEvent::ExecuteHostCommand` keybind
      // we never register)  -  Phase 0 has no custom keybinds, so treat
      // anything else as a no-op rather than matching it by name.
      Ok(_) => {},
      Err(err) => {
        sink.line(Stream::Err, format_args!("xi repl: input error: {err}"));
        break;
      },
    }
  }

  Ok(())
}

/// Whether every non-empty line of `input` (known to contain at least one
/// `\n`) parses cleanly on its own, with no daemon round-trip - see
/// [`run_loop`]'s doc comment for why this, not "does the whole buffer
/// evaluate without error", is the reliable way to tell "N pasted
/// one-liners" apart from "one deliberately-continued expression".
fn looks_like_independent_lines(input: &str) -> bool {
  input
    .lines()
    .map(str::trim)
    .filter(|line| !line.is_empty())
    .all(|line| rnix_parser::Root::parse(line).errors().is_empty())
}

/// Print one [`eval`] outcome the same way every call site in
/// [`run_loop`] needs to - the single-expression case, the "whole
/// multi-line buffer parsed fine as one expression" case, and each
/// per-line retry after a multi-line buffer turned out not to be that.
fn report_eval_outcome(
  socket_path: &Path,
  palette: Palette,
  sink: &Sink,
  input: &str,
  outcome: Result<ExprEvalResult>,
) {
  match outcome {
    // A genuine evaluation failure (syntax error, undefined name,
    // missing attribute, ...) is ordinary REPL operation, not a reason
    // to drop the user into a whole different program - no other REPL
    // (python, node, a real `nix repl` itself) does that for a typo or
    // an expression typed before you finished it. Print it in xi's own
    // prompt and keep going; `:raw` stays available as an explicit
    // escape hatch for when the user actually wants a real `nix repl`
    // session, never automatic.
    Ok(ExprEvalResult::Error { message }) => {
      sink.line(Stream::Err, palette.inked(Role::Error, &message));
      if let Some(hint) = suggest::did_you_mean(socket_path, input, &message) {
        sink.line(Stream::Err, palette.inked(Role::Warning, &hint));
      }
    },
    Ok(result) => {
      sink.line(Stream::Out, render::render(palette, &result));
    },
    Err(err) => {
      sink.line(Stream::Err, palette.inked(Role::Error, &err.to_string()));
    },
  }
}

/// Strip a `:name` meta-command prefix from `input`, requiring that the
/// prefix either consume the whole input or be followed by whitespace -
/// `:doc` must not also match a hypothetical future `:docfoo` command.
/// Returns the trimmed remainder (empty when the input was exactly
/// `:name`).
fn strip_meta_command<'a>(input: &'a str, name: &str) -> Option<&'a str> {
  let rest = input.strip_prefix(name)?;
  if rest.is_empty() || rest.starts_with(char::is_whitespace) {
    Some(rest.trim())
  } else {
    None
  }
}

/// Dispatch the `:doc` meta-command (task 7.1). `expr` is already trimmed
/// of the `:doc` prefix; an empty `expr` ("the user typed `:doc` alone") is
/// a usage error, not a doc-scope one, so it gets its own message rather
/// than [`doc::run`]'s "not a package" wording.
fn handle_doc(
  socket_path: &Path,
  flake_root: &Path,
  palette: Palette,
  sink: &Sink,
  expr: &str,
) {
  if expr.is_empty() {
    sink.line(
      Stream::Err,
      palette.inked(
        Role::Warning,
        ":doc needs an expression, e.g. `:doc pkgs.hello`",
      ),
    );
    return;
  }
  doc::run(socket_path, flake_root, palette, sink, expr);
}

/// Dispatch the `:raw` meta-command (task 7.3). `rest` is already trimmed
/// of the `:raw` prefix; an empty `rest` means "just open a real
/// `nix repl`", a non-empty one is echoed as the expression to retype once
/// inside it (see [`raw`]'s doc comment for why it can't be ghost-typed).
fn handle_raw(flake_root: &Path, palette: Palette, sink: &Sink, rest: &str) {
  let trigger = if rest.is_empty() { None } else { Some(rest) };
  if let Err(err) = raw::enter(flake_root, palette, sink, trigger) {
    sink.line(
      Stream::Err,
      palette.inked(Role::Error, &format!("xi repl: nix repl failed: {err}")),
    );
  }
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use reedline::Prompt as _;

  use super::*;
  use crate::theme::ThemeName;

  /// Every write below goes through a capturing sink: no terminal, no
  /// process stream, no environment variable, and two tests running at
  /// once cannot see each other's bytes.
  fn capture() -> (Sink, Palette) {
    (Sink::capture(), Palette::of(ThemeName::Default))
  }

  #[test]
  fn an_answer_goes_to_stdout_and_nothing_else_does() {
    let (sink, palette) = capture();
    report_eval_outcome(
      Path::new("/nonexistent/socket"),
      palette,
      &sink,
      "1 + 1",
      Ok(ExprEvalResult::Scalar(serde_json::json!(2))),
    );
    assert_eq!(
      sink.captured(Stream::Out),
      format!("{}\n", palette.inked(Role::Text, "2")),
      "a result is the answer the invocation was asked for"
    );
    assert_eq!(
      sink.captured(Stream::Err),
      "",
      "and nothing about the run is written beside it"
    );
  }

  #[test]
  fn an_evaluation_error_goes_to_stderr_and_leaves_stdout_empty() {
    // The split this port had to preserve exactly: something downstream
    // of `xi repl` reads stdout as the answer, so a failed evaluation
    // must not land in it. `infinite recursion` is deliberately a shape
    // `suggest::did_you_mean` declines, so no daemon is reached for.
    let (sink, palette) = capture();
    report_eval_outcome(
      Path::new("/nonexistent/socket"),
      palette,
      &sink,
      "let x = x; in x",
      Ok(ExprEvalResult::Error {
        message: "infinite recursion encountered".to_owned(),
      }),
    );
    assert_eq!(sink.captured(Stream::Out), "");
    assert_eq!(
      sink.captured(Stream::Err),
      format!(
        "{}\n",
        palette.inked(Role::Error, "infinite recursion encountered")
      )
    );
  }

  #[test]
  fn a_transport_failure_goes_to_stderr_as_an_error() {
    let (sink, palette) = capture();
    report_eval_outcome(
      Path::new("/nonexistent/socket"),
      palette,
      &sink,
      "pkgs.hello",
      Err(
        ReplError::UnexpectedReply {
          detail: "replied Missing".to_owned(),
        }
        .into(),
      ),
    );
    assert_eq!(sink.captured(Stream::Out), "");
    assert!(sink.captured(Stream::Err).contains("replied Missing"));
  }

  #[test]
  fn a_usage_complaint_is_a_warning_on_stderr() {
    // `:doc` with no expression never reaches the daemon, so this is the
    // one dispatch path that can be driven with no fixture at all.
    let (sink, palette) = capture();
    handle_doc(
      Path::new("/nonexistent/socket"),
      Path::new("/nonexistent/flake"),
      palette,
      &sink,
      "",
    );
    assert_eq!(sink.captured(Stream::Out), "");
    assert!(
      sink
        .captured(Stream::Err)
        .contains(":doc needs an expression")
    );
    assert_eq!(
      sink.captured(Stream::Err),
      format!(
        "{}\n",
        palette.inked(
          Role::Warning,
          ":doc needs an expression, e.g. `:doc pkgs.hello`"
        )
      ),
      "a usage complaint is something to look at, not a failed outcome"
    );
  }

  #[test]
  fn two_sinks_do_not_see_one_another() {
    // The property a `println!` could not have had and the reason the
    // writes moved: the buffer lives in the value the test owns.
    let (first, palette) = capture();
    let (second, _) = capture();
    report_eval_outcome(
      Path::new("/nonexistent/socket"),
      palette,
      &first,
      "1",
      Ok(ExprEvalResult::Scalar(serde_json::json!(1))),
    );
    assert!(!first.captured(Stream::Out).is_empty());
    assert_eq!(second.captured(Stream::Out), "");
  }

  #[test]
  fn independent_one_liners_each_parse_cleanly_alone() {
    // The exact case that broke the first ("try whole, retry on syntax
    // error") version of this heuristic: Nix's grammar reads consecutive
    // juxtaposed expressions as function application, so
    // `"hello"\n1 + 1` parses as one (nonsensical, but syntactically
    // valid) application and never raises a syntax error at all - a
    // *runtime* "not a function" failure instead. Checking each line in
    // isolation sidesteps that trap entirely.
    assert!(looks_like_independent_lines("\"hello\"\n1 + 1\ntrue\nnull"));
  }

  #[test]
  fn a_deliberately_continued_expression_is_not_independent_lines() {
    // Exactly what reedline's own multiline continuation produces for a
    // manually-typed attrset spanning several lines: the first line on
    // its own has an unclosed brace, which is why reedline kept waiting
    // for more input instead of submitting after it.
    assert!(!looks_like_independent_lines("{ a = 1;\n  b = 2;\n}"));
  }

  #[test]
  fn a_single_line_with_no_newline_is_not_asked_about() {
    // `run_loop` only calls this when `input.contains('\n')`; documented
    // here so the one-line case is not silently assumed to pass if that
    // guard is ever removed.
    assert!(looks_like_independent_lines("1 + 1"));
  }

  #[test]
  fn strip_meta_command_matches_exact_name() {
    assert_eq!(strip_meta_command(":doc", ":doc"), Some(""));
  }

  #[test]
  fn strip_meta_command_matches_name_plus_argument() {
    assert_eq!(
      strip_meta_command(":doc pkgs.hello", ":doc"),
      Some("pkgs.hello")
    );
  }

  #[test]
  fn strip_meta_command_rejects_a_longer_command_with_the_same_prefix() {
    // `:docfoo` must not be treated as `:doc` with a glued-on argument.
    assert_eq!(strip_meta_command(":docfoo", ":doc"), None);
  }

  #[test]
  fn strip_meta_command_rejects_an_unrelated_command() {
    assert_eq!(strip_meta_command(":raw", ":doc"), None);
  }

  #[test]
  fn history_path_is_scoped_per_flake_root() {
    let a = history_path(Path::new("/tmp/flake-a"));
    let b = history_path(Path::new("/tmp/flake-b"));
    assert_ne!(a, b, "different flake roots must not share a history file");
    assert_eq!(
      history_path(Path::new("/tmp/flake-a")),
      a,
      "the same flake root must always resolve to the same history file"
    );
  }

  #[test]
  fn history_path_lives_under_its_own_repl_component() {
    let path = history_path(Path::new("/tmp/flake-a"));
    // Distinct from `dirs::state_dir`'s `develop` component - this history
    // has nothing to do with the daemon's own state.
    assert!(path.components().any(|c| c.as_os_str() == "repl"));
    assert!(!path.components().any(|c| c.as_os_str() == "develop"));
    assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("history"));
  }

  #[test]
  fn flake_prompt_segment_is_just_xi_without_a_flake_nix() {
    let tmp = tempfile::tempdir().expect("mktemp");
    let segment = flake_left_prompt_segment(tmp.path());
    let prompt = DefaultPrompt::new(segment, DefaultPromptSegment::Empty);
    assert_eq!(prompt.render_prompt_left(), "xi");
  }

  #[test]
  fn flake_prompt_segment_names_the_flake_root_when_flake_nix_exists() {
    let tmp = tempfile::tempdir().expect("mktemp");
    let flake_root = tmp.path().join("my-flake");
    std::fs::create_dir(&flake_root).expect("mkdir");
    std::fs::write(flake_root.join("flake.nix"), "{ }").expect("write");

    let segment = flake_left_prompt_segment(&flake_root);
    let prompt = DefaultPrompt::new(segment, DefaultPromptSegment::Empty);
    assert_eq!(prompt.render_prompt_left(), "xi(my-flake)");
  }
}
