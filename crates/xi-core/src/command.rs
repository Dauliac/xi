use std::{
  collections::HashMap,
  convert::Infallible,
  env,
  ffi::{OsStr, OsString},
  io::{Read, Write},
  path::PathBuf,
  str::FromStr,
  sync::{Mutex, OnceLock},
};

use color_eyre::{
  Result,
  eyre::{self, Context, bail},
};
// Bead xi-watm.4.1 deleted a
// `pub use nix_command::{CommandKind, NixCommand, find_real_nix_binary};`
// from this line. It read as a facade and was a transitive door:
// `xi-darwin`, `xi-nixos`, `xi-home` and `xi-search` reached
// `nix-command` through it while declaring no edge to it at all, which is
// why `openspec/changes/xi-nix-fact-repository/design.md` section 5 calls
// the claim that Cargo makes such a bypass impossible verified false. A
// manifest-scanning gate would have read green for all seventeen crates
// that name `xi-core` while the door stood open - the same shape as the
// design system's `layer-reexport-leak`, which exists because
// `xi_core::glyph` re-exported the value tier. Those four now declare
// `nix-command` and name it directly; `xi` and `xi-remote` already
// declared it and were only reaching the wrong way.
//
// `find_real_nix_binary` is not re-imported privately here because this
// module never called it. Only the re-export's consumers did, which is the
// tell that the line was serving them rather than this file.
use nix_command::{CommandKind, NixCommand};
use secrecy::{ExposeSecret, SecretString};
use subprocess::{Exec, ExitStatus, Redirection};
use thiserror::Error;
use tracing::{debug, info, warn};
use which::which;

use crate::{
  args::NixBuildPassthroughArgs,
  installable::Installable,
  prompt,
  sink::{Sink, Stream},
};

#[must_use]
pub fn get_sudo_opts() -> Vec<String> {
  let sudoopts = env::var("XI_SUDOOPTS")
    .or_else(|_| env::var("NIX_SUDOOPTS"))
    .ok()
    .filter(|s| !s.is_empty());

  let Some(opts) = sudoopts else {
    return Vec::new();
  };

  shlex::split(&opts).unwrap_or_else(|| {
    warn!(
      "Failed to parse sudo opts from XI_SUDOOPTS/NIX_SUDOOPTS, ignoring. \
       Value: {opts}"
    );
    Vec::new()
  })
}

/// Execute a command, relaying its output onto `sink` while optionally
/// capturing it for error reporting.
///
/// # Arguments
///
/// * `capture_output` - When `true`, stdout and stderr are accumulated and
///   returned as strings. When `false`, output is relayed but not captured.
/// * `sink` - Where the child's two pipes land, one on each of the sink's
///   streams. What stood here was `std::io::stdout()` and `std::io::stderr()`
///   taken inside the reader threads, which made this function its own
///   composition root: nothing could see what the child said without capturing
///   the process's real streams, and `xi-remote` had grown a sink-taking copy
///   of this whole function (`copy.rs::exec_with_stream_relay`) rather than
///   call one that wrote to the process directly.
///
/// # Returns
///
/// Returns the exit status and captured stdout/stderr (or empty strings if
/// `capture_output` is `false`), or an error.
///
/// # Errors
///
/// Returns an error if:
///
/// - The command fails to start
/// - stdout or stderr cannot be captured
/// - The command fails to complete
/// - Either output thread panics
pub fn exec_with_streaming(
  cmd: Exec,
  capture_output: bool,
  sink: &Sink,
) -> Result<(subprocess::ExitStatus, String, String)> {
  let mut job = cmd
    .stdout(Redirection::Pipe)
    .start()
    .wrap_err("Failed to start command")?;

  let stdout_pipe = job
    .stdout
    .take()
    .ok_or_else(|| eyre::eyre!("Failed to capture stdout"))?;

  // Cloned rather than borrowed: the reader thread outlives this call and
  // so needs a `'static` handle, and a clone addresses the same target, so
  // the two threads cannot disagree about where the bytes go.
  let out_sink = sink.clone();
  let stdout_thread = std::thread::spawn(move || {
    let mut stdout_writer = out_sink.writer(Stream::Out);
    let mut stdout_reader = std::io::BufReader::new(stdout_pipe);
    let mut stdout_bytes = Vec::new();
    let mut stdout_buf = [0u8; 4096];

    loop {
      match stdout_reader.read(&mut stdout_buf) {
        Ok(0) => break,
        Ok(n) => {
          // Dropped, not raised, as before. The common failure is a
          // closed pipe (`xi … | head`), which arrives here rather than
          // on the caller's thread: a reader thread that raised it would
          // report a succeeding copy as "Stdout thread panicked".
          let _ = stdout_writer.write_all(&stdout_buf[..n]);
          let _ = stdout_writer.flush();
          if capture_output {
            stdout_bytes.extend_from_slice(&stdout_buf[..n]);
          }
        },
        Err(e) => {
          debug!("stdout read error: {e}");
          break;
        },
      }
    }

    if capture_output {
      String::from_utf8_lossy(&stdout_bytes).into_owned()
    } else {
      String::new()
    }
  });

  let stderr_thread = job.stderr.take().map(|stderr_pipe| {
    // Cloned inside the `map` so the handle is only made when there is a
    // second pipe to drain, and so the one above is not moved twice.
    let err_sink = sink.clone();
    std::thread::spawn(move || {
      let mut stderr_writer = err_sink.writer(Stream::Err);
      let mut stderr_reader = std::io::BufReader::new(stderr_pipe);
      let mut stderr_bytes = Vec::new();
      let mut stderr_buf = [0u8; 4096];

      loop {
        match stderr_reader.read(&mut stderr_buf) {
          Ok(0) => break,
          Ok(n) => {
            let _ = stderr_writer.write_all(&stderr_buf[..n]);
            let _ = stderr_writer.flush();
            if capture_output {
              stderr_bytes.extend_from_slice(&stderr_buf[..n]);
            }
          },
          Err(e) => {
            debug!("stderr read error: {e}");
            break;
          },
        }
      }

      if capture_output {
        String::from_utf8_lossy(&stderr_bytes).into_owned()
      } else {
        String::new()
      }
    })
  });

  let exit_status = job
    .wait()
    .wrap_err("Failed to wait for command completion")?;

  let stdout_output = stdout_thread
    .join()
    .map_err(|_| eyre::eyre!("Stdout thread panicked"))?;
  let stderr_output = stderr_thread
    .map(|t| t.join().map_err(|_| eyre::eyre!("Stderr thread panicked")))
    .transpose()?
    .unwrap_or_default();

  Ok((exit_status, stdout_output, stderr_output))
}

static PASSWORD_CACHE: OnceLock<Mutex<HashMap<String, SecretString>>> =
  OnceLock::new();

/// Retrieves a cached password for the specified host.
///
/// # Arguments
///
/// * `host` - The host identifier (e.g., "user@hostname" or "hostname") to look
///   up in the cache
///
/// # Returns
///
/// * `Some(SecretString)` - If a password for the host exists in the cache
/// * `None` - If no password has been cached for this host
///
/// # Errors
///
/// Returns an error if the password cache lock is poisoned.
pub fn get_cached_password(host: &str) -> Result<Option<SecretString>> {
  let cache = PASSWORD_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
  let guard = cache
    .lock()
    .map_err(|_| eyre::eyre!("Password cache lock poisoned"))?;
  Ok(guard.get(host).cloned())
}

/// Stores a password in the cache for the specified host.
///
/// The password is stored as a `SecretString` to ensure secure memory
/// handling. Cached passwords persist for the lifetime of the program and can
/// be retrieved using [`get_cached_password`].
///
/// # Arguments
///
/// * `host` - The host identifier (e.g., "user@hostname" or "hostname") to
///   associate with the password
/// * `password` - The password to cache, wrapped in a `SecretString` for secure
///   handling
///
/// # Errors
///
/// Returns an error if the password cache lock is poisoned.
pub fn cache_password(host: &str, password: SecretString) -> Result<()> {
  let cache = PASSWORD_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

  cache
    .lock()
    .map_err(|_| eyre::eyre!("Password cache lock poisoned"))?
    .insert(host.to_string(), password);

  Ok(())
}

fn ssh_wrap(
  cmd: Exec,
  ssh: Option<&str>,
  password: Option<&SecretString>,
) -> Exec {
  if let Some(ssh) = ssh {
    let mut ssh_cmd = Exec::cmd("ssh")
      .arg("-T")
      .arg(ssh)
      .arg(cmd.to_cmdline_lossy());

    if let Some(pwd) = password {
      let stdin_data: Vec<u8> =
        format!("{}\n", pwd.expose_secret()).into_bytes();
      ssh_cmd = ssh_cmd.stdin(stdin_data);
    }

    ssh_cmd
  } else {
    cmd
  }
}

