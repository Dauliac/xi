pub mod schema;

#[cfg(unix)] use std::os::unix::fs::PermissionsExt;
use std::{
  ffi::{OsStr, OsString},
  io::{self, Read, Write},
  path::PathBuf,
  process::{Command, ExitStatus, Output, Stdio},
  sync::{OnceLock, mpsc},
  thread,
  time::{Duration, Instant},
};

use subprocess::Exec;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
  #[error("io: {0}")]
  Io(#[from] io::Error),
  #[error("command '{command}' failed")]
  CommandFailed { command: String },
  #[error("nix {command} timed out after {} seconds", duration.as_secs())]
  Timeout {
    command:  String,
    duration: Duration,
  },
  /// A pure-eval caller was handed something that could only evaluate
  /// with `--impure`, or that would smuggle extra arguments into the
  /// `nix eval` argv.
  #[error("refusing to pure-eval {what} '{value}': {reason}")]
  ImpureInput {
    /// Which input was rejected: `flake reference` or `attribute path`.
    what:   &'static str,
    /// The offending text, as the caller spelled it.
    value:  String,
    /// Why it cannot be evaluated purely.
    reason: &'static str,
  },
  /// `nix eval` exited non-zero. For a pure-eval probe this is the
  /// ordinary "attribute does not exist" answer, not a malfunction.
  #[error("nix eval '{installable}' failed: {stderr}")]
  EvalFailed {
    /// The `<ref>#<attr>` the eval was asked for.
    installable: String,
    /// Trimmed stderr from nix, or a note that it was empty.
    stderr:      String,
  },
  #[error("nix eval '{installable}' produced non-UTF-8 output")]
  NonUtf8 {
    /// The `<ref>#<attr>` the eval was asked for.
    installable: String,
  },
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandKind {
  Build,
  Config,
  Copy,
  Develop,
  Eval,
  Flake,
  Fmt,
  PathInfo,
  PrintDevEnv,
  Repl,
  Run,
  Shell,
  Store,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandSpec {
  pub name:             &'static str,
  pub print_build_logs: bool,
  pub interactive:      bool,
}

pub const COMMAND_SPECS: &[CommandSpec] = &[
  CommandSpec {
    name:             "build",
    print_build_logs: true,
    interactive:      false,
  },
  CommandSpec {
    name:             "config",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "copy",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "develop",
    print_build_logs: true,
    interactive:      true,
  },
  CommandSpec {
    name:             "eval",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "flake",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "fmt",
    print_build_logs: true,
    interactive:      false,
  },
  CommandSpec {
    name:             "path-info",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "print-dev-env",
    print_build_logs: false,
    interactive:      false,
  },
  CommandSpec {
    name:             "repl",
    print_build_logs: false,
    interactive:      true,
  },
  CommandSpec {
    name:             "run",
    print_build_logs: true,
    interactive:      true,
  },
  CommandSpec {
    name:             "shell",
    print_build_logs: true,
    interactive:      true,
  },
  CommandSpec {
    name:             "store",
    print_build_logs: false,
    interactive:      false,
  },
];

impl CommandKind {
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    self.spec().name
  }

  /// Whether this kind takes flake arguments at all, and so may receive
  /// `--override-input`. Store-level commands operate on store paths, not
  /// flakes, and would reject the flag.
  #[must_use]
  pub const fn accepts_flake_overrides(self) -> bool {
    !matches!(
      self,
      Self::Store | Self::Copy | Self::PathInfo | Self::Config
    )
  }

  #[must_use]
  pub const fn spec(self) -> CommandSpec {
    match self {
      Self::Build => COMMAND_SPECS[0],
      Self::Config => COMMAND_SPECS[1],
      Self::Copy => COMMAND_SPECS[2],
      Self::Develop => COMMAND_SPECS[3],
      Self::Eval => COMMAND_SPECS[4],
      Self::Flake => COMMAND_SPECS[5],
      Self::Fmt => COMMAND_SPECS[6],
      Self::PathInfo => COMMAND_SPECS[7],
      Self::PrintDevEnv => COMMAND_SPECS[8],
      Self::Repl => COMMAND_SPECS[9],
      Self::Run => COMMAND_SPECS[10],
      Self::Shell => COMMAND_SPECS[11],
      Self::Store => COMMAND_SPECS[12],
    }
  }
}

/// Whether a `nix flake <sub>` subcommand exists to write `flake.lock`.
///
/// `--override-input` implies `--no-write-lock-file`, so injecting it into
/// these would make them silently stop doing their job. `CommandKind::Flake`
/// cannot express this on its own: its single variant covers `update`,
/// `lock`, `check`, `show` and `metadata` alike, so the subcommand itself
/// has to be inspected.
#[must_use]
pub fn is_lock_writing_flake_subcommand(subcommand: &str) -> bool {
  matches!(subcommand, "update" | "lock")
}

impl TryFrom<&str> for CommandKind {
  type Error = UnknownCommand;

  fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
    match value {
      "build" => Ok(Self::Build),
      "config" => Ok(Self::Config),
      "copy" => Ok(Self::Copy),
      "develop" => Ok(Self::Develop),
      "eval" => Ok(Self::Eval),
      "flake" => Ok(Self::Flake),
      "fmt" => Ok(Self::Fmt),
      "path-info" => Ok(Self::PathInfo),
      "print-dev-env" => Ok(Self::PrintDevEnv),
      "repl" => Ok(Self::Repl),
      "run" => Ok(Self::Run),
      "shell" => Ok(Self::Shell),
      "store" => Ok(Self::Store),
      command => {
        Err(UnknownCommand {
          command: command.to_string(),
        })
      },
    }
  }
}

