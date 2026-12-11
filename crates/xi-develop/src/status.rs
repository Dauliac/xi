//! `xi develop status`, ported across the facade.
//!
//! This module is task 15.6's proof that the boundary in
//! `openspec/changes/xi-output-design-system/specs/xi-output-architecture`
//! is a boundary and not a diagram. It is split in three, and the split
//! is the whole point:
//!
//! | part | knows | reads |
//! | ---- | ----- | ----- |
//! | [`Observed`] and [`observe`] | what happened | the daemon socket, the env, git, the queue |
//! | [`view`] | how the facts compose into a record | nothing at all |
//! | [`report`] | that bytes eventually have to land somewhere | the [`Sink`] its caller handed it |
//!
//! [`view`] is a pure function from a value to a [`View`]. It consults no
//! terminal, no environment variable and no global, which is what lets
//! `tests/bdd_status_view.rs` build a fixture, render it with
//! [`Plain`](xi_view::Plain) and assert on the bytes.
//!
//! # Why every row is present, even when the fact is not
//!
//! `xi-output-state`'s scenario "A missing optional fact is rendered
//! absent" says the row stays and is marked absent, "rather than the row
//! being omitted", because a dropped row and an unsupported one are
//! indistinguishable to a reader who does not know the schema. So
//! [`view`] emits the same seventeen labels every time and fills the ones
//! it has no fact for with [`Value::Absent`], each carrying *why*.
//!
//! # Why there is exactly one `KeyVal`
//!
//! The same spec's "Labels share one column" scenario records the defect
//! this port removes: `xi develop status` aligned five of its six labels
//! and left `last eval:` one column out, because each line was its own
//! `format_args!` with hand-typed padding. A
//! [`KeyVal`](xi_view::KeyVal) computes its column from *its own* rows
//! and offers no settable width, so putting every label in one block is
//! the fix, and splitting them into two blocks is the only way to
//! reintroduce the bug.

use color_eyre::Result;
use xi_core::sink::{Sink, Stream};
use xi_view::{
  Absence,
  Block,
  KeyVal,
  Note,
  Outcome,
  PathRef,
  Remedy,
  Renderer,
  Report,
  Subject,
  SubjectKind,
  Value,
  View,
  ViewName,
};

use crate::{
  daemon::{self, protocol::DaemonState, state_meta},
  dirs,
  flake_detect,
  meta,
  trust,
};

/// Everything one `xi develop status` invocation found out.
///
/// A plain value with no behaviour, so a test can write down a situation
/// that would need a daemon, a git index and a populated cache queue to
/// occur for real.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
  /// The working directory is inside a flake.
  Flake(Box<FlakeFacts>),
  /// It is not.
  NoFlake,
}

/// The facts about the flake the invocation ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlakeFacts {
  /// The flake root, as a path the operator can `cd` to.
  pub root:          String,
  /// Its content-addressed identity.
  pub flake_id:      String,
  /// The immediate parent flake this one sits inside of, when nested:
  /// the parent's root path and its flake id.
  pub nested:        Option<(String, String)>,
  /// Whether this flake is allowed to activate automatically.
  pub trusted:       bool,
  /// Whether this shell is inside a devshell already.
  pub session:       Session,
  /// What the per-flake daemon is doing.
  pub daemon:        Daemon,
  /// The last cached evaluation, when there is one.
  pub last_eval:     Option<Eval>,
  /// How many watched files the git index holds; `None` when the index
  /// could not be read, which is a different answer from zero.
  pub watched:       Option<u64>,
  /// Cache pushes waiting to be flushed.
  pub queued_pushes: u64,
  /// The lines of the daemon's last build failure, when it has one.
  pub last_error:    Vec<String>,
}

/// Whether the calling shell is inside a devshell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
  /// Inside one, of a named kind.
  Active {
    /// How it was entered, spelled the way the operator would say it.
    how: String,
  },
  /// Not inside one.
  Inactive,
}

/// What the per-flake daemon is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Daemon {
  /// Answering on its socket.
  Running(Running),
  /// Not answering, and what happens next.
  Stopped {
    /// What will bring it back, in words.
    next: String,
  },
}

