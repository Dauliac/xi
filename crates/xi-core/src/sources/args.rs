//! The `xi <scope> sources` maintenance surface.
//!
//! This group lives in `xi-core` rather than in the `xi` binary crate
//! because every scope crate (`xi-nixos`, `xi-darwin`, `xi-home`) has to
//! mount it, and none of them can depend on `xi`.
//!
//! There is deliberately no `--scope` flag. Scope comes from the verb
//! that owns the group, resolved through [`Scope`], so it cannot be
//! stated twice and cannot contradict itself. See
//! `openspec/changes/xi-sources-config/design.md`.
//!
//! This is the operator-maintenance surface, not the way a machine is
//! set up: that is `xi deploy --adopt [<remote-url>]`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use clap::{Args, Subcommand};
use color_eyre::{Result, eyre::eyre};
use tracing::{debug, warn};
use xi_view::{Plain, Renderer as _};

use super::{
  GitopsHealth,
  Scope,
  SourcesContext,
  SourcesId,
  SourcesStatusResponse,
  cache_prestage::{self, PrestageOptions, PrestageStatus},
  config::{Layers, Provenance, ResolvedSources, ScopePaths, SourcesConfig},
  conflict::{
    DiffDisclosure,
    ObservedRefs,
    SourcesDiffResponse,
    SourcesSyncResponse,
    SyncRequest,
    sync,
    three_way_diff,
  },
  events::{self, EventKind, EventsQuery},
  lock::{ActorName, LockOptions, SourcesLock},
  log::{self, Level as LogLevelFilter, TailFilter, TailRequest},
};
use crate::{
  command::ElevationStrategy,
  sink::{Sink, Stream},
};

/// Inspect and manage the config repo this scope deploys from
#[derive(Debug, Clone, Args)]
pub struct SourcesProxy {
  #[clap(subcommand)]
  pub command: SourcesCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum SourcesCommand {
  /// Report the sources model for this scope as a JSON envelope
  Status(StatusArgs),
  /// Diff the remote, the sources dir and the working dir
  Diff(DiffArgs),
  /// Copy the sources dir over the working dir, one way
  Sync(SyncArgs),
  /// Prestage, unstage or inspect this scope's binary-cache config
  Cache(CacheProxy),
  /// Read the gitops daemon's structured log for this scope
  Log(LogArgs),
  /// List the gitops daemon's structured events for this scope
  Events(EventsArgs),
}

/// `xi <scope> sources log` - the log-reading verb group.
///
/// A group of one today (`tail`); `xi-sources-observability` names no
/// second log-reading verb, so this stays a group rather than a bare
/// `xi <scope> sources log-tail` for the same reason `sources` itself
/// is a group: room to grow without a breaking rename.
#[derive(Debug, Clone, Args)]
pub struct LogArgs {
  #[clap(subcommand)]
  pub command: LogCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum LogCommand {
  /// Stream the resolved sink's log
  Tail(LogTailArgs),
}

#[derive(Debug, Clone, Args)]
pub struct LogTailArgs {
  /// Keep streaming as new lines arrive, like `tail -f`.
  #[arg(long)]
  pub follow: bool,

  /// Only show lines at or after this RFC 3339 timestamp.
  ///
  /// At system scope this is passed through to `journalctl --since`
  /// verbatim, which also accepts relative forms (`"1 hour ago"`); at
  /// user scope only RFC 3339 is understood, since there is no
  /// `journalctl` doing the parsing.
  #[arg(long)]
  pub since: Option<String>,

  /// Only show lines at or above this level (trace|debug|info|warn|error).
  #[arg(long)]
  pub level: Option<String>,
}

/// `xi <scope> sources events` - the event-store readout verb.
#[derive(Debug, Clone, Args)]
pub struct EventsArgs {
  /// Only show events at or after this RFC 3339 timestamp.
  #[arg(long)]
  pub since: Option<String>,

  /// Only show events of this kind (fetch|advance|verify|build|activate|
  /// hook|lock-wait).
  #[arg(long)]
  pub kind: Option<String>,

  /// Show at most this many events.
  #[arg(long)]
  pub limit: Option<u32>,

  /// Emit the house JSON envelope instead of a plain table.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct StatusArgs {
  /// Remote URL of the config repo.
  ///
  /// Highest rung of the precedence ladder. Omit it to let
  /// `XI_SOURCES_REMOTE`, `.xi.toml [sources]`, or the Nix module
  /// answer.
  #[arg(long, env = "XI_SOURCES_REMOTE")]
  pub remote: Option<String>,

  /// Add a `provenance` map naming the rung that answered for each key.
  #[arg(long)]
  pub explain: bool,

  /// Emit the house JSON envelope instead of the resolved-config report.
  ///
  /// This surface used to print the envelope and nothing else, so the
  /// provenance it computed was reachable only by a machine. Task 2.7
  /// makes the human report the default and keeps the envelope here,
  /// unchanged, for the readers that parse it.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct DiffArgs {
  /// Emit the house JSON envelope instead of the plain diff body.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct SyncArgs {
  /// Overwrite uncommitted edits in the working dir.
  ///
  /// The edits are lost without recovery. Without this flag a dirty
  /// working dir is a refusal, which is the default because the sync is
  /// a copy-with-erase and git cannot undo what was never committed.
  #[arg(long)]
  pub force_dirty: bool,

  /// Emit the house JSON envelope instead of a human summary.
  #[arg(long)]
  pub json: bool,
}

/// `xi <scope> sources cache ...`: prestage, unstage, status.
#[derive(Debug, Clone, Args)]
pub struct CacheProxy {
  #[clap(subcommand)]
  pub command: CacheCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum CacheCommand {
  /// Discover this scope's declared caches and write them before the
  /// first build
  Prestage(CachePrestageArgs),
  /// Reverse a prestage, restoring `nix.conf` byte-for-byte
  Unstage(CacheUnstageArgs),
  /// Report whether a prestage is active and what it put in effect
  Status(CacheStatusArgs),
}

#[derive(Debug, Clone, Args)]
pub struct CachePrestageArgs {
  /// `<flake-ref>[#<attr>]` to pure-eval the cache settings from.
  ///
  /// Defaults to this scope's own sources dir, and the attribute path
  /// defaults to the well-known candidates for this scope's hostname
  /// and user when no `#<attr>` is given.
  pub target: Option<String>,

