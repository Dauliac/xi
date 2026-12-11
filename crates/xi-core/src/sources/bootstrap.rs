//! The `xi-sources-bootstrap` capability: turning a bare machine into a
//! managed one, reversibly.
//!
//! The field has converged on a two-stage bootstrap and so has xi:
//!
//! 1. `scripts/bootstrap.sh` detects the host, downloads the binary, verifies
//!    it against an inline SHA-256, and `exec`s it. That is all it does.
//! 2. This module carries everything else. The planner, the preflight checks,
//!    the installer delegation, and the receipt that makes the whole thing
//!    reversible all live in the binary, which is what lets a bare machine and
//!    a managed machine take the exact same command.
//!
//! Nothing here reaches the machine except through [`Runner`], so the
//! paths that install Nix, call `sudo`, or `scp` a binary to another host
//! are all exercised in tests without doing any of those things.
//!
//! # The allowed host binaries: nix, `sh`, `curl`, and nothing else
//!
//! Everything else xi needs on a bare host it obtains from the store
//! once nix exists (git is [`Action::ObtainGit`], xi-git-one-seam
//! GS-005). `installer_script` shells out to `curl | sh` deliberately -
//! xi delegates the installers' platform complexity rather than
//! vendoring it - and that is not changing. A new host-binary
//! dependency is a policy change, not a convenience; it belongs in a
//! design, not a diff.
//!
//! Spec:
//! `openspec/changes/xi-sources-bootstrap/specs/xi-sources-bootstrap/spec.md`

use std::{
  cell::RefCell,
  fmt,
  fs,
  io,
  path::{Path, PathBuf},
  process::{Command, Stdio},
  time::SystemTime,
};

use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use super::{
  Scope,
  cache_prestage,
  config::{Installer, ScopePaths},
  lock::{ActorName, LockOptions, SourcesLock},
};
use crate::{
  args::CacheTarget,
  prompt::{Answer, Confirmation},
  sink::{Sink, Stream},
};

// ---------------------------------------------------------------------------
// Env toggles
// ---------------------------------------------------------------------------

/// Suppresses every confirmation prompt on the bootstrap path.
///
/// Read by both halves of the bootstrap: the shell stub honours it when
/// it cannot reattach a tty, and the planner honours it instead of
/// printing its plan and asking.
pub const NO_CONFIRM_ENV: &str = "XI_BOOTSTRAP_NO_CONFIRM";

/// Base URL the shell stub downloads the binary from.
///
/// Named here so the stub and the documentation cannot drift; the binary
/// itself never downloads anything.
pub const URL_OVERRIDE_ENV: &str = "XI_BOOTSTRAP_URL_OVERRIDE";

/// Whether confirmation prompts are suppressed for this process.
#[must_use]
pub fn no_confirm_from_env() -> bool {
  std::env::var(NO_CONFIRM_ENV).is_ok_and(|v| {
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
  })
}

// ---------------------------------------------------------------------------
// Runner  -  the only way this module touches the machine
// ---------------------------------------------------------------------------

/// The exit status and captured output of one command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOutcome {
  /// Exit code, or 128 + signal when the child was killed.
  pub code:   i32,
  /// Captured stdout, empty for the streaming variants.
  pub stdout: String,
  /// Captured stderr, empty for the streaming variants.
  pub stderr: String,
}

impl CommandOutcome {
  /// A clean exit.
  #[must_use]
  pub const fn success(&self) -> bool {
    self.code == 0
  }

  /// The outcome of a command that was never run.
  #[must_use]
  pub const fn skipped() -> Self {
    Self {
      code:   0,
      stdout: String::new(),
      stderr: String::new(),
    }
  }
}

/// Everything the planner is allowed to do to the machine.
///
/// One trait rather than scattered `Command::new` calls, because the
/// actions this capability performs (install Nix, call sudo, `scp` a
/// binary to a host) are precisely the actions a test must never
/// actually perform. [`RecordingRunner`] is the double.
pub trait Runner {
  /// Whether `program` resolves on `PATH`.
  fn has_program(&self, program: &str) -> bool;

  /// Run `argv`, capturing stdout and stderr.
  ///
  /// # Errors
  ///
  /// Fails when the program cannot be spawned. A command that ran and
  /// exited non-zero is an `Ok` outcome carrying its code: the caller
  /// decides whether that code is fatal.
  fn run(&self, argv: &[String]) -> io::Result<CommandOutcome>;

  /// Run `argv` with the operator's stdio, so its logs stream live.
  ///
  /// # Errors
  ///
  /// Fails when the program cannot be spawned; see [`Runner::run`].
  fn run_streaming(&self, argv: &[String]) -> io::Result<CommandOutcome>;

  /// Run a shell pipeline with the operator's stdio.
  ///
  /// The upstream Nix installers are documented, supported, and tested
  /// as `curl … | sh -s -- install …`. Decomposing that into an argv
  /// would mean re-implementing their redirect handling and owning the
  /// result; shelling out keeps the command byte-identical to the one
  /// their documentation prints.
  ///
  /// # Errors
  ///
  /// Fails when the shell itself cannot be spawned; see
  /// [`Runner::run`].
  fn run_shell(&self, script: &str) -> io::Result<CommandOutcome>;
}

/// The real machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRunner;

impl SystemRunner {
  fn finish(mut cmd: Command, capture: bool) -> io::Result<CommandOutcome> {
    if capture {
      let out = cmd.output()?;
      return Ok(CommandOutcome {
        code:   exit_code(out.status),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
      });
    }
    let status = cmd
      .stdin(Stdio::inherit())
      .stdout(Stdio::inherit())
      .stderr(Stdio::inherit())
      .status()?;
    Ok(CommandOutcome {
      code:   exit_code(status),
      stdout: String::new(),
      stderr: String::new(),
    })
  }
}

/// A process's exit code, folding a signal death into `128 + signal`.
fn exit_code(status: std::process::ExitStatus) -> i32 {
  status.code().unwrap_or_else(|| {
    #[cfg(unix)]
    {
      use std::os::unix::process::ExitStatusExt as _;
      status.signal().map_or(1, |sig| 128 + sig)
    }
    #[cfg(not(unix))]
    {
      1
    }
  })
}

impl Runner for SystemRunner {
  fn has_program(&self, program: &str) -> bool {
    which::which(program).is_ok()
  }

  fn run(&self, argv: &[String]) -> io::Result<CommandOutcome> {
    let Some((program, args)) = argv.split_first() else {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    };
    debug!("running {argv:?}");
    let mut cmd = Command::new(program);
    cmd.args(args);
    Self::finish(cmd, true)
  }

  fn run_streaming(&self, argv: &[String]) -> io::Result<CommandOutcome> {
    let Some((program, args)) = argv.split_first() else {
      return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    };
    debug!("running {argv:?}");
    let mut cmd = Command::new(program);
    cmd.args(args);
    Self::finish(cmd, false)
  }

  fn run_shell(&self, script: &str) -> io::Result<CommandOutcome> {
    debug!("running shell: {script}");
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(script);
    Self::finish(cmd, false)
  }
}

/// A runner that records instead of running.
///
/// This is the dry-run executor and the test double in one: it answers
/// `has_program` from a fixed list, returns a scripted exit code for any
/// command whose text matches a registered substring, and keeps every
/// invocation in order so a test can assert on what the planner *would*
/// have done.
#[derive(Debug, Default)]
pub struct RecordingRunner {
  programs: Vec<String>,
  failures: Vec<(String, i32)>,
  calls:    RefCell<Vec<String>>,
}

impl RecordingRunner {
  /// A runner where no program exists and every command succeeds.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Declare `program` present on `PATH`.
  #[must_use]
  pub fn with_program(mut self, program: &str) -> Self {
    self.programs.push(program.to_owned());
    self
  }

  /// Make any command whose text contains `needle` exit with `code`.
  #[must_use]
  pub fn failing(mut self, needle: &str, code: i32) -> Self {
    self.failures.push((needle.to_owned(), code));
    self
  }

  /// Every command this runner was asked to run, in order.
  #[must_use]
  pub fn calls(&self) -> Vec<String> {
    self.calls.borrow().clone()
  }

  /// Whether any recorded command contains `needle`.
  #[must_use]
  pub fn ran(&self, needle: &str) -> bool {
    self.calls.borrow().iter().any(|c| c.contains(needle))
  }

  fn record(&self, text: String) -> CommandOutcome {
    let code = self
      .failures
      .iter()
      .find_map(|(needle, code)| text.contains(needle).then_some(*code))
      .unwrap_or(0);
    self.calls.borrow_mut().push(text);
    CommandOutcome {
      code,
      stdout: String::new(),
      stderr: String::new(),
    }
  }
}

impl Runner for RecordingRunner {
  fn has_program(&self, program: &str) -> bool {
    self.programs.iter().any(|p| p == program)
  }

  fn run(&self, argv: &[String]) -> io::Result<CommandOutcome> {
    Ok(self.record(argv.join(" ")))
  }

  fn run_streaming(&self, argv: &[String]) -> io::Result<CommandOutcome> {
    Ok(self.record(argv.join(" ")))
  }

  fn run_shell(&self, script: &str) -> io::Result<CommandOutcome> {
    Ok(self.record(script.to_owned()))
  }
}

// ---------------------------------------------------------------------------
// Cache prestage  -  the one phase that is a capability, not a command
// ---------------------------------------------------------------------------

/// Puts this host's declared substituters in effect before the first
/// build.
///
/// A second seam beside [`Runner`] rather than an argv run through it,
/// because this phase is not a command: it is
/// [`cache_prestage::Prestage`], a library call that reads a flake
/// attribute and `[cache.*]`, writes `xi.conf`, amends `nix.conf` and
/// records a receipt that can reverse all of it byte-for-byte. Spelling
/// it as `xi ... sources cache prestage` through the runner would mean
/// re-entering a binary that, during a bootstrap, is `./xi-bootstrap`
/// in a directory about to be deleted.
///
/// The same reason [`Runner`] exists applies: the phase's test must not
/// need a `nix` to evaluate a flake, nor write this machine's
/// `/etc/nix`. [`RecordingPrestager`] is the double.
pub trait CachePrestager {
  /// Prestage the caches `sources_dir`'s flake (and this scope's
  /// config) declare.
  ///
  /// # Errors
  ///
  /// The message names why. A phase that fails records nothing, so the
  /// receipt never claims substituters that are not in effect.
  fn prestage(&self, sources_dir: &Path) -> Result<PrestageEffect, String>;
}

/// What a [`CachePrestager`] did, in the terms the receipt needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrestageEffect {
  /// Which scope's files were (or were not) written - the scope an
  /// unstage has to be aimed at.
  pub scope:   Scope,
  /// Whether this run wrote anything, i.e. whether there is anything
  /// for [`Reversal::CacheUnstage`] to undo.
  ///
  /// False for three different runs that all end well: a flake that
  /// declares no cache, a fragment that already held exactly these
  /// bytes, and a host whose `nix.conf` a Nix module owns. In the
  /// middle case some *earlier* prestage wrote the fragment, and
  /// reversing that from this receipt would undo an act the bootstrap
  /// did not perform.
  pub wrote:   bool,
  /// The one line the operator sees for this phase, and the note a
  /// no-op records in the receipt so the file says why there is
  /// nothing to reverse.
  pub summary: String,
}

/// The real prestage: [`cache_prestage::Prestage`] against this host's
/// own files.
///
/// Holds what the phase cannot derive from a `sources_dir`: which scope
/// is being bootstrapped, and the `[cache.*]` targets `config.toml`
/// declared with the candidate they are scoped against. The targets are
/// not an optional extra - a bare machine's flake may declare no cache
/// at all while the operator's config declares the only one that
/// matters, which is the gap `xi-binary-cache-pull-source` exists to
/// close.
#[derive(Debug, Clone)]
pub struct NixCachePrestager {
  scope:               Scope,
  targets:             Vec<CacheTarget>,
  candidate:           Option<String>,
  trust_declared_keys: bool,
}

impl NixCachePrestager {
  /// A prestager for `scope` with no config targets, i.e. the flake
  /// attribute as the only input source.
  #[must_use]
  pub const fn new(scope: Scope) -> Self {
    Self {
      scope,
      targets: Vec::new(),
      candidate: None,
      trust_declared_keys: false,
    }
  }

  /// Add the `[cache.*]` input source, scoped to `candidate` the way
  /// every other cache verb scopes it.
  #[must_use]
  pub fn with_targets(
    mut self,
    targets: Vec<CacheTarget>,
    candidate: Option<String>,
  ) -> Self {
    self.targets = targets;
    self.candidate = candidate;
    self
  }

  /// Take the declared key list on faith, as
  /// `--trust-declared-keys` does.
  #[must_use]
  pub const fn trusting_declared_keys(mut self, trust: bool) -> Self {
    self.trust_declared_keys = trust;
    self
  }
}

impl CachePrestager for NixCachePrestager {
  fn prestage(&self, sources_dir: &Path) -> Result<PrestageEffect, String> {
    // `path:` so Nix reads the clone as a flake reference and not as an
    // attribute, same spelling `cache_prestage::default_flake_ref` uses.
    let flake_ref = format!("path:{}", sources_dir.display());
    let candidates = cache_prestage::candidates_for(None, None)
      .map_err(|err| err.to_string())?;
    let config = cache_prestage::ConfigPullSource::live(
      &self.targets,
      self.candidate.as_deref(),
    );

    let live = cache_prestage::Prestage::live(self.scope);
    let prestage = live.as_prestage();
    let owner = prestage.conf_owner();
    let report = prestage
      .run_under_held_lock(
        &flake_ref,
        &candidates,
        &config,
        &cache_prestage::PrestageOptions {
          trust_declared_keys: self.trust_declared_keys,
        },
        &*owner,
      )
      .map_err(|err| err.to_string())?;

    Ok(PrestageEffect {
      scope:   self.scope,
      wrote:   report.status == cache_prestage::PrestageStatus::Applied,
      summary: prestage_summary(&report, &flake_ref),
    })
  }
}

/// One line describing what a prestage run means for the first build.
///
/// Four outcomes, each of which the operator reads differently: the
/// caches are in effect, they were already in effect, a module owns the
/// file and has to declare them, or nothing declared any and the first
/// build will substitute from whatever this host already trusted.
fn prestage_summary(
  report: &cache_prestage::PrestageReport,
  flake_ref: &str,
) -> String {
  let notes = report
    .config_targets
    .iter()
    .filter_map(cache_prestage::TargetPull::note)
    .collect::<Vec<_>>()
    .join("; ");
  let suffix = if notes.is_empty() {
    String::new()
  } else {
    format!(" ({notes})")
  };

  match report.status {
    cache_prestage::PrestageStatus::Applied => {
      format!(
        "prestaged {} substituter(s) from {flake_ref} into {}{suffix}",
        report.settings.substituters.len(),
        report.paths.xi_conf.display()
      )
    },
    cache_prestage::PrestageStatus::Unchanged => {
      report.module_remedy.as_ref().map_or_else(
        || {
          format!(
            "{} already declares these substituters; nothing was \
             written{suffix}",
            report.paths.xi_conf.display()
          )
        },
        |remedy| {
          format!(
            "a Nix module manages {}, so nothing was written: {remedy}",
            report.paths.nix_conf.display()
          )
        },
      )
    },
    cache_prestage::PrestageStatus::Missing => {
      format!(
        "neither {flake_ref} nor this scope's config declares a substituter; \
         the first build uses whatever this host already trusts{suffix}"
      )
    },
  }
}