#[allow(dead_code)] // shut up
#[derive(Debug, Clone)]
pub enum EnvAction {
  /// Set an environment variable to a specific value
  Set(String),

  /// Preserve an environment variable from the current environment
  Preserve,

  /// Remove/unset an environment variable
  Remove,
}

/// Strategy argument for handling privilege elevation when running commands.
///
/// Defines how `xi` should handle privilege elevation for commands
/// that require root access (e.g., `switch-to-configuration`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElevationStrategyArg {
  /// No elevation - commands run without privilege escalation.
  None,

  /// Automatically detect and use the first available elevation program
  /// (tries doas -> sudo -> run0 -> pkexec in order). Uses askpass helper if
  /// available.
  Auto,

  /// Use elevation program but skip password prompting for remote hosts with
  /// NOPASSWD configured.
  Passwordless,

  /// Use the specified elevation program.
  Program(PathBuf),
}

impl FromStr for ElevationStrategyArg {
  type Err = Infallible;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "none" => Ok(Self::None),
      "auto" => Ok(Self::Auto),
      "passwordless" => Ok(Self::Passwordless),
      _ => {
        s.strip_prefix("program:").map_or_else(
          || Ok(Self::Program(PathBuf::from(s))),
          |rest| Ok(Self::Program(PathBuf::from(rest))),
        )
      },
    }
  }
}

/// Strategy for handling privilege elevation at runtime.
///
/// This enum defines how `xi` should handle privilege elevation for commands
/// that require root access (e.g., `switch-to-configuration`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElevationStrategy {
  /// Automatically detect and use the first available elevation program
  /// (tries doas -> sudo -> run0 -> pkexec in order). Uses askpass helper if
  /// available.
  Auto,

  /// Try the specified elevation program first, fall back to `Auto` if not
  /// found. Corresponds to CLI argument that is a path.
  Prefer(PathBuf),

  /// Use only the specified program name.
  #[allow(dead_code, reason = "In use")]
  Force(&'static str),

  /// Do not use any elevation program. Commands run without privilege
  /// escalation. This will fail for commands requiring root unless the user is
  /// already root or the system has other privilege mechanisms configured.
  None,

  /// Use elevation program but skip password prompting. For remote hosts with
  /// passwordless sudo (NOPASSWD in sudoers) or similar configurations. The
  /// elevation command runs without `--stdin` or password input.
  Passwordless,
}

impl ElevationStrategy {
  /// Resolves the elevation strategy to an actual program path.
  ///
  /// Attempts to find an appropriate privilege elevation program based on the
  /// strategy variant and system availability.
  ///
  /// # Returns
  ///
  /// Returns `Ok(PathBuf)` containing the path to the elevation program binary.
  ///
  /// # Errors
  ///
  /// Returns an error if:
  ///
  /// - `None` variant: Always fails (elevation is disabled via
  ///   `--elevation-strategy=none`)
  /// - `Force` variant: The specified program is not found in PATH
  /// - Other variants: No suitable elevation programs are available on the
  ///   system
  pub fn resolve(&self) -> Result<PathBuf> {
    match self {
      Self::Auto | Self::Passwordless => Self::choice(),
      Self::Prefer(program) => {
        which(program).or_else(|_| {
          warn!(
            ?program,
            "Preferred elevation program not found, falling back to \
             auto-detection"
          );
          Self::choice()
        })
      },
      Self::Force(program_name) => {
        which(program_name).context(format!(
          "Forced elevation program '{program_name}' not found in PATH"
        ))
      },
      // Only reachable if resolve() is called directly. Safe since callers
      // check is_some() before invoking resolve().
      Self::None => bail!("Elevation disabled via --elevation-strategy=none"),
    }
  }

  /// Gets a path to a privilege elevation program based on what is available in
  /// the system.
  ///
  /// This function checks for the existence of common privilege elevation
  /// program names in the `PATH` using the `which` crate and returns a Ok
  /// result with the `OsString` of the path to the binary. In the case none
  /// of the checked programs are found a Err result is returned.
  ///
  /// The search is done in this order:
  ///
  /// 1. `doas`
  /// 2. `sudo`
  /// 3. `run0`
  /// 4. `pkexec`
  ///
  /// The logic for choosing this order is that a person with `doas` installed
  /// is more likely to be using it as their main privilege elevation program.
  /// `run0` and `pkexec` are preinstalled in any `NixOS` system with polkit
  /// support installed, so they have been placed lower as it's easier to
  /// deactivate sudo than it is to remove `run0`/`pkexec`
  ///
  /// # Returns
  ///
  /// * `Result<PathBuf>` - The absolute path to the privilege elevation program
  ///   binary or an error if a program can't be found.
  fn choice() -> Result<PathBuf> {
    const STRATEGIES: [&str; 4] = ["doas", "sudo", "run0", "pkexec"];

    for strategy in STRATEGIES {
      if let Ok(path) = which(strategy) {
        debug!(?path, "{strategy} path found");
        return Ok(path);
      }
    }

    Err(eyre::eyre!(
      "No elevation strategy found. Checked: {}",
      STRATEGIES.join(", ")
    ))
  }
}

/// Identifies a resolved elevation program by its known type.
///
/// Replaces string-based program name matching with a typed enum,
/// enabling compile-time exhaustiveness checks and centralising
/// program-specific behaviour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElevationProgram {
  Doas,
  Sudo,
  Run0,
  Pkexec,
  /// An unrecognised program found via PATH or explicit specification.
  Other(String),
}

impl ElevationProgram {
  /// Classify a resolved binary path into a known program type.
  #[must_use]
  pub fn classify(path: &std::path::Path) -> Self {
    match path.file_name().and_then(|n| n.to_str()) {
      Some("doas") => Self::Doas,
      Some("sudo") => Self::Sudo,
      Some("run0") => Self::Run0,
      Some("pkexec") => Self::Pkexec,
      Some(other) => Self::Other(other.to_string()),
      None => Self::Other(String::new()),
    }
  }

  /// Whether this program supports `SUDO_ASKPASS` / `-A`.
  #[must_use]
  pub const fn supports_askpass(&self) -> bool {
    matches!(self, Self::Sudo)
  }

  /// Extra arguments needed by this program.
  #[must_use]
  pub const fn extra_args(&self) -> &[&str] {
    match self {
      Self::Run0 => &["--pty-late"],
      _ => &[],
    }
  }

  /// Whether this program supports `--stdin` password input.
  #[must_use]
  pub const fn supports_stdin_password(&self) -> bool {
    matches!(self, Self::Sudo)
  }

  /// Whether this program accepts custom sudo options from `XI_SUDOOPTS`.
  #[must_use]
  pub const fn accepts_sudo_opts(&self) -> bool {
    matches!(self, Self::Sudo)
  }
}

/// Intermediate representation of an elevation command, shared between
/// `build_sudo_cmd` (returns `Exec`) and `build_sudo_parts` (returns
/// `Vec<String>`).
struct SudoSpec {
  program_path: PathBuf,
  program_kind: ElevationProgram,
  pre_args:     Vec<String>,
  env_args:     Vec<String>,
}

#[derive(Debug)]
#[allow(clippy::struct_field_names)]
pub struct Command {
  dry:         bool,
  message:     Option<String>,
  command:     OsString,
  args:        Vec<OsString>,
  elevate:     Option<ElevationStrategy>,
  ssh:         Option<String>,
  show_output: bool,
  env_vars:    HashMap<String, EnvAction>,
}

impl Command {
  pub fn new<S: AsRef<OsStr>>(command: S) -> Self {
    Self {
      dry:         false,
      message:     None,
      command:     command.as_ref().to_os_string(),
      args:        vec![],
      elevate:     None,
      ssh:         None,
      show_output: false,
      env_vars:    HashMap::new(),
    }
  }

  /// Set whether to run the command with elevated privileges.
  #[must_use]
  pub fn elevate(mut self, elevate: Option<ElevationStrategy>) -> Self {
    self.elevate = elevate;
    self
  }

  /// Set whether to perform a dry run.
  #[must_use]
  pub const fn dry(mut self, dry: bool) -> Self {
    self.dry = dry;
    self
  }

  /// Set whether to show command output.
  #[must_use]
  pub const fn show_output(mut self, show_output: bool) -> Self {
    self.show_output = show_output;
    self
  }

  /// Add a single argument to the command.
  #[must_use]
  pub fn arg<S: AsRef<OsStr>>(mut self, arg: S) -> Self {
    self.args.push(arg.as_ref().to_os_string());
    self
  }

  /// Add multiple arguments to the command.
  #[must_use]
  pub fn args<I>(mut self, args: I) -> Self
  where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
  {
    for elem in args {
      self.args.push(elem.as_ref().to_os_string());
    }
    self
  }

  /// Set a message to display before running the command.
  #[must_use]
  pub fn message<S: AsRef<str>>(mut self, message: S) -> Self {
    self.message = Some(message.as_ref().to_string());
    self
  }