  /// Skip the HTTPS key check and take the flake's declared keys on
  /// faith.
  ///
  /// For airgapped setups and caches with no metadata endpoint. Prints
  /// a warning naming every key it waves through.
  #[arg(long)]
  pub trust_declared_keys: bool,

  /// Emit the house JSON envelope instead of a human summary.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct CacheUnstageArgs {
  /// Emit the house JSON envelope instead of a human summary.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct CacheStatusArgs {
  /// Emit the house JSON envelope instead of a human summary.
  #[arg(long)]
  pub json: bool,
}

impl SourcesProxy {
  /// Dispatch the selected verb at `scope`.
  ///
  /// `scope` is supplied by the parent command, which is the only thing
  /// that knows it. `elevation` likewise, and for a sharper reason: the
  /// strategy comes from the global `-e, --elevation-strategy`, which
  /// only the composition root parses, and every scope head's `Sources`
  /// arm used to call `proxy.run(Self::scope(), sink)` and drop it while
  /// each sibling arm passed it on. So the flag this subcommand's own
  /// `--help` advertises did nothing at all, and the one verb that needs
  /// it had to be prefixed with `sudo` by hand. See
  /// `openspec/changes/xi-binary-cache-pull/design.md`, "the root /
  /// non-root tension".
  ///
  /// `None` means the head that mounted this group cannot reach a
  /// privileged write. `xi home sources` is the one such head: its scope
  /// is [`Scope::User`], whose files live under the caller's own
  /// `$XDG_CONFIG_HOME`.
  ///
  /// # Errors
  ///
  /// Propagates config-load, I/O and serialisation errors.
  pub fn run(
    self,
    scope: Scope,
    elevation: Option<&ElevationStrategy>,
    sink: &Sink,
  ) -> Result<()> {
    // The read-path rule, enforced here rather than trusted to each
    // verb: a strategy only reaches a verb that is allowed to write.
    // `SourcesCommand::elevates` is the single place that says which
    // those are, so a verb added to the wrong arm cannot inherit
    // privilege by accident.
    let elevates = self.command.elevates();
    let elevation = elevation.filter(|_| elevates);
    match self.command {
      SourcesCommand::Status(args) => args.run(scope, sink),
      SourcesCommand::Diff(args) => args.run(scope, sink),
      SourcesCommand::Sync(args) => args.run(scope, sink),
      SourcesCommand::Cache(proxy) => proxy.run(scope, elevation, sink),
      SourcesCommand::Log(args) => args.run(scope, sink),
      SourcesCommand::Events(args) => args.run(scope, sink),
    }
  }
}

impl SourcesCommand {
  /// Whether this verb may ask for privilege elevation.
  ///
  /// Only the cache group contains verbs that write outside the scope's
  /// own state dir, and only two of its three do. Everything else here
  /// reads: `status`, `diff`, `log` and `events` answer from the state
  /// dir and the working tree, and `sync` copies inside the sources dir
  /// the scope's own user already owns.
  ///
  /// This exists for `xi-binary-cache-pull`'s read-path rule, the rule
  /// that resolves the root / non-root tension rather than papering over
  /// it: a password prompt appearing in the middle of a read is worse
  /// than a slow read, because in a non-interactive context it hangs for
  /// a reason unrelated to what was asked. Filtering the strategy out
  /// before dispatch is stronger than every read verb remembering to
  /// ignore it.
  #[must_use]
  pub const fn elevates(&self) -> bool {
    match self {
      Self::Cache(proxy) => proxy.command.elevates(),
      Self::Status(_)
      | Self::Diff(_)
      | Self::Sync(_)
      | Self::Log(_)
      | Self::Events(_) => false,
    }
  }
}

impl CacheCommand {
  /// Whether this cache verb may ask for privilege elevation.
  ///
  /// `prestage` and `unstage` write the directory `nix.conf` lives in,
  /// which at [`Scope::System`] is `/etc/nix`. `status` reads the
  /// generated fragment and the receipt and nothing else, so it stays on
  /// the read side of the contract alongside `xi build` and
  /// `xi cache doctor`.
  #[must_use]
  pub const fn elevates(&self) -> bool {
    matches!(self, Self::Prestage(_) | Self::Unstage(_))
  }
}

impl CacheProxy {
  /// Dispatch the selected cache verb at `scope`.
  ///
  /// # Errors
  ///
  /// Propagates lock, discovery, I/O and serialisation errors.
  pub fn run(
    self,
    scope: Scope,
    elevation: Option<&ElevationStrategy>,
    sink: &Sink,
  ) -> Result<()> {
    match self.command {
      CacheCommand::Prestage(args) => args.run(scope, elevation, sink),
      CacheCommand::Unstage(args) => args.run(scope, elevation, sink),
      // Deliberately not handed the strategy: see
      // `SourcesCommand::elevates`. The asymmetry with its two siblings
      // is the contract, not an omission.
      CacheCommand::Status(args) => args.run(scope, sink),
    }
  }
}

/// What the invoking user's privileges allow for a cache write at a
/// given scope.
///
/// Resolved once, before the write is attempted, so a `nix.conf`
/// directory the caller cannot write is announced as a remedy rather
/// than discovered as a bare `EACCES` out of `cache_prestage`'s
/// `write_atomic`. That is the house rule the cache doctor's `Remedy`
/// already follows.
///
/// This is deliberately the *naming* half of the privilege contract and
/// not the applying half. Routing the write itself through
/// [`Self::Available`]'s program is the plan/apply split, which cannot
/// land before the `ConfOwner` ownership detector exists: on a
/// declaratively-managed host the correct answer is to refuse with a
/// module remedy, and elevating first would write the one file that must
/// never be written. The program path is carried here so that split has
/// exactly one place to take it from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WritePrivilege {
  /// The write lands as the invoking user: a user scope, or a caller
  /// that is already root.
  Direct,
  /// A system write is needed and `--elevation-strategy` resolved to a
  /// program that exists.
  Available(PathBuf),
  /// A system write is needed and nothing can carry it: the operator
  /// passed `--elevation-strategy=none`, no elevation program is
  /// installed, or this head mounts no privileged path at all.
  Missing,
}

impl WritePrivilege {
  /// Resolve against the live process.
  fn resolve(scope: Scope, elevation: Option<&ElevationStrategy>) -> Self {
    Self::resolve_as(scope, elevation, nix::unistd::Uid::effective().is_root())
  }

