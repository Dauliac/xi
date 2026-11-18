pub mod args;

use color_eyre::Result;
use xi_core::{
  args::CacheTarget,
  cache,
  cache_queue,
  cache_queue::QueueConfig,
  glyph,
  sink::{Sink, Stream},
  sources::credentials::Secret,
};
use xi_view::{
  Block,
  HealthCheck,
  Note,
  Observation,
  Outcome,
  Remedy,
  Renderer as _,
  Report,
  View,
  ViewName,
};

use self::args::{CacheCommand, CacheProxy, PosthookCommand, RetryArgs};

impl CacheProxy {
  /// Run the selected cache subcommand.
  ///
  /// # Errors
  /// Returns an error if the subcommand fails.
  pub fn run(self, sink: &Sink) -> Result<()> {
    match self.command {
      CacheCommand::Status => status(sink),
      CacheCommand::Retry(ref args) => retry(args, sink),
      CacheCommand::Clear => {
        cache_queue::clear();
        say(sink, Stream::Out, Outcome::Ok, "cache push queue cleared");
        Ok(())
      },
      CacheCommand::Doctor => doctor(sink),
      CacheCommand::Posthook(PosthookCommand::Enable) => posthook_enable(sink),
      CacheCommand::Posthook(PosthookCommand::Disable) => {
        posthook_disable(sink)
      },
      CacheCommand::PosthookRun => posthook_run(sink),
    }
  }
}

/// `xi cache doctor`: for each configured target, check its credential
/// files, its endpoint's reachability, its signing key, and whether the
/// effective pull key resolves.
///
/// # It is a `HealthCheck`, which it always was
///
/// This was eleven `format_args!` lines writing a glyph and a sentence into
/// a sink, one per check per target, with a `usize` of problems threaded
/// back up to decide the exit code. That is a health check written out by
/// hand: `xi doctor` already produces [`Observation`]s and folds them, and
/// the only thing that made this surface different was that nobody had
/// said so.
///
/// Three things the fold gives for free, which the hand-written version
/// could not:
///
/// * **The repeated check name goes.** Eight targets with an unreadable
///   credentials file were eight lines each naming the check; folding groups
///   them by `(check, outcome)` and states the instances under one finding.
/// * **The remedy is stated once.** `doctor_pull_key`'s message carried "set
///   `pull_public_key` or `signing_key`" inline, in the middle of a sentence;
///   it is a [`Remedy`] now, and `Remedies` deduplicates it across targets.
/// * **The tally replaces the verdict line.** "every configured target looks
///   healthy" was a line this function decided to print by comparing a counter
///   to zero. The component counts its own findings, so there is nothing to
///   keep in step.
///
/// # Errors
///
/// Bails when any finding is a failure, which is what makes the exit code
/// a property of the observations rather than of a counter.
fn doctor(sink: &Sink) -> Result<()> {
  let targets = crate::config::ConfigStore::load_default()
    .and_then(|store| store.config())
    .map(|config| config.cache.targets)
    .unwrap_or_default();

  let health = HealthCheck::folded(observe(&targets));
  let failed = health.has_failure();
  let view = View::report(
    ViewName::DoctorReport,
    Report::new().with(Block::HealthCheck(health)),
  );
  for line in crate::live::renderer().render_to_string(&view).lines() {
    sink.line(Stream::Out, line);
  }

  if failed {
    color_eyre::eyre::bail!(
      "cache configuration problems found across {} target(s)",
      targets.len()
    )
  }
  Ok(())
}

/// Everything the cache checks found, as raw observations.
///
/// No target is a special case here: "no targets configured" is an
/// observation like any other, because a reader asking `xi cache doctor`
/// with nothing configured is asking the same question as one with eight
/// targets and deserves the same shape of answer.
fn observe(targets: &[CacheTarget]) -> Vec<Observation> {
  if targets.is_empty() {
    return vec![
      Observation::new(
        "cache-targets",
        "no cache targets are configured",
        Outcome::Warn,
        "none found in config.toml",
      )
      .with_remedy(Remedy::always(
        "xi cache --help",
        "see how to declare a cache target",
      )),
    ];
  }

  let mut found = Vec::new();
  for target in targets {
    found.extend(check_credentials(target));
    found.extend(check_endpoint(target));
    found.extend(check_signing_key(target));
    found.extend(check_pull_key(target));
  }
  found
}