  /// Preserve multiple environment variables from the current environment
  #[must_use]
  pub fn preserve_envs<I, K>(mut self, keys: I) -> Self
  where
    I: IntoIterator<Item = K>,
    K: AsRef<str>,
  {
    for key in keys {
      let key_str = key.as_ref().to_string();
      self.env_vars.insert(key_str, EnvAction::Preserve);
    }
    self
  }

  /// Set an environment variable to a specific value
  #[must_use]
  pub fn set_env<K, V>(mut self, key: K, value: V) -> Self
  where
    K: AsRef<str>,
    V: AsRef<str>,
  {
    self.env_vars.insert(
      key.as_ref().to_string(),
      EnvAction::Set(value.as_ref().to_string()),
    );
    self
  }

  /// Configure environment for Nix and xi operations
  #[must_use]
  pub fn with_required_env(mut self) -> Self {
    // Centralized list of environment variables to preserve
    // This is not a part of Nix's environment, but it might be necessary.
    // nixos-rebuild preserves it, so we do too.
    const PRESERVE_ENV: &[&str] = &[
      "LOCALE_ARCHIVE",
      // PATH needs to be preserved so that xi can invoke CLI utilities.
      "PATH",
      // Make sure NIX_SSHOPTS applies to nix commands that invoke ssh, such as
      // `nix copy`
      "NIX_SSHOPTS",
      // This is relevant for Home-Manager systems
      "HOME_MANAGER_BACKUP_EXT",
      // Preserve other Nix-related environment variables
      // TODO: is this everything we need? Previously we only preserved *some*
      // variables and xi continued to work, but any missing vars might
      // break functionality completely unexpectedly. This list could
      // change at any moment. This better be enough. Ugh.
      "NIX_CONFIG",
      "NIX_PATH",
      "NIX_REMOTE",
      "NIX_SSL_CERT_FILE",
      "NIX_USER_CONF_FILES",
    ];

    // Always explicitly set USER if present
    if let Ok(user) = env::var("USER") {
      self
        .env_vars
        .insert("USER".to_string(), EnvAction::Set(user));
    }

    // Only propagate HOME for non-elevated commands
    if self.elevate.is_none()
      && let Ok(home) = env::var("HOME")
    {
      self
        .env_vars
        .insert("HOME".to_string(), EnvAction::Set(home));
    }

    // INFO: Setting HOME to "" for macos
    // ref: https://github.com/NixOS/nix/blob/d5d7ca01b3dcf48f43819012c580cfb57cb08e47/src/libutil/unix/users.cc#L52
    if self.elevate.is_some() && cfg!(target_os = "macos") {
      self
        .env_vars
        .insert("HOME".to_string(), EnvAction::Set(String::new()));
    }

    // Preserve all variables in PRESERVE_ENV if present
    for &key in PRESERVE_ENV {
      if env::var(key).is_ok() {
        self.env_vars.insert(key.to_string(), EnvAction::Preserve);
      }
    }

    // Explicitly set XI_* variables
    for (key, value) in env::vars() {
      if key.starts_with("XI_") {
        self.env_vars.insert(key, EnvAction::Set(value));
      }
    }

    debug!(
      "Configured envs: {}",
      self
        .env_vars
        .iter()
        .map(|(key, action)| {
          match action {
            EnvAction::Set(value) => format!("{key}={value}"),
            EnvAction::Preserve => format!("{key}=<preserved>"),
            EnvAction::Remove => format!("{key}=<removed>"),
          }
        })
        .collect::<Vec<_>>()
        .join(", ")
    );

    self
  }

  fn apply_env_to_exec(&self, mut cmd: Exec) -> Exec {
    for (key, action) in &self.env_vars {
      match action {
        EnvAction::Set(value) => {
          cmd = cmd.env(key, value);
        },
        EnvAction::Preserve => {
          // Only preserve if present in current environment
          if let Ok(value) = env::var(key) {
            cmd = cmd.env(key, value);
          }
        },
        EnvAction::Remove => {
          // For remove, we'll handle this in the sudo construction
          // by not including it in preserved variables
        },
      }
    }
    cmd
  }

  /// Resolve the elevation command specification. Shared by
  /// `build_sudo_cmd` and `build_sudo_parts`.
  fn resolve_sudo_spec(&self) -> Result<SudoSpec> {
    let elevation_strategy = self
      .elevate
      .as_ref()
      .ok_or_else(|| eyre::eyre!("Command not found for elevation"))?;

    let program_path = elevation_strategy
      .resolve()
      .context("Failed to resolve elevation program")?;

    let program_kind = ElevationProgram::classify(&program_path);

    let mut pre_args = Vec::new();

    // Use XI_SUDO_ASKPASS program for sudo if present, but NOT for
    // Passwordless variant
    if program_kind.supports_askpass()
      && !matches!(elevation_strategy, ElevationStrategy::Passwordless)
      && env::var("XI_SUDO_ASKPASS").is_ok()
    {
      pre_args.push("-A".to_string());
    }

    // Program-specific extra args (e.g. --pty-late for run0)
    for arg in program_kind.extra_args() {
      pre_args.push((*arg).to_string());
    }

    // Sudo-specific opts from XI_SUDOOPTS / NIX_SUDOOPTS
    if program_kind.accepts_sudo_opts() {
      pre_args.extend(get_sudo_opts());
    }

    let env_args = Self::env_assignments(&self.env_vars)
      .into_iter()
      .map(|(key, value)| format!("{key}={value}"))
      .collect();

    Ok(SudoSpec {
      program_path,
      program_kind,
      pre_args,
      env_args,
    })
  }

  /// Resolve `env_vars` to the `(key, value)` pairs that should actually
  /// reach the child, honouring `XI_PRESERVE_ENV` (set to `"0"` to
  /// disable preserving variables marked [`EnvAction::Preserve`]).
  ///
  /// Shared by [`Self::resolve_sudo_spec`] (consumed as bare argv, no
  /// quoting needed) and [`Self::run_elevated_batch`] (shell-quoted,
  /// since those tokens land inside an `sh -c` script).
  fn env_assignments(
    env_vars: &HashMap<String, EnvAction>,
  ) -> Vec<(String, String)> {
    let preserve_env = env::var("XI_PRESERVE_ENV")
      .as_deref()
      .map_or(true, |x| !matches!(x, "0"));

    let mut assignments = Vec::new();
    for (key, action) in env_vars {
      match action {
        EnvAction::Set(value) => assignments.push((key.clone(), value.clone())),
        EnvAction::Preserve if preserve_env => {
          if let Ok(value) = env::var(key) {
            assignments.push((key.clone(), value));
          }
        },
        _ => {},
      }
    }
    assignments
  }

  /// Creates an `Exec` that elevates the program with proper environment
  /// handling.
  fn build_sudo_cmd(&self) -> Result<Exec> {
    let spec = self.resolve_sudo_spec()?;
    let mut cmd = Exec::cmd(&spec.program_path);

    // Set SUDO_ASKPASS env var when askpass is in use
    if spec.program_kind.supports_askpass()
      && !matches!(self.elevate.as_ref(), Some(ElevationStrategy::Passwordless))
      && let Ok(askpass) = env::var("XI_SUDO_ASKPASS")
    {
      cmd = cmd.env("SUDO_ASKPASS", askpass);
    }

    for arg in &spec.pre_args {
      cmd = cmd.arg(arg);
    }

    cmd = cmd.arg("env");
    for arg in &spec.env_args {
      cmd = cmd.arg(arg);
    }

    Ok(cmd)
  }

  #[allow(dead_code, reason = "Kept for symmetry with build_sudo_cmd")]
  fn build_sudo_parts(&self) -> Result<Vec<String>> {
    let spec = self.resolve_sudo_spec()?;
    let mut parts = vec![spec.program_path.to_string_lossy().to_string()];
    parts.extend(spec.pre_args);
    parts.push("env".to_string());
    parts.extend(spec.env_args);
    Ok(parts)
  }

  /// Create a sudo command for self-elevation with proper environment handling
  ///
  /// # Errors
  ///
  /// Returns an error if the current executable path cannot be determined or
  /// sudo command cannot be built.
  pub fn self_elevate_cmd(
    strategy: ElevationStrategy,
  ) -> Result<std::process::Command> {
    let args: Vec<String> = env::args().skip(1).collect();
    Self::self_elevate_cmd_with_args(strategy, args)
  }