#[derive(Debug, Error, Eq, PartialEq)]
#[error("unknown nix command '{command}'")]
pub struct UnknownCommand {
  command: String,
}

#[derive(Debug)]
enum PipeEvent {
  Stdout(Vec<u8>),
  Stderr(Vec<u8>),
  Error(io::Error),
}

/// Hand one drained pipe event to the writer for the stream it came from.
///
/// Split out of the drain loop in [`NixCommand::run_with_logs`] so the one
/// regression that matters here, crossing the two streams, can be pinned by
/// a unit test without spawning a child process.
fn relay(event: &PipeEvent, out: &mut dyn Write, err: &mut dyn Write) {
  match event {
    PipeEvent::Stdout(data) => {
      let _ = out.write_all(data);
    },
    PipeEvent::Stderr(data) => {
      let _ = err.write_all(data);
    },
    // An `Error` event ends the run at the call site and carries no child
    // bytes, so there is nothing to relay.
    PipeEvent::Error(_) => {},
  }
}

fn read_pipe<R: Read>(
  mut reader: R,
  tx: &mpsc::Sender<PipeEvent>,
  is_stderr: bool,
) {
  let mut buf = [0u8; 4096];
  loop {
    match reader.read(&mut buf) {
      Ok(0) => break,
      Ok(n) => {
        let event = if is_stderr {
          PipeEvent::Stderr(buf[..n].to_vec())
        } else {
          PipeEvent::Stdout(buf[..n].to_vec())
        };
        if tx.send(event).is_err() {
          break;
        }
      },
      Err(e) => {
        let _ = tx.send(PipeEvent::Error(e));
        break;
      },
    }
  }
}

/// Cached result of the real nix binary lookup.
static REAL_NIX_BIN: OnceLock<OsString> = OnceLock::new();

/// Find the real `nix` binary by walking `$PATH` and skipping shell-script
/// wrappers (like the xi nix-alias wrapper).
///
/// The real nix is an ELF/Mach-O binary — not a `#!` script. This prevents
/// infinite recursion when xi's nix wrapper (which calls `xi nix`) is
/// prepended to `$PATH`.
///
/// Users can set `XI_NIX_BIN` to explicitly point at the real binary.
/// The result is cached for the lifetime of the process.
#[must_use]
pub fn find_real_nix_binary() -> OsString {
  REAL_NIX_BIN
    .get_or_init(|| {
      find_real_nix_binary_uncached().unwrap_or_else(|| OsString::from("nix"))
    })
    .clone()
}

/// [`find_real_nix_binary`] without the last-resort `"nix"` literal:
/// `None` means no real nix exists, which is a fact a caller can act on
/// (the bootstrap's install-or-skip decision), where the fallback
/// spelling only defers the failure to the first spawn. Uncached, since
/// its callers probe once rather than per invocation, and a bootstrap
/// changes the answer mid-process.
#[must_use]
pub fn find_real_nix_binary_checked() -> Option<OsString> {
  find_real_nix_binary_uncached()
}