  /// Resolve against an arbitrary answer to "am I root".
  ///
  /// Split out for the same reason `ConfPaths` splits `resolve_with` out
  /// of `resolve`: the table has a root row, and no test may require
  /// being root to exercise it.
  fn resolve_as(
    scope: Scope,
    elevation: Option<&ElevationStrategy>,
    is_root: bool,
  ) -> Self {
    if matches!(scope, Scope::User) || is_root {
      return Self::Direct;
    }
    match elevation {
      // `none` is the operator declining elevation and `None` is a head
      // with no privileged path; both leave a system write uncarried,
      // and both deserve the same remedy.
      None | Some(ElevationStrategy::None) => Self::Missing,
      Some(strategy) => {
        strategy.resolve().map_or(Self::Missing, Self::Available)
      },
    }
  }

  /// Act on the privilege before a system-scope write (task 6.3).
  ///
  /// The plan/apply split: [`Self::Direct`] proceeds in-process;
  /// [`Self::Missing`] prints the PLAN - what the verb would touch and
  /// the elevated command to run - writes nothing and asks the caller to
  /// stop, so an unprivileged `prestage --scope system` never reaches
  /// the `EACCES` inside `write_atomic`; [`Self::Available`] re-runs
  /// this same xi invocation under the resolved elevation program and
  /// asks the caller to stop with that child's outcome.
  ///
  /// `Ok(None)` means proceed; `Ok(Some(()))` means the verb is done
  /// (planned, or delegated to the elevated child).
  ///
  /// # Errors
  ///
  /// The elevated child's spawn failure or non-zero exit.
  fn enact(&self, scope: Scope, verb: &str, sink: &Sink) -> Result<Option<()>> {
    match self {
      Self::Direct => Ok(None),
      Self::Missing => {
        let paths = cache_prestage::ConfPaths::resolve(scope);
        sink.line(
          Stream::Out,
          format_args!(
            "plan: cache {verb} at {scope} scope would write {} and {} \
             (root-owned), and record its receipt at {}",
            paths.nix_conf.display(),
            paths.xi_conf.display(),
            paths.receipt.display(),
          ),
        );
        sink.line(
          Stream::Out,
          format_args!(
            "nothing was modified. To apply, run it with privilege:\n  sudo \
             xi {} sources cache {verb}",
            scope.sources_verb(),
          ),
        );
        Ok(Some(()))
      },
      Self::Available(program) => {
        let argv: Vec<String> = std::env::args().collect();
        let status = elevated(program, &argv)
          .status()
          .map_err(|e| eyre!("failed to run {}: {e}", program.display()))?;
        if status.success() {
          Ok(Some(()))
        } else {
          Err(eyre!(
            "elevated cache {verb} exited with {}",
            status
              .code()
              .map_or_else(|| "a signal".to_owned(), |c| c.to_string())
          ))
        }
      },
    }
  }

  /// Say what this means for the write about to be attempted.
  ///
  /// [`Self::Missing`] warns, because the write is about to fail and the
  /// operator can fix it. [`Self::Available`] only debugs: the operator
  /// asked for elevation and the plan/apply split owes them the real
  /// thing, so a warning here would cry wolf.
  fn announce(&self, scope: Scope, verb: &str) {
    match self {
      Self::Direct => {},
      Self::Available(program) => {
        debug!(
          "cache {verb} at {scope} scope writes {}, which needs root; \
           elevation resolved to {}",
          conf_dir(scope).display(),
          program.display(),
        );
      },
      Self::Missing => {
        warn!(
          "cache {verb} at {scope} scope writes {}, which needs root. This \
           process is not root and no elevation program is available; re-run \
           it as `sudo xi {} sources cache {verb}`.",
          conf_dir(scope).display(),
          scope.sources_verb(),
        );
      },
    }
  }
}

/// The elevated re-run of this same invocation (task 6.6).
///
/// `--elevation-strategy` is deliberately NOT stripped from the argv:
/// the child runs as root, `WritePrivilege::resolve` answers `Direct`
/// for root before consulting the strategy, so the recursion terminates
/// there, and stripping arguments would make the replayed command not
/// the one the operator typed.
fn elevated(program: &Path, argv: &[String]) -> std::process::Command {
  let mut command = std::process::Command::new(program);
  command.args(argv);
  command
}

/// The directory a cache write for `scope` lands in, for a message.
///
/// Read off `ConfPaths` rather than spelled out, so a fixture sysroot
/// and the real `/etc/nix` are named by the same code.
fn conf_dir(scope: Scope) -> PathBuf {
  let paths = cache_prestage::ConfPaths::resolve(scope);
  paths
    .nix_conf
    .parent()
    .map_or_else(|| paths.nix_conf.clone(), Path::to_path_buf)
}

impl LogArgs {
  /// Dispatch the selected log verb at `scope`.
  ///
  /// # Errors
  ///
  /// Propagates [`LogTailArgs::run`]'s errors.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    match self.command {
      LogCommand::Tail(args) => args.run(scope, sink),
    }
  }
}

/// Take the sources lock for a cache mutation, or say who has it.
///
/// `ActorName::CachePrestage` is the lowest-priority actor: it only
/// warms a cache, so it is correct for it to queue behind a human at a
/// terminal, an inbound push, bootstrap or a daemon tick. See
/// `openspec/changes/xi-sources-cache-prestage/design.md` and xi-wtrq.
fn take_cache_lock(
  paths: &ScopePaths,
  intent: String,
  sink: &Sink,
) -> Result<SourcesLock> {
  SourcesLock::acquire(
    &paths.state_dir,
    &LockOptions::new(ActorName::CachePrestage, intent),
    sink,
  )
  .map_err(|err| eyre!("{err}"))
}