  /// Like [`Self::self_elevate_cmd`], but re-executes with `args`
  /// instead of the current process's own argv.
  ///
  /// For a caller that has decided, in-process, on a *different*
  /// invocation to re-run as root than the one the user actually
  /// typed - e.g. `xi deploy`'s bootstrap-adopt turning a bare `xi
  /// deploy` into an explicit `xi deploy --adopt <cwd>` once the
  /// operator confirms it - where [`Self::self_elevate_cmd`]'s own
  /// `env::args()` would still be the bare invocation, silently
  /// discarding that decision across the re-exec.
  ///
  /// # Errors
  ///
  /// Returns an error if the current executable path cannot be determined or
  /// sudo command cannot be built.
  pub fn self_elevate_cmd_with_args<I, S>(
    strategy: ElevationStrategy,
    args: I,
  ) -> Result<std::process::Command>
  where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
  {
    // Get the current executable path
    let current_exe =
      env::current_exe().context("Failed to get current executable path")?;

    // Self-elevation with proper environment handling
    let cmd_builder = Self::new(&current_exe)
      .elevate(Some(strategy))
      .with_required_env();

    let spec = cmd_builder.resolve_sudo_spec()?;
    let mut sudo_parts = vec![spec.program_path.to_string_lossy().to_string()];
    sudo_parts.extend(spec.pre_args);
    sudo_parts.push("env".to_string());
    sudo_parts.extend(spec.env_args);

    // Add the target executable and arguments
    sudo_parts.push(current_exe.to_string_lossy().to_string());
    sudo_parts.extend(args.into_iter().map(|a| a.as_ref().to_string()));

    let mut std_cmd = std::process::Command::new(&sudo_parts[0]);
    if sudo_parts.len() > 1 {
      std_cmd.args(&sudo_parts[1..]);
    }

    // Set SUDO_ASKPASS env var when the resolved program supports it
    if spec.program_kind.supports_askpass()
      && let Ok(askpass) = env::var("XI_SUDO_ASKPASS")
    {
      std_cmd.env("SUDO_ASKPASS", askpass);
    }
    Ok(std_cmd)
  }

  /// Run the configured command.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails to execute or returns a non-zero
  /// exit status.
  ///
  /// # Panics
  ///
  /// Panics if the command result is unexpectedly None.
  pub fn run(&self) -> Result<()> {
    // Prompt for elevation password if needed for remote deployment.
    // Note: Only sudo supports stdin password input. For remote deployments
    // with doas/run0, use --elevation-strategy=passwordless instead.
    let sudo_password = if self.ssh.is_some() && self.elevate.is_some() {
      let host = self.ssh.as_ref().ok_or_else(|| {
        eyre::eyre!("SSH host is None but elevation is required")
      })?;
      if let Some(cached_password) = get_cached_password(host)? {
        Some(cached_password)
      } else {
        let password = prompt::secret(&format!("[sudo] password for {host}:"))
          .context("Failed to read sudo password")?;
        if password.is_empty() {
          bail!("Password cannot be empty");
        }
        let secret_password = SecretString::new(password.into());
        cache_password(host, secret_password.clone())?;
        Some(secret_password)
      }
    } else {
      None
    };

    let cmd = if self.elevate.is_some() && self.ssh.is_none() {
      // Local elevation
      self.build_sudo_cmd()?.arg(&self.command).args(&self.args)
    } else if self.elevate.is_some() && self.ssh.is_some() {
      // Build elevation command for SSH remote deployment
      let elevation_program = self
        .elevate
        .as_ref()
        .ok_or_else(|| {
          eyre::eyre!("Elevation program is None but elevation is required")
        })?
        .resolve()
        .context("Failed to resolve elevation program")?;

      let program_kind = ElevationProgram::classify(&elevation_program);

      let mut elev_cmd = Exec::cmd(&elevation_program);

      // Add program-specific arguments
      if program_kind.supports_stdin_password() {
        elev_cmd = elev_cmd.arg("--prompt=").arg("--stdin");
      }
      if program_kind.accepts_sudo_opts() {
        elev_cmd = elev_cmd.args(get_sudo_opts());
      }
      for arg in program_kind.extra_args() {
        elev_cmd = elev_cmd.arg(*arg);
      }

      // Add env command to handle environment variables
      elev_cmd = elev_cmd.arg("env");
      for (key, action) in &self.env_vars {
        match action {
          EnvAction::Set(value) => {
            let quoted_value =
              shlex::try_quote(value).unwrap_or_else(|_| value.clone().into());
            elev_cmd = elev_cmd.arg(format!("{key}={quoted_value}"));
          },
          EnvAction::Preserve => {
            if let Ok(value) = env::var(key) {
              let quoted_value = shlex::try_quote(&value)
                .unwrap_or_else(|_| value.clone().into());
              elev_cmd = elev_cmd.arg(format!("{key}={quoted_value}"));
            }
          },
          EnvAction::Remove => {},
        }
      }

      elev_cmd.arg(&self.command).args(&self.args)
    } else {
      // No elevation
      self.apply_env_to_exec(Exec::cmd(&self.command).args(&self.args))
    };

    // Configure output redirection based on show_output setting
    let cmd = ssh_wrap(
      if self.show_output {
        cmd.stderr(Redirection::Merge)
      } else {
        cmd.stderr(Redirection::None).stdout(Redirection::None)
      },
      self.ssh.as_deref(),
      sudo_password.as_ref(),
    );

    if let Some(m) = &self.message {
      info!("{m}");
    }

    debug!(?cmd);

    if self.dry {
      return Ok(());
    }

    let msg = self
      .message
      .clone()
      .unwrap_or_else(|| "Command failed".to_string());

    if self.show_output {
      let exit_status = cmd.join().wrap_err(msg.clone())?;
      if !exit_status.success() {
        return Err(eyre::eyre!(format!("{} ({})", msg, exit_status)));
      }
      Ok(())
    } else {
      let res = cmd.capture();
      match res {
        Ok(capture) => {
          let status = &capture.exit_status;
          if !status.success() {
            let stderr = capture.stderr_str();
            if stderr.trim().is_empty() {
              return Err(eyre::eyre!(format!("{} ({})", msg, status)));
            }
            return Err(eyre::eyre!(format!(
              "{} ({})\nstderr:\n{}",
              msg, status, stderr
            )));
          }
          Ok(())
        },
        Err(e) => Err(e).wrap_err(msg),
      }
    }
  }

  /// Join `steps`' argv (each with its own per-step env assignments)
  /// into a single `&&`-chained `sh -c` script, so each step's own
  /// shell token is independently quoted. Shared by
  /// [`Self::build_elevated_batch_cmd`] and its tests.
  fn elevated_batch_script(steps: &[Self]) -> String {
    let mut script_parts = Vec::with_capacity(steps.len());
    for step in steps {
      let mut tokens = Vec::new();

      for (key, value) in Self::env_assignments(&step.env_vars) {
        let quoted =
          shlex::try_quote(&value).unwrap_or_else(|_| value.clone().into());
        tokens.push(format!("{key}={quoted}"));
      }

      let command_str = step.command.to_string_lossy();
      tokens.push(
        shlex::try_quote(&command_str)
          .unwrap_or_else(|_| command_str.clone())
          .into_owned(),
      );
      for arg in &step.args {
        let arg_str = arg.to_string_lossy();
        tokens.push(
          shlex::try_quote(&arg_str)
            .unwrap_or_else(|_| arg_str.clone())
            .into_owned(),
        );
      }

      script_parts.push(tokens.join(" "));
    }
    script_parts.join(" && ")
  }

  /// Build the single elevated `sh -c` [`Exec`] for `steps`, using the
  /// first step's elevation strategy. Callers must have already
  /// checked `steps` is non-empty and its first step is elevated.
  fn build_elevated_batch_cmd(steps: &[Self]) -> Result<Exec> {
    let first = &steps[0];
    let spec = first.resolve_sudo_spec()?;
    let script = Self::elevated_batch_script(steps);

    let mut cmd = Exec::cmd(&spec.program_path);

    if spec.program_kind.supports_askpass()
      && !matches!(
        first.elevate.as_ref(),
        Some(ElevationStrategy::Passwordless)
      )
      && let Ok(askpass) = env::var("XI_SUDO_ASKPASS")
    {
      cmd = cmd.env("SUDO_ASKPASS", askpass);
    }

    for arg in &spec.pre_args {
      cmd = cmd.arg(arg);
    }
    Ok(cmd.arg("sh").arg("-c").arg(&script))
  }