/// A daemon that answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
  /// Its state, spelled for an operator rather than as a variant name.
  pub state:       String,
  /// What that state means for the run.
  pub outcome:     Outcome,
  /// How long it has been up.
  pub uptime_secs: u64,
  /// How many shells are attached.
  pub consumers:   u64,
  /// The devshell target it evaluated.
  pub target:      String,
  /// How many packages that target has.
  pub packages:    u64,
  /// Store paths being pushed to a cache right now.
  pub pushing:     u64,
}

impl Running {
  /// Read a daemon's state through the catalog in
  /// [`state_meta`](crate::daemon::state_meta).
  ///
  /// The catalog already owns the operator-facing word for every
  /// `DaemonState` and the category that decides its severity, and it is
  /// parity-checked against the enum at compile time and at startup. A
  /// second mapping written here would be a second thing to forget when
  /// a variant is added, so this lowercases the catalog's `display`
  /// rather than restating it: `BuildFailed` reaches the screen as
  /// `build failed`, never as `BuildFailed`.
  #[must_use]
  pub fn describe(state: &DaemonState) -> (String, Outcome) {
    let Some(entry) = state_meta::meta_for_state(state) else {
      // Unreachable while `assert_parity` holds, and a status report is
      // not a place to panic: say what is known.
      return ("unrecognised".to_owned(), Outcome::Warn);
    };
    let outcome = match entry.category {
      state_meta::Category::Ok => Outcome::Ok,
      state_meta::Category::Busy | state_meta::Category::Neutral => {
        Outcome::Info
      },
      state_meta::Category::Warn => Outcome::Warn,
      state_meta::Category::Error => Outcome::Fail,
    };
    (entry.display.to_lowercase(), outcome)
  }
}

/// The cached evaluation behind the current environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eval {
  /// How long ago it ran.
  pub age_secs:    u64,
  /// How long it took.
  pub duration_ms: u64,
  /// How many packages it produced.
  pub packages:    u64,
  /// The derivation output, when the meta records one.
  pub store_path:  Option<String>,
  /// The environment file the shell sources, when it exists.
  pub env_file:    Option<String>,
  /// The input hash the eval cache keyed on, when there is one.
  pub input_hash:  Option<String>,
}

/// The reason attached to every row the daemon would have supplied.
const NO_DAEMON: &str = "the daemon is not running";
/// The reason attached to every row a cached evaluation would have
/// supplied.
const NO_EVAL: &str = "no cached evaluation yet";

/// Build the `status.report` view for `observed`.
///
/// Pure: same value in, same bytes out, on any machine, with no terminal
/// attached and no variable set.
#[must_use]
pub fn view(observed: &Observed) -> View {
  View::report(ViewName::StatusReport, match observed {
    Observed::NoFlake => no_flake_report(),
    Observed::Flake(facts) => flake_report(facts),
  })
}

/// The record for a directory that is not in a flake.
///
/// Still a record with a row in it: "not in a flake directory" as bare
/// prose says nothing about what was looked for.
fn no_flake_report() -> Report {
  Report::new()
    .with(Block::KeyVal(KeyVal::new().with(
      "flake",
      Value::Absent(Absence::new(
        "no flake.nix in this directory or any parent",
      )),
    )))
    .noting(Note::new(
      Outcome::Warn,
      "not in a flake directory, so there is no devshell to report on",
    ))
}

/// The record for a flake.
fn flake_report(facts: &FlakeFacts) -> Report {
  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Flake, facts.root.clone()))
    .with(Block::KeyVal(rows(facts)));

  if !facts.last_error.is_empty() {
    // A header before the body, the way the replaced code wrote
    // `Last error:` before its indented lines. Without it a thirty-line
    // nix failure arrives as thirty unrelated findings and a reader
    // cannot tell where one error stops. The lines stay one note each
    // rather than one note with newlines in it, because a note is prose
    // that every renderer is free to wrap, and a build log is not prose.
    report = report
      .noting(Note::new(Outcome::Fail, "the daemon's last build failed:"));
    for line in &facts.last_error {
      report = report.noting(Note::new(Outcome::Fail, line.clone()));
    }
  }
  if !facts.trusted {
    report = report.remedying(Remedy::always(
      "xi develop trust",
      "trust this flake so entering it activates the devshell",
    ));
  }
  if facts.queued_pushes > 0 {
    // The wording is `xi_core::cache::RETRY_REMEDY` and not a literal,
    // because `Remedies::push` keys on the command alone: if a report
    // ever carries this remedy and the one `xi_core::cache` pushes, the
    // loser's sentence is dropped without a word. Byte-identical by
    // construction now rather than by review.
    report = report.remedying(Remedy::always(
      xi_core::cache::RETRY_REMEDY.0,
      xi_core::cache::RETRY_REMEDY.1,
    ));
  }
  report
}