/// A prestager that records instead of prestaging.
///
/// [`RecordingRunner`]'s counterpart for the second seam, and for the
/// same two uses: the test double, and the dry-run executor for a plan
/// that must describe this phase without performing it.
#[derive(Debug)]
pub struct RecordingPrestager {
  effect:  PrestageEffect,
  failure: Option<String>,
  asked:   RefCell<Vec<PathBuf>>,
}

impl RecordingPrestager {
  /// A prestager that claims to have written `scope`'s files.
  #[must_use]
  pub fn writing(scope: Scope) -> Self {
    Self {
      effect:  PrestageEffect {
        scope,
        wrote: true,
        summary: "recorded prestage wrote the fragment".to_owned(),
      },
      failure: None,
      asked:   RefCell::new(Vec::new()),
    }
  }

  /// A prestager that wrote nothing, for `reason`.
  #[must_use]
  pub fn quiet(scope: Scope, reason: &str) -> Self {
    Self {
      effect:  PrestageEffect {
        scope,
        wrote: false,
        summary: reason.to_owned(),
      },
      failure: None,
      asked:   RefCell::new(Vec::new()),
    }
  }

  /// A prestager that fails with `message`.
  #[must_use]
  pub fn failing(scope: Scope, message: &str) -> Self {
    Self {
      failure: Some(message.to_owned()),
      ..Self::writing(scope)
    }
  }

  /// Every sources dir it was asked about, in order.
  #[must_use]
  pub fn asked(&self) -> Vec<PathBuf> {
    self.asked.borrow().clone()
  }
}

impl CachePrestager for RecordingPrestager {
  fn prestage(&self, sources_dir: &Path) -> Result<PrestageEffect, String> {
    self.asked.borrow_mut().push(sources_dir.to_path_buf());
    if let Some(message) = &self.failure {
      return Err(message.clone());
    }
    Ok(self.effect.clone())
  }
}

// ---------------------------------------------------------------------------
// Host facts  -  everything preflight needs to know, as data
// ---------------------------------------------------------------------------

/// `SELinux` enforcement state, as reported by `/sys/fs/selinux/enforce`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Selinux {
  /// No `SELinux` on this host.
  Absent,
  /// Loaded but not enforcing.
  Permissive,
  /// Enforcing. The upstream installers cannot label `/nix` here.
  Enforcing,
}

/// Which flavour of WSL, if any, this host is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wsl {
  /// Not WSL.
  No,
  /// WSL1, which has no working `systemd` and no real kernel.
  One,
  /// WSL2, which is a normal Linux kernel and is supported.
  Two,
}

/// Where `SELinux` publishes its enforcement state.
pub const SELINUX_ENFORCE_PATH: &str = "/sys/fs/selinux/enforce";

/// Where Linux publishes the kernel release string.
pub const OSRELEASE_PATH: &str = "/proc/sys/kernel/osrelease";

/// Classify the contents of [`SELINUX_ENFORCE_PATH`].
///
/// `None` means the file is absent, which is how a host without `SELinux`
/// presents. Pure so the three outcomes are testable on any machine.
#[must_use]
pub fn classify_selinux(enforce_file: Option<&str>) -> Selinux {
  match enforce_file.map(str::trim) {
    None => Selinux::Absent,
    Some("1") => Selinux::Enforcing,
    Some(_) => Selinux::Permissive,
  }
}

/// Classify the kernel release string into a WSL flavour.
///
/// WSL2 advertises itself in the release string (`…-microsoft-standard-WSL2`);
/// WSL1 says only `Microsoft`. Anything without `microsoft` is not WSL.
#[must_use]
pub fn classify_wsl(osrelease: Option<&str>) -> Wsl {
  let Some(release) = osrelease.map(str::trim).filter(|r| !r.is_empty()) else {
    return Wsl::No;
  };
  let lower = release.to_ascii_lowercase();
  if !lower.contains("microsoft") {
    return Wsl::No;
  }
  if lower.contains("wsl2") {
    Wsl::Two
  } else {
    Wsl::One
  }
}

/// The `uname -s` family this binary was built for, lowercased.
///
/// Spelled the way `uname -s` spells it so the mismatch error reads the
/// way the spec states the rule.
#[must_use]
pub const fn host_os() -> &'static str {
  if cfg!(target_os = "macos") {
    "darwin"
  } else {
    std::env::consts::OS
  }
}

/// Everything [`check_preflight`] inspects, gathered once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFacts {
  /// `uname -s`, lowercased: `linux`, `darwin`, …
  pub os:                String,
  /// Whether a usable, real `nix` exists: resolved through
  /// `find_real_nix_binary_checked`, which rejects `#!` scripts, so
  /// xi's own nix wrapper can never be mistaken for nix (GS-008).
  pub nix_present:       bool,
  /// Whether the git seam resolves a binary (GS-005): when it does, the
  /// obtain phase is a no-op.
  pub git_resolves:      bool,
  /// Whether a receipt from a previous bootstrap exists.
  pub receipt:           Option<PathBuf>,
  /// Whether `sudo -n true` succeeds (or this process is already root).
  pub passwordless_sudo: bool,
  /// `SELinux` enforcement state.
  pub selinux:           Selinux,
  /// WSL flavour.
  pub wsl:               Wsl,
}

impl HostFacts {
  /// Probe the live machine.
  ///
  /// Every probe is cheap and local: two binary resolutions, two small
  /// reads under `/sys` and `/proc`, and one `sudo -n true`. Nothing
  /// here touches the network, because preflight has to work before Nix
  /// exists.
  #[must_use]
  pub fn probe(runner: &dyn Runner, receipt_path: &Path) -> Self {
    let sudo = is_root()
      || runner
        .run(&argv(["sudo", "-n", "true"]))
        .is_ok_and(|out| out.success());

    Self {
      os:                host_os().to_owned(),
      nix_present:       nix_command::find_real_nix_binary_checked().is_some(),
      git_resolves:      xi_git::Git::resolve().is_some(),
      receipt:           receipt_path
        .is_file()
        .then(|| receipt_path.to_path_buf()),
      passwordless_sudo: sudo,
      selinux:           classify_selinux(
        fs::read_to_string(SELINUX_ENFORCE_PATH).ok().as_deref(),
      ),
      wsl:               classify_wsl(
        fs::read_to_string(OSRELEASE_PATH).ok().as_deref(),
      ),
    }
  }
}

/// Whether this process is already root, in which case `sudo` is moot.
fn is_root() -> bool {
  nix::unistd::Uid::effective().is_root()
}

/// Build an owned argv from string literals.
fn argv<const N: usize>(parts: [&str; N]) -> Vec<String> {
  parts.iter().map(|p| (*p).to_owned()).collect()
}

// ---------------------------------------------------------------------------
// Preflight
// ---------------------------------------------------------------------------

/// The escape hatches that let preflight proceed anyway.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreflightOpts {
  /// Bootstrap a host that already carries a receipt.
  pub force:            bool,
  /// Let `sudo` prompt instead of requiring `sudo -n true`.
  pub interactive_sudo: bool,
  /// Proceed on an SELinux-enforcing host.
  pub allow_selinux:    bool,
  /// The `uname -s` value this verb manages, when the verb pins one.
  ///
  /// `None` skips the check. Scope alone cannot answer it: `system` and
  /// `darwin` are both [`Scope::System`] and disagree about the OS.
  pub expect_os:        Option<&'static str>,
}

/// Why preflight refused.
///
/// Every variant names the flag or the command that gets past it: a
/// refusal the operator cannot act on is just an outage.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PreflightError {
  /// A receipt from a previous bootstrap is already on the host.
  #[error(
    "this host is already managed by xi: {} records a previous \
     bootstrap.\nRe-run with --force to bootstrap it again, or `xi system \
     uninstall` to reverse it first.",
    path.display()
  )]
  AlreadyBootstrapped {
    /// The receipt that was found.
    path: PathBuf,
  },

  /// `sudo -n true` failed and no interactive fallback was permitted.
  #[error(
    "`sudo -n true` failed: xi cannot elevate without a password.\nRun `sudo \
     -v` first, or pass --interactive-sudo to let sudo prompt."
  )]
  NoPasswordlessSudo,

  /// The host OS is not the one this verb manages.
  #[error(
    "`uname -s` reports {actual}, but this verb manages {expected} hosts"
  )]
  OsMismatch {
    /// What the verb manages.
    expected: String,
    /// What the host actually is.
    actual:   String,
  },

  /// `SELinux` is enforcing, which breaks `/nix` labelling.
  #[error(
    "SELinux is in Enforcing mode; the Nix installer cannot label /nix.\nSet \
     it permissive (`setenforce 0`) or pass --allow-selinux to try anyway."
  )]
  SelinuxEnforcing,

  /// WSL1 cannot run the Nix daemon.
  #[error(
    "this host is WSL1, which cannot run the Nix daemon.\nUpgrade the \
     distribution with `wsl --set-version <distro> 2`."
  )]
  Wsl1,
}

/// Decide whether this host may be bootstrapped.
///
/// Pure: every input is in `facts`, so each refusal has a unit test and
/// none of them need the condition to be true of the test machine.
///
/// Checks run in the spec's order, which is also cheapest-consequence
/// first: an already-managed host is a no-op the operator probably
/// wants, a missing sudo is a fixable setup problem, and the three
/// platform rejections are the ones that would otherwise fail halfway
/// through installing Nix.
///
/// # Errors
///
/// Returns the first refusal that applies.
pub fn check_preflight(
  facts: &HostFacts,
  opts: &PreflightOpts,
) -> Result<(), PreflightError> {
  if let Some(path) = facts.receipt.as_ref()
    && !opts.force
  {
    return Err(PreflightError::AlreadyBootstrapped { path: path.clone() });
  }

  if !facts.passwordless_sudo && !opts.interactive_sudo {
    return Err(PreflightError::NoPasswordlessSudo);
  }

  if let Some(expected) = opts.expect_os
    && expected != facts.os
  {
    return Err(PreflightError::OsMismatch {
      expected: expected.to_owned(),
      actual:   facts.os.clone(),
    });
  }

  if facts.selinux == Selinux::Enforcing && !opts.allow_selinux {
    return Err(PreflightError::SelinuxEnforcing);
  }

  if facts.wsl == Wsl::One {
    return Err(PreflightError::Wsl1);
  }

  Ok(())
}

// ---------------------------------------------------------------------------
// Installer backends
// ---------------------------------------------------------------------------

/// The documented one-liner for each installer backend.
///
/// Byte-identical to what each project's own documentation prints, on
/// purpose: xi delegates the planner complexity (`SELinux`, WSL, APFS
/// volumes, daemon units) rather than vendoring it, and a command that
/// has drifted from upstream's is a command upstream will not support.
#[must_use]
pub const fn installer_script(backend: Installer) -> &'static str {
  match backend {
    Installer::Lix => {
      "curl -sSf -L https://install.lix.systems/lix | sh -s -- install \
       --no-confirm"
    },
    Installer::Detsys | Installer::None => {
      "curl -LsSf https://install.determinate.systems/nix | sh -s -- install \
       --no-confirm --determinate=false"
    },
  }
}

/// The command that reverses an install by `backend`.
///
/// Both backends are the Determinate Systems installer - Lix ships a
/// fork of it - so both leave the same `/nix/nix-installer` behind and
/// both reverse through it. The backend is still recorded in the
/// receipt and still branched on here, so the day the two diverge there
/// is one place to change.
#[must_use]
pub fn nix_uninstall_argv(backend: Installer) -> Option<Vec<String>> {
  match backend {
    Installer::Detsys | Installer::Lix => {
      Some(argv(["/nix/nix-installer", "uninstall", "--no-confirm"]))
    },
    // Nothing was installed, so there is nothing to reverse.
    Installer::None => None,
  }
}

/// The backend used when no layer named one: Lix, by policy (GS-007).
///
/// The repository-inspection heuristic that used to answer here was
/// never reachable: the scan read the cloned repo while the install
/// precedes the clone, so the default always answered. A dead code path
/// implying xi honours a repository's declaration is worse than its
/// absence, so it was deleted rather than reordered around; the cost (a
/// repo declaring another substituter misses its cache on the first
/// build) is bounded by `CachePrestage`, which configures the repo's
/// substituters after the clone and before anything is built.
#[must_use]
pub const fn default_installer() -> Installer {
  Installer::Lix
}

/// Resolve the backend, honouring an explicit setting over the default.
#[must_use]
pub fn resolve_installer(explicit: Option<Installer>) -> Installer {
  explicit.unwrap_or_else(default_installer)
}

/// The error text for `installer = "none"` on a host without Nix.
///
/// Names the key and all three of its values, because the only way out
/// of this refusal is to change that key or install Nix by hand.
#[must_use]
pub fn installer_none_error() -> String {
  format!(
    "nix is not on PATH and `installer = \"none\"` opts out of installing \
     it.\nSet `installer` to one of {} in [sources], or install Nix yourself \
     and re-run.",
    Installer::ALL.join(", ")
  )
}

// ---------------------------------------------------------------------------
// Receipt
// ---------------------------------------------------------------------------

/// Filename of the receipt, at both scopes.
pub const RECEIPT_FILE: &str = "bootstrap-receipt.json";

/// Schema version of the receipt document.
pub const RECEIPT_SCHEMA_VERSION: u32 = 1;

/// Directory the receipt lives in for `scope`.
///
/// System scope puts it at `/var/lib/xi/`, one level above the state
/// dir, because the receipt describes the bootstrap of the *host* rather
/// than the state of one adopted source. User scope has nowhere above
/// `${XDG_STATE_HOME}/xi` to put it, so it goes in the state dir. Both
/// follow `XI_SOURCES_STATE_DIR` when it redirects the state dir, which
/// is what keeps the whole capability testable without writing to
/// `/var`.
#[must_use]
pub fn receipt_dir(scope: Scope, paths: &ScopePaths) -> PathBuf {
  match scope {
    Scope::User => paths.state_dir.clone(),
    Scope::System => {
      paths
        .state_dir
        .parent()
        .map_or_else(|| paths.state_dir.clone(), Path::to_path_buf)
    },
  }
}

/// Full path of the receipt for `scope`.
#[must_use]
pub fn receipt_path(scope: Scope, paths: &ScopePaths) -> PathBuf {
  receipt_dir(scope, paths).join(RECEIPT_FILE)
}

/// The canonical GC-root link for a git [`Action::ObtainGit`] obtained.
///
/// One name, in the scope's state dir, so the plan builder that creates
/// it and the `xi doctor` check that reports it redundant (once an
/// activated configuration's wrapper declares a git, GS-006) agree on
/// where it is without a receipt lookup.
#[must_use]
pub fn obtained_git_root(paths: &ScopePaths) -> PathBuf {
  paths.state_dir.join("git-root")
}