fn find_real_nix_binary_uncached() -> Option<OsString> {
  // Explicit override
  if let Ok(explicit) = std::env::var("XI_NIX_BIN") {
    let p = PathBuf::from(&explicit);
    if p.is_file() {
      return Some(OsString::from(explicit));
    }
  }

  let path_var = std::env::var("PATH").ok()?;

  for dir in std::env::split_paths(&path_var) {
    let candidate = dir.join("nix");
    if !candidate.is_file() {
      continue;
    }

    // Check executable permission (unix only)
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(&candidate)
      && meta.permissions().mode() & 0o111 == 0
    {
      continue;
    }

    // Read the first 2 bytes to distinguish ELF/binary from shell-script
    // wrapper
    if let Ok(file) = std::fs::File::open(&candidate) {
      let mut buf = [0u8; 2];
      if io::Read::read_exact(&mut io::BufReader::new(file), &mut buf).is_ok()
        && buf == *b"#!"
      {
        // Shell script wrapper — skip it
        continue;
      }
    }

    return Some(OsString::from(candidate));
  }

  None
}

pub struct NixCommand {
  kind:                    Option<CommandKind>,
  binary:                  OsString,
  global_args:             Vec<OsString>,
  args:                    Vec<OsString>,
  env:                     Vec<(OsString, OsString)>,
  impure:                  bool,
  print_build_logs:        bool,
  interactive:             bool,
  timeout:                 Option<Duration>,
  eval_profiler_mode:      Option<String>,
  eval_profiler_frequency: Option<u32>,
  eval_profile_file:       Option<String>,
}

impl NixCommand {
  #[must_use]
  pub fn new(kind: CommandKind) -> Self {
    let spec = kind.spec();
    Self {
      kind:                    Some(kind),
      binary:                  find_real_nix_binary(),
      global_args:             Vec::new(),
      args:                    Vec::new(),
      env:                     Vec::new(),
      impure:                  false,
      print_build_logs:        spec.print_build_logs,
      interactive:             spec.interactive,
      timeout:                 None,
      eval_profiler_mode:      None,
      eval_profiler_frequency: None,
      eval_profile_file:       None,
    }
  }

  #[must_use]
  pub fn raw() -> Self {
    Self {
      kind:                    None,
      binary:                  find_real_nix_binary(),
      global_args:             Vec::new(),
      args:                    Vec::new(),
      env:                     Vec::new(),
      impure:                  false,
      print_build_logs:        false,
      interactive:             false,
      timeout:                 None,
      eval_profiler_mode:      None,
      eval_profiler_frequency: None,
      eval_profile_file:       None,
    }
  }

  #[must_use]
  pub fn arg<S: AsRef<OsStr>>(mut self, arg: S) -> Self {
    self.args.push(arg.as_ref().to_os_string());
    self
  }

  #[must_use]
  pub fn global_arg<S: AsRef<OsStr>>(mut self, arg: S) -> Self {
    self.global_args.push(arg.as_ref().to_os_string());
    self
  }

  #[must_use]
  pub fn global_args<I>(mut self, args: I) -> Self
  where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
  {
    self
      .global_args
      .extend(args.into_iter().map(|arg| arg.as_ref().to_os_string()));
    self
  }

  #[must_use]
  pub fn args_ref(mut self, args: &[String]) -> Self {
    self.args.extend(args.iter().map(OsString::from));
    self
  }

  #[must_use]
  pub fn args<I>(mut self, args: I) -> Self
  where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
  {
    self
      .args
      .extend(args.into_iter().map(|arg| arg.as_ref().to_os_string()));
    self
  }

  #[must_use]
  pub fn env<K: AsRef<OsStr>, V: AsRef<OsStr>>(
    mut self,
    key: K,
    value: V,
  ) -> Self {
    self
      .env
      .push((key.as_ref().to_os_string(), value.as_ref().to_os_string()));
    self
  }

  #[must_use]
  pub fn envs<I, K, V>(mut self, envs: I) -> Self
  where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
  {
    for (key, value) in envs {
      self = self.env(key, value);
    }
    self
  }

