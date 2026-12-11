pub mod args;

use color_eyre::Result;
use tracing::debug;
use xi_core::{
  args::{CacheCredentials, CacheTarget},
  cache,
  cache_queue,
  cache_queue::QueueConfig,
  glyph,
  nix_trust::{NixConfigShow, NixSettingReader},
  sink::{Sink, Stream},
  sources::{cache_prestage::pull_not_configured_note, credentials::Secret},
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
      CacheCommand::Key(ref args) => key(args.target.as_deref(), sink),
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
/// # Why "every configured target looks healthy" cannot be said again
///
/// That sentence was printed by comparing a counter to zero, and the
/// counter only ever saw failures. A target configured for push and not
/// for pull produced *no* observations from either pull-side check, so
/// the counter stayed at zero and the line claimed health for a cache
/// nothing could fetch from - the reproduction in
/// `openspec/changes/xi-binary-cache-pull/proposal.md`. The verdict is
/// the fold's own tally now, and the two checks that used to say nothing
/// do say so (see [`pull_not_configured`]), which is what makes the
/// claim unavailable rather than merely unspoken: a warning counted in
/// the summary cannot be re-derived into health by a later caller.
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

  let health = HealthCheck::folded(observe(&targets, &NixConfigShow));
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
fn observe(
  targets: &[CacheTarget],
  settings: &dyn NixSettingReader,
) -> Vec<Observation> {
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

  // Read once per run rather than once per target: `nix config show`
  // is a subprocess, and what it answers is a property of the host.
  let environment = SigningEnvironment::read(settings);

  let mut found = Vec::new();
  for target in targets {
    found.extend(check_credentials(target));
    found.extend(check_endpoint(target));
    found.extend(check_signing_key(target));
    found.extend(check_pull_key(target));
    found.extend(check_push_signature(target, environment));
  }
  found
}

/// Whether each secret file this target names can be read.
///
/// One observation per file, because a readable access key and an
/// unreadable secret key are two different answers and folding them into
/// one would lose the half that matters.
///
/// `push_url_file` is in the list for the same reason, and it used to be
/// in no list at all: a target that pushes with a file-backed URL and no
/// `[credentials]` table left this check with nothing to say, so the one
/// field whose unreadability blocks every push was the one field the
/// doctor never probed (SC-BC-010 wants the unreadable file named). The
/// `credentials` early return is gone with it.
fn check_credentials(target: &CacheTarget) -> Vec<Observation> {
  const CHECK: &str = "cache-credentials";
  let no_credentials = CacheCredentials::default();
  let credentials = target.credentials.as_ref().unwrap_or(&no_credentials);

  let mut found = Vec::new();
  for (label, path) in [
    ("push-url-file", &target.push_url_file),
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

/// What a pull-side check leaves behind when the target names no
/// `pull_url` for it to check against.
///
/// # Why a check that cannot run still speaks
///
/// [`check_endpoint`] and [`check_pull_key`] both used to
/// `return Vec::new()` here, and the fold cannot report a row nobody
/// handed it: a target configured for push and not for pull came out of
/// `xi cache doctor` byte-identical to one that works, which is the
/// third of the three stacked silences the proposal's reproduction ran
/// into. An omitted check is not a passing check, and the two checks
/// that cannot run are exactly the two that know why.
///
/// # Why the sentence is not written here
///
/// The detail is [`pull_not_configured_note`]'s, the same sentence the
/// prestage report carries and the same one warned on the way past a
/// target that contributes nothing. Three spellings of "this cache
/// cannot be fetched from" would read as three separate problems; its
/// own doc comment names this finding as one of its three callers.
///
/// The *title* is each check's own, because [`HealthCheck::folded`]
/// groups by `(check, outcome)` and prints one title per group: a title
/// shared between the endpoint check and the key check would claim one
/// of them had run.
fn pull_not_configured(
  check: &'static str,
  title: &'static str,
  target: &CacheTarget,
) -> Observation {
  Observation::new(
    check,
    title,
    Outcome::Warn,
    pull_not_configured_note(&target.name, target.is_configured()),
  )
  .with_remedy(declare_pull_url())
}

/// The remedy both pull-side gaps carry.
///
/// A pasteable assignment rather than a verb, because there is no verb:
/// `pull_url` is a line in `config.toml`, and the precedent for printing
/// the line instead of a command is
/// [`crate::config::cache_signing_key_assignment`]. Both checks carry
/// the same one deliberately - [`Remedies`](xi_view::Remedies)
/// deduplicates by command, so an operator missing both an endpoint and
/// a key is told once instead of twice.
///
/// It is a [`Remedy::when`] rather than a [`Remedy::always`] because the
/// condition is the judgement xi is not making. Nothing here derives a
/// pull URL from the push side: for the R2 and S3 setups this change
/// came from, the readable endpoint is a different scheme on a different
/// host, so a derived value would be confidently wrong.
fn declare_pull_url() -> Remedy {
  Remedy::when(
    "pull_url = \"https://<cache-host>\"",
    "name where this target's paths can be fetched back from, in its \
     [cache.<name>] table",
    "the cache serves reads over http(s); an s3:// push URL is not a pull URL",
  )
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
    return vec![pull_not_configured(
      CHECK,
      "there is no pull endpoint to reach, because pull is not configured",
      target,
    )];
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
    return vec![pull_not_configured(
      CHECK,
      "no trusted public key is in effect, because pull is not configured",
      target,
    )];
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

/// The Nix setting that decides whether an unsigned path is refused on
/// the way back into a store.
const REQUIRE_SIGS_SETTING: &str = "require-sigs";

/// The Nix setting naming the secrets the daemon signs with on its own,
/// without any `[cache.*]` target asking it to.
const SECRET_KEY_FILES_SETTING: &str = "secret-key-files";

/// What the host's own Nix configuration contributes to the question
/// "will the paths this target pushes be usable again".
///
/// Two settings, read once per run, as a value - so a test writes a host
/// down in two lines instead of arranging one, the same shape
/// [`xi_core::nix_trust::TrustSettings`] takes for the trust gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SigningEnvironment {
  /// `require-sigs`: whether a store refuses a path that carries no
  /// signature it trusts.
  require_sigs: bool,
  /// Whether `secret-key-files` names anything at all, which is the one
  /// way a pushed path can arrive signed although no target names a
  /// `signing_key`. The paths themselves are not kept: which key signed
  /// is the daemon's business, and reading a secret to find out is not
  /// a diagnostic's business.
  host_signs:   bool,
}

impl SigningEnvironment {
  /// Nix's own defaults, which are also the answer when the setting
  /// cannot be read.
  ///
  /// Deliberately the loud direction. `require-sigs` defaults to `true`
  /// and `secret-key-files` to empty, so a host xi cannot interrogate is
  /// assumed to be the host the proposal found: one that will refuse the
  /// unsigned paths already in the bucket. Assuming the quiet direction
  /// would re-create the silence - a bucket filling with paths nothing
  /// can fetch back, and a doctor with nothing to say about it.
  const DEFAULTS: Self = Self {
    require_sigs: true,
    host_signs:   false,
  };

  /// Read both settings through `reader`.
  ///
  /// A failure is not propagated. `xi cache doctor` is the verb an
  /// operator runs *because* something is wrong, and refusing to report
  /// nine working checks over an unreachable daemon would be the worst
  /// possible moment to withhold them. The unreadable setting falls back
  /// to [`Self::DEFAULTS`] and says so at debug level.
  fn read(reader: &dyn NixSettingReader) -> Self {
    let effective = |setting: &'static str| -> Option<String> {
      match reader.setting(setting) {
        Ok(value) => value,
        Err(e) => {
          debug!("[cache] could not read the effective {setting}: {e}");
          None
        },
      }
    };

    Self {
      require_sigs: effective(REQUIRE_SIGS_SETTING)
        .as_deref()
        .and_then(nix_bool)
        .unwrap_or(Self::DEFAULTS.require_sigs),
      host_signs:   effective(SECRET_KEY_FILES_SETTING)
        .map_or(Self::DEFAULTS.host_signs, |raw| {
          raw.split_whitespace().next().is_some()
        }),
    }
  }
}

/// Read a Nix boolean setting as `nix config show` prints it.
///
/// `true`/`false` is what current Nix prints; `1`/`0` and `yes`/`no` are
/// accepted because `nix.conf` admits them and an older `nix config
/// show` echoes the file's own spelling. An unrecognised value is
/// `None` rather than `false`: guessing in either direction would be
/// worse than falling back to the documented default.
fn nix_bool(raw: &str) -> Option<bool> {
  match raw.trim().to_ascii_lowercase().as_str() {
    "true" | "1" | "yes" => Some(true),
    "false" | "0" | "no" => Some(false),
    _ => None,
  }
}

/// Whether anything will sign the paths this target pushes, and what
/// becomes of them on the way back if nothing does.
///
/// # The gap that started the change
///
/// The reproduction had no `signing_key` on the target and an empty
/// `secret-key-files` on the host, so everything already in the bucket
/// was unsigned and `require-sigs = true` would refuse all of it. No
/// check asked: `check_signing_key` returns `None` when there is no key
/// to check, and "nothing to check" was reported as nothing at all.
/// This is that question, and it is the one the doctor can answer
/// without a push, a network or a key.
///
/// # Why `require-sigs` is read from this host
///
/// `require-sigs` belongs to whoever is pulling, and xi cannot read
/// another machine's settings. This host is the available proxy and
/// usually the right one - the operator pulling from their own cache is
/// typically the operator who pushed to it - and when the proxy is
/// wrong it errs loud: Nix's default is `true`, so a host that says
/// nothing is reported as one that would refuse.
///
/// # Why the predicate comes from `xi_core`
///
/// [`cache::signing_posture`] is the same function the push path
/// consults before it decides whether to run `nix store sign`. One
/// predicate, so a target the push logs as unsigned cannot be a target
/// the doctor calls signed.
fn check_push_signature(
  target: &CacheTarget,
  environment: SigningEnvironment,
) -> Vec<Observation> {
  const CHECK: &str = "cache-push-signature";

  if cache::signing_posture(target).is_signed() {
    // `check_signing_key` owns that answer, down to whether the key
    // reads and converts. Saying it twice would fold into two findings
    // about one key.
    return Vec::new();
  }

  if environment.host_signs {
    return vec![Observation::new(
      CHECK,
      "the target names no signing_key, but this host signs what it builds",
      Outcome::Info,
      format!(
        "{}: {SECRET_KEY_FILES_SETTING} is set on this host",
        target.name
      ),
    )];
  }

  let title = if environment.require_sigs {
    "paths pushed to this target would be refused on pull, because nothing \
     signs them"
  } else {
    "paths are pushed to this target unsigned, and this host happens not to \
     require signatures"
  };
  let outcome = if environment.require_sigs {
    Outcome::Warn
  } else {
    Outcome::Info
  };

  vec![
    Observation::new(
      CHECK,
      title,
      outcome,
      format!(
        "{}: no signing_key, {SECRET_KEY_FILES_SETTING} is empty, \
         {REQUIRE_SIGS_SETTING} is {}",
        target.name, environment.require_sigs
      ),
    )
    .with_remedy(Remedy::always(
      KEY_VERB,
      "generate the signing key this target pushes with, and record its path",
    )),
  ]
}

/// The verb [`key`] is reached by, spelled the way an operator types it.
///
/// A constant because this remedy is the whole point of section 1
/// existing: the operator was expected to know that
/// `nix key generate-secret` exists, where to redirect it and to
/// `chmod 600` the result afterwards. A remedy naming the wrong verb
/// would leave them exactly where the proposal found them.
///
/// Bare, with no target name, although the finding is per-target: the
/// fold keeps one remedy per `(check, outcome)` group, so a
/// `xi cache key <name>` here would name whichever target happened to be
/// first in `config.toml` and silently drop the rest. [`key`] with no
/// argument walks every configured target and is idempotent for the ones
/// already done, so the bare verb is both the shorter sentence and the
/// complete one.
const KEY_VERB: &str = "xi cache key";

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
  // Composed from `xi_core::cache::RETRY_REMEDY` rather than typed,
  // which is bead `xi-irwf`: this was the fourth spelling of one piece
  // of advice, and the only one a `Remedy` could not see. `Remedies`
  // keys on the command, so a hand-typed sentence here could never be
  // deduplicated against the two real remedies - it just disagreed with
  // them in public.
  //
  // Still a raw line rather than a `Remedy` rendered through
  // `live::renderer()`, because the whole of this queue listing is raw
  // lines and half-porting one sentence would put two layouts on one
  // page. `crates/xi` is the composition root and may write bytes; what
  // it may not do is invent the words.
  sink.line(
    Stream::Out,
    format_args!(
      "Run {} to {}",
      xi_core::cache::RETRY_REMEDY.0,
      xi_core::cache::RETRY_REMEDY.1
    ),
  );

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

/// `xi cache key`: generate the Ed25519 signing secret a target needs
/// in order to sign the paths it pushes, and record where it went.
///
/// # Why a verb owns this at all
///
/// The operator was expected to know three things nothing wrote down:
/// that `nix key generate-secret` exists, that its output has to be
/// redirected to a path `signing_key` then names, and that the file has
/// to be `chmod 600` afterwards. Forgetting the first is the failure
/// that started this change - a bucket full of unsigned paths that
/// `require-sigs = true` refuses on the way back, while
/// [`doctor`] called the target healthy.
///
/// # No arguments in the common case
///
/// With no target named, every configured `[cache.*]` is walked. "Which
/// of my caches has no key" is a question xi can answer from
/// `config.toml` and the operator cannot without reading every table,
/// and [`xi_core::cache::ensure_signing_key`] is idempotent, so walking
/// all of them costs nothing for the ones already done.
///
/// # What it never does
///
/// It never mints into an explicitly configured `signing_key`. That
/// field is the sops-nix / agenix escape hatch, which means something
/// other than xi produces the file: minting into a mount point would
/// race whatever does, and relocating it would break the mount. Such a
/// target is reported and left exactly as configured.
///
/// It never writes `config.toml` when a Nix module owns it, or when the
/// file assembles itself from `!include` directives - see
/// [`crate::config::ConfigStore::save_unless_managed`] for both, and
/// why neither is an error.
///
/// And no other verb mints. A push that generated a key as a side
/// effect would write a credential nobody asked for, at a path nobody
/// chose, under whatever privilege the build happened to hold; the
/// guard for that lives beside
/// [`xi_core::cache::signing_posture`].
///
/// # Errors
///
/// Returns an error when `config.toml` cannot be read, when a named
/// target is not configured, when key generation fails, or when
/// recording the path fails for a reason that is not "something else
/// owns the file".
pub fn key(target: Option<&str>, sink: &Sink) -> Result<()> {
  let mut store = crate::config::ConfigStore::load_default()?;
  let configured = store.config()?.cache.targets;

  let selected: Vec<CacheTarget> = target.map_or_else(
    || configured.clone(),
    |name| {
      configured
        .iter()
        .filter(|t| t.name == name)
        .cloned()
        .collect()
    },
  );
  if selected.is_empty() {
    return Err(no_such_target(target, &configured, store.path()));
  }

  // Taken before the first mutation, because `directory` borrows the
  // store and `set_cache_signing_key` needs it mutably.
  let config_dir = store.directory().to_path_buf();
  let mut found = Vec::new();
  let mut derived: Vec<(String, std::path::PathBuf)> = Vec::new();

  for selected_target in &selected {
    match cache::resolve_signing_key_location(selected_target, &config_dir)? {
      cache::KeyLocation::Configured(path) => {
        found.push(observe_configured_key(&selected_target.name, &path));
      },
      cache::KeyLocation::Derived(path) => {
        let outcome = cache::ensure_signing_key(&path, &selected_target.name)?;
        found.push(observe_minted_key(&selected_target.name, &path, outcome));
        store.set_cache_signing_key(&selected_target.name, &path)?;
        derived.push((selected_target.name.clone(), path));
      },
    }
  }

  // One save for every target, because the document is one file; the
  // reporting below is still per-target, because the remedy for a
  // refusal is.
  if !derived.is_empty() {
    let outcome = store.save_unless_managed()?;
    found.extend(observe_recording(outcome, &derived, store.path()));
  }

  let view = View::report(
    ViewName::StatusReport,
    Report::new().with(Block::HealthCheck(HealthCheck::folded(found))),
  );
  for line in crate::live::renderer().render_to_string(&view).lines() {
    sink.line(Stream::Out, line);
  }
  Ok(())
}

/// What the key verb saw for a target whose `signing_key` it did not
/// choose.
///
/// An absent file is a warning rather than a failure: a `signing_key`
/// under `/run/secrets` is a secret manager's mount point, and "not
/// mounted yet" is the same non-failure [`Secret::from_file`] already
/// models as `Pending`.
fn observe_configured_key(name: &str, path: &std::path::Path) -> Observation {
  const CHECK: &str = "cache-key-configured";
  if path.exists() {
    Observation::new(
      CHECK,
      "signing_key is set explicitly and was left exactly as configured",
      Outcome::Info,
      format!("{name}: {}", path.display()),
    )
  } else {
    Observation::new(
      CHECK,
      "signing_key is set explicitly but nothing is mounted there yet",
      Outcome::Warn,
      format!("{name}: {}", path.display()),
    )
    .with_remedy(Remedy::when(
      "xi cache doctor",
      "re-check the key once the secret is mounted",
      "the path is produced by sops-nix, agenix or another secret manager",
    ))
  }
}

/// What the key verb did at a path it derived itself.
///
/// "Already in place" carries [`Outcome::Info`] rather than
/// [`Outcome::Ok`] deliberately. [`HealthCheck::folded`] groups by
/// `(check, outcome)` and prints the first title in each group, so two
/// different sentences sharing a check *and* an outcome would print one
/// of them for both - and "generated a key" is exactly the claim that
/// must not be made about a key that was already there.
fn observe_minted_key(
  name: &str,
  path: &std::path::Path,
  outcome: cache::KeyOutcome,
) -> Observation {
  const CHECK: &str = "cache-key";
  match outcome {
    cache::KeyOutcome::Created => {
      Observation::new(
        CHECK,
        "a signing key was generated, readable by its owner only",
        Outcome::Ok,
        format!("{name}: {}", path.display()),
      )
    },
    cache::KeyOutcome::AlreadyPresent => {
      Observation::new(
        CHECK,
        "a signing key was already in place and was not regenerated",
        Outcome::Info,
        format!("{name}: {}", path.display()),
      )
    },
  }
}

/// What became of recording the derived paths in `config.toml`.
///
/// One observation per target although one `save` covers all of them,
/// because the remedy for a refusal is per-target: the operator needs
/// the assignment line for each one, and `Remedies` keeps every distinct
/// line exactly once.
///
/// The refusal is [`Outcome::Info`], not a failure. "A Nix module owns
/// this file" is an answer - the same judgement `cache_prestage` makes
/// about a scope that was never prestaged - and the key itself was
/// generated either way, so there is nothing for the operator to redo.
fn observe_recording(
  outcome: crate::config::SaveOutcome,
  derived: &[(String, std::path::PathBuf)],
  config_path: &std::path::Path,
) -> Vec<Observation> {
  const CHECK: &str = "cache-key-recorded";
  derived
    .iter()
    .map(|(name, path)| {
      outcome.because().map_or_else(
        || {
          Observation::new(
            CHECK,
            "the derived signing_key was recorded in config.toml",
            Outcome::Ok,
            format!("{name}: {}", config_path.display()),
          )
        },
        |why| {
          Observation::new(
            CHECK,
            "the key was generated but its path is xi's to report rather than \
             to write, so it has to be declared",
            Outcome::Info,
            format!("{name}: {why}"),
          )
          .with_remedy(Remedy::when(
            crate::config::cache_signing_key_assignment(name, path),
            "declare the key path, then switch",
            format!("{} is not xi's to write", config_path.display()),
          ))
        },
      )
    })
    .collect()
}

/// The error for `xi cache key <name>` against a target nothing
/// declares.
///
/// Names every target that *is* declared, because the likeliest cause is
/// a typo and the list is short enough to print - the same courtesy
/// `parse_cache_target` extends for an unknown `preset`.
fn no_such_target(
  requested: Option<&str>,
  configured: &[CacheTarget],
  config_path: &std::path::Path,
) -> color_eyre::eyre::Report {
  let names = || {
    configured
      .iter()
      .map(|t| t.name.as_str())
      .collect::<Vec<_>>()
      .join(", ")
  };
  match requested {
    Some(name) if configured.is_empty() => {
      color_eyre::eyre::eyre!(
        "no cache target '{name}': {} declares none at all; run `xi cache \
         --help` to see how to declare one",
        config_path.display()
      )
    },
    Some(name) => {
      color_eyre::eyre::eyre!(
        "no cache target '{name}' in {}; configured: {}",
        config_path.display(),
        names()
      )
    },
    None => {
      color_eyre::eyre::eyre!(
        "{} declares no [cache.<name>] target, so there is no signing key to \
         generate; run `xi cache --help` to see how to declare one",
        config_path.display()
      )
    },
  }
}

/// The reporting half of `xi cache key`, which is the half that can be
/// asserted without a `nix`, a config file or an environment.
#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod key_verb_tests {
  use std::path::{Path, PathBuf};

  use xi_core::args::CacheTarget;
  use xi_view::Outcome;

  use super::{
    no_such_target,
    observe_configured_key,
    observe_minted_key,
    observe_recording,
  };
  use crate::config::SaveOutcome;

  fn derived() -> Vec<(String, PathBuf)> {
    vec![("r2".to_owned(), PathBuf::from("/cfg/xi/keys/r2.secret"))]
  }

  // 1.4b, the reporting half: the output names the module assignment.
  #[test]
  fn a_store_managed_config_toml_is_reported_with_the_assignment_to_add() {
    let found = observe_recording(
      SaveOutcome::RefusedDeclarative,
      &derived(),
      Path::new("/home/op/.config/xi/config.toml"),
    );

    assert_eq!(found.len(), 1);
    let observation = &found[0];
    assert_eq!(
      observation.outcome,
      Outcome::Info,
      "a module-managed config is an answer, not a malfunction"
    );
    let remedy = observation
      .remedy
      .as_ref()
      .expect("the operator needs the line to paste");
    assert_eq!(
      remedy.command,
      "programs.xi.settings.cache.\"r2\".signing_key = \
       \"/cfg/xi/keys/r2.secret\";"
    );
  }

  #[test]
  fn an_included_config_toml_is_reported_the_same_way_for_its_own_reason() {
    let found = observe_recording(
      SaveOutcome::RefusedIncluded,
      &derived(),
      Path::new("/home/op/.config/xi/config.toml"),
    );
    assert!(
      found[0].detail.contains("!include"),
      "{:?}",
      found[0].detail
    );
    assert!(found[0].remedy.is_some());
  }

  #[test]
  fn a_written_config_toml_carries_no_remedy() {
    let found = observe_recording(
      SaveOutcome::Written,
      &derived(),
      Path::new("/home/op/.config/xi/config.toml"),
    );
    assert_eq!(found[0].outcome, Outcome::Ok);
    assert!(
      found[0].remedy.is_none(),
      "nothing is left for the operator to do"
    );
  }

  #[test]
  fn created_and_already_present_do_not_fold_into_one_sentence() {
    let created = observe_minted_key(
      "r2",
      Path::new("/cfg/xi/keys/r2.secret"),
      xi_core::cache::KeyOutcome::Created,
    );
    let present = observe_minted_key(
      "r2",
      Path::new("/cfg/xi/keys/r2.secret"),
      xi_core::cache::KeyOutcome::AlreadyPresent,
    );
    assert_eq!(created.check, present.check);
    assert_ne!(
      created.outcome, present.outcome,
      "same check and same outcome would print one title for both"
    );
    assert!(created.title.contains("generated"), "{}", created.title);
    assert!(
      present.title.contains("not regenerated"),
      "{}",
      present.title
    );
  }

  /// Task 1.6: an explicit `signing_key` is neither written nor
  /// relocated. The field is the sops-nix / agenix escape hatch, so the
  /// path is taken verbatim (not re-rooted under the config dir), the
  /// Configured arm only OBSERVES (nothing is minted at the path), and
  /// nothing is staged for the config write-back, which only derived
  /// paths feed.
  #[test]
  fn an_explicit_signing_key_is_neither_written_nor_relocated() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let config_dir = tmp.path().join("config");
    let mounted = tmp.path().join("secrets").join("r2-key");
    let target = CacheTarget {
      name: "r2".to_owned(),
      signing_key: Some(mounted.display().to_string()),
      ..CacheTarget::default()
    };

    let location =
      xi_core::cache::resolve_signing_key_location(&target, &config_dir)
        .expect("an explicit signing_key is never refused");
    assert_eq!(
      location,
      xi_core::cache::KeyLocation::Configured(mounted.clone()),
      "the configured spelling is taken verbatim, not relocated"
    );

    let seen = observe_configured_key(&target.name, location.path());
    assert!(
      !mounted.exists(),
      "observing a configured key must not mint one at its path"
    );
    assert!(
      !config_dir.exists(),
      "no derived key dir appears for a target that configured its own"
    );
    assert_eq!(seen.outcome, Outcome::Warn, "unmounted is a warning");
  }

  #[test]
  fn an_unmounted_explicit_key_is_a_warning_and_not_a_failure() {
    let missing = observe_configured_key(
      "r2",
      Path::new("/run/secrets/this-is-not-mounted"),
    );
    assert_eq!(missing.outcome, Outcome::Warn);
    assert!(!missing.outcome.is_failure());
    assert!(missing.remedy.is_some());
  }

  #[test]
  fn a_target_nothing_declares_is_named_alongside_the_ones_that_are() {
    let configured = vec![
      CacheTarget {
        name: "r2".to_owned(),
        ..CacheTarget::default()
      },
      CacheTarget {
        name: "cachix".to_owned(),
        ..CacheTarget::default()
      },
    ];

    let err = no_such_target(
      Some("typo"),
      &configured,
      Path::new("/home/op/.config/xi/config.toml"),
    );
    let message = err.to_string();
    assert!(message.contains("typo"), "{message}");
    assert!(message.contains("r2, cachix"), "{message}");

    let empty =
      no_such_target(None, &[], Path::new("/home/op/.config/xi/config.toml"))
        .to_string();
    assert!(empty.contains("[cache.<name>]"), "{empty}");
    assert!(empty.contains("xi cache --help"), "{empty}");
  }
}