/// One planner phase, as it appears in the receipt.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
  /// Preflight gate.
  CheckPreflight,
  /// Delegated Nix install.
  InstallNix,
  /// Obtaining git from the binary cache, when nothing resolves one.
  ObtainGit,
  /// Clone of the config repo into the sources dir.
  CloneSources,
  /// Substituter configuration, before the first build.
  CachePrestage,
  /// The first build and activation.
  FirstSwitch,
  /// Enabling the gitops daemon.
  EnableGitops,
  /// Closing the receipt.
  WriteReceipt,
}

impl ActionKind {
  /// The wire spelling, matching the serde representation.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::CheckPreflight => "check-preflight",
      Self::InstallNix => "install-nix",
      Self::ObtainGit => "obtain-git",
      Self::CloneSources => "clone-sources",
      Self::CachePrestage => "cache-prestage",
      Self::FirstSwitch => "first-switch",
      Self::EnableGitops => "enable-gitops",
      Self::WriteReceipt => "write-receipt",
    }
  }
}

impl fmt::Display for ActionKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// How one applied phase is undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reversal", rename_all = "kebab-case")]
pub enum Reversal {
  /// Nothing to undo. A gate that only read the machine, or a phase
  /// whose effect is not something `uninstall` should replay.
  Nothing {
    /// Why there is nothing to do, for the operator reading the file.
    note: String,
  },
  /// Run this command.
  Run {
    /// The exact argv, so the receipt is readable without xi.
    argv: Vec<String>,
  },
  /// Delete this path, recursively.
  RemovePath {
    /// What to delete.
    path: PathBuf,
  },
  /// Reverse the cache prestage for one scope.
  ///
  /// Not a [`Reversal::Run`] argv, for the same reason
  /// [`CachePrestager`] is not a command: putting `nix.conf` back
  /// byte-for-byte is driven by a receipt
  /// ([`cache_prestage::CacheReceipt`]) that records what the file
  /// looked like before xi touched it, and no argv can carry that. In
  /// process like [`Reversal::RemovePath`] already is, and honouring
  /// `XI_NIX_SYSROOT` the same way every other path in that capability
  /// does.
  ///
  /// Recorded only when the phase actually wrote something: see
  /// [`PrestageEffect::wrote`].
  CacheUnstage {
    /// Whose `nix.conf` to restore.
    scope: Scope,
  },
  /// A sibling capability owns the reversal and has not landed yet.
  ///
  /// Recorded rather than silently dropped: a receipt that claims a
  /// phase is reversible when nothing can reverse it is worse than one
  /// that says who owes the implementation.
  Pending {
    /// The capability that owns it, e.g. `xi-sources-cache-prestage`.
    capability: String,
    /// What it will have to undo.
    note:       String,
  },
}

impl Reversal {
  /// Nothing to undo, with the reason.
  #[must_use]
  pub fn nothing(note: &str) -> Self {
    Self::Nothing {
      note: note.to_owned(),
    }
  }

  /// A sibling capability's job.
  #[must_use]
  pub fn pending(capability: &str, note: &str) -> Self {
    Self::Pending {
      capability: capability.to_owned(),
      note:       note.to_owned(),
    }
  }

  /// Execute this reversal.
  ///
  /// # Errors
  ///
  /// Propagates I/O failures and non-zero exits from [`Reversal::Run`].
  pub fn execute(&self, runner: &dyn Runner) -> Result<(), BootstrapError> {
    match self {
      Self::Nothing { note } => {
        debug!("nothing to reverse: {note}");
        Ok(())
      },
      Self::Run { argv } => {
        let out = runner.run_streaming(argv)?;
        if out.success() {
          return Ok(());
        }
        Err(BootstrapError::ReversalFailed {
          command: argv.join(" "),
          code:    out.code,
        })
      },
      Self::RemovePath { path } => {
        if !path.exists() {
          debug!("{} is already gone", path.display());
          return Ok(());
        }
        info!("removing {}", path.display());
        if path.is_dir() {
          fs::remove_dir_all(path)?;
        } else {
          fs::remove_file(path)?;
        }
        Ok(())
      },
      Self::CacheUnstage { scope } => {
        let live = cache_prestage::Prestage::live(*scope);
        match live.as_prestage().unstage() {
          Ok(report) => {
            info!("restored {}", report.nix_conf.display());
            Ok(())
          },
          // Already reversed, by hand or by an earlier `xi ... sources
          // cache unstage`. Missing is not a malfunction here any more
          // than it is in `CacheReceipt::load`, and an `uninstall` that
          // failed on it would strand every entry recorded before it.
          Err(cache_prestage::PrestageError::NotPrestaged { path }) => {
            debug!(
              "no cache prestage receipt at {}; nothing to reverse",
              path.display()
            );
            Ok(())
          },
          Err(err) => Err(BootstrapError::CacheUnstageFailed(err.to_string())),
        }
      },
      Self::Pending { capability, note } => {
        warn!(
          "cannot reverse {note}: {capability} owns that reversal and is not \
           implemented yet"
        );
        Ok(())
      },
    }
  }
}

/// One applied phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptEntry {
  /// Which phase this was.
  pub action:           ActionKind,
  /// When it was applied, RFC 3339 to the second.
  pub applied_at:       String,
  /// How to undo it.
  #[serde(flatten)]
  pub reversal:         Reversal,
  /// Which backend installed Nix, present only on `install-nix`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub nix_installed_by: Option<Installer>,
}

impl ReceiptEntry {
  /// Stamp an entry with the current time.
  #[must_use]
  pub fn now(action: ActionKind, reversal: Reversal) -> Self {
    Self {
      action,
      applied_at: timestamp(),
      reversal,
      nix_installed_by: None,
    }
  }

  /// Record which backend installed Nix.
  #[must_use]
  pub const fn installed_by(mut self, backend: Installer) -> Self {
    self.nix_installed_by = Some(backend);
    self
  }
}

/// The current time, RFC 3339 to the second.
fn timestamp() -> String {
  humantime::format_rfc3339_seconds(SystemTime::now()).to_string()
}

/// What a bootstrap did to this host, and how to undo it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
  /// See [`RECEIPT_SCHEMA_VERSION`].
  pub schema_version: u32,
  /// Which half of the machine was bootstrapped.
  pub scope:          Scope,
  /// The config repo that was adopted, if the run got that far.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub remote:         Option<String>,
  /// Applied phases, in the order they were applied.
  pub entries:        Vec<ReceiptEntry>,
}

impl Receipt {
  /// An empty receipt for `scope`.
  #[must_use]
  pub const fn new(scope: Scope) -> Self {
    Self {
      schema_version: RECEIPT_SCHEMA_VERSION,
      scope,
      remote: None,
      entries: Vec::new(),
    }
  }

  /// Name the config repo this bootstrap adopted.
  #[must_use]
  pub fn for_remote(mut self, remote: Option<String>) -> Self {
    self.remote = remote;
    self
  }

  /// Load the receipt at `path`.
  ///
  /// An absent file is `Ok(None)`: "never bootstrapped" is a normal
  /// state. A present but unparsable file is an error, because
  /// treating it as absent would let a second bootstrap run over the
  /// first one's state.
  ///
  /// # Errors
  ///
  /// Returns [`BootstrapError::BadReceipt`] for a malformed file and
  /// propagates other I/O errors.
  pub fn load(path: &Path) -> Result<Option<Self>, BootstrapError> {
    let raw = match fs::read_to_string(path) {
      Ok(raw) => raw,
      Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
      Err(e) => return Err(BootstrapError::Io(e)),
    };
    serde_json::from_str(&raw).map(Some).map_err(|source| {
      BootstrapError::BadReceipt {
        path: path.to_path_buf(),
        source,
      }
    })
  }

  /// Write the receipt to `path`, owner-only.
  ///
  /// Written through a temporary file in the same directory and renamed
  /// into place, so a crash mid-write leaves the previous receipt rather
  /// than a truncated one. See `xi-sources-crash-recovery`.
  ///
  /// # Errors
  ///
  /// Propagates I/O and serialisation errors.
  pub fn save(&self, path: &Path) -> Result<(), BootstrapError> {
    if let Some(parent) = path.parent() {
      fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(self)
      .map_err(|e| BootstrapError::Io(io::Error::other(e)))?;

    // Through the shared helper rather than a hand-rolled
    // temp-and-rename. Both are atomic, but only the helper's
    // `<name>.tmp.<pid>` naming is one `super::repair` can sweep and
    // `unknown_state_files` can tell apart from corruption: a receipt
    // write killed before its rename used to leave a
    // `bootstrap-receipt.json.tmp` that nothing would ever clean up and
    // that degraded the status envelope for good.
    // `0600`, the mode `harden` applied before, and applied to the temp
    // file so the receipt is never briefly readable at the umask.
    super::atomic::write_atomic(path, body.as_bytes(), Some(0o600))?;
    Ok(())
  }

  /// Which backend installed Nix during this bootstrap, if any did.
  #[must_use]
  pub fn nix_installed_by(&self) -> Option<Installer> {
    self
      .entries
      .iter()
      .find(|e| e.action == ActionKind::InstallNix)
      .and_then(|e| e.nix_installed_by)
  }

  /// Whether `action` was applied.
  #[must_use]
  pub fn applied(&self, action: ActionKind) -> bool {
    self.entries.iter().any(|e| e.action == action)
  }

  /// Every applied phase, in order.
  #[must_use]
  pub fn applied_kinds(&self) -> Vec<ActionKind> {
    self.entries.iter().map(|e| e.action).collect()
  }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Why a bootstrap stopped.
#[derive(Debug, thiserror::Error)]
pub enum BootstrapError {
  /// Preflight refused.
  #[error(transparent)]
  Preflight(#[from] PreflightError),

  /// The delegated installer exited non-zero.
  #[error(
    "the {backend} Nix installer exited {code}.\nNothing was recorded; fix \
     the installer's complaint and re-run, or pick another backend with \
     --installer."
  )]
  InstallerFailed {
    /// Which backend was invoked.
    backend: Installer,
    /// Its exit code.
    code:    i32,
  },

  /// `installer = "none"`, and Nix is still absent.
  #[error("{0}")]
  NixStillAbsent(String),

  /// This system has no stamped git path to obtain.
  #[error(
    "no git store path is stamped for {system}; the supported systems are the \
     stamped ones (see STAMPED_GIT_PATHS)"
  )]
  GitUnstamped {
    /// The `<arch>-<os>` this host reports.
    system: String,
  },

  /// No git resolved, and nothing has obtained one yet.
  #[error(
    "no git binary could be resolved (XI_GIT_BIN, XI_TOOL_PATH, PATH); \
     install git and re-run (obtaining one from the store is the ObtainGit \
     phase, xi-git-one-seam GS-005)"
  )]
  GitUnresolved,

  /// A phase's command failed.
  #[error("{action} failed: `{command}` exited {code}")]
  PhaseFailed {
    /// Which phase.
    action:  ActionKind,
    /// The command it ran.
    command: String,
    /// Its exit code.
    code:    i32,
  },

  /// The cache-prestage phase could not put the substituters in
  /// effect.
  ///
  /// Carries the capability's own message rather than an exit code: the
  /// failure comes from a library call (an unverifiable signing key, a
  /// `nix.conf` that cannot be read), not from a command with a status.
  #[error(
    "cache prestage failed: {0}\nNothing was recorded for that phase; fix the \
     complaint and re-run, and the first build will be cache-fast."
  )]
  CachePrestageFailed(String),

  /// `uninstall` could not reverse the cache prestage.
  #[error(
    "could not reverse the cache prestage: {0}\nThe rest of the receipt was \
     left in place, so a retry picks up where this stopped."
  )]
  CacheUnstageFailed(String),

  /// A reversal command failed during `uninstall`.
  #[error("reversal `{command}` exited {code}")]
  ReversalFailed {
    /// The command that failed.
    command: String,
    /// Its exit code.
    code:    i32,
  },

  /// The operator declined the plan.
  #[error("bootstrap declined; nothing was changed")]
  Declined,

  /// There is no receipt to reverse.
  #[error(
    "no bootstrap receipt at {}: this host was not bootstrapped by xi, so \
     there is nothing to uninstall",
    path.display()
  )]
  NoReceipt {
    /// Where the receipt was looked for.
    path: PathBuf,
  },

  /// The receipt exists but cannot be parsed.
  #[error("the receipt at {} is malformed: {source}", path.display())]
  BadReceipt {
    /// The malformed file.
    path:   PathBuf,
    /// The parse failure.
    #[source]
    source: serde_json::Error,
  },

  /// The sources lock could not be acquired: another actor holds it
  /// (named, with its intent and the estimated wait), or
  /// `XI_SOURCES_LOCK_WAIT` is set to something unparsable.
  #[error("{0}")]
  Lock(String),

  /// An SSH target that is not a bare `ssh://[user@]host[:port]`.
  #[error(
    "`{raw}` is not a remote-bootstrap target.\nExpected \
     `ssh://[user@]host[:port]` with no path, as in `ssh://admin@example.net`."
  )]
  BadSshTarget {
    /// What the operator wrote.
    raw: String,
  },

  /// Something underneath failed.
  #[error(transparent)]
  Io(#[from] io::Error),
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/// Which rebuild command activates a given scope's configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchBackend {
  /// NixOS.
  NixosRebuild,
  /// nix-darwin.
  DarwinRebuild,
  /// home-manager.
  HomeManager,
}

impl SwitchBackend {
  /// The argv that performs the first switch from `sources_dir`.
  #[must_use]
  pub fn argv(self, sources_dir: &Path, host: Option<&str>) -> Vec<String> {
    let flake = host.map_or_else(
      || sources_dir.display().to_string(),
      |h| format!("{}#{h}", sources_dir.display()),
    );
    match self {
      Self::NixosRebuild => {
        vec![
          "nixos-rebuild".to_owned(),
          "switch".to_owned(),
          "--flake".to_owned(),
          flake,
        ]
      },
      Self::DarwinRebuild => {
        vec![
          "darwin-rebuild".to_owned(),
          "switch".to_owned(),
          "--flake".to_owned(),
          flake,
        ]
      },
      Self::HomeManager => {
        vec![
          "home-manager".to_owned(),
          "switch".to_owned(),
          "--flake".to_owned(),
          flake,
        ]
      },
    }
  }
}