  #[must_use]
  pub const fn impure(mut self, yes: bool) -> Self {
    self.impure = yes;
    self
  }

  #[must_use]
  pub fn binary<S: AsRef<OsStr>>(mut self, path: S) -> Self {
    self.binary = path.as_ref().to_os_string();
    self
  }

  #[must_use]
  pub const fn interactive(mut self, yes: bool) -> Self {
    self.interactive = yes;
    self
  }

  #[must_use]
  pub const fn print_build_logs(mut self, yes: bool) -> Self {
    self.print_build_logs = yes;
    self
  }

  #[must_use]
  pub const fn with_timeout(mut self, timeout: Duration) -> Self {
    self.timeout = Some(timeout);
    self
  }

  #[must_use]
  pub fn eval_profiler<S: Into<String>>(mut self, mode: S) -> Self {
    self.eval_profiler_mode = Some(mode.into());
    self
  }

  #[must_use]
  pub const fn eval_profiler_frequency(mut self, hz: u32) -> Self {
    self.eval_profiler_frequency = Some(hz);
    self
  }

  #[must_use]
  pub fn eval_profile_file<S: Into<String>>(mut self, path: S) -> Self {
    self.eval_profile_file = Some(path.into());
    self
  }

  #[must_use]
  pub fn with_required_env(mut self) -> Self {
    const PRESERVE_ENV: &[&str] = &[
      "LOCALE_ARCHIVE",
      "PATH",
      "NIX_SSHOPTS",
      "HOME_MANAGER_BACKUP_EXT",
      "NIX_CONFIG",
      "NIX_PATH",
      "NIX_REMOTE",
      "NIX_SSL_CERT_FILE",
      "NIX_USER_CONF_FILES",
    ];

    if let Ok(user) = std::env::var("USER") {
      self = self.env("USER", user);
    }
    if let Ok(home) = std::env::var("HOME") {
      self = self.env("HOME", home);
    }

    for key in PRESERVE_ENV {
      if let Ok(value) = std::env::var(key) {
        self = self.env(key, value);
      }
    }

    for (key, value) in std::env::vars() {
      if key.starts_with("XI_") {
        self = self.env(key, value);
      }
    }

    self
  }

  #[must_use]
  pub fn argv(&self) -> Vec<OsString> {
    let mut argv = vec![self.binary.clone()];
    argv.extend(self.global_args.iter().cloned());
    if let Some(kind) = self.kind {
      argv.push(OsString::from(kind.as_str()));
    }
    if self.print_build_logs
      && !self
        .args
        .iter()
        .any(|a| a == OsStr::new("--no-build-output"))
    {
      argv.push(OsString::from("--print-build-logs"));
    }
    if self.impure {
      argv.push(OsString::from("--impure"));
    }
    if let Some(ref mode) = self.eval_profiler_mode {
      argv.push(OsString::from("--eval-profiler"));
      argv.push(OsString::from(mode));
    }
    if let Some(hz) = self.eval_profiler_frequency {
      argv.push(OsString::from("--eval-profiler-frequency"));
      argv.push(OsString::from(hz.to_string()));
    }
    if let Some(ref path) = self.eval_profile_file {
      argv.push(OsString::from("--eval-profile-file"));
      argv.push(OsString::from(path));
    }
    argv.extend(self.args.iter().cloned());
    argv
  }

  #[must_use]
  pub fn to_std_command(&self) -> Command {
    let argv = self.argv();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    for (k, v) in &self.env {
      cmd.env(k, v);
    }
    cmd
  }

  pub fn to_exec(&self) -> Exec {
    let argv = self.argv();
    let mut cmd = Exec::cmd(&argv[0]).args(&argv[1..]);
    for (key, value) in &self.env {
      cmd = cmd.env(key, value);
    }
    cmd
  }

  #[must_use]
  pub fn into_parts(
    self,
  ) -> (OsString, Vec<OsString>, Vec<(OsString, OsString)>) {
    let mut argv = self.argv();
    let binary = argv.remove(0);
    (binary, argv, self.env)
  }

  #[must_use]
  pub fn nix_store() -> Self {
    Self::raw().binary("nix-store")
  }