/// Whether each credentials file this target names can be read.
///
/// Two observations at most, one per file, because a readable access key
/// and an unreadable secret key are two different answers and folding them
/// into one would lose the half that matters.
fn check_credentials(target: &CacheTarget) -> Vec<Observation> {
  const CHECK: &str = "cache-credentials";
  let Some(credentials) = &target.credentials else {
    return Vec::new();
  };

  let mut found = Vec::new();
  for (label, path) in [
    ("access-key-id-file", &credentials.access_key_id_file),
    (
      "secret-access-key-file",
      &credentials.secret_access_key_file,
    ),
  ] {
    let Some(path) = path else {
      continue;
    };
    found.push(match Secret::from_file(std::path::Path::new(path)) {
      Ok(_) => {
        Observation::new(
          CHECK,
          "credentials are mounted and readable",
          Outcome::Ok,
          format!("{}: {label}", target.name),
        )
      },
      Err(e) => {
        Observation::new(
          CHECK,
          "a credentials file could not be read",
          Outcome::Fail,
          format!("{}: {label} ({path}): {e}", target.name),
        )
      },
    });
  }
  found
}

/// Whether this target's pull endpoint answers.
///
/// A non-http(s) `pull_url` is [`Outcome::Info`] rather than a pass: the
/// check did not run, and reporting it as healthy would be claiming
/// something nothing verified. That distinction was already here, as the
/// comment explaining why the line used `Icon::Info` instead of a
/// hand-typed dash.
fn check_endpoint(target: &CacheTarget) -> Vec<Observation> {
  const CHECK: &str = "cache-endpoint";
  let Some(pull_url) = &target.pull_url else {
    return Vec::new();
  };
  if !pull_url.starts_with("http://") && !pull_url.starts_with("https://") {
    return vec![Observation::new(
      CHECK,
      "endpoint reachability was not checked",
      Outcome::Info,
      format!("{}: pull_url is not http(s)", target.name),
    )];
  }

  vec![match cache::check_endpoint_reachable(pull_url) {
    Ok(()) => {
      Observation::new(
        CHECK,
        "the endpoint is reachable",
        Outcome::Ok,
        format!("{}: {pull_url}", target.name),
      )
    },
    Err(e) => {
      Observation::new(
        CHECK,
        "the endpoint could not be reached",
        Outcome::Fail,
        format!("{}: {pull_url}: {e}", target.name),
      )
    },
  }]
}

/// Whether this target's signing key reads and converts.
fn check_signing_key(target: &CacheTarget) -> Vec<Observation> {
  const CHECK: &str = "cache-signing-key";
  match cache::check_signing_key(target) {
    None => Vec::new(),
    Some(Ok(_)) => {
      vec![Observation::new(
        CHECK,
        "the signing key reads and converts to a public key",
        Outcome::Ok,
        target.name.clone(),
      )]
    },
    Some(Err(e)) => {
      vec![Observation::new(
        CHECK,
        "the signing key could not be used",
        Outcome::Fail,
        format!("{}: {e}", target.name),
      )]
    },
  }
}

/// Whether a trusted public key can be resolved for this target.
///
/// The failure carries a [`Remedy`]. It used to carry the same advice
/// inside its own sentence - "set `pull_public_key` or `signing_key`", in
/// parentheses, in the middle of the message - which meant eight targets
/// printed the advice eight times and no renderer could tell it from the
/// finding.
fn check_pull_key(target: &CacheTarget) -> Vec<Observation> {
  const CHECK: &str = "cache-pull-key";
  if target.pull_url.is_none() {
    return Vec::new();
  }
  vec![cache::resolve_pull_public_key(target).map_or_else(
    || {
      Observation::new(
        CHECK,
        "pull_url is set but no trusted public key could be resolved",
        Outcome::Fail,
        target.name.clone(),
      )
      .with_remedy(Remedy::always(
        "xi cache --help",
        "set `pull_public_key` or `signing_key` on the target",
      ))
    },
    |key| {
      Observation::new(
        CHECK,
        "a trusted public key resolved",
        Outcome::Ok,
        format!("{}: {key}", target.name),
      )
    },
  )]
}