impl CachePrestageArgs {
  /// Discover and write this scope's cache config.
  ///
  /// The sources lock is taken inside [`cache_prestage::Prestage::run`],
  /// not here: it covers the read-only discovery too, so a write cannot
  /// race a build triggered the moment it lands. Taking it a second time
  /// at this layer would self-deadlock against the same lock file.
  ///
  /// `elevation` is the strategy the scope head was given. It is not
  /// applied here yet - see [`WritePrivilege`] for why the plan/apply
  /// split waits on the ownership detector - but it is what decides
  /// whether this write gets a remedy before it fails or an `EACCES`
  /// after.
  ///
  /// # Errors
  ///
  /// Propagates the lock, the hostname lookup (when no `#<attr>` is
  /// given), the discovery reader, the key guard and the write.
  pub fn run(
    self,
    scope: Scope,
    elevation: Option<&ElevationStrategy>,
    sink: &Sink,
  ) -> Result<()> {
    let privilege = WritePrivilege::resolve(scope, elevation);
    privilege.announce(scope, "prestage");
    if privilege.enact(scope, "prestage", sink)?.is_some() {
      return Ok(());
    }

    let target = self
      .target
      .unwrap_or_else(|| cache_prestage::default_flake_ref(scope));
    let (flake_ref, attr) = cache_prestage::split_target(&target);
    let candidates = cache_prestage::candidates_for(attr, None)?;

    let live = cache_prestage::Prestage::live(scope);
    let report = live
      .as_prestage()
      .run(
        &flake_ref,
        &candidates,
        &PrestageOptions {
          trust_declared_keys: self.trust_declared_keys,
        },
        sink,
      )
      .map_err(|err| eyre!("{err}"))?;

    if self.json {
      sink.line(Stream::Out, serde_json::to_string_pretty(&report)?);
      return Ok(());
    }

    match report.status {
      PrestageStatus::Applied => {
        sink.line(
          Stream::Out,
          format_args!(
            "prestaged {} substituter(s) from {} ({}): wrote {}",
            report.settings.substituters.len(),
            flake_ref,
            report.attr_path.as_deref().unwrap_or("?"),
            report.paths.xi_conf.display()
          ),
        );
      },
      PrestageStatus::Unchanged => {
        sink.line(
          Stream::Out,
          format_args!(
            "cache config from {flake_ref} already matches {}; nothing to do",
            report.paths.xi_conf.display()
          ),
        );
      },
      PrestageStatus::Missing => {
        sink.line(
          Stream::Out,
          format_args!(
            "{flake_ref} declares no cache settings at any well-known \
             attribute path; nothing was written"
          ),
        );
      },
    }
    Ok(())
  }
}

impl CacheUnstageArgs {
  /// Reverse a prestage, restoring `nix.conf` byte-for-byte.
  ///
  /// # Errors
  ///
  /// Propagates the lock and [`cache_prestage::PrestageError`]: no
  /// receipt to reverse, or `nix.conf` was edited since the prestage.
  pub fn run(
    self,
    scope: Scope,
    elevation: Option<&ElevationStrategy>,
    sink: &Sink,
  ) -> Result<()> {
    // Unstage restores `nix.conf` and removes `xi.conf`, so it needs
    // exactly the privilege prestage needed. Being the undo verb does
    // not make it cheaper.
    let privilege = WritePrivilege::resolve(scope, elevation);
    privilege.announce(scope, "unstage");
    if privilege.enact(scope, "unstage", sink)?.is_some() {
      return Ok(());
    }

    let paths = ScopePaths::resolve(scope);
    let _lock = take_cache_lock(
      &paths,
      format!("xi {} sources cache unstage", scope.as_str()),
      sink,
    )?;

    let live = cache_prestage::Prestage::live(scope);
    let report = live.as_prestage().unstage().map_err(|err| eyre!("{err}"))?;

    if self.json {
      sink.line(Stream::Out, serde_json::to_string_pretty(&report)?);
      return Ok(());
    }

    if report.include_removed || report.xi_conf_removed {
      sink.line(
        Stream::Out,
        format_args!(
          "restored {}; removed {}",
          report.nix_conf.display(),
          if report.xi_conf_removed {
            "xi.conf"
          } else {
            "the !include line"
          }
        ),
      );
    } else {
      sink.line(
        Stream::Out,
        format_args!(
          "{} was already clean; nothing to undo",
          report.nix_conf.display()
        ),
      );
    }
    Ok(())
  }
}

impl CacheStatusArgs {
  /// Report whether a prestage is active for this scope.
  ///
  /// Reads the fragment and the receipt rather than taking the lock:
  /// like `sources status`, this is the reader path the race spec
  /// exempts, so it stays answerable while a prestage or another
  /// actor holds the lock.
  ///
  /// # Errors
  ///
  /// Propagates read failures from [`cache_prestage::Prestage::status`].
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let live = cache_prestage::Prestage::live(scope);
    let report = live.as_prestage().status().map_err(|err| eyre!("{err}"))?;

    if self.json {
      sink.line(Stream::Out, serde_json::to_string_pretty(&report)?);
      return Ok(());
    }

    Self::render_human(&report, sink);
    Ok(())
  }

  /// The terminal rendering, split from [`CacheStatusArgs::run`] so a
  /// test can hand it a constructed report: `run` resolves the live
  /// scope paths internally and offers nothing to inject.
  fn render_human(report: &cache_prestage::CacheStatusReport, sink: &Sink) {
    if report.active {
      sink.line(
        Stream::Out,
        format_args!(
          "cache prestage active: {} substituter(s) via {}",
          report.settings.substituters.len(),
          report.xi_conf.display()
        ),
      );
    } else {
      sink.line(Stream::Out, "cache prestage inactive for this scope");
    }
    // Task 8.2 (xi-binary-cache-conf-owner): the envelope carried the
    // overlaps while this renderer dropped them, so the double
    // declaration was visible to `--json` and invisible to the terminal
    // that asked. The warning text already names the substituter, both
    // files and the remedy - it is the SHARED text the detection site
    // warns with, which is what keeps the two from drifting.
    for overlap in &report.overlaps {
      sink.line(Stream::Err, &overlap.warning);
    }
  }
}