  #[must_use]
  pub fn nix_instantiate() -> Self {
    Self::raw().binary("nix-instantiate")
  }

  /// Run the command with the parent's stdio inherited, relaying nothing.
  ///
  /// This is the whole of `run_with_logs` for a command the schema marks
  /// interactive: the child owns the terminal, so there is nothing for
  /// this crate to copy. It is a separate entry point so a call site that
  /// only ever launches `nix repl`, `nix develop` or `nix run` does not
  /// have to conjure two writers the inherited path never touches. Reach
  /// for [`NixCommand::run_with_logs`] when the command may be
  /// non-interactive: it keeps its own guard and falls back here.
  ///
  /// # Errors
  ///
  /// Returns an error if the command cannot be started or waiting for it
  /// fails.
  pub fn run_inherited(&self) -> Result<ExitStatus> {
    Ok(
      self
        .to_std_command()
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .stdin(Stdio::inherit())
        .status()?,
    )
  }

  /// Run the command, relaying the child's stdout and stderr to the two
  /// writers the caller supplies.
  ///
  /// The writers are why this takes parameters at all. The body used to
  /// hold `io::stdout()`/`io::stderr()`, which made the lowest-level
  /// command builder in the tree the one place deciding where
  /// operator-facing bytes land: a caller could neither capture them in a
  /// test nor route them through its own sink. `&mut dyn Write` is `std`
  /// only, so this crate keeps its two dependencies, and a
  /// `xi_core::sink::Sink` writer (which implements `std::io::Write`)
  /// drops straight in. Naming `Sink` here is impossible anyway -
  /// `xi-core` depends on this crate, so the edge would be a cycle.
  ///
  /// Taking two writers rather than one keeps the streams apart; a caller
  /// that wants them merged can pass the same writer twice, but it has to
  /// say so.
  ///
  /// Interactive commands inherit stdio instead and the writers go
  /// unused: see [`NixCommand::run_inherited`].
  ///
  /// Write errors stay dropped, as they were before. The common one is a
  /// closed pipe (`xi build | head`), which is not the nix run failing.
  ///
  /// # Errors
  ///
  /// Returns an error if the command cannot be started, stdout or stderr
  /// cannot be captured, a pipe read fails, waiting for the process fails, or
  /// the configured timeout expires.
  pub fn run_with_logs(
    &self,
    out: &mut dyn Write,
    err: &mut dyn Write,
  ) -> Result<ExitStatus> {
    if self.interactive {
      return self.run_inherited();
    }

    let mut cmd = self.to_std_command();
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| self.command_failed())?;
    let stderr = child.stderr.take().ok_or_else(|| self.command_failed())?;
    let (tx, rx) = mpsc::channel();
    let stdout_thread = thread::spawn({
      let tx = tx.clone();
      move || read_pipe(stdout, &tx, false)
    });
    let stderr_thread = thread::spawn(move || read_pipe(stderr, &tx, true));
    let start = Instant::now();

    loop {
      if let Some(timeout) = self.timeout
        && start.elapsed() > timeout
      {
        kill_wait_join(&mut child, stdout_thread, stderr_thread)?;
        return Err(self.timeout_error(timeout));
      }

      match rx.recv_timeout(Duration::from_millis(100)) {
        Ok(event @ (PipeEvent::Stdout(_) | PipeEvent::Stderr(_))) => {
          relay(&event, out, err);
        },
        Ok(PipeEvent::Error(e)) => {
          kill_wait_join(&mut child, stdout_thread, stderr_thread)?;
          return Err(Error::Io(e));
        },
        Err(mpsc::RecvTimeoutError::Timeout) => {},
        Err(mpsc::RecvTimeoutError::Disconnected) => break,
      }
    }

    let _ = stdout_thread.join();
    let _ = stderr_thread.join();
    Ok(child.wait()?)
  }

  /// Run the command and collect its output.
  ///
  /// Interactive commands inherit stdio directly.
  ///
  /// # Errors
  ///
  /// Returns an error if the command cannot be started or its output cannot be
  /// collected.
  pub fn output(&self) -> Result<Output> {
    let mut cmd = self.to_std_command();
    if self.interactive {
      return Ok(
        cmd
          .stdout(Stdio::inherit())
          .stderr(Stdio::inherit())
          .stdin(Stdio::inherit())
          .output()?,
      );
    }
    Ok(cmd.output()?)
  }

  fn command_failed(&self) -> Error {
    Error::CommandFailed {
      command: self.command_name(),
    }
  }

  fn timeout_error(&self, duration: Duration) -> Error {
    Error::Timeout {
      command: self.command_name(),
      duration,
    }
  }

  fn command_name(&self) -> String {
    self.kind.map_or_else(
      || self.binary.to_string_lossy().into_owned(),
      |kind| kind.as_str().to_string(),
    )
  }
}