/// Say one thing, with its severity, through the design system.
///
/// The shape twelve call sites in this module were writing by hand as
/// `format_args!("{} {message}", Icon::X.glyph())`. A [`Note`] is "a piece
/// of prose attached to a report rather than to a row", and it carries an
/// [`Outcome`] - so the glyph, the ink and the spacing are decided one tier
/// up, and the call site says only what it means.
///
/// What this replaces is not just a glyph. It is the decision that a
/// severity is drawn as a glyph *at all*: a note rendered where colour and
/// unicode are unavailable comes back with the outcome's word beside the
/// mark, which is the tier floor the design system owns and that no
/// `format_args!` here could honour.
fn say(sink: &Sink, stream: Stream, outcome: Outcome, text: impl Into<String>) {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().noting(Note::new(outcome, text)),
  );
  for line in crate::live::renderer().render_to_string(&view).lines() {
    sink.line(stream, line);
  }
}

/// "push" or "pushes", for `n` of them.
///
/// One function, because five call sites each wrote
/// `if n == 1 { "" } else { "es" }` inline and a sixth would have been the
/// one that got it wrong. It is not a design-system row: pluralising an
/// English noun is a fact about the sentence, not about how the sentence
/// is drawn, and `Unit`'s own words are the ones the facade governs.
const fn pushes(n: u64) -> &'static str {
  if n == 1 { "push" } else { "pushes" }
}

/// Load queue config from config.toml, falling back to defaults.
fn load_queue_config() -> QueueConfig {
  crate::config::ConfigStore::load_default().map_or_else(
    |_| QueueConfig::default(),
    |store| {
      store
        .config()
        .map_or_else(|_| QueueConfig::default(), |config| config.cache.queue)
    },
  )
}

#[allow(clippy::unnecessary_wraps)]
fn status(sink: &Sink) -> Result<()> {
  let entries = cache_queue::load();
  let config = load_queue_config();

  if entries.is_empty() {
    say(sink, Stream::Out, Outcome::Ok, "cache push queue is empty");
    return Ok(());
  }

  say(
    sink,
    Stream::Out,
    Outcome::Warn,
    format!(
      "{} pending cache {}",
      entries.len(),
      pushes(entries.len() as u64)
    ),
  );
  sink.line(
    Stream::Out,
    format_args!(
      "  (max_size: {}, expiry: {}d, drain_interval: {}s)",
      config.max_size,
      config.expiry_secs / 86400,
      config.drain_interval_secs
    ),
  );

  for entry in &entries {
    let age = cache_queue::now_secs().saturating_sub(entry.enqueued_at);
    let age_str = format_age(age);
    let retries = if entry.retry_count > 0 {
      format!(", {} retries", entry.retry_count)
    } else {
      String::new()
    };

    let display_path = entry
      .store_path
      .strip_prefix("/nix/store/")
      .unwrap_or(&entry.store_path);

    sink.line(
      Stream::Out,
      format_args!(
        "  {display_path} {} {} ({age_str}{retries})",
        glyph::TRANSITION,
        entry.target.name,
      ),
    );

    if !entry.last_error.is_empty() {
      let first_line = entry.last_error.lines().next().unwrap_or("");
      sink.line(Stream::Out, format_args!("    {first_line}"));
    }
  }

  sink.blank(Stream::Out);
  sink.line(Stream::Out, "Run xi cache retry to flush the queue");

  Ok(())
}