impl LogTailArgs {
  /// Stream the resolved sink's log for `scope` to stdout.
  ///
  /// # Errors
  ///
  /// Returns an error if `--since` or `--level` fail to parse, or if
  /// reading the sink fails: the user-scope log file cannot be opened
  /// (most commonly because the daemon has never run, so no log exists
  /// yet), or `journalctl` cannot be spawned at system scope.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let since: Option<DateTime<Utc>> = self
      .since
      .as_deref()
      .map(|raw| {
        DateTime::parse_from_rfc3339(raw)
          .map(|dt| dt.with_timezone(&Utc))
          .map_err(|e| eyre!("invalid '--since' value '{raw}': {e}"))
      })
      .transpose()?;
    let level = self
      .level
      .as_deref()
      .map(LogLevelFilter::parse)
      .transpose()
      .map_err(|e| eyre!(e))?;

    let request = TailRequest {
      filter: TailFilter { since, level },
      follow: self.follow,
    };
    let paths = ScopePaths::resolve(scope);
    log::tail(
      scope,
      &paths.state_dir,
      &request,
      &mut sink.writer(Stream::Out),
    )
    .map_err(|e| {
      eyre!(
        "reading the {scope} sources log failed: {e}\nHas the gitops daemon \
         run yet? See [[xi-sources-gitops]]."
      )
    })
  }
}

impl EventsArgs {
  /// List events from the resolved scope's event store.
  ///
  /// # Errors
  ///
  /// Returns an error if `--since` or `--kind` fail to parse, if reading
  /// the store fails, or if JSON serialisation fails.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let since: Option<DateTime<Utc>> = self
      .since
      .as_deref()
      .map(|raw| {
        DateTime::parse_from_rfc3339(raw)
          .map(|dt| dt.with_timezone(&Utc))
          .map_err(|e| eyre!("invalid '--since' value '{raw}': {e}"))
      })
      .transpose()?;
    let kind = self
      .kind
      .as_deref()
      .map(EventKind::parse)
      .transpose()
      .map_err(|e| eyre!(e))?;

    let query = EventsQuery {
      since,
      kind,
      limit: self.limit,
    };
    let paths = ScopePaths::resolve(scope);
    let response = events::events(scope, &paths.state_dir, &query)
      .map_err(|e| eyre!("reading the {scope} sources events failed: {e}"))?;

    if self.json {
      sink.line(Stream::Out, serde_json::to_string_pretty(&response)?);
      return Ok(());
    }

    if response.events.is_empty() {
      sink.line(
        Stream::Out,
        format_args!("no events recorded for {scope} scope yet"),
      );
      return Ok(());
    }

    sink.line(
      Stream::Out,
      format_args!(
        "{:<24} {:<10} {:<10} {:<8} {:<10}  MESSAGE",
        "TIMESTAMP", "KIND", "OUTCOME", "MS", "SHA"
      ),
    );
    for event in &response.events {
      let sha = event
        .new_sha
        .as_deref()
        .map_or_else(String::new, |sha| sha.chars().take(10).collect());
      sink.line(
        Stream::Out,
        format_args!(
          "{:<24} {:<10} {:<10} {:<8} {:<10}  {}",
          event.ts,
          event.kind,
          event.outcome.as_deref().unwrap_or("-"),
          event
            .duration_ms
            .map_or_else(|| "-".to_owned(), |ms| ms.to_string()),
          sha,
          event.message.as_deref().unwrap_or(""),
        ),
      );
    }
    Ok(())
  }
}

impl DiffArgs {
  /// Print the three-way diff for this scope.
  ///
  /// With no working dir configured this is the two-way `remote →
  /// sources` diff, which is the whole report rather than a degraded
  /// version of it: on a machine with no editable clone there is no
  /// third ref to compare against.
  ///
  /// # Errors
  ///
  /// Propagates config-load errors and JSON serialisation errors. An
  /// unreachable ref is *not* an error: it degrades its own leg and the
  /// envelope says so, because one missing object should not hide the
  /// legs that did resolve.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let paths = ScopePaths::resolve(scope);
    let resolved = resolve_layers(SourcesConfig::default(), &paths)?;
    let working_dir = working_dir_for(&resolved, &paths);

    let recorded = super::RefLineage {
      remote_head:       super::read_state_file(
        &paths.state_dir,
        "remote-head",
      )?,
      working_head:      super::read_state_file(
        &paths.state_dir,
        "working-head",
      )?,
      sources_head:      super::read_state_file(
        &paths.state_dir,
        "sources-head",
      )?,
      active_generation: None,
    };
    let refs = ObservedRefs::observe(
      &paths.sources_dir,
      working_dir.as_deref(),
      &recorded,
    );
    // The sources dir is what a relative `source` anchors to for the
    // push that actually uploads these secrets
    // (`xi-deploy::push::orchestrate`), so it is the anchor the diff has
    // to classify against too, or the two would disagree about which
    // file a stanza names.
    let report = three_way_diff(
      &paths.sources_dir,
      working_dir.as_deref(),
      &refs,
      DiffDisclosure {
        declared:   &resolved.secrets,
        config_dir: &paths.sources_dir,
      },
    );

    if self.json {
      sink.line(
        Stream::Out,
        format_args!(
          "{}",
          serde_json::to_string_pretty(&SourcesDiffResponse::new(report))?
        ),
      );
      return Ok(());
    }

    if let Some(reason) = report.degraded_reason() {
      warn!("{reason}");
    }
    sink.fragment(Stream::Out, report.render());
    Ok(())
  }
}

impl SyncArgs {
  /// Copy the sources dir over the working dir.
  ///
  /// Takes the sources lock (`ActorName::Sync`) before the copy, which is
  /// the first write: a daemon tick or a switch could otherwise observe
  /// or produce a half-written working dir. Released by `Drop` once this
  /// returns, success or failure alike.
  ///
  /// # Errors
  ///
  /// Returns an error when no working dir is configured (there is
  /// nothing to sync into), when the sources lock is held by another
  /// actor (the error names the holder and the estimated wait), when the
  /// working dir is dirty and `--force-dirty` was not given, and on any
  /// git or filesystem failure during the copy.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let paths = ScopePaths::resolve(scope);
    let resolved = resolve_layers(SourcesConfig::default(), &paths)?;
    let Some(working_dir) = working_dir_for(&resolved, &paths) else {
      return Err(eyre!(
        "no working dir is configured for the {scope} scope, so there is \
         nothing to sync into.\nSet `[sources] working-dir` in .xi.toml or \
         `XI_SOURCES_WORKING_DIR` to the clone you edit by hand."
      ));
    };