/// One planner phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
  /// Gate the whole run.
  CheckPreflight(PreflightOpts),
  /// Delegate the Nix install, unless Nix is already present.
  InstallNix {
    /// The resolved backend.
    backend: Installer,
  },
  /// Obtain git from the binary cache, unless one already resolves.
  ///
  /// GS-005: on a bare host nothing earlier than nix can supply git,
  /// and the clone right after this needs one. Substituting a stamped
  /// store path is a download and nothing else: no evaluation, by the
  /// measurement in the change's measurement-obtaining-git.md.
  ObtainGit {
    /// The pinned store path for this host's system.
    store_path: String,
    /// The GC root that keeps the obtained path alive (GS-006).
    root_link:  PathBuf,
  },
  /// Clone the config repo.
  CloneSources {
    /// Remote git URL.
    remote:       String,
    /// Branch to track.
    branch:       String,
    /// Where the clone goes.
    dest:         PathBuf,
    /// Where [`Action::ObtainGit`] rooted a git, when the plan carries
    /// that phase: the clone falls back to it when resolution finds
    /// nothing, which on a bare host is exactly the obtained one.
    git_fallback: Option<PathBuf>,
  },
  /// Configure substituters before the first build.
  CachePrestage {
    /// The clone whose substituters are read.
    sources_dir: PathBuf,
  },
  /// Build and activate.
  FirstSwitch {
    /// Which rebuild command to invoke.
    backend:     SwitchBackend,
    /// The flake to build from.
    sources_dir: PathBuf,
    /// The configuration name within the flake.
    host:        Option<String>,
  },
  /// Turn the gitops daemon on.
  EnableGitops {
    /// Which scope's daemon.
    scope: Scope,
  },
  /// Close the receipt.
  WriteReceipt {
    /// Where the receipt lives.
    path: PathBuf,
  },
}

impl Action {
  /// Which phase this is.
  #[must_use]
  pub const fn kind(&self) -> ActionKind {
    match self {
      Self::CheckPreflight(..) => ActionKind::CheckPreflight,
      Self::InstallNix { .. } => ActionKind::InstallNix,
      Self::ObtainGit { .. } => ActionKind::ObtainGit,
      Self::CloneSources { .. } => ActionKind::CloneSources,
      Self::CachePrestage { .. } => ActionKind::CachePrestage,
      Self::FirstSwitch { .. } => ActionKind::FirstSwitch,
      Self::EnableGitops { .. } => ActionKind::EnableGitops,
      Self::WriteReceipt { .. } => ActionKind::WriteReceipt,
    }
  }

  /// One line for the plan preview.
  #[must_use]
  pub fn describe(&self) -> String {
    match self {
      Self::CheckPreflight(..) => {
        "check this host can be bootstrapped".to_owned()
      },
      Self::InstallNix { backend } => {
        format!("install Nix with the {backend} installer, if nix is absent")
      },
      Self::ObtainGit { store_path, .. } => {
        format!(
          "obtain git from {GIT_SUBSTITUTER} ({store_path}), unless one \
           already resolves"
        )
      },
      Self::CloneSources {
        remote,
        branch,
        dest,
        ..
      } => {
        format!("clone {remote} ({branch}) into {}", dest.display())
      },
      Self::CachePrestage { .. } => {
        "configure substituters before the first build".to_owned()
      },
      Self::FirstSwitch {
        backend,
        sources_dir,
        host,
      } => {
        format!(
          "build and activate with `{}`",
          backend.argv(sources_dir, host.as_deref()).join(" ")
        )
      },
      Self::EnableGitops { scope } => {
        format!("enable the gitops daemon for the {scope} scope")
      },
      Self::WriteReceipt { path } => {
        format!("record what was done in {}", path.display())
      },
    }
  }

  /// Perform this phase.
  ///
  /// `Ok(None)` means the phase was a no-op that must not appear in the
  /// receipt: [`Action::ObtainGit`] on a host where a git already
  /// resolves (GS-005's second scenario). A pre-existing nix, by
  /// contrast, IS recorded (GS-008), because "not xi's to remove" is a
  /// fact the reversal needs.
  ///
  /// # Errors
  ///
  /// Returns the phase's failure. A phase that fails records nothing,
  /// so the receipt never claims an effect that did not happen.
  pub fn apply(
    &self,
    runner: &dyn Runner,
    facts: &HostFacts,
    prestager: &dyn CachePrestager,
  ) -> Result<Option<Reversal>, BootstrapError> {
    match self {
      Self::CheckPreflight(opts) => {
        check_preflight(facts, opts)?;
        Ok(Some(Reversal::nothing("preflight only read the host")))
      },

      Self::InstallNix { backend } => install_nix(*backend, runner, facts),

      Self::ObtainGit {
        store_path,
        root_link,
      } => obtain_git(store_path, root_link, runner, facts),

      Self::CloneSources {
        remote,
        branch,
        dest,
        git_fallback,
      } => {
        // Resolved through the seam (GS-003), executed through the
        // Runner so the recording tests and the streamed clone progress
        // stay honest. On a bare host resolution finds nothing and the
        // fallback is the git ObtainGit just rooted.
        let git = xi_git::Git::resolve()
          .or_else(|| {
            git_fallback
              .as_ref()
              .map(|link| xi_git::Git::at(link.join("bin/git")))
          })
          .ok_or(BootstrapError::GitUnresolved)?;
        let out = runner.run_streaming(&[
          git.binary().display().to_string(),
          "clone".to_owned(),
          "--branch".to_owned(),
          branch.clone(),
          "--".to_owned(),
          remote.clone(),
          dest.display().to_string(),
        ])?;
        if !out.success() {
          return Err(BootstrapError::PhaseFailed {
            action:  ActionKind::CloneSources,
            command: format!("git clone {remote}"),
            code:    out.code,
          });
        }
        Ok(Some(Reversal::RemovePath { path: dest.clone() }))
      },

      // The phase this capability was planned around from the start.
      // It stood as a `warn!` stub while `xi-sources-cache-prestage`
      // could read only a flake attribute, which is why a fresh
      // machine's first build substituted from `cache.nixos.org` and
      // nothing else, however many `[cache.*]` targets its config
      // declared. Both input sources now feed the one writer, so the
      // phase performs it.
      Self::CachePrestage { sources_dir } => {
        let effect = prestager
          .prestage(sources_dir)
          .map_err(BootstrapError::CachePrestageFailed)?;
        info!("{}", effect.summary);
        // A real reversal when something was written, and the reason
        // there is nothing to reverse when nothing was. Never
        // `Reversal::pending` again: that recorded an unpaid debt, and
        // the debt is paid.
        Ok(Some(if effect.wrote {
          Reversal::CacheUnstage {
            scope: effect.scope,
          }
        } else {
          Reversal::nothing(&effect.summary)
        }))
      },

      Self::FirstSwitch {
        backend,
        sources_dir,
        host,
      } => {
        let command = backend.argv(sources_dir, host.as_deref());
        let out = runner.run_streaming(&command)?;
        if !out.success() {
          return Err(BootstrapError::PhaseFailed {
            action:  ActionKind::FirstSwitch,
            command: command.join(" "),
            code:    out.code,
          });
        }
        // Undoing an activation is a generation rollback, which is
        // `xi <scope> rollback` and not something `uninstall` should
        // replay from a receipt: the generation it would roll back to
        // may not be the one that was current at bootstrap time.
        Ok(Some(Reversal::nothing(
          "activation is undone by a generation rollback, not by uninstall",
        )))
      },

      // Owned by xi-sources-gitops.
      Self::EnableGitops { scope } => {
        warn!(
          "enabling the gitops daemon is owned by xi-sources-gitops and is \
           not implemented yet; the {scope} scope will not self-update"
        );
        Ok(Some(Reversal::pending(
          "xi-sources-gitops",
          "disable the gitops daemon",
        )))
      },

      Self::WriteReceipt { path } => {
        Ok(Some(Reversal::RemovePath { path: path.clone() }))
      },
    }
  }
}

/// Phase 2: delegate the Nix install.
///
/// Three outcomes, per spec: Nix already present is a silent no-op that
/// records nothing; `installer = "none"` on a host without Nix halts
/// naming the key; anything else shells out to the backend's own
/// documented one-liner.
fn install_nix(
  backend: Installer,
  runner: &dyn Runner,
  facts: &HostFacts,
) -> Result<Option<Reversal>, BootstrapError> {
  if facts.nix_present {
    // Recorded rather than silent (GS-008): "pre-existing" in the
    // receipt is what stops a later reversal from uninstalling a nix xi
    // never installed.
    debug!("nix is already present; recording it as pre-existing");
    return Ok(Some(Reversal::nothing(
      "nix was pre-existing; not xi's to install or remove",
    )));
  }

  if backend == Installer::None {
    return Err(BootstrapError::NixStillAbsent(installer_none_error()));
  }

  info!("installing Nix with the {backend} installer");
  let out = runner.run_shell(installer_script(backend))?;
  if !out.success() {
    return Err(BootstrapError::InstallerFailed {
      backend,
      code: out.code,
    });
  }

  // The installer claiming success while leaving no `nix` on PATH is
  // rare but not impossible (a half-applied APFS volume, a daemon that
  // failed to start). Checking is cheap and the alternative is a
  // confusing failure three phases later.
  if !runner.has_program("nix") {
    return Err(BootstrapError::NixStillAbsent(format!(
      "the {backend} installer exited 0 but `nix` is still not on PATH.\nOpen \
       a new shell (the installer edits your profile) and re-run, or check \
       its output above."
    )));
  }

  Ok(Some(nix_uninstall_argv(backend).map_or_else(
    || Reversal::nothing("nothing was installed"),
    |argv| Reversal::Run { argv },
  )))
}

/// The binary cache a stamped git path substitutes from.
pub const GIT_SUBSTITUTER: &str = "https://cache.nixos.org";

/// The pinned git store path per supported system.
///
/// Templated at release time like the bootstrap stub's inline SHA-256;
/// until that pipeline lands, these are the measured pin from
/// `openspec/changes/xi-git-one-seam/measurement-obtaining-git.md`
/// (nixpkgs 4533d929, gitMinimal 2.52.0, all three substitutable from
/// cache.nixos.org as measured on 2026-12-06).
pub const STAMPED_GIT_PATHS: &[(&str, &str)] = &[
  (
    "x86_64-linux",
    "/nix/store/a8mapvrhrzw6ahgb7iv72h3jbm5ghwdy-git-minimal-2.52.0",
  ),
  (
    "aarch64-linux",
    "/nix/store/4z8fpyp1v7b5nnzs7rlpd199ldrhjxxr-git-minimal-2.52.0",
  ),
  (
    "aarch64-darwin",
    "/nix/store/dbd3ngiax26c6grkriygc14vdwfqwlvv-git-minimal-2.52.0",
  ),
];

/// The stamped git path for this host's system.
///
/// `XI_OBTAIN_GIT_PATH` overrides the stamp. It carries the same trust
/// as the existing `XI_GIT_BIN` rung - whoever sets the process
/// environment already chooses the git - and exists for the two callers
/// that cannot use the stamp: the release pipeline templating a fresh
/// path, and the sandboxed VM test, whose guest has no network to
/// substitute the stamped one.
///
/// # Errors
///
/// Returns [`BootstrapError::GitUnstamped`] on a system the release did
/// not stamp, which is also the supported-systems list.
pub fn stamped_git_path() -> Result<String, BootstrapError> {
  if let Ok(path) = std::env::var("XI_OBTAIN_GIT_PATH")
    && !path.is_empty()
  {
    return Ok(path);
  }
  let system = format!("{}-{}", std::env::consts::ARCH, host_os());
  STAMPED_GIT_PATHS
    .iter()
    .find(|(stamped, _)| *stamped == system)
    .map(|(_, path)| (*path).to_owned())
    .ok_or(BootstrapError::GitUnstamped { system })
}

/// Obtain git from the binary cache and root it (GS-005, GS-006).
///
/// Substituting a pinned store path is a download and nothing else: no
/// evaluation, no registry, no flake. The path is then rooted so a
/// later `nix-collect-garbage` cannot take the daemon's git out from
/// under a working machine; the recorded reversal removes exactly that
/// root link and nothing else, which is what makes the reversal safe on
/// a host whose git xi did not obtain.
fn obtain_git(
  store_path: &str,
  root_link: &Path,
  runner: &dyn Runner,
  facts: &HostFacts,
) -> Result<Option<Reversal>, BootstrapError> {
  if facts.git_resolves {
    debug!("a git already resolves; the obtain phase is a no-op");
    return Ok(None);
  }
  obtain_git_via(runner, store_path, root_link)?;
  Ok(Some(Reversal::RemovePath {
    path: root_link.to_path_buf(),
  }))
}

/// The obtain itself: substitute the stamped path and root it.
///
/// Shared between [`Action::ObtainGit`] (the receipted planner phase)
/// and the live adopt path's obtain-or-use in `switch`, so the two
/// flows cannot drift in what "obtain" means.
///
/// # Errors
///
/// Returns the failing command and its exit code.
pub(crate) fn obtain_git_via(
  runner: &dyn Runner,
  store_path: &str,
  root_link: &Path,
) -> Result<(), BootstrapError> {
  // Obtain means ensure-present-then-root: when the path is already
  // valid, skip the substitution outright. `nix copy` contacts the
  // substituter even when there is nothing to copy, which on an
  // offline host turns a no-op into minutes of DNS retries.
  let present = runner.run(&[
    "nix".to_owned(),
    "path-info".to_owned(),
    store_path.to_owned(),
  ])?;
  if present.success() {
    debug!("{store_path} is already valid; only rooting it");
    return root_git(runner, store_path, root_link);
  }

  info!("obtaining git from {GIT_SUBSTITUTER}");
  let copy = runner.run_streaming(&[
    "nix".to_owned(),
    "copy".to_owned(),
    "--from".to_owned(),
    GIT_SUBSTITUTER.to_owned(),
    store_path.to_owned(),
  ])?;
  if !copy.success() {
    return Err(BootstrapError::PhaseFailed {
      action:  ActionKind::ObtainGit,
      command: format!("nix copy {store_path}"),
      code:    copy.code,
    });
  }

  root_git(runner, store_path, root_link)
}

/// Root `store_path` at `root_link` (GS-006).
fn root_git(
  runner: &dyn Runner,
  store_path: &str,
  root_link: &Path,
) -> Result<(), BootstrapError> {
  let rooted = runner.run(&[
    "nix-store".to_owned(),
    "--add-root".to_owned(),
    root_link.display().to_string(),
    "-r".to_owned(),
    store_path.to_owned(),
  ])?;
  if !rooted.success() {
    return Err(BootstrapError::PhaseFailed {
      action:  ActionKind::ObtainGit,
      command: format!("nix-store --add-root {}", root_link.display()),
      code:    rooted.code,
    });
  }
  Ok(())
}

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

/// An ordered, previewable, reversible bootstrap.
#[derive(Debug, Clone)]
pub struct BootstrapPlan {
  /// Which half of the machine this plan bootstraps.
  pub scope:          Scope,
  /// Where the receipt is written.
  pub receipt_path:   PathBuf,
  /// `ScopePaths::state_dir` for this scope - where the sources lock
  /// lives. Not derivable from `receipt_path`: at system scope the
  /// receipt sits in the state dir's *parent* (see
  /// [`receipt_dir`]), so the two have to be named separately.
  pub lock_state_dir: PathBuf,
  /// The config repo being adopted, recorded in the receipt.
  pub remote:         Option<String>,
  /// The phases, in execution order.
  pub actions:        Vec<Action>,
}

impl BootstrapPlan {
  /// An empty plan for `scope`.
  #[must_use]
  pub const fn new(
    scope: Scope,
    receipt_path: PathBuf,
    lock_state_dir: PathBuf,
  ) -> Self {
    Self {
      scope,
      receipt_path,
      lock_state_dir,
      remote: None,
      actions: Vec::new(),
    }
  }