  /// Run several related local commands that each need the same
  /// elevation as ONE elevation prompt, instead of one per command.
  ///
  /// A `nixos`/`darwin`/`system-manager` activation is really a short
  /// sequence of root-only steps (set the system profile, then run
  /// `switch-to-configuration`/`activate`). Calling [`Self::run`] on
  /// each separately spawns a fresh `sudo`/`doas`/`pkexec` per step;
  /// with a GUI askpass or Touch ID (`pam_tid`) that shows as a
  /// separate popup per step rather than once for the whole
  /// activation, since those typically re-prompt per invocation even
  /// within sudo's own timestamp cache window. This instead joins the
  /// steps' argv (each with its own per-step env assignments) into a
  /// single `sh -c 'step1 && step2 && ...'` script and wraps *that* in
  /// one elevation invocation, so a failing step aborts the rest
  /// exactly as the sequential `?`-chained calls did.
  ///
  /// If the first step isn't elevated, elevation wasn't needed for
  /// this run (already root, `--elevation-strategy=none`, etc.) -
  /// every step is expected to share that, so each runs via
  /// [`Self::run`] directly rather than through an elevation program
  /// at all.
  ///
  /// # Errors
  ///
  /// Returns an error if the elevation program cannot be resolved, if
  /// any step's command/args contain invalid UTF-8, or if the combined
  /// script (or, when unelevated, any individual step) exits non-zero.
  pub fn run_elevated_batch(steps: &[Self]) -> Result<()> {
    let Some(first) = steps.first() else {
      return Ok(());
    };

    if first.elevate.is_none() {
      for step in steps {
        step.run()?;
      }
      return Ok(());
    }

    let dry = steps.iter().any(|step| step.dry);
    let show_output = steps.iter().any(|step| step.show_output);

    for step in steps {
      if let Some(m) = &step.message {
        info!("{m}");
      }
    }

    let cmd = Self::build_elevated_batch_cmd(steps)?;

    let cmd = if show_output {
      cmd.stderr(Redirection::Merge)
    } else {
      cmd.stderr(Redirection::None).stdout(Redirection::None)
    };

    debug!(?cmd);

    if dry {
      return Ok(());
    }

    let msg = "Elevated batch command failed".to_string();

    if show_output {
      let exit_status = cmd.join().wrap_err(msg.clone())?;
      if !exit_status.success() {
        return Err(eyre::eyre!(format!("{} ({})", msg, exit_status)));
      }
      Ok(())
    } else {
      match cmd.capture() {
        Ok(capture) => {
          let status = &capture.exit_status;
          if !status.success() {
            let stderr = capture.stderr_str();
            if stderr.trim().is_empty() {
              return Err(eyre::eyre!(format!("{} ({})", msg, status)));
            }
            return Err(eyre::eyre!(format!(
              "{} ({})\nstderr:\n{}",
              msg, status, stderr
            )));
          }
          Ok(())
        },
        Err(e) => Err(e).wrap_err(msg),
      }
    }
  }

  /// Run the configured command and capture its output.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails to execute.
  pub fn run_capture(&self) -> Result<Option<String>> {
    let cmd = self.apply_env_to_exec(
      Exec::cmd(&self.command)
        .args(&self.args)
        .stderr(Redirection::None)
        .stdout(Redirection::Pipe),
    );

    if let Some(m) = &self.message {
      info!("{m}");
    }

    debug!(?cmd);

    if self.dry {
      return Ok(None);
    }
    Ok(Some(cmd.capture()?.stdout_str()))
  }
}

#[derive(Debug)]
pub struct Build {
  message:     Option<String>,
  installable: Installable,
  extra_args:  Vec<OsString>,
  elevate:     Option<ElevationStrategy>,
}

impl Build {
  #[must_use]
  pub const fn new(installable: Installable) -> Self {
    Self {
      message: None,
      installable,
      extra_args: vec![],
      elevate: None,
    }
  }

  /// Run the build itself under elevation.
  ///
  /// Needed when the installable resolves through a path only root can
  /// read - a system scope's managed sources clone
  /// (`/var/lib/xi/sources`, intentionally `0750 root:xi-status` so an
  /// unprivileged caller cannot tamper with what it fetches from) is
  /// the case this exists for: Nix's own `git+file` fetcher refuses to
  /// open a repository it does not own (libgit2's dubious-ownership
  /// check), which an unprivileged build hits before it ever gets to
  /// evaluate anything.
  ///
  /// When set, [`Self::run`] does not run `nix build` (optionally
  /// piped through `nom`) directly - it delegates to [`Command`]'s own
  /// elevation machinery instead, which has no concept of the `nom`
  /// pipeline. An elevated build's output is nix's own plain, streamed
  /// build log, not nix-output-monitor's formatting.
  #[must_use]
  pub fn elevate(mut self, elevate: Option<ElevationStrategy>) -> Self {
    self.elevate = elevate;
    self
  }

  #[must_use]
  pub fn message<S: AsRef<str>>(mut self, message: S) -> Self {
    self.message = Some(message.as_ref().to_string());
    self
  }

  #[must_use]
  pub fn extra_arg<S: AsRef<OsStr>>(mut self, arg: S) -> Self {
    self.extra_args.push(arg.as_ref().to_os_string());
    self
  }

  #[must_use]
  pub fn extra_args<I>(mut self, args: I) -> Self
  where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
  {
    for elem in args {
      self.extra_args.push(elem.as_ref().to_os_string());
    }
    self
  }

  #[must_use]
  pub fn passthrough(self, passthrough: &NixBuildPassthroughArgs) -> Self {
    self.extra_args(passthrough.generate_passthrough_args())
  }

  /// Run the build command.
  ///
  /// The stream is **parsed**, not forwarded: bead xi-w0ie. Task 10.1 took
  /// the `nom` pipe out and left this site streaming raw nix at the
  /// terminal, which made `xi-nixlog` a model of a stream no invocation
  /// read. [`crate::nixlog::run_live`] is the reader; nix's message blocks go
  /// through it byte-exact and everything else becomes a
  /// [`Session`](xi_nixlog::Session).
  ///
  /// `monitor` is the live region, and it arrives from the composition
  /// root rather than being built here: `xi-live` is a renderer, so only
  /// the root may name one, and `xi os`, `xi home` and `xi darwin` thread
  /// it down to this call. `None` is the pipe, the file and the CI log,
  /// and that path appends through `sink` byte-for-byte as it did before
  /// there was a region.
  ///
  /// The session is still dropped, and now for a reason that holds: what
  /// draws is the monitor, fed line by line as the stream arrives, so a
  /// [`Session`](xi_nixlog::Session) handed back after the build ended
  /// would reach nothing the monitor had not already been told.
  ///
  /// **The elevated path is not parsed**, and that is unchanged rather
  /// than overlooked. [`Self::run_elevated`] hands the invocation to
  /// [`Command`]'s elevation machinery, whose stream belongs to `sudo` as
  /// much as to nix; [`Self::elevate`]'s own doc comment has said since
  /// before this change that an elevated build's output is "nix's own
  /// plain, streamed build log". Reading it means reading a pipe a prompt
  /// may be waiting on, which is a different problem from this one.
  ///
  /// # Errors
  ///
  /// Returns an error if the build command fails to execute.
  pub fn run(
    &self,
    sink: &Sink,
    monitor: Option<&mut dyn crate::nixlog::Monitor>,
  ) -> Result<()> {
    if let Some(m) = &self.message {
      info!("{m}");
    }

    if let Some(strategy) = self.elevate.clone() {
      // The region is dropped unfinished, and that costs nothing: a
      // region reserves rows as a number and writes no byte until its
      // first frame, so one handed to a path that never feeds it leaves
      // the terminal exactly as it found it. Measured, not assumed -
      // opening a `Driver` and dropping it emits zero bytes.
      return self.run_elevated(strategy);
    }

    let installable_args = self.installable.to_args();

    let base_command = NixCommand::new(CommandKind::Build)
      .print_build_logs(false)
      .args(&installable_args)
      .args(&self.extra_args)
      .to_exec();

    // No nom. Task 10.1, decision-nom.md: nom owns the stream
    // exclusively and cannot be asked to render less, so coexisting
    // with xi's own live view means printing the build twice. The
    // retention is that nom stays on PATH as an operator-invoked
    // tool; what goes is xi piping into it.
    //
    // What replaced it is xi reading the stream itself, which is the
    // other half of that decision: "One process can be the reader."
    crate::nixlog::run_live(base_command, sink, monitor)?;

    Ok(())
  }

  /// [`Self::run`]'s elevated path: the same `nix build` invocation
  /// [`NixCommand`] would have produced unelevated, run through
  /// [`Command`]'s own elevation machinery so the sudo/doas/pkexec
  /// prompt actually happens. `into_parts` is what keeps the two paths
  /// from drifting apart: same binary, same argv, same env, decided in
  /// exactly one place ([`NixCommand`] itself).
  fn run_elevated(&self, strategy: ElevationStrategy) -> Result<()> {
    let installable_args = self.installable.to_args();
    let (binary, args, env) = NixCommand::new(CommandKind::Build)
      .print_build_logs(false)
      .args(&installable_args)
      .args(&self.extra_args)
      .into_parts();

    let mut cmd = Command::new(binary)
      .args(args)
      .elevate(Some(strategy))
      .with_required_env();
    for (key, value) in env {
      cmd = cmd.set_env(
        key.to_string_lossy().as_ref(),
        value.to_string_lossy().as_ref(),
      );
    }
    cmd.show_output(true).run()
  }
}