/// The seventeen rows, in a fixed order, in one block.
fn rows(facts: &FlakeFacts) -> KeyVal {
  let (daemon_state, uptime, consumers, target, daemon_packages, pushing) =
    match &facts.daemon {
      Daemon::Running(running) => {
        (
          Value::State {
            outcome: running.outcome,
            text:    running.state.clone(),
          },
          count(running.uptime_secs, "seconds"),
          count(running.consumers, "attached shells"),
          Value::text(running.target.clone()),
          Some(count(running.packages, "packages")),
          count(running.pushing, "paths"),
        )
      },
      Daemon::Stopped { next } => {
        (
          Value::State {
            outcome: Outcome::Info,
            text:    format!("not running; {next}"),
          },
          absent(NO_DAEMON),
          absent(NO_DAEMON),
          absent(NO_DAEMON),
          None,
          absent(NO_DAEMON),
        )
      },
    };

  let eval = facts.last_eval.as_ref();
  KeyVal::new()
    .with("flake id", Value::text(facts.flake_id.clone()))
    .with(
      "nested",
      optional(
        facts.nested.as_ref().map(|(parent, fid)| {
          Value::State {
            outcome: Outcome::Info,
            text:    format!("under {parent} ({fid})"),
          }
        }),
        "this flake sits under no ancestor flake",
      ),
    )
    .with("trust", trust_value(facts.trusted))
    .with("session", session_value(&facts.session))
    .with("daemon", daemon_state)
    .with("uptime", uptime)
    .with("consumers", consumers)
    .with("target", target)
    .with(
      "packages",
      daemon_packages
        .or_else(|| eval.map(|e| count(e.packages, "packages")))
        .unwrap_or_else(|| absent(NO_EVAL)),
    )
    .with("cache push", pushing)
    .with(
      "last eval",
      optional(eval.map(|e| age(e.age_secs)), NO_EVAL),
    )
    .with(
      "eval time",
      optional(eval.map(|e| Value::text(millis(e.duration_ms))), NO_EVAL),
    )
    .with(
      "drv path",
      optional(
        eval
          .and_then(|e| e.store_path.clone())
          .map(|p| Value::Path(PathRef::store(p))),
        NO_EVAL,
      ),
    )
    .with(
      "env file",
      optional(
        eval.and_then(|e| e.env_file.clone()).map(Value::text),
        NO_EVAL,
      ),
    )
    .with(
      "eval cache",
      optional(
        eval
          .and_then(|e| e.input_hash.clone())
          .map(|h| Value::text(format!("{h} (lock mode)"))),
        "this evaluation was not keyed on a lock hash",
      ),
    )
    .with(
      "watched",
      optional(
        // The noun says *which* files, because `7 files` alone is a
        // number a reader cannot interpret - and the unit is a free-form
        // `String`, so carrying it costs nothing. The replaced code said
        // so and the port had quietly dropped it.
        facts
          .watched
          .map(|n| count(n, "files (flake.nix + flake.lock)")),
        "this flake is not a git repository, so nothing is indexed",
      ),
    )
    .with("queue", queue_value(facts.queued_pushes))
}

/// `trusted` as a severity-carrying value.
fn trust_value(trusted: bool) -> Value {
  if trusted {
    Value::State {
      outcome: Outcome::Ok,
      text:    "trusted".to_owned(),
    }
  } else {
    Value::State {
      outcome: Outcome::Warn,
      text:    "untrusted".to_owned(),
    }
  }
}