  /// Name the config repo being adopted.
  #[must_use]
  pub fn for_remote(mut self, remote: Option<String>) -> Self {
    self.remote = remote;
    self
  }

  /// Append a phase.
  #[must_use]
  pub fn with(mut self, action: Action) -> Self {
    self.actions.push(action);
    self
  }

  /// The plan as the operator sees it before confirming.
  #[must_use]
  pub fn preview(&self) -> String {
    let body = self
      .actions
      .iter()
      .enumerate()
      .map(|(i, action)| format!("  {}. {}", i + 1, action.describe()))
      .collect::<Vec<_>>()
      .join("\n");
    format!(
      "xi will bootstrap the {} scope of this host:\n{body}\n\nEvery step is \
       recorded in {} so `xi system uninstall` can reverse it.",
      self.scope,
      self.receipt_path.display()
    )
  }

  /// Print the plan and ask, unless prompting is suppressed.
  ///
  /// The preview goes to [`Stream::Err`] and not stdout: it is about the
  /// run, not its result. The prompt that follows is
  /// [`Confirmation::ask`]'s business, and reports
  /// [`Answer::Unattended`] when there is nothing to ask on.
  ///
  /// # Errors
  ///
  /// Returns [`BootstrapError::Declined`] when the operator says no, and
  /// the same when there is no terminal to ask on - a bootstrap that
  /// cannot ask must not assume yes. [`NO_CONFIRM_ENV`] is the way
  /// through for scripted runs.
  pub fn confirm(
    &self,
    no_confirm: bool,
    sink: &Sink,
  ) -> Result<(), BootstrapError> {
    if no_confirm || no_confirm_from_env() {
      debug!("plan confirmation suppressed");
      return Ok(());
    }

    sink.line(Stream::Err, self.preview());

    match Confirmation::new("Proceed?").ask() {
      Answer::Yes => Ok(()),
      Answer::No => Err(BootstrapError::Declined),
      Answer::Unattended(why) => {
        warn!(
          "cannot prompt for confirmation ({why}); set {NO_CONFIRM_ENV}=1 to \
           run unattended"
        );
        Err(BootstrapError::Declined)
      },
    }
  }

  /// Execute every phase in order, writing the receipt as it goes.
  ///
  /// The receipt is saved after each applied phase, not at the end, so a
  /// crash or a power loss halfway through still leaves something
  /// `xi system uninstall` can reverse.
  ///
  /// Per the `xi-sources-crash-recovery` capability's "receipt
  /// consistency" rule, each phase runs inside its own
  /// [`super::transaction::Transaction`]: the sentinel is published
  /// before [`Action::apply`] runs and the receipt save - the phase's
  /// one write that matters to `xi system uninstall` - is the last thing
  /// that happens before the transaction commits and clears it. A crash
  /// between a phase's physical effect landing and its receipt entry
  /// being written leaves that sentinel behind, naming the `bootstrap`
  /// actor and the phase, for `xi sources repair` to find; nothing here
  /// depends on `Transaction`'s shadow-promotion machinery, since a
  /// bootstrap phase's effect (an installed Nix, a cloned sources dir) is
  /// not a file this process can stage beside its destination the way
  /// `switch`'s adoption can.
  ///
  /// Takes the sources lock (`ActorName::Bootstrap`) before the first
  /// phase and holds it for every phase, not just `CloneSources`: a
  /// concurrent daemon tick or switch must not race the machine's own
  /// first-run adoption. Released by `Drop` once this returns, success or
  /// failure alike. That lock is why the cache-prestage phase goes
  /// through [`cache_prestage::Prestage::run_under_held_lock`] rather
  /// than the locking entry point every other caller uses: the holder
  /// cannot wait on itself.
  ///
  /// # Errors
  ///
  /// Returns [`BootstrapError::Lock`] when the sources lock is held by
  /// another actor or `XI_SOURCES_LOCK_WAIT` is unparsable, and otherwise
  /// the first phase failure. The receipt on disk is accurate about what
  /// ran: a failing phase contributes no entry.
  pub fn execute(
    &self,
    runner: &dyn Runner,
    facts: &HostFacts,
    prestager: &dyn CachePrestager,
    sink: &Sink,
  ) -> Result<Receipt, BootstrapError> {
    let intent = format!("xi {} bootstrap", self.scope.as_str());
    let opts = LockOptions::from_env(ActorName::Bootstrap, intent)
      .map_err(BootstrapError::Lock)?;
    let _lock = SourcesLock::acquire(&self.lock_state_dir, &opts, sink)
      .map_err(|err| BootstrapError::Lock(err.to_string()))?;

    let mut receipt = Receipt::new(self.scope).for_remote(self.remote.clone());

    for action in &self.actions {
      let kind = action.kind();
      debug!("phase {kind}: {}", action.describe());

      let txn = super::transaction::Transaction::begin(
        &self.lock_state_dir,
        ActorName::Bootstrap.as_str(),
        format!(
          "xi {} bootstrap: {}",
          self.scope.as_str(),
          action.describe()
        ),
      )?;

      match action.apply(runner, facts, prestager) {
        Ok(None) => {
          info!("phase {kind} was a no-op");
          txn.commit()?;
        },
        Ok(Some(reversal)) => {
          let mut entry = ReceiptEntry::now(kind, reversal);
          if let Action::InstallNix { backend } = action {
            entry = entry.installed_by(*backend);
          }
          receipt.entries.push(entry);
          // The receipt save is the last write before the sentinel
          // comes off: a kill between here and `commit` still leaves
          // the entry on disk (the save below already finished), so
          // there is nothing for repair to reconstruct for this phase -
          // only a harmless abandoned sentinel to clear.
          receipt.save(&self.receipt_path)?;
          txn.commit()?;
        },
        Err(e) => {
          // Persist what did happen before surfacing the failure, so
          // the operator can reverse a partial bootstrap. The
          // transaction for *this* phase is dropped without committing,
          // which rolls it back (clears the sentinel): the phase itself
          // failed, not merely crashed, so there is nothing abandoned
          // to find on the next run.
          if !receipt.entries.is_empty() {
            receipt.save(&self.receipt_path)?;
          }
          return Err(e);
        },
      }
    }

    Ok(receipt)
  }
}

// ---------------------------------------------------------------------------
// Uninstall
// ---------------------------------------------------------------------------

/// Reverse a recorded bootstrap.
///
/// Entries are reversed last-applied-first, with one exception: the
/// `write-receipt` entry is held back and the receipt file is deleted at
/// the very end. Reversing it in strict order would delete the receipt
/// before the entries it describes had been reversed, which is exactly
/// the state a crash must not be able to produce.
///
/// # Errors
///
/// Returns [`BootstrapError::NoReceipt`] when there is nothing to
/// reverse, and the first reversal failure otherwise.
pub fn uninstall(
  receipt_path: &Path,
  runner: &dyn Runner,
) -> Result<Vec<ActionKind>, BootstrapError> {
  let Some(receipt) = Receipt::load(receipt_path)? else {
    return Err(BootstrapError::NoReceipt {
      path: receipt_path.to_path_buf(),
    });
  };

  let mut reversed = Vec::new();
  for entry in receipt.entries.iter().rev() {
    if entry.action == ActionKind::WriteReceipt {
      continue;
    }
    info!("reversing {}", entry.action);
    entry.reversal.execute(runner)?;
    reversed.push(entry.action);
  }

  // The receipt goes last, and only once everything it describes is
  // undone.
  if receipt_path.exists() {
    fs::remove_file(receipt_path)?;
    reversed.push(ActionKind::WriteReceipt);
  }

  Ok(reversed)
}

// ---------------------------------------------------------------------------
// Remote SSH form
// ---------------------------------------------------------------------------

/// Where the xi binary is staged on the remote host.
pub const REMOTE_BINARY: &str = "./xi-bootstrap";

/// A `ssh://[user@]host[:port]` bootstrap target.
///
/// Deliberately *not* a config-repo remote: those always carry a path,
/// and that difference is what tells the two apart in the same argument
/// position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
  /// Login user, when the operator named one.
  pub user: Option<String>,
  /// Hostname or address.
  pub host: String,
  /// Non-default port, when the operator named one.
  pub port: Option<u16>,
}

impl SshTarget {
  /// Parse a bare `ssh://[user@]host[:port]`.
  ///
  /// Returns `None` for anything else, including an `ssh://` URL with a
  /// path - that is a config repo, and reading it as a host would
  /// `scp` a binary to a machine the operator never named.
  #[must_use]
  pub fn parse(raw: &str) -> Option<Self> {
    let rest = raw.trim().strip_prefix("ssh://")?;
    if rest.is_empty() || rest.contains('/') {
      return None;
    }

    let (user, authority) = match rest.split_once('@') {
      Some((user, authority)) if !user.is_empty() => {
        (Some(user.to_owned()), authority)
      },
      Some(_) => return None,
      None => (None, rest),
    };

    let (host, port) = match authority.rsplit_once(':') {
      Some((host, port)) => (host, Some(port.parse::<u16>().ok()?)),
      None => (authority, None),
    };
    if host.is_empty() {
      return None;
    }

    Some(Self {
      user,
      host: host.to_owned(),
      port,
    })
  }

  /// The `[user@]host` string ssh and scp both take.
  #[must_use]
  pub fn destination(&self) -> String {
    self
      .user
      .as_ref()
      .map_or_else(|| self.host.clone(), |u| format!("{u}@{}", self.host))
  }
}

/// The `xi deploy` flags that replay what `xi <verb> switch <remote_url>`
/// used to do, for each scope verb this module's `verb` parameter
/// accepts.
///
/// `verb` names a scope ("home") or a system-scope mechanism ("os",
/// "darwin", "system") - the same four strings `xi <verb> switch` used
/// to accept as its command name, now passed through as `--scope`/
/// `--mechanism` instead, since `switch` itself no longer parses
/// (xi-fxgx.5.4).
fn deploy_args_for_verb(verb: &str) -> &'static [&'static str] {
  match verb {
    "home" => &["--scope", "user"],
    "os" => &["--scope", "system", "--mechanism", "nixos"],
    "darwin" => &["--scope", "system", "--mechanism", "darwin"],
    _ => &["--scope", "system", "--mechanism", "system-manager"],
  }
}