    let intent = format!("xi {} sources sync", scope.as_str());
    let opts = LockOptions::from_env(ActorName::Sync, intent)
      .map_err(|err| eyre!("{err}"))?
      .with_progress();
    let _lock = SourcesLock::acquire(&paths.state_dir, &opts, sink)
      .map_err(|err| eyre!("{err}"))?;

    let outcome = sync(&SyncRequest {
      sources_dir: &paths.sources_dir,
      working_dir: &working_dir,
      state_dir:   &paths.state_dir,
      force_dirty: self.force_dirty,
      what:        &format!("xi {} sources sync", scope.as_str()),
    })
    .map_err(|e| eyre!(e.to_string()))?;

    if self.json {
      sink.line(
        Stream::Out,
        format_args!(
          "{}",
          serde_json::to_string_pretty(&SourcesSyncResponse::new(outcome))?
        ),
      );
      return Ok(());
    }

    sink.line(
      Stream::Out,
      format_args!(
        "synced {} file(s), deleted {}, HEAD now {}",
        outcome.written.len(),
        outcome.deleted.len(),
        outcome.sources_head
      ),
    );
    Ok(())
  }
}

/// The working dir for this scope, config rungs first.
///
/// The config ladder outranks the state dir for the same reason it
/// outranks it for `remote`: an explicit setting beats whatever a past
/// `switch` happened to record. A recorded path that no longer exists is
/// dropped rather than used, since every caller of this would otherwise
/// have to re-check it.
///
/// A state dir that cannot be read records nothing, which is the same
/// answer as a machine that never adopted a working dir, so there is no
/// error left for this to return.
pub(crate) fn working_dir_for(
  resolved: &ResolvedSources,
  paths: &ScopePaths,
) -> Option<PathBuf> {
  let configured = resolved.working_dir.clone().or_else(|| {
    super::read_state_file(&paths.state_dir, "working-dir")
      .ok()
      .flatten()
      .map(PathBuf::from)
  });

  configured.filter(|dir| {
    let live = dir.is_dir();
    if !live {
      warn!(
        "recorded working dir {} no longer exists; ignoring it",
        dir.display()
      );
    }
    live
  })
}

/// Where this scope's working dir is, for callers outside this module.
///
/// # Errors
///
/// Propagates config-load and state-dir read errors.
pub fn resolve_working_dir(scope: Scope) -> Result<Option<PathBuf>> {
  let paths = ScopePaths::resolve(scope);
  let resolved = resolve_layers(SourcesConfig::default(), &paths)?;
  Ok(working_dir_for(&resolved, &paths))
}

impl StatusArgs {
  /// Print the sources status envelope on stdout.
  ///
  /// Nothing but the envelope goes to stdout, preserving xi's
  /// stdout/stderr split: diagnostics go to stderr via `tracing`.
  ///
  /// # Errors
  ///
  /// Propagates config-load errors, I/O errors from the state-dir load,
  /// and JSON serialisation errors.
  pub fn run(self, scope: Scope, sink: &Sink) -> Result<()> {
    let paths = ScopePaths::resolve(scope);
    let cli = SourcesConfig {
      remote: self.remote,
      ..SourcesConfig::default()
    };
    let resolved = resolve_layers(cli, &paths)?;

    // The config ladder is not the only place a remote can come from:
    // `xi <scope> switch <remote-url>` records what it adopted in the
    // state dir, and that machine may have no `.xi.toml` at all. Fall
    // back to it so `status` can name the remote the machine is
    // actually deployed from, rather than reporting an empty identity.
    let mut resolved = resolved;
    let remote = if let Some(remote) = resolved.remote.clone() {
      remote
    } else {
      let recorded = super::read_state_file(&paths.state_dir, "remote-url")?;
      if recorded.is_some() {
        // Name the rung that actually answered. Leaving this as
        // `default` would be wrong twice over: there is no built-in
        // default remote, and `--explain` exists precisely to say
        // where a value came from.
        resolved
          .provenance
          .0
          .insert("remote".to_owned(), Provenance::StateDir);
      }
      recorded.unwrap_or_default()
    };
    let sources_id = SourcesId::new(scope, &remote);

    // Read the lock before the model, and without acquiring it: `status` is
    // the reader path `xi-sources-race` explicitly exempts, so it must stay
    // answerable while a daemon tick or a push holds the lock.
    let lock = super::lock::status(&paths.state_dir)?;

    let context =
      SourcesContext::load(sources_id, paths.sources_dir, paths.state_dir)?;

    // Gitops health is owned by `xi-sources-gitops`; until that daemon
    // exists there is nothing tracking this source.
    let status = context.status(&GitopsHealth::Disabled);

    if self.json {
      let mut response = SourcesStatusResponse::new(status).with_lock(lock);
      if self.explain {
        response = response.with_provenance(resolved.provenance.clone());
      }
      sink.line(Stream::Out, serde_json::to_string_pretty(&response)?);
      return Ok(());
    }

    // The resolved ladder, as `ConfigLocation`s: each key with the rung
    // that answered and the next rung down when one exists.
    for line in Plain::bare()
      .render_to_string(&crate::config_view::view(scope.as_str(), &resolved))
      .lines()
    {
      sink.line(Stream::Out, line);
    }
    Ok(())
  }
}

/// Build the precedence ladder for one invocation.
///
/// Rungs, highest first: the CLI flags the caller already parsed, the
/// `XI_SOURCES_*` environment, the project `.xi.toml [sources]`, and the
/// Nix-module-written per-scope `sources.toml`. The fifth rung
/// (built-in defaults) is supplied by [`Layers::resolve`].
///
/// # Errors
///
/// Propagates the load-time validation error from whichever surface is
/// malformed, so a bad value is reported with its file+line or variable
/// name rather than at first fetch.
pub fn resolve_layers(
  cli: SourcesConfig,
  paths: &ScopePaths,
) -> Result<ResolvedSources> {
  let layers = Layers {
    cli,
    env: SourcesConfig::from_env()?,
    toml: SourcesConfig::from_toml_file(std::path::Path::new(".xi.toml"))?,
    nix_module: SourcesConfig::from_toml_file(&paths.config_file)?,
  };

  let resolved = layers.resolve();
  resolved
    .check_consistency()
    .map_err(|e| color_eyre::eyre::eyre!(e))?;
  Ok(resolved)
}