#[derive(Debug, Error)]
// `{0}`, not `{0:?}`. `subprocess::ExitStatus` has a `Display` that
// writes "exit code 1" or "signal 9"; its `Debug` writes
// `ExitStatus(Exited(1))`. Measuring task 10.2 found the Debug form on
// the last line of 18 of the 39 failing corpus captures, which is a Rust
// value shown to someone who wanted to know why their build failed.
//
// A first pass at this bead wrote a local helper matching on `code()`
// and `signal()` by hand. That was a second vocabulary for something the
// dependency already names, and it would have drifted from upstream the
// first time the crate added a case. Deleted.
#[error("the command failed: {0}")]
pub struct ExitError(ExitStatus);

impl ExitError {
  #[must_use]
  pub const fn new(status: ExitStatus) -> Self {
    Self(status)
  }
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::unreachable,
    reason = "Fine in tests"
  )]
  use std::{env, ffi::OsString};

  use serial_test::serial;

  use super::*;
  use crate::test_utils::EnvGuard;

  #[test]
  fn test_env_action_variants() {
    // Test that all EnvAction variants are correctly created
    let set_action = EnvAction::Set("test_value".to_string());
    let preserve_action = EnvAction::Preserve;
    let remove_action = EnvAction::Remove;

    match set_action {
      EnvAction::Set(val) => assert_eq!(val, "test_value"),
      _ => unreachable!("Expected Set variant"),
    }

    assert!(matches!(preserve_action, EnvAction::Preserve));
    assert!(matches!(remove_action, EnvAction::Remove));
  }

  #[test]
  fn test_command_new() {
    let cmd = Command::new("test-command");

    assert_eq!(cmd.command, OsString::from("test-command"));
    assert!(!cmd.dry);
    assert!(cmd.message.is_none());
    assert!(cmd.args.is_empty());
    assert!(cmd.elevate.is_none());
    assert!(cmd.ssh.is_none());
    assert!(!cmd.show_output);
    assert!(cmd.env_vars.is_empty());
  }

  #[test]
  fn test_command_builder_pattern() {
    let cmd = Command::new("test")
      .dry(true)
      .show_output(true)
      .elevate(Some(ElevationStrategy::Force("sudo")))
      .message("test message")
      .arg("arg1")
      .args(["arg2", "arg3"]);

    assert!(cmd.dry);
    assert!(cmd.show_output);
    assert_eq!(cmd.elevate, Some(ElevationStrategy::Force("sudo")));
    assert_eq!(cmd.message, Some("test message".to_string()));
    assert_eq!(cmd.args, vec![
      OsString::from("arg1"),
      OsString::from("arg2"),
      OsString::from("arg3")
    ]);
  }

  #[test]
  fn test_preserve_envs() {
    let cmd = Command::new("test").preserve_envs(["VAR1", "VAR2", "VAR3"]);

    assert_eq!(cmd.env_vars.len(), 3);
    assert!(matches!(
      cmd.env_vars.get("VAR1"),
      Some(EnvAction::Preserve)
    ));
    assert!(matches!(
      cmd.env_vars.get("VAR2"),
      Some(EnvAction::Preserve)
    ));
    assert!(matches!(
      cmd.env_vars.get("VAR3"),
      Some(EnvAction::Preserve)
    ));
  }

  #[test]
  #[serial]
  fn test_with_required_env_home_user() {
    let _home_guard = EnvGuard::new("HOME", "/test/home");
    let _user_guard = EnvGuard::new("USER", "testuser");

    let cmd = Command::new("test").with_required_env();

    // Should preserve HOME and USER as Set actions
    assert!(
      matches!(cmd.env_vars.get("HOME"), Some(EnvAction::Set(val)) if val == "/test/home")
    );
    assert!(
      matches!(cmd.env_vars.get("USER"), Some(EnvAction::Set(val)) if val == "testuser")
    );

    // Should preserve all Nix-related variables if present
    for key in [
      "PATH",
      "NIX_CONFIG",
      "NIX_PATH",
      "NIX_REMOTE",
      "NIX_SSHOPTS",
      "NIX_SSL_CERT_FILE",
      "NIX_USER_CONF_FILES",
      "LOCALE_ARCHIVE",
      "HOME_MANAGER_BACKUP_EXT",
    ] {
      if cmd.env_vars.contains_key(key) {
        assert!(matches!(cmd.env_vars.get(key), Some(EnvAction::Preserve)));
      }
    }
  }

  #[test]
  #[serial]
  fn test_with_required_env_missing_home_user() {
    // Test behavior when HOME/USER are not set
    unsafe {
      env::remove_var("HOME");
      env::remove_var("USER");
    }

    let cmd = Command::new("test").with_required_env();

    // Should not have HOME or USER in env_vars if they're not set
    assert!(!cmd.env_vars.contains_key("HOME"));
    assert!(!cmd.env_vars.contains_key("USER"));

    // Should preserve Nix-related variables if present
    for key in [
      "PATH",
      "NIX_CONFIG",
      "NIX_PATH",
      "NIX_REMOTE",
      "NIX_SSHOPTS",
      "NIX_SSL_CERT_FILE",
      "NIX_USER_CONF_FILES",
      "LOCALE_ARCHIVE",
      "HOME_MANAGER_BACKUP_EXT",
    ] {
      if let Some(action) = cmd.env_vars.get(key) {
        assert!(matches!(action, EnvAction::Preserve));
      }
    }
  }

  #[test]
  #[serial]
  fn test_with_required_env_xi_vars() {
    let _guard1 = EnvGuard::new("XI_TEST_VAR", "test_value");
    let _guard2 = EnvGuard::new("XI_ANOTHER_VAR", "another_value");
    let _guard3 = EnvGuard::new("NOT_XI_VAR", "should_not_be_included");

    let cmd = Command::new("test").with_required_env();

    // Should include XI_* variables as Set actions
    assert!(
      matches!(cmd.env_vars.get("XI_TEST_VAR"), Some(EnvAction::Set(val)) if val == "test_value")
    );
    assert!(
      matches!(cmd.env_vars.get("XI_ANOTHER_VAR"), Some(EnvAction::Set(val)) if val == "another_value")
    );

    // Should not include non-xi variables
    assert!(!cmd.env_vars.contains_key("NOT_XI_VAR"));
  }

  #[test]
  #[serial]
  fn test_combined_env_methods() {
    let _home_guard = EnvGuard::new("HOME", "/test/home");
    let _xi_guard = EnvGuard::new("XI_TEST", "xi_value");

    let cmd = Command::new("test")
      .with_required_env()
      .preserve_envs(["EXTRA_VAR"]);

    // Should have HOME from with_nix_env
    assert!(
      matches!(cmd.env_vars.get("HOME"), Some(EnvAction::Set(val)) if val == "/test/home")
    );

    // Should have XI variables from with_required_env
    assert!(
      matches!(cmd.env_vars.get("XI_TEST"), Some(EnvAction::Set(val)) if val == "xi_value")
    );

    // Should have Nix variables preserved
    assert!(matches!(
      cmd.env_vars.get("PATH"),
      Some(EnvAction::Preserve)
    ));

    // Should have extra preserved variable
    assert!(matches!(
      cmd.env_vars.get("EXTRA_VAR"),
      Some(EnvAction::Preserve)
    ));
  }

  #[test]
  fn test_env_vars_override_behavior() {
    let mut cmd = Command::new("test");

    // First add a variable as Preserve
    cmd
      .env_vars
      .insert("TEST_VAR".to_string(), EnvAction::Preserve);
    assert!(matches!(
      cmd.env_vars.get("TEST_VAR"),
      Some(EnvAction::Preserve)
    ));

    // Then override it as Set
    cmd.env_vars.insert(
      "TEST_VAR".to_string(),
      EnvAction::Set("new_value".to_string()),
    );
    assert!(
      matches!(cmd.env_vars.get("TEST_VAR"), Some(EnvAction::Set(val)) if val == "new_value")
    );
  }

  #[test]
  fn test_build_sudo_cmd_basic() {
    let cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));
    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");

    // Platform-agnostic: 'sudo' may be a full path or just the program name.
    // Accept any command line where a token ends with 'sudo'.
    let cmdline = sudo_exec.to_cmdline_lossy();
    assert!(cmdline.split_whitespace().any(|tok| tok.ends_with("sudo")));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_preserve_vars() {
    let _preserve_env_guard = EnvGuard::new("XI_PRESERVE_ENV", "1");
    let _var1_guard = EnvGuard::new("VAR1", "1");
    let _var2_guard = EnvGuard::new("VAR2", "2");

    let cmd = Command::new("test")
      .preserve_envs(["VAR1", "VAR2"])
      .elevate(Some(ElevationStrategy::Force("sudo")));

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    assert!(cmdline.contains("env"));
    assert!(cmdline.contains("VAR1=1"));
    assert!(cmdline.contains("VAR2=2"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_preserve_vars_disabled() {
    let _preserve_env_guard = EnvGuard::new("XI_PRESERVE_ENV", "0");
    let _var1_guard = EnvGuard::new("VAR1", "1");
    let _var2_guard = EnvGuard::new("VAR2", "2");

    let cmd = Command::new("test")
      .preserve_envs(["VAR1", "VAR2"])
      .elevate(Some(ElevationStrategy::Force("sudo")));

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    assert!(cmdline.contains("env"));
    assert!(!cmdline.contains("VAR1=1"));
    assert!(!cmdline.contains("VAR2=2"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_set_vars() {
    let mut cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));
    cmd.env_vars.insert(
      "TEST_VAR".to_string(),
      EnvAction::Set("test_value".to_string()),
    );

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    // Should contain env command with variable
    assert!(cmdline.contains("env"));
    assert!(cmdline.contains("TEST_VAR=test_value"));
  }

  #[test]
  fn test_elevation_strategy_passwordless_resolves() {
    let strategy = ElevationStrategy::Passwordless;
    let result = strategy.resolve();

    // Passwordless should resolve to an elevation program just like Auto
    assert!(result.is_ok());
    let program = result.unwrap();
    assert!(!program.as_os_str().is_empty());
  }

  #[test]
  fn test_elevation_strategy_arg_program_prefix_parsing() {
    let parsed = "program:/path/to/bin".parse::<ElevationStrategyArg>();
    assert!(parsed.is_ok());
    match parsed.unwrap() {
      ElevationStrategyArg::Program(path) => {
        assert_eq!(path, PathBuf::from("/path/to/bin"));
      },
      _ => unreachable!("Expected Program variant"),
    }
  }

  #[test]
  fn test_build_sudo_cmd_force_no_stdin() {
    let cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));

    let sudo_exec =
      cmd.build_sudo_cmd().expect("build_sudo_cmd should succeed");
    let cmdline = sudo_exec.to_cmdline_lossy();

    // Force("sudo") uses regular sudo without --stdin or --prompt flags
    assert!(cmdline.contains("sudo"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_remove_vars() {
    let _preserve_guard = EnvGuard::new("VAR_TO_PRESERVE", "preserve");
    let _remove_guard = EnvGuard::new("VAR_TO_REMOVE", "remove");

    let mut cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));
    cmd
      .env_vars
      .insert("VAR_TO_PRESERVE".to_string(), EnvAction::Preserve);
    cmd
      .env_vars
      .insert("VAR_TO_REMOVE".to_string(), EnvAction::Remove);

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    assert!(cmdline.contains("env"));
    assert!(cmdline.contains("VAR_TO_PRESERVE=preserve"));
    assert!(!cmdline.contains("VAR_TO_REMOVE"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_askpass() {
    let _guard = EnvGuard::new("XI_SUDO_ASKPASS", "/path/to/askpass");

    let cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));
    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    // Should contain -A flag for askpass
    assert!(cmdline.contains("-A"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_env_added_once() {
    let _preserve_guard = EnvGuard::new("PRESERVE_VAR", "preserve");

    let mut cmd =
      Command::new("test").elevate(Some(ElevationStrategy::Force("sudo")));
    cmd.env_vars.insert(
      "TEST_VAR1".to_string(),
      EnvAction::Set("value1".to_string()),
    );
    cmd.env_vars.insert(
      "TEST_VAR2".to_string(),
      EnvAction::Set("value2".to_string()),
    );
    cmd
      .env_vars
      .insert("PRESERVE_VAR".to_string(), EnvAction::Preserve);

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    // Count occurrences of "env" in the command line
    let env_count = cmdline.matches(" env ").count()
      + usize::from(cmdline.starts_with("env "))
      + usize::from(cmdline.ends_with(" env"));

    // Should contain env command exactly once when there are explicit
    // environment variables
    assert_eq!(
      env_count, 1,
      "env command should appear exactly once in: {cmdline}"
    );

    // Should contain our explicit environment variables
    assert!(cmdline.contains("TEST_VAR1=value1"));
    assert!(cmdline.contains("TEST_VAR2=value2"));
    // and the preserved too
    assert!(cmdline.contains("PRESERVE_VAR=preserve"));
  }

  #[test]
  #[serial]
  fn test_build_sudo_cmd_with_nix_config_spaces() {
    let _nix_config_guard = EnvGuard::new(
      "NIX_CONFIG",
      "access-tokens = github.com=ghp_11111aaaaa22222bbbbb",
    );

    let cmd = Command::new("test")
      .elevate(Some(ElevationStrategy::Force("sudo")))
      .with_required_env();

    let sudo_exec = cmd
      .build_sudo_cmd()
      .expect("build_sudo_cmd should succeed in test");
    let cmdline = sudo_exec.to_cmdline_lossy();

    // Should contain the NIX_CONFIG variable with proper quoting
    // shlex::quote will use single quotes for values with spaces
    assert!(cmdline.contains(
      "'NIX_CONFIG=access-tokens = github.com=ghp_11111aaaaa22222bbbbb'"
    ));

    // The important thing is that NIX_CONFIG appears properly quoted,
    // which prevents shell parsing issues
    assert!(cmdline.contains("'NIX_CONFIG="));
  }

  #[test]
  fn test_elevated_batch_joins_steps_into_one_sudo_invocation() {
    let steps = vec![
      Command::new("/bin/one")
        .arg("a")
        .elevate(Some(ElevationStrategy::Force("sudo"))),
      Command::new("/bin/two")
        .arg("b")
        .elevate(Some(ElevationStrategy::Force("sudo"))),
    ];

    let exec = Command::build_elevated_batch_cmd(&steps)
      .expect("build_elevated_batch_cmd should succeed in test");
    let cmdline = exec.to_cmdline_lossy();

    // Exactly one sudo invocation...
    assert_eq!(
      cmdline
        .split_whitespace()
        .filter(|t| t.ends_with("sudo"))
        .count(),
      1
    );
    // ...wrapping a single script that chains both steps with `&&`.
    assert!(cmdline.contains("/bin/one a && /bin/two b"));
  }

  #[test]
  fn test_elevated_batch_script_quotes_each_step_independently() {
    let steps = vec![
      Command::new("/bin/one").arg("has space"),
      Command::new("/bin/two").set_env("KEY", "value with space"),
    ];

    let script = Command::elevated_batch_script(&steps);
    assert_eq!(
      script,
      "/bin/one 'has space' && KEY='value with space' /bin/two"
    );
  }

  #[test]
  fn test_run_elevated_batch_without_elevation_runs_each_step() {
    // No elevation set: run_elevated_batch must not require (or
    // resolve) an elevation program at all.
    let steps = [
      Command::new("true").dry(true),
      Command::new("true").dry(true),
    ];
    Command::run_elevated_batch(&steps)
      .expect("unelevated batch should just run each step");
  }

  #[test]
  fn test_run_elevated_batch_empty_is_noop() {
    Command::run_elevated_batch(&[]).expect("an empty batch should be a no-op");
  }

  #[test]
  fn test_build_new() {
    let installable = Installable::Flake {
      reference: "github:user/repo".to_string(),
      attribute: vec!["package".to_string()],
    };

    let build = Build::new(installable.clone());

    assert!(build.message.is_none());
    assert_eq!(build.installable.to_args(), installable.to_args());
    assert!(build.extra_args.is_empty());
    assert!(build.elevate.is_none());
  }

  #[test]
  fn test_build_elevate_sets_the_strategy() {
    let installable = Installable::Flake {
      reference: "github:user/repo".to_string(),
      attribute: vec!["package".to_string()],
    };

    let build =
      Build::new(installable).elevate(Some(ElevationStrategy::Force("sudo")));

    assert_eq!(build.elevate, Some(ElevationStrategy::Force("sudo")));
  }

  #[test]
  fn test_build_builder_pattern() {
    let installable = Installable::Flake {
      reference: "github:user/repo".to_string(),
      attribute: vec!["package".to_string()],
    };

    let build = Build::new(installable)
      .message("Building package")
      .extra_arg("--verbose")
      .extra_args(["--option", "setting", "value"]);

    assert_eq!(build.message, Some("Building package".to_string()));
    assert_eq!(build.extra_args, vec![
      OsString::from("--verbose"),
      OsString::from("--option"),
      OsString::from("setting"),
      OsString::from("value")
    ]);
  }

  #[test]
  fn test_ssh_wrap_with_ssh() {
    let cmd = subprocess::Exec::cmd("echo").arg("hello");
    let wrapped = ssh_wrap(cmd, Some("user@host"), None);

    let cmdline = wrapped.to_cmdline_lossy();
    assert!(cmdline.starts_with("ssh"));
    assert!(cmdline.contains("-T"));
    assert!(cmdline.contains("user@host"));
  }

  #[test]
  fn test_ssh_wrap_without_ssh() {
    let cmd = subprocess::Exec::cmd("echo").arg("hello");
    let expected = cmd.to_cmdline_lossy();
    let wrapped = ssh_wrap(cmd, None, None);

    // Should return the original command unchanged
    assert_eq!(wrapped.to_cmdline_lossy(), expected);
  }

  #[test]
  fn test_ssh_wrap_with_password() {
    let cmd = subprocess::Exec::cmd("echo").arg("hello");
    let password = SecretString::new("testpass".into());
    let wrapped = ssh_wrap(cmd, Some("user@host"), Some(&password));

    let cmdline = wrapped.to_cmdline_lossy();
    assert!(cmdline.starts_with("ssh"));
    assert!(cmdline.contains("-T"));
    assert!(cmdline.contains("user@host"));
  }

  #[test]
  fn test_parse_cmdline_simple() {
    let result = shlex::split("cmd arg1 arg2 arg3").unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg1", "arg2", "arg3"]);
  }

  #[test]
  fn test_parse_cmdline_with_single_quotes() {
    let result = shlex::split("cmd 'arg with spaces' arg2").unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg with spaces", "arg2"]);
  }

  #[test]
  fn test_parse_cmdline_with_double_quotes() {
    let result =
      shlex::split(r#"cmd "arg with spaces" arg2"#).unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg with spaces", "arg2"]);
  }

  #[test]
  fn test_parse_cmdline_mixed_quotes() {
    let result = shlex::split(r#"cmd 'single quoted' "double quoted" normal"#)
      .unwrap_or_default();
    assert_eq!(result, vec![
      "cmd",
      "single quoted",
      "double quoted",
      "normal"
    ]);
  }

  #[test]
  fn test_parse_cmdline_with_equals_in_quotes() {
    let result = shlex::split("sudo env 'PATH=/path/with spaces' /bin/cmd")
      .unwrap_or_default();
    assert_eq!(result, vec![
      "sudo",
      "env",
      "PATH=/path/with spaces",
      "/bin/cmd"
    ]);
  }

  #[test]
  fn test_parse_cmdline_multiple_spaces() {
    let result = shlex::split("cmd    arg1     arg2").unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg1", "arg2"]);
  }

  #[test]
  fn test_parse_cmdline_leading_trailing_spaces() {
    let result = shlex::split("  cmd arg1 arg2  ").unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg1", "arg2"]);
  }

  #[test]
  fn test_parse_cmdline_empty_string() {
    let result = shlex::split("").unwrap_or_default();
    assert_eq!(result, Vec::<String>::default());
  }

  #[test]
  fn test_parse_cmdline_only_spaces() {
    let result = shlex::split("   ").unwrap_or_default();
    assert_eq!(result, Vec::<String>::default());
  }

  #[test]
  fn test_parse_cmdline_realistic_sudo() {
    let cmdline =
      r"/usr/bin/sudo env 'PATH=/path with spaces' /usr/bin/xi clean all";
    let result = shlex::split(cmdline).unwrap_or_default();
    assert_eq!(result, vec![
      "/usr/bin/sudo",
      "env",
      "PATH=/path with spaces",
      "/usr/bin/xi",
      "clean",
      "all"
    ]);
  }

  #[test]
  #[serial]
  fn test_apply_env_to_exec() {
    let _guard = EnvGuard::new("EXISTING_VAR", "existing_value");

    let mut cmd = Command::new("test");
    cmd.env_vars.insert(
      "SET_VAR".to_string(),
      EnvAction::Set("set_value".to_string()),
    );
    cmd
      .env_vars
      .insert("EXISTING_VAR".to_string(), EnvAction::Preserve);
    cmd
      .env_vars
      .insert("MISSING_VAR".to_string(), EnvAction::Preserve);
    cmd
      .env_vars
      .insert("REMOVE_VAR".to_string(), EnvAction::Remove);

    let exec = subprocess::Exec::cmd("echo");
    let result = cmd.apply_env_to_exec(exec);

    // We *can't* easily test the exact environment variables set on Exec,
    // but we *can* verify the method doesn't panic and returns an Exec
    let cmdline = result.to_cmdline_lossy();
    assert!(
      cmdline.contains("echo"),
      "Command line should contain 'echo': {cmdline}"
    );
  }

  #[test]
  fn an_exit_status_reads_as_a_code_not_as_a_rust_value() {
    // This test asserted `contains("Command exited with status")` until
    // bead xi-1r9b, which is the string that carried
    // `ExitStatus(Exited(1))` onto the last line of 19 of the 39 failing
    // corpus captures. It passed throughout, because it pinned the
    // prefix and never looked at the value.
    let exit_status = subprocess::Exec::cmd("false")
      .join()
      .expect("failed to run 'false'");
    let rendered = format!("{}", ExitError(exit_status));

    // What an operator can act on.
    assert!(rendered.contains("exit code 1"), "{rendered}");

    // And the guard that is the actual point of this test: the Debug
    // form must not come back. Without this half, `{0:?}` could be
    // restored and the assertion above would still pass, because Debug
    // also contains the digit.
    assert!(
      !rendered.contains("ExitStatus("),
      "the Rust value is back on an operator's screen: {rendered}"
    );
  }

  #[test]
  fn a_killed_command_reads_as_a_signal() {
    // The second branch of the upstream `Display`, which a status from
    // `false` never reaches. Without this, "killed by a signal" would be
    // untested and a change there would be invisible.
    let status = subprocess::Exec::cmd("sh")
      .arg("-c")
      .arg("kill -9 $$")
      .join()
      .expect("failed to run the shell");
    let rendered = format!("{}", ExitError(status));

    assert!(rendered.contains("signal 9"), "{rendered}");
    assert!(!rendered.contains("ExitStatus("), "{rendered}");
  }

  #[test]
  fn test_env_action_debug() {
    let set_action = EnvAction::Set("value".to_string());
    let preserve_action = EnvAction::Preserve;
    let remove_action = EnvAction::Remove;

    // Test that Debug is implemented (this will compile-fail if not)
    let _debug_set = format!("{set_action:?}");
    let _debug_preserve = format!("{preserve_action:?}");
    let _debug_remove = format!("{remove_action:?}");
  }

  #[test]
  fn test_env_action_clone() {
    let original = EnvAction::Set("value".to_string());
    let cloned = original.clone();

    match (original, cloned) {
      (EnvAction::Set(orig_val), EnvAction::Set(cloned_val)) => {
        assert_eq!(orig_val, cloned_val);
      },
      #[allow(clippy::unreachable, reason = "Should never happen")]
      _ => unreachable!("Clone should preserve variant and value"),
    }
  }

  #[test]
  fn test_parse_cmdline_escaped_quotes() {
    // shlex handles backslash escapes within double quotes
    let result =
      shlex::split(r#"cmd "arg with \"escaped\" quotes""#).unwrap_or_default();
    assert_eq!(result, vec!["cmd", r#"arg with "escaped" quotes"#]);
  }

  #[test]
  fn test_parse_cmdline_nested_quotes() {
    // Single quotes inside double quotes are preserved literally
    let result = shlex::split(r#"cmd "it's a test""#).unwrap_or_default();
    assert_eq!(result, vec!["cmd", "it's a test"]);
  }

  #[test]
  fn test_parse_cmdline_backslash_outside_quotes() {
    // Backslash escapes space outside quotes
    let result = shlex::split(r"cmd arg\ with\ space").unwrap_or_default();
    assert_eq!(result, vec!["cmd", "arg with space"]);
  }

  #[test]
  fn test_parse_cmdline_nix_store_paths() {
    // Typical nix store paths should work
    let result = shlex::split(
      "/nix/store/abc123-foo/bin/cmd --flag /nix/store/def456-bar",
    )
    .unwrap_or_default();
    assert_eq!(result, vec![
      "/nix/store/abc123-foo/bin/cmd",
      "--flag",
      "/nix/store/def456-bar"
    ]);
  }

  #[test]
  fn test_parse_cmdline_env_vars_in_quotes() {
    // Environment variable syntax should be preserved
    let result =
      shlex::split(r#"env "PATH=$HOME/bin:$PATH" cmd"#).unwrap_or_default();
    assert_eq!(result, vec!["env", "PATH=$HOME/bin:$PATH", "cmd"]);
  }

  #[test]
  fn test_parse_cmdline_unclosed_quote_returns_none() {
    // shlex returns None for unclosed quotes, we return empty vec
    let result = shlex::split("cmd 'unclosed").unwrap_or_default();
    assert_eq!(result, Vec::<String>::default());
  }

  #[test]
  fn test_parse_cmdline_complex_sudo_command() {
    // Complex sudo command with multiple quoted args
    let cmdline = r#"/usr/bin/sudo -E env 'HOME=/root' "PATH=/usr/bin" /usr/bin/xi os switch"#;
    let result = shlex::split(cmdline).unwrap_or_default();
    assert_eq!(result, vec![
      "/usr/bin/sudo",
      "-E",
      "env",
      "HOME=/root",
      "PATH=/usr/bin",
      "/usr/bin/xi",
      "os",
      "switch"
    ]);
  }
}