/// Bootstrap another host over SSH, running the same planner there.
///
/// The transport is three commands and no magic: copy this binary over,
/// run it with the operator's arguments, remove it. Preflight runs on
/// the far side, which is the only place that can authoritatively
/// report that host's OS, `SELinux` state, and WSL flavour.
///
/// # Errors
///
/// Returns [`BootstrapError::PhaseFailed`] for a non-zero `scp` or
/// `ssh`. The cleanup step is best-effort: a leftover binary is worth a
/// warning, not a failed bootstrap.
pub fn bootstrap_over_ssh(
  target: &SshTarget,
  remote_url: &str,
  local_binary: &Path,
  verb: &str,
  runner: &dyn Runner,
) -> Result<(), BootstrapError> {
  let dest = target.destination();

  let mut scp = vec!["scp".to_owned()];
  if let Some(port) = target.port {
    // scp spells the port -P; ssh spells it -p. Getting this backwards
    // silently copies to the wrong place.
    scp.push("-P".to_owned());
    scp.push(port.to_string());
  }
  scp.push(local_binary.display().to_string());
  scp.push(format!("{dest}:{REMOTE_BINARY}"));

  info!("copying xi to {dest}");
  let out = runner.run_streaming(&scp)?;
  if !out.success() {
    return Err(BootstrapError::PhaseFailed {
      action:  ActionKind::CheckPreflight,
      command: scp.join(" "),
      code:    out.code,
    });
  }

  let mut ssh = vec!["ssh".to_owned()];
  if let Some(port) = target.port {
    ssh.push("-p".to_owned());
    ssh.push(port.to_string());
  }
  ssh.push(dest.clone());
  ssh.push(format!(
    "{REMOTE_BINARY} deploy {} --adopt {remote_url} {remote_url}",
    deploy_args_for_verb(verb).join(" ")
  ));

  info!("bootstrapping {dest} from {remote_url}");
  let run = runner.run_streaming(&ssh)?;

  // Clean up whether or not the bootstrap succeeded: leaving a binary
  // in the login dir of a host that failed to bootstrap is worse than
  // leaving nothing.
  let mut cleanup = vec!["ssh".to_owned()];
  if let Some(port) = target.port {
    cleanup.push("-p".to_owned());
    cleanup.push(port.to_string());
  }
  cleanup.push(dest.clone());
  cleanup.push(format!("rm -f {REMOTE_BINARY}"));
  if let Ok(out) = runner.run(&cleanup)
    && !out.success()
  {
    warn!("could not remove {REMOTE_BINARY} from {dest}");
  }

  if !run.success() {
    return Err(BootstrapError::PhaseFailed {
      action:  ActionKind::FirstSwitch,
      command: ssh.join(" "),
      code:    run.code,
    });
  }

  Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[expect(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "Fine in tests"
)]
mod tests {
  use tempfile::TempDir;

  use super::{super::lock, *};

  fn facts() -> HostFacts {
    HostFacts {
      os:                "linux".to_owned(),
      nix_present:       true,
      git_resolves:      true,
      receipt:           None,
      passwordless_sudo: true,
      selinux:           Selinux::Absent,
      wsl:               Wsl::No,
    }
  }

  /// The cache-prestage seam for every plan test that is not about the
  /// cache: it claims to have written, so the phase records its real
  /// reversal, and it evaluates no flake and writes no `/etc/nix`.
  fn prestager() -> RecordingPrestager {
    RecordingPrestager::writing(Scope::System)
  }

  // -- 4.3 platform classifiers -------------------------------------------

  #[test]
  fn selinux_classifier_covers_its_three_states() {
    assert_eq!(classify_selinux(None), Selinux::Absent);
    assert_eq!(classify_selinux(Some("1\n")), Selinux::Enforcing);
    assert_eq!(classify_selinux(Some("0")), Selinux::Permissive);
  }

  #[test]
  fn wsl2_is_told_apart_from_wsl1() {
    assert_eq!(classify_wsl(None), Wsl::No);
    assert_eq!(classify_wsl(Some("6.1.0-generic")), Wsl::No);
    assert_eq!(classify_wsl(Some("4.4.0-19041-Microsoft")), Wsl::One);
    assert_eq!(
      classify_wsl(Some("5.15.90.1-microsoft-standard-WSL2")),
      Wsl::Two
    );
  }

  // -- 4.1 / 4.2 preflight ------------------------------------------------

  #[test]
  fn an_existing_receipt_is_refused_without_force() {
    let mut f = facts();
    f.receipt = Some(PathBuf::from("/var/lib/xi/bootstrap-receipt.json"));

    let err = check_preflight(&f, &PreflightOpts::default())
      .expect_err("a managed host must be refused");
    assert!(matches!(err, PreflightError::AlreadyBootstrapped { .. }));
    assert!(err.to_string().contains("--force"), "got: {err}");

    check_preflight(&f, &PreflightOpts {
      force: true,
      ..PreflightOpts::default()
    })
    .expect("--force must get past the receipt");
  }

  #[test]
  fn missing_sudo_is_refused_unless_interactive() {
    let mut f = facts();
    f.passwordless_sudo = false;

    assert_eq!(
      check_preflight(&f, &PreflightOpts::default()),
      Err(PreflightError::NoPasswordlessSudo)
    );
    check_preflight(&f, &PreflightOpts {
      interactive_sudo: true,
      ..PreflightOpts::default()
    })
    .expect("--interactive-sudo must get past it");
  }

  #[test]
  fn enforcing_selinux_is_refused_unless_allowed() {
    let mut f = facts();
    f.selinux = Selinux::Enforcing;

    assert_eq!(
      check_preflight(&f, &PreflightOpts::default()),
      Err(PreflightError::SelinuxEnforcing)
    );
    check_preflight(&f, &PreflightOpts {
      allow_selinux: true,
      ..PreflightOpts::default()
    })
    .expect("--allow-selinux must get past it");
  }

  #[test]
  fn permissive_selinux_is_fine() {
    let mut f = facts();
    f.selinux = Selinux::Permissive;
    check_preflight(&f, &PreflightOpts::default()).expect("permissive is ok");
  }

  #[test]
  fn wsl1_is_refused_and_wsl2_is_not() {
    let mut f = facts();
    f.wsl = Wsl::One;
    assert_eq!(
      check_preflight(&f, &PreflightOpts::default()),
      Err(PreflightError::Wsl1)
    );

    // No flag gets past WSL1: there is no "try anyway" that works.
    assert!(
      check_preflight(&f, &PreflightOpts {
        force:            true,
        interactive_sudo: true,
        allow_selinux:    true,
        expect_os:        None,
      })
      .is_err()
    );

    f.wsl = Wsl::Two;
    check_preflight(&f, &PreflightOpts::default()).expect("WSL2 is supported");
  }

  #[test]
  fn an_os_mismatch_names_both_sides() {
    let f = facts();
    let err = check_preflight(&f, &PreflightOpts {
      expect_os: Some("darwin"),
      ..PreflightOpts::default()
    })
    .expect_err("linux host, darwin verb");
    assert_eq!(err, PreflightError::OsMismatch {
      expected: "darwin".to_owned(),
      actual:   "linux".to_owned(),
    });
    assert!(err.to_string().contains("linux"));
    assert!(err.to_string().contains("darwin"));
  }

  // -- 5.x installer selection -------------------------------------------

  #[test]
  fn the_default_backend_is_lix_by_policy() {
    assert_eq!(default_installer(), Installer::Lix);
    assert_eq!(resolve_installer(None), Installer::Lix);
  }

  #[test]
  fn an_explicit_backend_wins_over_the_default() {
    assert_eq!(
      resolve_installer(Some(Installer::Detsys)),
      Installer::Detsys
    );
    assert_eq!(resolve_installer(Some(Installer::None)), Installer::None);
  }

  // -- GS-005 / GS-006: obtaining git -------------------------------------

  #[test]
  fn obtain_git_is_a_silent_no_op_when_a_git_resolves() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new();
    let action = Action::ObtainGit {
      store_path: "/nix/store/stamped-git".to_owned(),
      root_link:  tmp.path().join("git-root"),
    };
    let reversal = action
      .apply(&runner, &facts(), &prestager())
      .expect("a no-op succeeds");
    assert!(reversal.is_none(), "a resolvable git obtains nothing");
    assert!(!runner.ran("nix copy"), "nothing may be downloaded");
  }

  #[test]
  fn obtain_git_copies_roots_and_records_the_link_removal() {
    let tmp = TempDir::new().unwrap();
    // The stamped path is absent, as on a real bare host.
    let runner = RecordingRunner::new().failing("path-info", 1);
    let bare = HostFacts {
      git_resolves: false,
      ..facts()
    };
    let root_link = tmp.path().join("git-root");
    let action = Action::ObtainGit {
      store_path: "/nix/store/stamped-git".to_owned(),
      root_link:  root_link.clone(),
    };
    let reversal = action
      .apply(&runner, &bare, &prestager())
      .expect("obtain succeeds")
      .expect("an obtained git is recorded");
    assert!(
      runner
        .ran("nix copy --from https://cache.nixos.org /nix/store/stamped-git"),
      "the obtain is a substitution, nothing else"
    );
    assert!(
      runner.ran("nix-store --add-root"),
      "the obtained path must be rooted (GS-006)"
    );
    assert_eq!(
      reversal,
      Reversal::RemovePath { path: root_link },
      "the reversal removes only the root xi created"
    );
  }

  /// An already-valid path is only rooted: `nix copy` contacts the
  /// substituter even with nothing to copy, which on an offline host
  /// turns the no-op into minutes of DNS retries (seen live in the
  /// e2e-debian guest).
  #[test]
  fn an_already_valid_path_is_rooted_without_contacting_the_cache() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new(); // path-info succeeds: valid
    let bare = HostFacts {
      git_resolves: false,
      ..facts()
    };
    let root_link = tmp.path().join("git-root");
    let action = Action::ObtainGit {
      store_path: "/nix/store/stamped-git".to_owned(),
      root_link:  root_link.clone(),
    };
    action
      .apply(&runner, &bare, &prestager())
      .expect("obtain succeeds")
      .expect("a rooted git is still recorded");
    assert!(!runner.ran("nix copy"), "no copy for a valid path");
    assert!(runner.ran("nix-store --add-root"), "but it is still rooted");
  }

  #[test]
  fn every_supported_system_has_a_stamped_git_path() {
    for system in ["x86_64-linux", "aarch64-linux", "aarch64-darwin"] {
      assert!(
        STAMPED_GIT_PATHS
          .iter()
          .any(|(stamped, _)| *stamped == system),
        "{system} is a supported system (commit 2bf7e84) and needs a stamp"
      );
    }
    assert_eq!(STAMPED_GIT_PATHS.len(), 3, "three systems, no more");
  }

  /// 8.4: the cost bound on the Lix-by-policy default is that the
  /// repo's own substituters are configured after the clone and before
  /// anything is built. The plan order is that bound.
  #[test]
  fn the_prestage_sits_between_clone_and_first_switch() {
    let tmp = TempDir::new().unwrap();
    let kinds: Vec<ActionKind> =
      full_plan(&tmp).actions.iter().map(Action::kind).collect();
    let pos = |kind: ActionKind| {
      kinds
        .iter()
        .position(|k| *k == kind)
        .unwrap_or_else(|| panic!("{kind} must be in the plan"))
    };
    assert!(pos(ActionKind::InstallNix) < pos(ActionKind::ObtainGit));
    assert!(pos(ActionKind::ObtainGit) < pos(ActionKind::CloneSources));
    assert!(pos(ActionKind::CloneSources) < pos(ActionKind::CachePrestage));
    assert!(pos(ActionKind::CachePrestage) < pos(ActionKind::FirstSwitch));
  }

  // -- GS-008: idempotent install, the three states ------------------------

  /// State two of design.md section 6: no receipt, nix present.
  #[test]
  fn a_pre_existing_nix_is_recorded_and_no_installer_runs() {
    let runner = RecordingRunner::new();
    let reversal = install_nix(Installer::Lix, &runner, &facts())
      .expect("a pre-existing nix is not an error")
      .expect("and is recorded, not silent");
    assert!(
      matches!(reversal, Reversal::Nothing { .. }),
      "pre-existing means not xi's to remove, got {reversal:?}"
    );
    assert!(
      !runner.ran("install.lix.systems") && !runner.ran("curl"),
      "no installer may run"
    );
  }

  /// The second run of design.md section 6: a receipt refuses the whole
  /// plan, so no installer runs, no git is obtained, no clone repeats.
  #[test]
  fn a_second_run_refuses_at_preflight_and_runs_no_phase() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new();
    let seen = HostFacts {
      receipt: Some(tmp.path().join(RECEIPT_FILE)),
      ..facts()
    };
    let err = full_plan(&tmp)
      .execute(&runner, &seen, &prestager(), &Sink::capture())
      .expect_err("a receipt refuses a re-run");
    assert!(
      matches!(
        err,
        BootstrapError::Preflight(PreflightError::AlreadyBootstrapped { .. })
      ),
      "got {err:?}"
    );
    assert!(
      !runner.ran("nix copy") && !runner.ran("git clone"),
      "no phase may have run"
    );
  }

  #[test]
  fn both_installer_commands_are_the_documented_one_liners() {
    assert!(
      installer_script(Installer::Detsys)
        .contains("install.determinate.systems/nix")
    );
    assert!(
      installer_script(Installer::Detsys).contains("--determinate=false")
    );
    assert!(installer_script(Installer::Lix).contains("install.lix.systems"));
    for backend in [Installer::Detsys, Installer::Lix] {
      assert!(installer_script(backend).contains("--no-confirm"));
    }
  }

  #[test]
  fn installer_none_names_every_accepted_value() {
    let msg = installer_none_error();
    for value in Installer::ALL {
      assert!(msg.contains(value), "{value} missing from: {msg}");
    }
    assert!(msg.contains("installer"));
  }

  // -- 5.1 / 5.3 / 5.4 / 5.5 / 5.6 install delegation --------------------

  #[test]
  fn nix_present_skips_both_backends() {
    for backend in [Installer::Detsys, Installer::Lix, Installer::None] {
      let runner = RecordingRunner::new().with_program("nix");
      let applied = install_nix(backend, &runner, &facts())
        .expect("a present nix is never an error")
        .unwrap_or_else(|| panic!("{backend} must record pre-existing"));
      // Recorded rather than silent (GS-008): "pre-existing" is what
      // stops a reversal from uninstalling a nix xi never installed.
      assert!(
        matches!(applied, Reversal::Nothing { .. }),
        "{backend}: pre-existing is not xi's to remove, got {applied:?}"
      );
      assert!(runner.calls().is_empty(), "{backend} must run nothing");
    }
  }

  #[test]
  fn installer_none_halts_when_nix_is_absent() {
    let mut f = facts();
    f.nix_present = false;
    let runner = RecordingRunner::new();

    let err = install_nix(Installer::None, &runner, &f)
      .expect_err("none plus no nix must halt");
    assert!(matches!(err, BootstrapError::NixStillAbsent(..)));
    assert!(runner.calls().is_empty());
  }

  #[test]
  fn detsys_shells_out_and_records_the_reversal() {
    let mut f = facts();
    f.nix_present = false;
    let runner = RecordingRunner::new().with_program("nix");

    let reversal = install_nix(Installer::Detsys, &runner, &f)
      .expect("install must succeed")
      .expect("an install must be recorded");

    assert!(runner.ran("install.determinate.systems/nix"));
    assert_eq!(reversal, Reversal::Run {
      argv: argv(["/nix/nix-installer", "uninstall", "--no-confirm"]),
    });
  }

  #[test]
  fn lix_shells_out_to_the_lix_installer() {
    let mut f = facts();
    f.nix_present = false;
    let runner = RecordingRunner::new().with_program("nix");

    install_nix(Installer::Lix, &runner, &f).expect("install must succeed");
    assert!(runner.ran("install.lix.systems"));
    assert!(!runner.ran("determinate.systems"));
  }

  #[test]
  fn a_failing_installer_is_an_error_naming_the_backend() {
    let mut f = facts();
    f.nix_present = false;
    let runner = RecordingRunner::new()
      .with_program("nix")
      .failing("install.lix.systems", 3);

    let err = install_nix(Installer::Lix, &runner, &f)
      .expect_err("a non-zero installer must fail the phase");
    match err {
      BootstrapError::InstallerFailed { backend, code } => {
        assert_eq!(backend, Installer::Lix);
        assert_eq!(code, 3);
      },
      other => panic!("expected InstallerFailed, got {other:?}"),
    }
  }

  #[test]
  fn an_installer_that_leaves_no_nix_is_still_a_failure() {
    let mut f = facts();
    f.nix_present = false;
    // No `nix` registered: the shell-out "succeeds" but PATH is empty.
    let runner = RecordingRunner::new();

    let err = install_nix(Installer::Detsys, &runner, &f)
      .expect_err("exit 0 without nix must not pass");
    assert!(matches!(err, BootstrapError::NixStillAbsent(..)));
  }

  // -- 3.3 receipt paths --------------------------------------------------

  #[test]
  fn the_system_receipt_sits_above_the_state_dir() {
    let paths = ScopePaths {
      sources_dir: PathBuf::from("/var/lib/xi/sources"),
      state_dir:   PathBuf::from("/var/lib/xi/state"),
      config_file: PathBuf::from("/etc/xi/sources.toml"),
    };
    assert_eq!(
      receipt_path(Scope::System, &paths),
      PathBuf::from("/var/lib/xi/bootstrap-receipt.json")
    );
  }

  #[test]
  fn the_user_receipt_sits_in_the_state_dir() {
    let paths = ScopePaths {
      sources_dir: PathBuf::from("/home/u/.local/share/xi/sources"),
      state_dir:   PathBuf::from("/home/u/.local/state/xi"),
      config_file: PathBuf::from("/home/u/.config/xi/sources.toml"),
    };
    assert_eq!(
      receipt_path(Scope::User, &paths),
      PathBuf::from("/home/u/.local/state/xi/bootstrap-receipt.json")
    );
  }

  // -- 3.3 / 8.3 receipt round trip --------------------------------------

  #[test]
  fn a_receipt_round_trips_through_json() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(RECEIPT_FILE);

    let mut receipt = Receipt::new(Scope::System)
      .for_remote(Some("https://git.example/cfg".to_owned()));
    receipt.entries.push(
      ReceiptEntry::now(ActionKind::InstallNix, Reversal::Run {
        argv: argv(["/nix/nix-installer", "uninstall"]),
      })
      .installed_by(Installer::Lix),
    );
    receipt.entries.push(ReceiptEntry::now(
      ActionKind::CloneSources,
      Reversal::RemovePath {
        path: PathBuf::from("/var/lib/xi/sources"),
      },
    ));

    receipt.save(&path).expect("save");
    let loaded = Receipt::load(&path).expect("load").expect("present");

    assert_eq!(loaded, receipt);
    assert_eq!(loaded.nix_installed_by(), Some(Installer::Lix));
    assert_eq!(loaded.schema_version, RECEIPT_SCHEMA_VERSION);
  }

  #[test]
  fn an_absent_receipt_is_not_an_error() {
    let tmp = TempDir::new().unwrap();
    assert!(
      Receipt::load(&tmp.path().join(RECEIPT_FILE))
        .expect("absent is fine")
        .is_none()
    );
  }

  #[test]
  fn a_malformed_receipt_is_an_error_naming_the_file() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(RECEIPT_FILE);
    fs::write(&path, "{ not json").unwrap();

    let err = Receipt::load(&path).expect_err("malformed must not be ignored");
    assert!(matches!(err, BootstrapError::BadReceipt { .. }));
    assert!(err.to_string().contains(RECEIPT_FILE));
  }

  #[cfg(unix)]
  #[test]
  fn a_saved_receipt_is_owner_only() {
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("deep").join(RECEIPT_FILE);
    Receipt::new(Scope::User).save(&path).expect("save");

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
  }

  // -- 6.1 ssh target parsing --------------------------------------------

  #[test]
  fn an_ssh_host_is_parsed_with_and_without_user_and_port() {
    assert_eq!(
      SshTarget::parse("ssh://example.net"),
      Some(SshTarget {
        user: None,
        host: "example.net".to_owned(),
        port: None,
      })
    );
    assert_eq!(
      SshTarget::parse("ssh://admin@example.net"),
      Some(SshTarget {
        user: Some("admin".to_owned()),
        host: "example.net".to_owned(),
        port: None,
      })
    );
    assert_eq!(
      SshTarget::parse("ssh://admin@example.net:2222"),
      Some(SshTarget {
        user: Some("admin".to_owned()),
        host: "example.net".to_owned(),
        port: Some(2222),
      })
    );
  }

  /// An `ssh://` URL *with* a path is a config repo, and reading it as a
  /// host would `scp` a binary to a machine nobody named.
  #[test]
  fn an_ssh_config_repo_url_is_not_a_bootstrap_target() {
    assert_eq!(SshTarget::parse("ssh://git.example/dotfiles"), None);
    assert_eq!(SshTarget::parse("ssh://git@git.example/cfg.git"), None);
    assert_eq!(SshTarget::parse("https://git.example/cfg"), None);
    assert_eq!(SshTarget::parse("ssh://"), None);
    assert_eq!(SshTarget::parse("ssh://@host"), None);
  }

  #[test]
  fn the_ssh_destination_omits_an_absent_user() {
    assert_eq!(
      SshTarget::parse("ssh://example.net").unwrap().destination(),
      "example.net"
    );
    assert_eq!(
      SshTarget::parse("ssh://admin@example.net")
        .unwrap()
        .destination(),
      "admin@example.net"
    );
  }

  // -- 6.2 ssh transport --------------------------------------------------

  #[test]
  fn remote_bootstrap_copies_runs_and_cleans_up() {
    let runner = RecordingRunner::new();
    let target = SshTarget::parse("ssh://admin@example.net:2222").unwrap();

    bootstrap_over_ssh(
      &target,
      "https://git.example/dotfiles",
      Path::new("/usr/bin/xi"),
      "system",
      &runner,
    )
    .expect("the transport must succeed");

    let calls = runner.calls();
    assert_eq!(calls.len(), 3, "scp, ssh, cleanup: {calls:?}");
    assert!(calls[0].starts_with("scp -P 2222 /usr/bin/xi "));
    assert!(calls[0].contains("admin@example.net:"));
    assert!(calls[1].contains("ssh -p 2222 admin@example.net"));
    assert!(calls[1].contains(
      "deploy --scope system --mechanism system-manager --adopt \
       https://git.example/dotfiles https://git.example/dotfiles"
    ));
    assert!(calls[2].contains("rm -f"));
  }

  #[test]
  fn a_failed_remote_switch_still_cleans_up_the_copied_binary() {
    let runner = RecordingRunner::new().failing("deploy", 7);
    let target = SshTarget::parse("ssh://example.net").unwrap();

    let err = bootstrap_over_ssh(
      &target,
      "https://git.example/cfg",
      Path::new("/usr/bin/xi"),
      "system",
      &runner,
    )
    .expect_err("a failing remote switch must surface");
    assert!(matches!(err, BootstrapError::PhaseFailed { code: 7, .. }));
    assert!(
      runner.ran("rm -f"),
      "cleanup must still run: {:?}",
      runner.calls()
    );
  }

  #[test]
  fn a_failed_scp_does_not_run_anything_else() {
    let runner = RecordingRunner::new().failing("scp", 1);
    let target = SshTarget::parse("ssh://example.net").unwrap();

    bootstrap_over_ssh(
      &target,
      "https://git.example/cfg",
      Path::new("/usr/bin/xi"),
      "system",
      &runner,
    )
    .expect_err("a failing scp must stop the transport");
    assert_eq!(runner.calls().len(), 1);
  }

  // -- 3.1 / 3.2 the plan -------------------------------------------------

  fn full_plan(tmp: &TempDir) -> BootstrapPlan {
    let sources = tmp.path().join("sources");
    let plan = BootstrapPlan::new(
      Scope::System,
      tmp.path().join(RECEIPT_FILE),
      tmp.path().join("state"),
    );
    plan
      .for_remote(Some("https://git.example/cfg".to_owned()))
      .with(Action::CheckPreflight(PreflightOpts::default()))
      .with(Action::InstallNix {
        backend: Installer::Detsys,
      })
      .with(Action::ObtainGit {
        store_path: "/nix/store/stamped-git".to_owned(),
        root_link:  tmp.path().join("git-root"),
      })
      .with(Action::CloneSources {
        remote:       "https://git.example/cfg".to_owned(),
        branch:       "main".to_owned(),
        dest:         sources.clone(),
        git_fallback: Some(tmp.path().join("git-root")),
      })
      .with(Action::CachePrestage {
        sources_dir: sources.clone(),
      })
      .with(Action::FirstSwitch {
        backend:     SwitchBackend::NixosRebuild,
        sources_dir: sources,
        host:        Some("laptop".to_owned()),
      })
      .with(Action::EnableGitops {
        scope: Scope::System,
      })
      .with(Action::WriteReceipt {
        path: tmp.path().join(RECEIPT_FILE),
      })
  }

  #[test]
  fn the_preview_lists_every_phase_in_order() {
    let tmp = TempDir::new().unwrap();
    let preview = full_plan(&tmp).preview();

    for fragment in [
      "check this host",
      "install Nix with the detsys installer",
      "clone https://git.example/cfg",
      "configure substituters",
      "nixos-rebuild switch --flake",
      "enable the gitops daemon",
      "record what was done",
    ] {
      assert!(preview.contains(fragment), "{fragment} missing: {preview}");
    }
    assert!(preview.contains("uninstall"), "got: {preview}");
  }

  #[test]
  fn the_phases_execute_in_the_spec_order() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");

    let receipt = full_plan(&tmp)
      .execute(&runner, &facts(), &prestager(), &Sink::capture())
      .expect("the plan must run");

    // InstallNix IS present even though `nix` already was: GS-008 wants
    // "pre-existing" in the receipt so the reversal knows whose nix it
    // is. ObtainGit is absent: a resolvable git obtains nothing, and an
    // un-run phase in the receipt would claim an effect that did not
    // happen.
    assert_eq!(receipt.applied_kinds(), vec![
      ActionKind::CheckPreflight,
      ActionKind::InstallNix,
      ActionKind::CloneSources,
      ActionKind::CachePrestage,
      ActionKind::FirstSwitch,
      ActionKind::EnableGitops,
      ActionKind::WriteReceipt,
    ]);
    assert_eq!(receipt.remote.as_deref(), Some("https://git.example/cfg"));
  }

  // -- 4.3 the cache-prestage phase ---------------------------------------

  /// Task 4.3: the phase performs the prestage and records how to
  /// reverse it.
  ///
  /// Both halves in one test because they are one claim: a phase that
  /// acts but records `Reversal::pending` is the stub this replaced, and
  /// a phase that records a reversal without acting is worse.
  #[test]
  fn the_cache_prestage_phase_prestages_the_clone_and_records_the_unstage() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");
    let prestager = RecordingPrestager::writing(Scope::System);

    let receipt = full_plan(&tmp)
      .execute(&runner, &facts(), &prestager, &Sink::capture())
      .expect("the plan must run");

    assert_eq!(
      prestager.asked(),
      vec![tmp.path().join("sources")],
      "the phase prestages from the clone phase 3 made, not from somewhere \
       else"
    );
    let entry = receipt
      .entries
      .iter()
      .find(|e| e.action == ActionKind::CachePrestage)
      .expect("the phase must appear in the receipt");
    assert_eq!(entry.reversal, Reversal::CacheUnstage {
      scope: Scope::System,
    });
  }

  /// A run that wrote nothing - no cache declared anywhere, or a
  /// module-owned `nix.conf` - records the reason, not a debt.
  #[test]
  fn a_prestage_that_wrote_nothing_records_why_there_is_nothing_to_reverse() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");
    let prestager =
      RecordingPrestager::quiet(Scope::System, "a Nix module manages nix.conf");

    let receipt = full_plan(&tmp)
      .execute(&runner, &facts(), &prestager, &Sink::capture())
      .expect("writing nothing is not a failure");

    let entry = receipt
      .entries
      .iter()
      .find(|e| e.action == ActionKind::CachePrestage)
      .expect("the phase still ran");
    let Reversal::Nothing { note } = &entry.reversal else {
      panic!("expected a reason, got {:?}", entry.reversal);
    };
    assert!(note.contains("Nix module"), "got: {note}");
    assert!(
      !matches!(entry.reversal, Reversal::Pending { .. }),
      "the pending debt this phase used to record has been paid"
    );
  }

  /// A failing prestage stops the plan before the first switch, and
  /// contributes no receipt entry: the host's substituters are not in
  /// effect and the receipt must not say otherwise.
  #[test]
  fn a_failing_prestage_stops_the_plan_and_records_nothing_for_itself() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");
    let prestager =
      RecordingPrestager::failing(Scope::System, "refusing 1 unverifiable key");

    let err = full_plan(&tmp)
      .execute(&runner, &facts(), &prestager, &Sink::capture())
      .expect_err("a failing prestage must stop the plan");
    let BootstrapError::CachePrestageFailed(message) = &err else {
      panic!("expected CachePrestageFailed, got {err:?}");
    };
    assert!(message.contains("unverifiable"), "got: {message}");

    let receipt = Receipt::load(&tmp.path().join(RECEIPT_FILE))
      .expect("load")
      .expect("the partial receipt must exist");
    assert_eq!(receipt.applied_kinds(), vec![
      ActionKind::CheckPreflight,
      ActionKind::InstallNix,
      ActionKind::CloneSources,
    ]);
    assert!(
      !runner.ran("nixos-rebuild"),
      "the first switch must not run without the caches it was sequenced after"
    );
  }

  /// The reversal is real, which is the other half of task 4.3: it puts
  /// `nix.conf` back byte-for-byte and takes the fragment and the
  /// receipt with it.
  ///
  /// `#[serial]` plus `EnvGuard`, the house pattern, because
  /// `Reversal::CacheUnstage` resolves this scope's real paths and the
  /// only honest way to point it at a fixture is the same
  /// XDG re-rooting the capability already honours. User scope on
  /// purpose: the system scope's reversal would reload the nix-daemon,
  /// which is a `systemctl` call no test may make.
  #[test]
  #[serial_test::serial]
  fn the_cache_unstage_reversal_restores_nix_conf_byte_for_byte() {
    let tmp = TempDir::new().unwrap();
    let config_home = tmp.path().join("config");
    let state_home = tmp.path().join("state");
    let _config = crate::test_utils::EnvGuard::new(
      "XDG_CONFIG_HOME",
      &config_home.display().to_string(),
    );
    let _state = crate::test_utils::EnvGuard::new(
      "XDG_STATE_HOME",
      &state_home.display().to_string(),
    );

    let paths = cache_prestage::ConfPaths::resolve(Scope::User);
    fs::create_dir_all(paths.nix_conf.parent().unwrap()).unwrap();
    fs::create_dir_all(paths.receipt.parent().unwrap()).unwrap();

    let before = "experimental-features = nix-command flakes\n";
    let appended = format!("{}\n", cache_prestage::INCLUDE_LINE);
    fs::write(&paths.nix_conf, format!("{before}{appended}")).unwrap();
    let settings = cache_prestage::CacheSettings {
      substituters:        vec!["https://cache.example.org".to_owned()],
      trusted_public_keys: Vec::new(),
    };
    fs::write(&paths.xi_conf, cache_prestage::render_xi_conf(&settings))
      .unwrap();
    cache_prestage::CacheReceipt {
      schema_version: cache_prestage::CACHE_SCHEMA_VERSION,
      scope: Scope::User,
      nix_conf: paths.nix_conf.clone(),
      xi_conf: paths.xi_conf.clone(),
      nix_conf_sha256_before: cache_prestage::sha256_hex(before),
      include_line: cache_prestage::INCLUDE_LINE.to_owned(),
      appended_suffix: Some(appended),
      timestamp: "2026-01-01T00:00:00Z".to_owned(),
      attr_path: "nixCache.settings".to_owned(),
      settings,
    }
    .store(&paths.receipt)
    .unwrap();

    let runner = RecordingRunner::new();
    Reversal::CacheUnstage { scope: Scope::User }
      .execute(&runner)
      .expect("the recorded prestage must reverse");

    assert_eq!(fs::read_to_string(&paths.nix_conf).unwrap(), before);
    assert!(!paths.xi_conf.exists(), "the fragment must be gone");
    assert!(!paths.receipt.exists(), "the cache receipt must be gone");
    assert!(
      runner.calls().is_empty(),
      "the reversal is a library call, not a command"
    );
  }

  /// Nothing to reverse is not a failure: an operator who already ran
  /// `unstage` by hand must still be able to finish an `uninstall`.
  #[test]
  #[serial_test::serial]
  fn a_cache_unstage_with_no_receipt_is_not_a_failure() {
    let tmp = TempDir::new().unwrap();
    let _config = crate::test_utils::EnvGuard::new(
      "XDG_CONFIG_HOME",
      &tmp.path().join("config").display().to_string(),
    );
    let _state = crate::test_utils::EnvGuard::new(
      "XDG_STATE_HOME",
      &tmp.path().join("state").display().to_string(),
    );

    Reversal::CacheUnstage { scope: Scope::User }
      .execute(&RecordingRunner::new())
      .expect("a prestage that is already reversed is reversed");
  }

  /// xi-spbi: every phase's receipt save runs inside the transaction
  /// boundary `xi-sources-crash-recovery` requires, and a fully
  /// successful run leaves no trace of it - each phase's sentinel is
  /// published, then cleared on that same phase's commit.
  #[test]
  fn a_successful_execute_leaves_no_transaction_sentinel_behind() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");

    full_plan(&tmp)
      .execute(&runner, &facts(), &prestager(), &Sink::capture())
      .expect("the plan must run");

    assert!(
      !tmp
        .path()
        .join("state")
        .join(super::super::transaction::SENTINEL_NAME)
        .exists(),
      "every phase's transaction must have committed and cleared its own \
       sentinel"
    );
  }

  /// xi-spbi, the acceptance criterion itself: a kill between a phase's
  /// receipt save and its transaction committing - the narrowest window
  /// the receipt-consistency rule defines - leaves an
  /// `AbandonedTransaction` finding naming the `bootstrap` actor, which
  /// `xi sources repair` then clears. Driven the same way
  /// `switch::tests::a_kill_before_commit_leaves_an_abandoned_
  /// transaction_naming_switch` is: `mem::forget` stands in for the
  /// SIGKILL a real crash would be, because this test process is itself
  /// alive and a live owner's sentinel must never be reported abandoned.
  #[test]
  fn a_kill_mid_phase_leaves_an_abandoned_transaction_naming_bootstrap() {
    use super::super::{
      repair::{self, Finding, RepairContext},
      transaction::{SENTINEL_NAME, Sentinel, Transaction},
    };

    let tmp = TempDir::new().unwrap();
    let state_dir = tmp.path().join("state");

    let txn = Transaction::begin(
      &state_dir,
      ActorName::Bootstrap.as_str(),
      "xi system bootstrap: install Nix",
    )
    .expect("begin transaction");
    std::mem::forget(txn);

    let mut sentinel = Sentinel::load(&state_dir)
      .expect("load sentinel")
      .expect("sentinel present");
    assert_eq!(
      sentinel.actor, "bootstrap",
      "a bootstrap phase must open its transaction under the bootstrap actor \
       name"
    );
    sentinel.pid = 0x7FFF_FFFF; // Above any real pid: stands in for "gone".
    fs::write(
      state_dir.join(SENTINEL_NAME),
      serde_json::to_vec_pretty(&sentinel).expect("serialise sentinel"),
    )
    .expect("rewrite sentinel as abandoned");

    let ctx = RepairContext {
      scope:            Scope::System,
      sources_dir:      tmp.path().join("sources"),
      state_dir:        state_dir.clone(),
      nix_conf:         None,
      xi_conf:          None,
      receipt_evidence: Vec::new(),
      resume_sync:      false,
    };

    let abandoned = repair::discover(&ctx)
      .expect("discover")
      .findings
      .into_iter()
      .find_map(|f| {
        match f {
          Finding::AbandonedTransaction { actor, .. } => Some(actor),
          _ => None,
        }
      })
      .expect("an abandoned transaction finding naming bootstrap");
    assert_eq!(abandoned, "bootstrap");

    let report = repair::execute(&ctx, false).expect("repair");
    assert!(report.is_clean(), "failures: {:?}", report.failures);
    assert!(
      !state_dir.join(SENTINEL_NAME).exists(),
      "repair clears the abandoned sentinel a killed phase left behind"
    );
  }

  /// xi-wtrq: `execute` takes the sources lock (`ActorName::Bootstrap`)
  /// before the first phase and releases it once it returns, so a
  /// concurrent daemon tick or switch cannot race first-run adoption.
  #[test]
  fn execute_takes_the_sources_lock_and_releases_it() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().with_program("nix");

    full_plan(&tmp)
      .execute(&runner, &facts(), &prestager(), &Sink::capture())
      .expect("the plan must run");

    let lock_path = tmp.path().join("state").join(lock::LOCK_FILE);
    assert!(
      lock_path.is_file(),
      "execute must have taken the lock, which creates {}",
      lock_path.display()
    );
    assert_eq!(
      fs::read_to_string(&lock_path).unwrap().trim(),
      "",
      "a released lock leaves an empty record"
    );
  }

  /// A plan cannot run while another actor holds the sources lock: the
  /// error names the holder rather than racing it.
  ///
  /// `#[serial]` plus `EnvGuard`, the house pattern
  /// (`crate::installable::tests`) for a test that has to mutate
  /// `XI_SOURCES_LOCK_WAIT`: `execute` has no `wait_for` of its own to
  /// shorten, only the env override `LockOptions::from_env` reads, and
  /// mutating process env is not safe across parallel tests.
  #[test]
  #[serial_test::serial]
  fn execute_refuses_a_held_lock_and_names_the_holder() {
    let _env = crate::test_utils::EnvGuard::new(lock::LOCK_WAIT_ENV, "50ms");
    let tmp = TempDir::new().unwrap();
    let state_dir = tmp.path().join("state");
    let runner = RecordingRunner::new().with_program("nix");

    let held = SourcesLock::acquire(
      &state_dir,
      &LockOptions::new(ActorName::Daemon, "tick").without_refresh(),
      &Sink::capture(),
    )
    .expect("the test takes the free lock first");

    let err = full_plan(&tmp)
      .execute(&runner, &facts(), &prestager(), &Sink::capture())
      .expect_err("a held lock must refuse the plan");
    let BootstrapError::Lock(message) = &err else {
      panic!("expected BootstrapError::Lock, got {err:?}");
    };
    assert!(message.contains("daemon"), "got: {message}");
    assert!(
      !runner.ran("git clone"),
      "a plan refused on the lock must not have run any phase"
    );

    held.release().expect("release");
  }

  /// Scenario: Nix install fails, bootstrap halts.
  #[test]
  fn a_failing_install_stops_the_plan_and_records_only_preflight() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new().failing("determinate.systems", 1);
    let mut f = facts();
    f.nix_present = false;

    let err = full_plan(&tmp)
      .execute(&runner, &f, &prestager(), &Sink::capture())
      .expect_err("a failing installer must stop the plan");
    assert!(matches!(err, BootstrapError::InstallerFailed { .. }));

    let receipt = Receipt::load(&tmp.path().join(RECEIPT_FILE))
      .expect("load")
      .expect("the partial receipt must exist");
    assert_eq!(receipt.applied_kinds(), vec![ActionKind::CheckPreflight]);
    assert!(!runner.ran("git clone"), "phase 3 must not have run");
  }

  /// Scenario: Sources clone fails, Nix install reversal available.
  #[test]
  fn a_failing_clone_leaves_the_nix_install_reversible() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new()
      .with_program("nix")
      .failing("git clone", 128);
    let mut f = facts();
    f.nix_present = false;

    full_plan(&tmp)
      .execute(&runner, &f, &prestager(), &Sink::capture())
      .expect_err("a failing clone must stop the plan");

    let receipt = Receipt::load(&tmp.path().join(RECEIPT_FILE))
      .expect("load")
      .expect("partial receipt");
    assert_eq!(receipt.applied_kinds(), vec![
      ActionKind::CheckPreflight,
      ActionKind::InstallNix,
    ]);
    assert_eq!(receipt.nix_installed_by(), Some(Installer::Detsys));

    let reversed = uninstall(&tmp.path().join(RECEIPT_FILE), &runner)
      .expect("the partial bootstrap must be reversible");
    assert!(reversed.contains(&ActionKind::InstallNix));
    assert!(runner.ran("/nix/nix-installer uninstall"));
  }

  // -- 7.x / 8.3 uninstall ------------------------------------------------

  /// Scenario: Full round trip is reversible.
  #[test]
  fn a_full_bootstrap_reverses_to_the_state_it_started_from() {
    let tmp = TempDir::new().unwrap();
    let receipt_path = tmp.path().join(RECEIPT_FILE);
    let sources = tmp.path().join("sources");
    let runner = RecordingRunner::new().with_program("nix");

    // Stand in for the clone the real phase 3 would have made.
    fs::create_dir_all(sources.join(".git")).unwrap();

    let plan = BootstrapPlan::new(
      Scope::System,
      receipt_path.clone(),
      tmp.path().join("state"),
    )
    .with(Action::CheckPreflight(PreflightOpts::default()))
    .with(Action::CloneSources {
      remote:       "https://git.example/cfg".to_owned(),
      branch:       "main".to_owned(),
      dest:         sources.clone(),
      git_fallback: None,
    })
    .with(Action::WriteReceipt {
      path: receipt_path.clone(),
    });
    plan
      .execute(&runner, &facts(), &prestager(), &Sink::capture())
      .expect("bootstrap");
    assert!(receipt_path.is_file());

    let reversed = uninstall(&receipt_path, &runner).expect("uninstall");

    assert_eq!(reversed, vec![
      ActionKind::CloneSources,
      ActionKind::CheckPreflight,
      ActionKind::WriteReceipt,
    ]);
    assert!(!sources.exists(), "the clone must be gone");
    assert!(!receipt_path.exists(), "the receipt must be gone");
  }

  #[test]
  fn uninstalling_an_unmanaged_host_says_so() {
    let tmp = TempDir::new().unwrap();
    let runner = RecordingRunner::new();
    let err = uninstall(&tmp.path().join(RECEIPT_FILE), &runner)
      .expect_err("nothing to reverse must be an error");
    assert!(matches!(err, BootstrapError::NoReceipt { .. }));
  }

  #[test]
  fn uninstall_calls_the_backend_that_installed_nix() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(RECEIPT_FILE);
    let mut receipt = Receipt::new(Scope::System);
    receipt.entries.push(
      ReceiptEntry::now(ActionKind::InstallNix, Reversal::Run {
        argv: nix_uninstall_argv(Installer::Lix).unwrap(),
      })
      .installed_by(Installer::Lix),
    );
    receipt.save(&path).unwrap();

    let runner = RecordingRunner::new();
    uninstall(&path, &runner).expect("uninstall");
    assert!(runner.ran("/nix/nix-installer uninstall --no-confirm"));
  }

  #[test]
  fn a_failing_reversal_stops_the_uninstall() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(RECEIPT_FILE);
    let mut receipt = Receipt::new(Scope::System);
    receipt.entries.push(ReceiptEntry::now(
      ActionKind::InstallNix,
      Reversal::Run {
        argv: argv(["/nix/nix-installer", "uninstall"]),
      },
    ));
    receipt.save(&path).unwrap();

    let runner = RecordingRunner::new().failing("nix-installer", 1);
    let err = uninstall(&path, &runner).expect_err("a failing reversal");
    assert!(matches!(err, BootstrapError::ReversalFailed { .. }));
    assert!(
      path.is_file(),
      "the receipt must survive a failed reversal so it can be retried"
    );
  }

  #[test]
  fn the_switch_backends_build_from_the_sources_dir() {
    let dir = Path::new("/var/lib/xi/sources");
    assert_eq!(
      SwitchBackend::NixosRebuild.argv(dir, Some("laptop")),
      argv([
        "nixos-rebuild",
        "switch",
        "--flake",
        "/var/lib/xi/sources#laptop",
      ])
    );
    assert_eq!(
      SwitchBackend::HomeManager.argv(dir, None),
      argv(["home-manager", "switch", "--flake", "/var/lib/xi/sources"])
    );
    assert!(
      SwitchBackend::DarwinRebuild
        .argv(dir, Some("mac"))
        .contains(&"darwin-rebuild".to_owned())
    );
  }
}