#[cfg(test)]
#[expect(clippy::expect_used, clippy::panic, reason = "Fine in tests")]
mod tests {
  use tempfile::TempDir;

  use super::*;
  use crate::sources::cache_prestage::{
    AttrReader,
    ConfPaths,
    DaemonReload,
    KeyAdvertiser,
    Prestage,
    TrustingGate,
  };

  /// A flake that declares nothing, which is the "pull config is absent"
  /// half of the read-path rule.
  struct NoAttrs;

  impl AttrReader for NoAttrs {
    fn read(&self, _: &str, _: &str) -> Result<Option<String>, String> {
      Ok(None)
    }
  }

  /// Never reached by a read path, and loud about it if it ever is.
  struct NoKeys;

  impl KeyAdvertiser for NoKeys {
    fn advertised_keys(&self, _: &str) -> Result<Vec<String>, String> {
      panic!("a read path must not reach the HTTPS key check")
    }
  }

  /// Never reached by a read path either: a reload is a write's epilogue.
  struct NoDaemon;

  impl DaemonReload for NoDaemon {
    fn reload(&self) -> Result<(), String> {
      panic!("a read path must not reload the daemon")
    }
  }

  fn cache(command: CacheCommand) -> SourcesCommand {
    SourcesCommand::Cache(CacheProxy { command })
  }

  /// Task 6.4 of the privilege contract: a read requests no elevation
  /// and writes no system path when pull config is absent.
  ///
  /// Both halves are asserted on one fixture because they are one rule.
  /// What `xi build` needs to know is whether pull config is in effect,
  /// and this is the reader that answers; the reproduction in
  /// `openspec/changes/xi-binary-cache-pull/proposal.md` is a host where
  /// it was not. With nothing declared anywhere the answer must be
  /// "inactive" over an untouched `/etc/nix` - not a write, and not a
  /// password prompt in the middle of a build.
  ///
  /// The scope here is `System` deliberately: a `User` fixture would
  /// pass for the uninteresting reason that user paths need no privilege
  /// at all.
  #[test]
  fn a_read_path_requests_no_elevation_and_writes_no_system_path() {
    let root = TempDir::new().expect("tempdir");
    let nix_dir = root.path().join("etc/nix");
    let state_dir = root.path().join("var/lib/xi");
    let paths = ConfPaths::under(&nix_dir, &state_dir);

    let (reader, advertiser, reload) = (NoAttrs, NoKeys, NoDaemon);
    let report = Prestage {
      scope:          Scope::System,
      paths:          paths.clone(),
      lock_state_dir: state_dir.clone(),
      reader:         &reader,
      advertiser:     &advertiser,
      reload:         &reload,
      trust:          &TrustingGate,
    }
    .status()
    .expect("a read path answers without privilege");

    assert!(
      !report.active,
      "no pull config was prestaged, so none can be active"
    );

    // No system path was written: not the generated fragment, not the
    // receipt, not the operator's own `nix.conf`, and not even the
    // directory they live in.
    assert!(!paths.xi_conf.exists(), "the read path wrote xi.conf");
    assert!(!paths.receipt.exists(), "the read path wrote a receipt");
    assert!(!paths.nix_conf.exists(), "the read path wrote nix.conf");
    assert!(!nix_dir.exists(), "the read path created the nix.conf dir");
    assert!(!state_dir.exists(), "the read path created the state dir");

    // And no elevation was requested, which is structural rather than
    // incidental: `cache status` is classified as a read verb, so
    // `SourcesProxy::run` filters the strategy out before dispatch and
    // `CacheStatusArgs::run` has no parameter to receive it through.
    let status = cache(CacheCommand::Status(CacheStatusArgs { json: false }));
    assert!(!status.elevates());
  }

  /// Only the two cache verbs that write may elevate.
  ///
  /// Spelled out one variant at a time rather than with a wildcard, so
  /// that adding a verb to this group forces a decision here instead of
  /// inheriting whichever answer the catch-all happened to give.
  #[test]
  fn only_the_two_cache_write_verbs_may_elevate() {
    let read_paths = [
      SourcesCommand::Status(StatusArgs {
        remote:  None,
        explain: false,
        json:    false,
      }),
      SourcesCommand::Diff(DiffArgs { json: false }),
      SourcesCommand::Sync(SyncArgs {
        force_dirty: false,
        json:        false,
      }),
      SourcesCommand::Log(LogArgs {
        command: LogCommand::Tail(LogTailArgs {
          follow: false,
          since:  None,
          level:  None,
        }),
      }),
      SourcesCommand::Events(EventsArgs {
        since: None,
        kind:  None,
        limit: None,
        json:  false,
      }),
      cache(CacheCommand::Status(CacheStatusArgs { json: false })),
    ];
    for command in read_paths {
      assert!(
        !command.elevates(),
        "a read path must not be able to elevate: {command:?}"
      );
    }

    assert!(
      cache(CacheCommand::Prestage(CachePrestageArgs {
        target:              None,
        trust_declared_keys: false,
        json:                false,
      }))
      .elevates()
    );
    let unstage =
      cache(CacheCommand::Unstage(CacheUnstageArgs { json: false }));
    assert!(unstage.elevates());
  }