/// The session as a severity-carrying value.
fn session_value(session: &Session) -> Value {
  match session {
    Session::Active { how } => {
      Value::State {
        outcome: Outcome::Ok,
        text:    format!("active ({how})"),
      }
    },
    Session::Inactive => {
      Value::State {
        outcome: Outcome::Warn,
        text:    "not active".to_owned(),
      }
    },
  }
}

/// An empty queue is a fact; a non-empty one is a warning.
fn queue_value(queued: u64) -> Value {
  if queued == 0 {
    return count(0, "pending pushes");
  }
  Value::State {
    outcome: Outcome::Warn,
    text:    format!(
      "{queued} pending push{}",
      if queued == 1 { "" } else { "es" }
    ),
  }
}

/// A quantity with its noun.
fn count(n: u64, unit: &str) -> Value {
  Value::Count {
    n,
    unit: unit.to_owned(),
  }
}

/// A stated absence.
fn absent(because: &str) -> Value {
  Value::Absent(Absence::new(because))
}

/// `value`, or an absence carrying `because`.
fn optional(value: Option<Value>, because: &str) -> Value {
  value.unwrap_or_else(|| absent(because))
}

/// An age, in the coarsest unit that still says something.
fn age(secs: u64) -> Value {
  if secs < 60 {
    Value::text(format!("{secs}s ago"))
  } else if secs < 3600 {
    Value::text(format!("{}m ago", secs / 60))
  } else {
    Value::text(format!("{}h ago", secs / 3600))
  }
}

/// Milliseconds as the seconds an operator reads.
///
/// Rounded to the nearest tenth, not truncated. Truncating prints a
/// 50 ms evaluation as `0.0s`, which reads as no time at all in exactly
/// the case where the number is interesting - did the cache hit? - and
/// it is a silent change from the `{:.1}` the replaced code used.
fn millis(ms: u64) -> String {
  let tenths = (ms + 50) / 100;
  format!("{}.{}s", tenths / 10, tenths % 10)
}

/// Run `xi develop status`, writing the rendered record to `sink`.
///
/// The thin half of the port. Everything that decides *what to say* is
/// [`observe`] and [`view`]; this function names a stream and nothing
/// else, because the bytes are `renderer`'s.
///
/// `renderer` is the composition root's, and it reaches here the same way
/// the four other rendering sites in this crate get theirs: `DevelopArgs::run`
/// takes a `&dyn Renderer` from `crates/xi/src/interface.rs` and passes it
/// to the arm. The doc here used to say that the `Plain::bare()` on this
/// line would "become that argument" on the day the composition root
/// handed one down. The root had been handing one down since the dispatch
/// arm was wired, so the promise was overdue rather than pending, and
/// until it was kept `xi develop status` was the one surface in a crate
/// that had otherwise finished the port that could not honour a capability
/// the operator's terminal advertised - it rendered a `Note` unstyled
/// while `xi develop list`, two arms away in the same `match`, did not.
///
/// # Errors
///
/// Propagates a failure to read the working directory.
pub fn report(sink: &Sink, renderer: &dyn Renderer) -> Result<()> {
  let observed = observe()?;
  for line in renderer.render_to_string(&view(&observed)).lines() {
    sink.line(Stream::Out, line);
  }
  Ok(())
}