#[cfg(test)]
mod gc_tests {
  #![expect(clippy::expect_used, reason = "Fine in tests")]

  use std::{io, path::Path, process::Command};

  use tempfile::TempDir;

  use super::{CommandOutcome, Runner, obtain_git_via};

  /// A [`Runner`] that redirects the obtain's exact commands into a
  /// scratch store, so a REAL `nix-store --gc` can be run against the
  /// root they create without touching the host store (task 11.3).
  /// Only the store is redirected; the subcommands, the `--add-root`
  /// argument shape and the root link are the production ones.
  struct ScratchStoreRunner {
    store:   String,
    /// `<nix package>/bin`, absolute: the nextest environment has no
    /// nix on PATH, so `nix`/`nix-store` resolve through it.
    nix_bin: std::path::PathBuf,
  }

  impl ScratchStoreRunner {
    fn exec(&self, argv: &[String]) -> io::Result<CommandOutcome> {
      let rewritten: Vec<String> = if argv[0] == "nix" && argv[1] == "copy" {
        // The production `--from <substituter>` becomes `--to <scratch>`:
        // the path is already valid on the host, so the copy is local.
        vec![
          "nix".into(),
          "copy".into(),
          "--no-check-sigs".into(),
          "--to".into(),
          self.store.clone(),
          argv[4].clone(),
        ]
      } else {
        let mut v = vec![argv[0].clone(), "--store".into(), self.store.clone()];
        v.extend(argv[1..].iter().cloned());
        v
      };
      let out = Command::new(self.nix_bin.join(&rewritten[0]))
        .args(&rewritten[1..])
        .output()?;
      Ok(CommandOutcome {
        code:   out.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
      })
    }
  }