  /// The privilege table from
  /// `openspec/changes/xi-binary-cache-pull/design.md`, one row per
  /// assertion.
  ///
  /// `resolve_as` takes "am I root" as an argument precisely so the root
  /// row is reachable from a test that is not root.
  #[test]
  fn write_privilege_table() {
    // A user-scope write lands under the caller's own config dir, so no
    // strategy is relevant however loudly one is asked for. This is the
    // row that makes `xi home sources` passing `None` correct.
    assert_eq!(
      WritePrivilege::resolve_as(
        Scope::User,
        Some(&ElevationStrategy::Auto),
        false
      ),
      WritePrivilege::Direct
    );
    assert_eq!(
      WritePrivilege::resolve_as(Scope::User, None, false),
      WritePrivilege::Direct
    );

    // Already root: nothing to elevate through.
    assert_eq!(
      WritePrivilege::resolve_as(Scope::System, None, true),
      WritePrivilege::Direct
    );

    // The operator declined elevation. The write still needs root, so
    // this is a remedy to print, not a reason to say nothing.
    assert_eq!(
      WritePrivilege::resolve_as(
        Scope::System,
        Some(&ElevationStrategy::None),
        false
      ),
      WritePrivilege::Missing
    );

    // A head that reaches no privileged path passes `None`; if such a
    // head ever did reach a system write, that is uncarried too.
    assert_eq!(
      WritePrivilege::resolve_as(Scope::System, None, false),
      WritePrivilege::Missing
    );

    // A named program that is not installed is not a carrier either.
    // `Force` rather than `Prefer`/`Auto` on purpose: those fall back to
    // auto-detection, which would find the test machine's own `sudo`
    // and make the assertion depend on the host.
    assert_eq!(
      WritePrivilege::resolve_as(
        Scope::System,
        Some(&ElevationStrategy::Force("xi-no-such-elevation-program")),
        false
      ),
      WritePrivilege::Missing
    );
  }

  /// Task 6.5: an unprivileged system prestage with no elevation prints
  /// the plan and the elevated command, modifies nothing, and surfaces
  /// no write error. Driven through `enact` with the resolved-privilege
  /// table's `Missing` row, which is exactly what an unprivileged
  /// `--elevation-strategy none` resolves to (held by
  /// `write_privilege_table`).
  #[test]
  fn an_unprivileged_system_prestage_plans_instead_of_failing() {
    let sink = Sink::capture();
    let outcome = WritePrivilege::Missing
      .enact(Scope::System, "prestage", &sink)
      .expect("planning is not a failure");
    assert_eq!(outcome, Some(()), "the verb is done after the plan");

    let out = sink.captured(Stream::Out);
    for needle in [
      "plan:",
      "nix.conf",
      "nothing was modified",
      "sudo xi system",
    ] {
      assert!(out.contains(needle), "missing '{needle}':\n{out}");
    }
    let err = sink.captured(Stream::Err);
    assert!(
      // `rror` and not `error`: the tail is what both spellings share,
      // so this catches `Error:` too. `typos --write-changes` narrowed
      // it to the lowercase word once; `_typos.toml` now declares it.
      !err.contains("EACCES") && !err.contains("rror"),
      "no write error may surface:\n{err}"
    );
    // Modifies nothing is held by construction: the Missing arm has no
    // write in it, and `enact` returning Some(()) is what stops the
    // verb before the writer that would have raised EACCES.
  }

  /// Task 6.6: with an available strategy the write goes through it -
  /// the same xi invocation is re-run under the resolved program, and
  /// its exit is this verb's outcome.
  #[test]
  fn an_available_strategy_carries_the_write() {
    let tmp = TempDir::new().expect("tempdir");
    let marker = tmp.path().join("ran");
    let fake = tmp.path().join("fake-sudo");
    std::fs::write(
      &fake,
      format!("#!/bin/sh\nprintf '%s ' \"$@\" > {}\n", marker.display()),
    )
    .expect("write fake elevation program");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt as _;
      std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755))
        .expect("chmod");
    }

    let sink = Sink::capture();
    let outcome = WritePrivilege::Available(fake)
      .enact(Scope::System, "prestage", &sink)
      .expect("a zero exit from the elevated child is success");
    assert_eq!(outcome, Some(()), "the parent's work ends with the child");
    let recorded =
      std::fs::read_to_string(&marker).expect("the program really ran");
    assert!(
      recorded.contains("args"),
      "the child replays this invocation's argv: {recorded}"
    );

    // And a failing child is this verb's failure, not a silent success.
    let failing = tmp.path().join("fake-sudo-fails");
    std::fs::write(&failing, "#!/bin/sh\nexit 7\n").expect("write");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt as _;
      std::fs::set_permissions(
        &failing,
        std::fs::Permissions::from_mode(0o755),
      )
      .expect("chmod");
    }
    let err = WritePrivilege::Available(failing)
      .enact(Scope::System, "prestage", &Sink::capture())
      .expect_err("the child's failure propagates");
    assert!(err.to_string().contains('7'), "{err}");
  }

  /// Task 8.2 (xi-binary-cache-conf-owner): the terminal rendering of
  /// `cache status` names an overlapping substituter and both files.
  /// The envelope always carried `overlaps`; this is the line the
  /// human renderer used to drop.
  #[test]
  fn cache_status_renders_the_overlap_warning() {
    use crate::sources::cache_prestage::{
      CacheSettings,
      CacheStatusReport,
      SubstituterDeclaration,
      SubstituterOverlap,
    };

    let report = CacheStatusReport {
      schema_version:  crate::sources::SOURCES_SCHEMA_VERSION,
      scope:           Scope::User,
      active:          true,
      nix_conf:        PathBuf::from("/home/op/.config/nix/nix.conf"),
      xi_conf:         PathBuf::from("/home/op/.config/nix/xi.conf"),
      include_present: true,
      xi_conf_present: true,
      receipt_present: true,
      settings:        CacheSettings {
        substituters:        vec!["https://cache.example.org".to_owned()],
        trusted_public_keys: Vec::new(),
      },
      attr_path:       None,
      prestaged_at:    None,
      overlaps:        vec![SubstituterOverlap {
        substituter: "https://cache.example.org".to_owned(),
        declaration: SubstituterDeclaration::Both,
        warning:     "https://cache.example.org is declared in nix.conf \
                          and                       in xi.conf; run unstage \
                          to drop one"
          .to_owned(),
      }],
    };

    let sink = Sink::capture();
    CacheStatusArgs::render_human(&report, &sink);
    let out = sink.captured(Stream::Out);
    let err = sink.captured(Stream::Err);
    assert!(out.contains("cache prestage active"), "{out}");
    for needle in ["cache.example.org", "nix.conf", "xi.conf", "unstage"] {
      assert!(
        err.contains(needle),
        "the overlap line must carry '{needle}':\nout={out}\nerr={err}"
      );
    }
  }
}