#[allow(clippy::unnecessary_wraps)]
fn retry(args: &RetryArgs, sink: &Sink) -> Result<()> {
  let count = cache_queue::pending_count();
  if count == 0 {
    say(
      sink,
      Stream::Out,
      Outcome::Ok,
      "cache push queue is empty, nothing to retry",
    );
    return Ok(());
  }

  // Build config: config.toml < CLI flags
  let mut config = load_queue_config();
  if let Some(days) = args.max_age_days {
    config.expiry_secs = days * 24 * 3600;
  }
  if let Some(size) = args.max_size {
    config.max_size = size;
  }

  // `Outcome::Info` and not a loading glyph. This line says work is
  // starting, and the design system's answer to "in flight" is a frame
  // of a pinned region rather than a mark on an append-only line -
  // which is why `Icon::Loading` had no `Outcome` to map onto.
  say(
    sink,
    Stream::Out,
    Outcome::Info,
    format!("retrying {count} queued {}", pushes(count as u64)),
  );

  let result = cache_queue::drain(
    &|target, path| cache::push_single_target(target, path),
    &config,
  );

  if result.succeeded > 0 {
    say(
      sink,
      Stream::Out,
      Outcome::Ok,
      format!(
        "{} {} succeeded",
        result.succeeded,
        pushes(u64::from(result.succeeded))
      ),
    );
  }
  if result.expired > 0 {
    sink.line(
      Stream::Out,
      format_args!(
        "  {} expired (>{}d)",
        result.expired,
        config.expiry_secs / 86400
      ),
    );
  }
  if result.missing > 0 {
    sink.line(
      Stream::Out,
      format_args!("  {} store paths no longer exist", result.missing),
    );
  }
  if result.failed > 0 {
    say(
      sink,
      Stream::Out,
      Outcome::Warn,
      format!(
        "{} {} still failing",
        result.failed,
        pushes(u64::from(result.failed))
      ),
    );
    if args.clear_on_failure {
      cache_queue::clear();
      sink.line(Stream::Out, "  queue cleared (--clear-on-failure)");
    }
  }

  Ok(())
}

/// Where the posthook reversal receipt lives, alongside the prestage
/// receipt's own state directory.
fn posthook_receipt_path() -> std::path::PathBuf {
  let prestage_paths = xi_core::sources::cache_prestage::ConfPaths::resolve(
    xi_core::sources::Scope::System,
  );
  prestage_paths.receipt.parent().map_or_else(
    || {
      std::path::PathBuf::from("/var/lib/xi")
        .join(xi_core::cache_posthook::POSTHOOK_RECEIPT_NAME)
    },
    |dir| dir.join(xi_core::cache_posthook::POSTHOOK_RECEIPT_NAME),
  )
}

/// `xi cache posthook enable`: write the wrapper script and point
/// `nix.conf`'s `post-build-hook` at it.
///
/// Targets the system-scope `nix.conf` (`/etc/nix/nix.conf`, or
/// `$XI_NIX_SYSROOT/etc/nix/nix.conf` under test)  -  `post-build-hook` is
/// a daemon-wide setting, so a per-user `nix.conf` would only apply when
/// that user runs Nix without a daemon at all. Writing there requires
/// the invoking user to already have permission to edit that file
/// (e.g. running under `sudo`); this does not yet elevate on its own.
fn posthook_enable(sink: &Sink) -> Result<()> {
  use xi_core::cache_posthook::{
    AmendOutcome,
    PostHookReceipt,
    RECEIPT_WIRE_VERSION,
    amend_nix_conf_for_posthook,
    render_hook_script,
  };

  let paths = xi_core::sources::cache_prestage::ConfPaths::resolve(
    xi_core::sources::Scope::System,
  );
  let xi_binary = std::env::current_exe().map_err(|e| {
    color_eyre::eyre::eyre!("failed to resolve xi's own executable path: {e}")
  })?;
  let hook_script = paths
    .nix_conf
    .parent()
    .unwrap_or_else(|| std::path::Path::new("/"))
    .join(xi_core::cache_posthook::HOOK_SCRIPT_NAME);

  xi_core::sources::cache_prestage::write_atomic(
    &hook_script,
    &render_hook_script(&xi_binary),
  )
  .map_err(|e| {
    color_eyre::eyre::eyre!("failed to write {}: {e}", hook_script.display())
  })?;
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
      &hook_script,
      std::fs::Permissions::from_mode(0o755),
    )
    .map_err(|e| {
      color_eyre::eyre::eyre!(
        "failed to make {} executable: {e}",
        hook_script.display()
      )
    })?;
  }

  match amend_nix_conf_for_posthook(&paths.nix_conf, &hook_script) {
    Ok((outcome, appended)) => {
      let receipt = PostHookReceipt {
        wire_version: RECEIPT_WIRE_VERSION,
        nix_conf: paths.nix_conf.clone(),
        appended,
        hook_script: hook_script.clone(),
      };
      receipt.store(&posthook_receipt_path()).map_err(|e| {
        color_eyre::eyre::eyre!("failed to write posthook receipt: {e}")
      })?;

      match outcome {
        AmendOutcome::Added => {
          say(
            sink,
            Stream::Out,
            Outcome::Ok,
            format!(
              "registered xi as post-build-hook in {}",
              paths.nix_conf.display()
            ),
          );
        },
        AmendOutcome::AlreadyPresent => {
          say(
            sink,
            Stream::Out,
            Outcome::Ok,
            "xi is already registered as post-build-hook",
          );
        },
      }
      Ok(())
    },
    Err(e) => Err(color_eyre::eyre::eyre!(e)),
  }
}