  impl Runner for ScratchStoreRunner {
    fn has_program(&self, _program: &str) -> bool {
      true
    }

    fn run(&self, argv: &[String]) -> io::Result<CommandOutcome> {
      self.exec(argv)
    }

    fn run_streaming(&self, argv: &[String]) -> io::Result<CommandOutcome> {
      self.exec(argv)
    }

    fn run_shell(&self, _script: &str) -> io::Result<CommandOutcome> {
      unreachable!("the obtain never shells out")
    }
  }

  /// A file with fixed content, so `add-path` is idempotent.
  fn tmp_payload() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("xi-gc-probe-payload");
    std::fs::create_dir_all(&dir).expect("payload dir");
    let file = dir.join("probe");
    std::fs::write(&file, "xi-gc-probe-v1\n").expect("payload");
    dir
  }

  fn gc(nix_bin: &Path, store: &str) {
    let out = Command::new(nix_bin.join("nix-store"))
      .args(["--store", store, "--gc"])
      .output()
      .expect("nix-store --gc should run");
    assert!(
      out.status.success(),
      "gc failed: {}",
      String::from_utf8_lossy(&out.stderr)
    );
  }

  /// GS-006 against a real garbage collector: the obtained path
  /// survives a GC while the root link stands, and is collected once
  /// the link - exactly what the recorded reversal removes - is gone.
  #[test]
  fn an_obtained_path_survives_gc_until_its_root_is_removed() {
    // The nix binaries, absolute: the nextest environment has no PATH
    // entry for them.
    let probe = Command::new("sh")
      .args([
        "-c",
        "readlink -f ${XI_NIX_BIN:-$(command -v nix)} 2>/dev/null",
      ])
      .output()
      .expect("sh runs");
    let resolved = String::from_utf8_lossy(&probe.stdout).trim().to_owned();
    let Some(rest) = resolved.strip_prefix("/nix/store/") else {
      // Skip silently (the sink-surface guard bans direct stream
      // writes crate-wide, tests included): no store-installed nix.
      return;
    };
    let nix_bin = Path::new("/nix/store")
      .join(rest.split('/').next().expect("store path component"))
      .join("bin");

    // The path under test is a fixed-content probe object, NOT a real
    // package: the collector treats any store path mapped by a running
    // process as a runtime root, so a binary something on the host
    // executes (nix itself, git's glibc) can never be collected and
    // would fail this test's second half for reasons outside it.
    // Fixed content keeps the host-store side-effect to one tiny
    // idempotent entry.
    let payload = tmp_payload();
    let add = Command::new(nix_bin.join("nix"))
      .args(["store", "add-path", "--name", "xi-gc-probe"])
      .arg(&payload)
      .output()
      .expect("nix runs");
    if !add.status.success() {
      // Skip silently (see above): the host store is not writable
      // here, e.g. inside a build sandbox.
      return;
    }
    let store_path = String::from_utf8_lossy(&add.stdout).trim().to_owned();

    let tmp = TempDir::new().expect("tempdir");
    let store = format!("local?root={}", tmp.path().display());
    let root_link = tmp.path().join("git-root");

    obtain_git_via(
      &ScratchStoreRunner {
        store:   store.clone(),
        nix_bin: nix_bin.clone(),
      },
      &store_path,
      &root_link,
    )
    .expect("the obtain succeeds against the scratch store");

    let in_scratch = tmp.path().join(store_path.trim_start_matches('/'));
    assert!(in_scratch.exists(), "the copy landed in the scratch store");
    assert!(root_link.exists(), "the root link exists");

    gc(&nix_bin, &store);
    assert!(
      in_scratch.exists(),
      "a rooted path must survive garbage collection (GS-006)"
    );

    // The reversal removes exactly the link; after it, GC may collect.
    std::fs::remove_file(&root_link).expect("remove root link");
    gc(&nix_bin, &store);
    assert!(
      !in_scratch.exists(),
      "an unrooted path must be collectable, or the reversal would leak"
    );
  }
}