// ---------------------------------------------------------------------------
// Pure eval
// ---------------------------------------------------------------------------

/// The experimental features a flake evaluation needs, as the single
/// value `--extra-experimental-features` takes.
///
/// Passed on every pure eval rather than assumed, because the machine
/// being prestaged may be a fresh install whose `nix.conf` enables
/// nothing.
pub const FLAKE_EVAL_FEATURES: &str = "nix-command flakes";

/// Reject an input that would turn a pure eval into something else.
///
/// Two distinct hazards share one guard. A value starting with `-` or
/// containing whitespace is argv smuggling: it would be read by `nix` as
/// further flags, and `--impure` among them would silently undo the
/// purity this function exists to guarantee. A `#` in the reference (or
/// in the attribute path) splits the installable somewhere the caller did
/// not intend, so the eval would answer about a different attribute than
/// the one that was asked for.
fn reject_impure_input(what: &'static str, value: &str) -> Result<()> {
  let fail = |reason: &'static str| {
    Err(Error::ImpureInput {
      what,
      value: value.to_string(),
      reason,
    })
  };

  if value.trim().is_empty() {
    return fail("it is empty");
  }
  if value.starts_with('-') {
    return fail("a leading '-' would be read as a flag, not as a value");
  }
  if value.chars().any(char::is_whitespace) {
    return fail("whitespace would smuggle additional arguments into nix eval");
  }
  if value.contains("--impure") || value.contains("impure=") {
    return fail(
      "this reader is pure-eval only and never falls back to --impure",
    );
  }
  if value.contains('#') {
    return fail(
      "'#' splits the installable; pass the reference and the attribute path \
       separately",
    );
  }
  Ok(())
}

/// The `nix eval` invocation [`pure_eval_apply_tostring`] runs.
///
/// Exposed separately so the argv can be asserted without a `nix` on
/// `PATH`, which is what makes the purity flags testable.
///
/// # Errors
///
/// Returns [`Error::ImpureInput`] when either input could only be
/// evaluated impurely, or would smuggle extra arguments into the argv.
pub fn pure_eval_command(
  flake_ref: &str,
  attr_path: &str,
) -> Result<NixCommand> {
  reject_impure_input("flake reference", flake_ref)?;
  reject_impure_input("attribute path", attr_path)?;

  Ok(
    NixCommand::new(CommandKind::Eval)
      .global_args(["--extra-experimental-features", FLAKE_EVAL_FEATURES])
      .arg("--no-write-lock-file")
      // The spec's purity requirement in one flag. `--impure` is never
      // added, but an inherited NIX_CONFIG could still allow
      // import-from-derivation, which would build a derivation during
      // what is supposed to be a read. A command-line `--option` beats
      // NIX_CONFIG, so saying it here closes that hole.
      .args(["--option", "allow-import-from-derivation", "false"])
      // Over and above the command the spec writes out: without it
      // `--apply toString` prints the *Nix spelling* of the string,
      // quotes included, and every caller would have to unquote it.
      .arg("--raw")
      .args(["--apply", "toString"])
      .arg(format!("{flake_ref}#{attr_path}")),
  )
}