/// `xi cache posthook disable`: undo `enable`.
fn posthook_disable(sink: &Sink) -> Result<()> {
  use xi_core::cache_posthook::{PostHookReceipt, remove_posthook_line};

  let receipt_path = posthook_receipt_path();
  let Some(receipt) = PostHookReceipt::load(&receipt_path).map_err(|e| {
    color_eyre::eyre::eyre!("failed to read posthook receipt: {e}")
  })?
  else {
    say(
      sink,
      Stream::Out,
      Outcome::Warn,
      "xi is not registered as post-build-hook (no receipt found)",
    );
    return Ok(());
  };

  let body = std::fs::read_to_string(&receipt.nix_conf).unwrap_or_default();
  let updated = remove_posthook_line(&body, receipt.appended.as_deref());
  xi_core::sources::cache_prestage::write_atomic(&receipt.nix_conf, &updated)
    .map_err(|e| {
    color_eyre::eyre::eyre!(
      "failed to update {}: {e}",
      receipt.nix_conf.display()
    )
  })?;

  let _ = std::fs::remove_file(&receipt.hook_script);
  PostHookReceipt::delete(&receipt_path).map_err(|e| {
    color_eyre::eyre::eyre!("failed to remove posthook receipt: {e}")
  })?;

  say(
    sink,
    Stream::Out,
    Outcome::Ok,
    format!(
      "unregistered xi as post-build-hook from {}",
      receipt.nix_conf.display()
    ),
  );
  Ok(())
}

/// Internal: invoked by the generated hook script on every Nix build.
///
/// Reads `$OUT_PATHS` (space-separated store paths, the protocol Nix's
/// `post-build-hook` itself defines) and enqueues/pushes each one
/// against the currently-configured `[cache.*]` targets. Runs with no
/// meaningful CWD (the nix-daemon has none), so match resolution has no
/// flake-ref/git-remote candidate: only targets with an empty `match`
/// list (the back-compat default) or `default = true` apply, exactly
/// like any other invocation with no resolvable remote.
#[allow(clippy::unnecessary_wraps)]
fn posthook_run(sink: &Sink) -> Result<()> {
  let Ok(out_paths) = std::env::var("OUT_PATHS") else {
    return Ok(());
  };

  let targets = crate::config::ConfigStore::load_default()
    .and_then(|store| store.config())
    .map(|config| config.cache.targets)
    .unwrap_or_default();
  if targets.is_empty() {
    return Ok(());
  }

  let cache_args = xi_core::args::CacheArgs {
    config_targets: targets,
    ..Default::default()
  };

  for path in out_paths.split_whitespace() {
    let push_result =
      cache::push_to_cache(&cache_args, std::path::Path::new(path));
    if push_result.required_failed() {
      say(
        sink,
        Stream::Err,
        Outcome::Fail,
        format!(
          "required cache target failed to push {path} from post-build-hook"
        ),
      );
    }
  }
  Ok(())
}

fn format_age(secs: u64) -> String {
  if secs < 60 {
    format!("{secs}s ago")
  } else if secs < 3600 {
    format!("{}m ago", secs / 60)
  } else if secs < 86400 {
    format!("{}h ago", secs / 3600)
  } else {
    format!("{}d ago", secs / 86400)
  }
}