/// The checks `xi cache doctor` folds, asserted against the exact
/// configuration the change was reported for.
///
/// Nothing here spawns a `nix`, opens a socket or reads a key. The two
/// settings the signing check needs arrive through
/// [`NixSettingReader`], which is what makes "a host that requires
/// signatures and has nothing to sign with" a two-line value instead of
/// a machine to arrange.
#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod doctor_tests {
  use std::io::Write as _;

  use xi_core::{
    args::{CacheCredentials, CacheProvider, CacheTarget},
    cache,
    nix_trust::NixSettingReader,
  };
  use xi_view::{HealthCheck, Outcome};

  use super::{
    KEY_VERB,
    REQUIRE_SIGS_SETTING,
    SECRET_KEY_FILES_SETTING,
    SigningEnvironment,
    check_endpoint,
    check_pull_key,
    check_push_signature,
    observe,
  };

  /// A host, as the two settings the signing check reads.
  ///
  /// `None` is "this nix does not know the setting", which
  /// [`NixSettingReader`] models as `Ok(None)` and which an old nix
  /// really does answer.
  struct Host {
    require_sigs:     Option<&'static str>,
    secret_key_files: Option<&'static str>,
  }

  impl Host {
    /// Nix out of the box, and the host the proposal found: signatures
    /// required, nothing configured to sign with.
    const fn stock() -> Self {
      Self {
        require_sigs:     Some("true"),
        secret_key_files: Some(""),
      }
    }
  }

  impl NixSettingReader for Host {
    fn setting(&self, setting: &str) -> Result<Option<String>, String> {
      let value = match setting {
        REQUIRE_SIGS_SETTING => self.require_sigs,
        SECRET_KEY_FILES_SETTING => self.secret_key_files,
        other => {
          return Err(format!(
            "the doctor asked for {other}, which this fixture does not model"
          ));
        },
      };
      Ok(value.map(str::to_owned))
    }
  }

  /// A host whose nix cannot be reached at all, counting the questions
  /// it was asked.
  ///
  /// The count is not decoration. [`SigningEnvironment::read`] swallows
  /// a reader failure on purpose, so a test that wanted to prove "this
  /// path asks the host nothing" and handed over nothing but a failing
  /// reader would pass against an implementation that asked twice.
  #[derive(Default)]
  struct Deaf {
    asked: std::cell::Cell<usize>,
  }

  impl NixSettingReader for Deaf {
    fn setting(&self, setting: &str) -> Result<Option<String>, String> {
      self.asked.set(self.asked.get().saturating_add(1));
      Err(format!("no nix here to ask about {setting}"))
    }
  }

  /// The proposal's `[cache.dauliac-r2]`, credentials and all: a
  /// provider, a bucket, two readable credential files, no `pull_url`
  /// and no `signing_key`.
  ///
  /// The credential files are real, and that is the point of the
  /// fixture. A doctor verdict that went non-healthy because a file was
  /// missing would prove nothing about the two gaps under test - and
  /// the reproduction's own output was two *passing* credential rows
  /// followed by a claim of health.
  fn push_only_r2(dir: &std::path::Path) -> CacheTarget {
    let mut written = Vec::new();
    for name in ["access-key-id", "secret-access-key"] {
      let path = dir.join(name);
      let mut file =
        std::fs::File::create(&path).expect("a fixture credential file");
      writeln!(file, "not-a-real-token").expect("write the fixture");
      written.push(path.display().to_string());
    }

    CacheTarget {
      name: "dauliac-r2".to_owned(),
      provider: Some(CacheProvider::CloudflareR2 {
        account_id: "0123456789abcdef".to_owned(),
      }),
      bucket: Some("nix-cache".to_owned()),
      credentials: Some(CacheCredentials {
        access_key_id_file:     Some(written[0].clone()),
        secret_access_key_file: Some(written[1].clone()),
      }),
      ..CacheTarget::default()
    }
  }

  // 9.5, the reproduction: provider + bucket + credentials and no
  // `pull_url` names both gaps and does not come out healthy.
  #[test]
  fn the_proposals_push_only_target_names_both_gaps_and_is_not_healthy() {
    let dir = tempfile::tempdir().expect("a fixture directory");
    let target = push_only_r2(dir.path());

    let found = observe(&[target], &Host::stock());

    // The credentials really are fine, exactly as the reproduction
    // printed them, so neither gap below is a missing file in disguise.
    let credentials: Vec<_> = found
      .iter()
      .filter(|o| o.check == "cache-credentials")
      .collect();
    assert_eq!(credentials.len(), 2, "{found:#?}");
    assert!(
      credentials.iter().all(|o| o.outcome == Outcome::Ok),
      "{credentials:#?}"
    );

    // Gap one: pull is not configured, said by both checks that cannot
    // run without it, and said in `pull_not_configured_note`'s words.
    let pull_gaps: Vec<_> = found
      .iter()
      .filter(|o| o.detail.contains("pull not configured"))
      .collect();
    assert_eq!(
      pull_gaps.len(),
      2,
      "the endpoint check and the key check each have to say why they could \
       not run: {found:#?}"
    );
    assert!(
      pull_gaps.iter().all(|o| o.detail.contains("dauliac-r2")),
      "{pull_gaps:#?}"
    );
    assert!(
      pull_gaps
        .iter()
        .all(|o| o.detail.contains("push configured")),
      "a target with a bucket is configured for push, and the sentence \
       distinguishes that from one configured for nothing: {pull_gaps:#?}"
    );

    // Gap two: nothing signs what it pushes, so nothing could pull the
    // paths back even once a `pull_url` exists.
    let signature = found
      .iter()
      .find(|o| o.check == "cache-push-signature")
      .expect("the signing posture is checked");
    assert_eq!(signature.outcome, Outcome::Warn, "{signature:#?}");
    assert!(
      signature.title.contains("refused on pull"),
      "{}",
      signature.title
    );
    assert_eq!(
      signature
        .remedy
        .as_ref()
        .expect("the gap has a verb")
        .command,
      KEY_VERB,
      "the remedy has to name section 1's verb, not nix's"
    );

    // 9.3: the verdict is the fold's, and the fold has warnings in it.
    let health = HealthCheck::folded(found);
    assert_ne!(
      health.summary().worst(),
      Some(Outcome::Ok),
      "this is the target `every configured target looks healthy` was printed \
       for: {health:#?}"
    );
    assert!(
      !health.has_failure(),
      "a configuration gap is not a broken file, so `xi cache doctor` still \
       exits zero - the verdict changed, the exit code did not"
    );
  }

  // 9.1, as a regression guard on the two `return Vec::new()`s: a
  // check that cannot run is not a check that passed.
  #[test]
  fn neither_pull_side_check_stays_silent_without_a_pull_url() {
    let target = CacheTarget {
      name: "r2".to_owned(),
      bucket: Some("nix-cache".to_owned()),
      ..CacheTarget::default()
    };

    for found in [check_endpoint(&target), check_pull_key(&target)] {
      assert_eq!(found.len(), 1, "{found:#?}");
      assert_eq!(found[0].outcome, Outcome::Warn);
      assert!(found[0].detail.contains("r2"), "{:#?}", found[0]);
    }

    // Two findings, one remedy: the fold keeps a remedy per
    // `(check, outcome)` group and `Remedies` deduplicates by command,
    // which is why both checks hand out the same one.
    let mut both = check_endpoint(&target);
    both.extend(check_pull_key(&target));
    let titles: Vec<_> = both.iter().map(|o| o.title.clone()).collect();
    assert_ne!(
      titles[0], titles[1],
      "a shared title would claim one of the two checks had run"
    );
    let health = HealthCheck::folded(both);
    assert_eq!(health.findings().len(), 2, "{health:#?}");
    assert_eq!(health.remedies().entries().len(), 1, "{health:#?}");
  }

  // 9.2, the arm that must not fire: a target with a key is the signing
  // key check's business, not this one's.
  #[test]
  fn a_target_that_names_a_signing_key_is_left_to_the_other_check() {
    let target = CacheTarget {
      name: "r2".to_owned(),
      signing_key: Some("/run/secrets/r2-cache".to_owned()),
      ..CacheTarget::default()
    };

    assert!(
      check_push_signature(&target, SigningEnvironment::read(&Host::stock()))
        .is_empty(),
      "two findings about one key would read as two problems"
    );
  }

  // 9.2: the host's own `secret-key-files` is the other way a pushed
  // path arrives signed, and a doctor that ignored it would warn about
  // a cache that works.
  #[test]
  fn a_host_that_signs_what_it_builds_is_a_note_and_not_a_warning() {
    let host = Host {
      require_sigs:     Some("true"),
      secret_key_files: Some("/etc/nix/key.sec"),
    };
    let target = CacheTarget {
      name: "r2".to_owned(),
      ..CacheTarget::default()
    };

    let found = check_push_signature(&target, SigningEnvironment::read(&host));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].outcome, Outcome::Info, "{:#?}", found[0]);
  }

  // 9.2: `require-sigs = false` still gets a sentence, because the
  // puller that refuses the path may not be this host.
  #[test]
  fn a_host_that_requires_no_signatures_is_told_without_being_warned() {
    let host = Host {
      require_sigs:     Some("false"),
      secret_key_files: Some(""),
    };
    let target = CacheTarget {
      name: "r2".to_owned(),
      ..CacheTarget::default()
    };

    let found = check_push_signature(&target, SigningEnvironment::read(&host));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].outcome, Outcome::Info, "{:#?}", found[0]);
    assert!(found[0].remedy.is_some(), "the fix is the same one");
  }

  // A host xi cannot interrogate reads as the host that would refuse,
  // because that is both nix's documented default and the loud
  // direction.
  #[test]
  fn an_unreachable_nix_reads_as_the_host_that_would_refuse() {
    assert_eq!(
      SigningEnvironment::read(&Deaf::default()),
      SigningEnvironment::DEFAULTS
    );
    assert_eq!(
      SigningEnvironment::read(&Host {
        require_sigs:     None,
        secret_key_files: None,
      }),
      SigningEnvironment::DEFAULTS,
      "an old nix that knows neither setting is not a host that signs"
    );
  }

  // One verb, two surfaces. The push log says this in its own sentence
  // (`unsigned_push_warning`, which carries its remedy inline because a
  // log line has nowhere else to put it); the report says it with a
  // `Remedy`. They have to name the same verb or they are two problems.
  #[test]
  fn the_push_log_and_the_doctor_send_the_operator_to_the_same_verb() {
    assert!(
      cache::unsigned_push_warning("r2").contains(KEY_VERB),
      "{}",
      cache::unsigned_push_warning("r2")
    );
  }

  // The field that blocks every push used to be checked by nothing: a
  // target with `push_url_file` and no `[credentials]` table left
  // `check_credentials` with its early return, so `xi cache doctor` was
  // silent about an unmounted push URL and still claimed health.
  #[test]
  fn an_unreadable_push_url_file_is_a_doctor_failure() {
    let target = CacheTarget {
      name: "secret-cache".to_owned(),
      push_url_file: Some("/does/not/exist/cache-url".to_owned()),
      ..CacheTarget::default()
    };

    let found = observe(&[target], &Host::stock());

    let row = found
      .iter()
      .find(|o| o.check == "cache-credentials")
      .expect("the push URL file is probed at all");
    assert_eq!(row.outcome, Outcome::Fail, "{row:#?}");
    assert!(
      row.detail.contains("push-url-file")
        && row.detail.contains("/does/not/exist/cache-url"),
      "SC-BC-010 wants the unreadable file named: {}",
      row.detail
    );
    assert!(
      HealthCheck::folded(found).has_failure(),
      "a failure is what makes `xi cache doctor` exit non-zero"
    );
  }

  // A remedy is only a remedy if the binary accepts it. `KEY_VERB` is a
  // string and the CLI is a separate parser, so nothing but a real parse
  // keeps the two honest - and for a while they were not: the verb body
  // existed, `KEY_VERB` named it, and `CacheCommand` had no `Key`
  // variant, so the doctor sent the operator to a command that exited 2.
  #[test]
  fn the_verb_the_doctor_sends_the_operator_to_parses() {
    use clap::Parser as _;

    let parsed =
      crate::interface::Main::try_parse_from(KEY_VERB.split_whitespace())
        .expect("the doctor's remedy has to be a command xi accepts");

    assert!(
      matches!(
        parsed.command,
        crate::interface::XiCommand::Cache(crate::cache::args::CacheProxy {
          command: super::args::CacheCommand::Key(_),
        })
      ),
      "`{KEY_VERB}` has to reach the key verb, not merely parse: {:?}",
      parsed.command
    );
  }

  // No targets at all is still an answer, and it must not be reached
  // through a `nix config show`: there is nothing to ask about.
  #[test]
  fn an_empty_config_asks_the_host_nothing() {
    let host = Deaf::default();

    let found = observe(&[], &host);

    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].check, "cache-targets");
    assert_eq!(
      host.asked.get(),
      0,
      "there is no target to ask about, so there is no subprocess to spawn"
    );
  }
}