/// Read one flake attribute as a string, by pure evaluation.
///
/// `--apply toString` is what lets a list of substituters come back as a
/// single space-separated string without building anything: the whole
/// point is to learn a machine's binary caches *before* its first build.
/// Nothing here writes a lock file, allows import-from-derivation, or
/// falls back to `--impure`.
///
/// # Errors
///
/// - [`Error::ImpureInput`] when an input could not be evaluated purely.
/// - [`Error::EvalFailed`] on any non-zero exit. For a probe of an attribute
///   that may not exist, that is the "missing" answer; callers decide whether
///   to treat it as fatal.
/// - [`Error::NonUtf8`] when nix printed bytes that are not UTF-8.
/// - [`Error::Io`] when the process could not be started.
pub fn pure_eval_apply_tostring(
  flake_ref: &str,
  attr_path: &str,
) -> Result<String> {
  let command = pure_eval_command(flake_ref, attr_path)?;
  let installable = format!("{flake_ref}#{attr_path}");
  let output = command.output()?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    return Err(Error::EvalFailed {
      installable,
      stderr: if stderr.is_empty() {
        format!("exited with {:?} and no stderr", output.status)
      } else {
        stderr
      },
    });
  }

  String::from_utf8(output.stdout)
    .map(|raw| raw.trim().to_string())
    .map_err(|_| Error::NonUtf8 { installable })
}