/// Find out what is true right now.
///
/// The impure half, and the only half that touches a socket, an
/// environment variable, a git index or the process-wide cache queue.
///
/// # Errors
///
/// Propagates a failure to read the working directory.
pub fn observe() -> Result<Observed> {
  let cwd = std::env::current_dir()?;
  let Some(root) = flake_detect::find_flake_root(&cwd) else {
    return Ok(Observed::NoFlake);
  };

  let flake_id = dirs::flake_id(&root);
  let state_dir = dirs::state_dir(&flake_id);
  let socket_path = dirs::daemon_socket_path(&flake_id);
  let status = daemon::client::status(&socket_path).ok();

  // Nested: is there an ancestor directory with its own flake.nix that
  // this one sits inside of? (outermost-first; the current flake is
  // always the last entry, so the one before it is the immediate
  // parent.)
  let stack = flake_detect::find_flake_stack(&cwd);
  let nested = (stack.len() > 1).then(|| {
    let parent = &stack[stack.len() - 2];
    (parent.display().to_string(), dirs::flake_id(parent))
  });

  let daemon = status.as_ref().map_or_else(
    || {
      Daemon::Stopped {
        next: if std::env::var_os("__XI_IN_DEVSHELL").is_some() {
          "it will restart on the next prompt".to_owned()
        } else {
          "it will start when you enter the flake directory".to_owned()
        },
      }
    },
    |s| {
      let (state, outcome) = Running::describe(&s.state);
      Daemon::Running(Running {
        state,
        outcome,
        uptime_secs: s.uptime_secs,
        consumers: u64::from(s.consumer_count),
        target: s.current_target.clone(),
        packages: u64::from(s.package_count),
        pushing: s.active_cache_pushes.len() as u64,
      })
    },
  );

  let last_eval = meta::load(&state_dir).ok().map(|m| {
    let env_link =
      dirs::current_link(&state_dir, &format!("env-{}", m.target), "sh");
    let env_exists = env_link.exists() || std::fs::read_link(&env_link).is_ok();
    Eval {
      age_secs:    meta::now_secs().saturating_sub(m.timestamp),
      duration_ms: m.eval_duration_ms,
      packages:    m.packages.len() as u64,
      store_path:  m.store_path,
      env_file:    env_exists.then(|| env_link.display().to_string()),
      input_hash:  m.input_hash,
    }
  });

  Ok(Observed::Flake(Box::new(FlakeFacts {
    root: root.display().to_string(),
    flake_id,
    nested,
    trusted: trust::is_trusted(&root),
    // Are we actually sitting inside an active devshell for *this*
    // flake right now (as opposed to merely having one trusted and a
    // daemon running for it)? Sync sets IN_NIX_SHELL; an async
    // activation sets __XI_IN_DEVSHELL and names its flake root.
    session: if std::env::var("IN_NIX_SHELL").ok().as_deref() == Some("impure")
    {
      Session::Active {
        how: "sync".to_owned(),
      }
    } else if std::env::var_os("__XI_IN_DEVSHELL").is_some()
      && std::env::var("__XI_FLAKE_ROOT")
        .is_ok_and(|f| std::path::Path::new(&f) == root.as_path())
    {
      Session::Active {
        how: "async".to_owned(),
      }
    } else {
      Session::Inactive
    },
    daemon,
    last_eval,
    watched: watched_files(&root),
    queued_pushes: xi_core::cache_queue::pending_count() as u64,
    last_error: status
      .as_ref()
      .filter(|s| matches!(s.state, DaemonState::BuildFailed { .. }))
      .map(|s| last_error_lines(&socket_path, s, &root))
      .unwrap_or_default(),
  })))
}

/// How many `flake.nix` / `flake.lock` files the git index holds.
///
/// `None` when there is no readable index: that is "this is not a git
/// repository", which is a different answer from "zero watched files",
/// and the view says so.
fn watched_files(root: &std::path::Path) -> Option<u64> {
  let repo = git2::Repository::open(root).ok()?;
  let index = repo.index().ok()?;
  Some(
    index
      .iter()
      .filter(|e| {
        let path = String::from_utf8_lossy(&e.path);
        let filename = path.rsplit('/').next().unwrap_or(&path);
        filename == "flake.nix" || filename == "flake.lock"
      })
      .count() as u64,
  )
}

/// The daemon's last build failure, one note per line.
fn last_error_lines(
  socket_path: &std::path::Path,
  status: &daemon::protocol::StatusResponse,
  root: &std::path::Path,
) -> Vec<String> {
  let cwd = root.display().to_string();
  let Ok(prompt) = daemon::client::prompt(
    socket_path,
    0,
    &status.current_target,
    &cwd,
    false,
    None,
  ) else {
    return Vec::new();
  };
  prompt
    .notifications
    .iter()
    .filter(|n| n.kind == daemon::protocol::NotifKind::Error)
    .flat_map(|n| n.message.lines().map(str::to_owned))
    .collect()
}