fn kill_wait_join(
  child: &mut std::process::Child,
  stdout_thread: thread::JoinHandle<()>,
  stderr_thread: thread::JoinHandle<()>,
) -> Result<()> {
  let _ = child.kill();
  let _ = stdout_thread.join();
  let _ = stderr_thread.join();
  child.wait()?;
  Ok(())
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  /// Extract just the args (without the binary path) from argv for easier
  /// assertions. The binary is a resolved path that varies per environment.
  fn argv_args(cmd: &NixCommand) -> Vec<OsString> {
    let argv = cmd.argv();
    argv[1..].to_vec()
  }

  /// Assert the binary in argv[0] is a nix binary (either "nix" or ends with
  /// "/nix").
  fn assert_nix_binary(cmd: &NixCommand) {
    let argv = cmd.argv();
    let bin = argv[0].to_string_lossy();
    assert!(
      bin == "nix" || bin.ends_with("/nix"),
      "Expected nix binary, got: {bin}"
    );
  }

  #[test]
  fn schema_parses_supported_commands() {
    for spec in COMMAND_SPECS {
      let kind = CommandKind::try_from(spec.name).unwrap();
      assert_eq!(kind.as_str(), spec.name);
    }
  }

  #[test]
  fn schema_rejects_unknown_commands() {
    assert_eq!(
      CommandKind::try_from("doctor"),
      Err(UnknownCommand {
        command: "doctor".to_string(),
      })
    );
  }

  #[test]
  fn argv_is_deterministic_and_schema_driven() {
    let cmd = NixCommand::new(CommandKind::Build)
      .arg("nixpkgs#hello")
      .impure(true);
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), [
      "build",
      "--print-build-logs",
      "--impure",
      "nixpkgs#hello"
    ]);
  }

  #[test]
  fn no_build_output_suppresses_print_build_logs() {
    let cmd = NixCommand::new(CommandKind::Build).arg("--no-build-output");
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), ["build", "--no-build-output"]);
  }

  #[test]
  fn eval_defaults_to_quiet_schema() {
    let cmd = NixCommand::new(CommandKind::Eval);
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), ["eval"]);
  }

  #[test]
  fn interactive_defaults_come_from_schema() {
    assert!(NixCommand::new(CommandKind::Repl).interactive);
    assert!(NixCommand::new(CommandKind::Run).interactive);
    assert!(NixCommand::new(CommandKind::Shell).interactive);
    assert!(NixCommand::new(CommandKind::Develop).interactive);
    assert!(!NixCommand::new(CommandKind::Build).interactive);
  }

  /// The streams must not cross. Before `run_with_logs` took writers that
  /// was only observable by running a real `nix` and watching a terminal;
  /// now it is a two-buffer assertion. Kept ASCII on purpose: a capturing
  /// writer decodes per call, so a multi-byte character split across two
  /// 4096-byte pipe reads would be lossy and make this flaky.
  #[test]
  fn relay_keeps_the_two_streams_apart() {
    let (mut out, mut err) = (Vec::new(), Vec::new());

    relay(&PipeEvent::Stdout(b"to-out".to_vec()), &mut out, &mut err);
    relay(&PipeEvent::Stderr(b"to-err".to_vec()), &mut out, &mut err);

    assert_eq!(out, b"to-out");
    assert_eq!(err, b"to-err");
  }

  /// An `Error` event is answered by ending the run, not by writing. If
  /// `relay` ever grew a write for it, those bytes would be xi's own
  /// words appearing in the middle of nix's log.
  #[test]
  fn relay_writes_nothing_for_an_error_event() {
    let (mut out, mut err) = (Vec::new(), Vec::new());

    relay(
      &PipeEvent::Error(io::Error::other("boom")),
      &mut out,
      &mut err,
    );

    assert!(out.is_empty());
    assert!(err.is_empty());
  }

  #[test]
  fn commands_default_to_no_timeout() {
    assert_eq!(NixCommand::new(CommandKind::Build).timeout, None);
    assert_eq!(NixCommand::raw().timeout, None);
  }

  #[test]
  fn with_timeout_sets_command_timeout() {
    assert_eq!(
      NixCommand::new(CommandKind::Build)
        .with_timeout(Duration::from_secs(30))
        .timeout,
      Some(Duration::from_secs(30))
    );
  }

  #[test]
  fn eval_profiler_flags_are_added_to_argv() {
    let cmd = NixCommand::new(CommandKind::Eval)
      .arg("nixpkgs#hello")
      .impure(true)
      .eval_profiler("flamegraph")
      .eval_profiler_frequency(9999)
      .eval_profile_file("/tmp/nix.profile");
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), [
      "eval",
      "--impure",
      "--eval-profiler",
      "flamegraph",
      "--eval-profiler-frequency",
      "9999",
      "--eval-profile-file",
      "/tmp/nix.profile",
      "nixpkgs#hello"
    ]);
  }

  #[test]
  fn global_args_are_inserted_before_subcommand() {
    let cmd = NixCommand::new(CommandKind::Eval)
      .global_args(["--extra-experimental-features", "nix-command flakes"])
      .arg("--raw")
      .arg("nixpkgs#hello");
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), [
      "--extra-experimental-features",
      "nix-command flakes",
      "eval",
      "--raw",
      "nixpkgs#hello"
    ]);
  }

  #[test]
  fn raw_command_omits_subcommand() {
    let cmd = NixCommand::raw().arg("--version");
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), ["--version"]);
  }

  #[test]
  fn alternate_binary_omits_nix_subcommand() {
    let argv = NixCommand::nix_store().arg("--optimise").argv();
    assert_eq!(argv, ["nix-store", "--optimise"]);
  }

  #[test]
  fn pure_eval_argv_is_pinned() {
    let cmd =
      pure_eval_command("path:/tmp/cfg", "nixCache.settings.substituters")
        .unwrap();
    assert_nix_binary(&cmd);
    assert_eq!(argv_args(&cmd), [
      "--extra-experimental-features",
      "nix-command flakes",
      "eval",
      "--no-write-lock-file",
      "--option",
      "allow-import-from-derivation",
      "false",
      "--raw",
      "--apply",
      "toString",
      "path:/tmp/cfg#nixCache.settings.substituters"
    ]);
  }

  #[test]
  fn pure_eval_never_adds_impure() {
    let cmd = pure_eval_command("path:/tmp/cfg", "nixCache.settings").unwrap();
    assert!(!cmd.impure, "the pure-eval reader must not set --impure");
    assert!(
      !argv_args(&cmd).iter().any(|a| a == OsStr::new("--impure")),
      "argv must not carry --impure"
    );
  }

  #[test]
  fn pure_eval_rejects_inputs_that_could_smuggle_impurity() {
    for (flake_ref, attr) in [
      ("--impure", "nixCache.settings"),
      ("path:/tmp/cfg --impure", "nixCache.settings"),
      ("-path:/tmp/cfg", "nixCache.settings"),
      ("path:/tmp/cfg#already", "nixCache.settings"),
      ("", "nixCache.settings"),
      ("path:/tmp/cfg", ""),
      ("path:/tmp/cfg", "nixCache.settings --impure"),
    ] {
      match pure_eval_command(flake_ref, attr) {
        Err(Error::ImpureInput { .. }) => {},
        Err(other) => {
          panic!(
            "expected ImpureInput for ({flake_ref:?}, {attr:?}), got {other:?}"
          )
        },
        Ok(cmd) => {
          panic!(
            "({flake_ref:?}, {attr:?}) should have been rejected, built {:?}",
            cmd.argv()
          )
        },
      }
    }
  }
}
