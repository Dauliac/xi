//! A decrypted `push_url_file` value must not reach xi's own output or the
//! retry queue on disk (bead xi-n2ew).
//!
//! The contract is `CacheTarget::push_url_file`'s own doc comment in
//! `crates/xi-core/src/args.rs`: the decrypted value is for a scoped child
//! process only, never "a socket message or a spawned shell command line".
//! What xi prints and what xi persists are the same kind of carrier, and
//! they are the three exposures this file pins:
//!
//! 1. the `info!` line that announces the push,
//! 2. the `warn!` that replays the child's stderr on failure  -  the same
//!    secret a second time in one run,
//! 3. `queue.json`'s `last_error`, which outlives the run.
//!
//! The fourth exposure, the `nix copy --to <url>` child's own argv, is NOT
//! covered here: `nix copy` has no non-argv way to name a destination store,
//! so the shim below still sees the secret in `$*`. That is a measurement,
//! not a passing test.
//!
//! The last two tests pin the other direction, because redaction that eats
//! the diagnosis is a defect of its own: an operator who configured no
//! secret must still be able to read the child, and one who did must still
//! not see the destination. A pass that only ever hides more cannot tell
//! those apart.
#![expect(clippy::expect_used, clippy::panic, reason = "Fine in tests")]

use std::{
  io,
  os::unix::fs::PermissionsExt as _,
  path::{Path, PathBuf},
  sync::{Arc, Mutex},
};

use serial_test::serial;
use xi_core::args::{CacheArgs, CacheTarget};

/// A push URL carrying a credential in a query parameter, which is where
/// `nix copy`'s S3 store actually takes one.
const SECRET_URL: &str = "s3://my-cache?endpoint=https://minio.example&\
                          secret-key=SUPERSECRET123&region=auto";
/// The substring whose appearance anywhere is the leak.
const SECRET: &str = "SUPERSECRET123";
/// A push URL whose secret is the HOST itself. That is the case
/// `CacheTarget::push_url_file`'s own doc comment names when it says a push
/// URL is worth encrypting because it "can embed an account id, a bucket
/// naming scheme" (crates/xi-core/src/args.rs:100-101), so a redaction that
/// keeps the host keeps the secret.
const SECRET_HOST_URL: &str = "s3://acme-7741-SUPERSECRET123-nix";

/// The fixture itself, because every other assertion in this file is an
/// *absence*: a `SECRET_URL` that stopped carrying `SECRET`  -  a typo, a
/// line continuation that swallowed the wrong characters  -  would make all
/// four of them pass for the wrong reason.
#[test]
fn the_fixture_url_really_carries_the_secret() {
  assert!(SECRET_URL.contains(SECRET), "{SECRET_URL}");
}

/// A fake `nix` that echoes its own argv to stderr and exits with
/// `XI_SHIM_EXIT`, so one test can drive the success branch and another the
/// failure branch of the same push.
///
/// Two lines, because a destination reaches a child's stderr in two
/// shapes. The first is the argv, where the destination is URL-shaped. The
/// second is how `nix` and the AWS SDK under it actually name a destination
/// they could not reach: the `--to` argument with its scheme stripped off,
/// which no pass over URL-shaped tokens can see.
///
/// The path is stable across tests in this binary because
/// `nix_command::find_real_nix_binary` caches its answer in a `OnceLock` for
/// the lifetime of the process: a per-test tempdir would be read once and
/// then ignored.
fn nix_shim() -> PathBuf {
  let dir = std::env::temp_dir().join("xi-n2ew-nix-shim");
  std::fs::create_dir_all(&dir).expect("create shim dir");
  let path = dir.join("nix");
  std::fs::write(
    &path,
    "#!/bin/sh\necho \"nix $*\" >&2\necho \"error: bucket '${3#*://}' is not \
     accessible\" >&2\nexit \"$XI_SHIM_EXIT\"\n",
  )
  .expect("write shim");
  std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
    .expect("chmod shim");
  path
}

/// A `tracing` writer that appends every formatted event into a shared
/// buffer  -  identical to `bdd_deploy_retry.rs::CaptureWriter`.
#[derive(Clone, Default)]
struct CaptureWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for CaptureWriter {
  fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
    self.0.lock().expect("capture lock").extend_from_slice(buf);
    Ok(buf.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

impl CaptureWriter {
  fn contents(&self) -> String {
    String::from_utf8_lossy(&self.0.lock().expect("capture lock")).into_owned()
  }
}

fn capture_logs() -> (CaptureWriter, tracing::subscriber::DefaultGuard) {
  let writer = CaptureWriter::default();
  let make_writer = {
    let writer = writer.clone();
    move || writer.clone()
  };
  let subscriber = tracing_subscriber::fmt()
    .with_max_level(tracing::Level::DEBUG)
    .with_writer(make_writer)
    .with_ansi(false)
    .finish();
  let guard = tracing::subscriber::set_default(subscriber);
  (writer, guard)
}

/// A target whose push URL lives in a file, as sops-nix / agenix mount it.
fn target_with_url_file(dir: &Path, url: &str) -> CacheTarget {
  let url_file = dir.join("cache-url");
  std::fs::write(&url_file, format!("{url}\n")).expect("write url file");
  CacheTarget {
    name: "secret-cache".to_owned(),
    push_url_file: Some(url_file.display().to_string()),
    ..CacheTarget::default()
  }
}

/// Point xi at the shim and give it a private state dir, then run `f`.
///
/// `#[serial]` is what makes the process-wide env writes safe.
fn with_shim<R>(state_home: &Path, exit: &str, f: impl FnOnce() -> R) -> R {
  let shim = nix_shim();
  // SAFETY: serialized via #[serial]  -  no other thread observes the
  // environment while this closure runs.
  unsafe {
    std::env::set_var("XI_NIX_BIN", &shim);
    std::env::set_var("XI_SHIM_EXIT", exit);
    std::env::set_var("XDG_STATE_HOME", state_home);
    // `CacheArgs::resolve_targets` reads this one, and an inherited value
    // would replace the fixture target with a CLI-shaped one.
    std::env::remove_var("XI_CACHE_URL");
  }
  f()
}

#[test]
#[serial]
fn the_push_announcement_does_not_name_the_decrypted_url() {
  let dir = tempfile::tempdir().expect("tempdir");
  let target = target_with_url_file(dir.path(), SECRET_URL);
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let logs = with_shim(dir.path(), "0", || {
    let (logs, _guard) = capture_logs();
    xi_core::cache::push_single_target(&target, &out_path)
      .expect("the shim exits 0, so the push succeeds");
    logs.contents()
  });

  assert!(
    logs.contains("secret-cache") && logs.contains(" to "),
    "the announcement must still happen, got: {logs}"
  );
  assert!(
    !logs.contains(SECRET),
    "the decrypted push URL reached xi's own output: {logs}"
  );
}

#[test]
#[serial]
fn the_replayed_child_stderr_does_not_name_the_decrypted_url() {
  let dir = tempfile::tempdir().expect("tempdir");
  let target = target_with_url_file(dir.path(), SECRET_URL);
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let (logs, error) = with_shim(dir.path(), "1", || {
    let (logs, _guard) = capture_logs();
    let error = xi_core::cache::push_single_target(&target, &out_path)
      .expect_err("the shim exits 1, so the push fails");
    (logs.contents(), format!("{error}"))
  });

  assert!(
    logs.contains("nix copy exited with status"),
    "the failure must still be reported, got: {logs}"
  );
  assert!(
    !logs.contains(SECRET),
    "the child's stderr replayed the decrypted push URL: {logs}"
  );
  assert!(
    !error.contains(SECRET),
    "the error carries the decrypted push URL to every caller: {error}"
  );
}

#[test]
#[serial]
fn an_unparseable_push_url_is_redacted_whole() {
  let dir = tempfile::tempdir().expect("tempdir");
  // Not a URL at all: an undecrypted blob, a stray armour header, a file xi
  // cannot parse. Redaction must fail closed rather than pass the value
  // through because it found no scheme worth keeping.
  let target = target_with_url_file(dir.path(), "not-a-url-SUPERSECRET123");
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let (logs, error) = with_shim(dir.path(), "1", || {
    let (logs, _guard) = capture_logs();
    let error = xi_core::cache::push_single_target(&target, &out_path)
      .expect_err("the shim exits 1, so the push fails");
    (logs.contents(), format!("{error}"))
  });

  assert!(
    !logs.contains(SECRET),
    "an unparseable push URL passed through to the log: {logs}"
  );
  assert!(
    !error.contains(SECRET),
    "an unparseable push URL passed through to the error: {error}"
  );
}

#[test]
#[serial]
fn the_retry_queue_does_not_persist_the_decrypted_url() {
  let dir = tempfile::tempdir().expect("tempdir");
  let state_home = dir.path().join("state");
  let target = target_with_url_file(dir.path(), SECRET_URL);
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let args = CacheArgs {
    config_targets: vec![target],
    ..CacheArgs::default()
  };

  with_shim(&state_home, "1", || {
    let (_logs, _guard) = capture_logs();
    let result = xi_core::cache::push_to_cache(&args, &out_path);
    assert!(
      result.outcomes.iter().any(|o| o.error.is_some()),
      "the shim exits 1, so the push must have failed"
    );
  });

  let queue = state_home.join("xi/cache/queue.json");
  let persisted = std::fs::read_to_string(&queue)
    .unwrap_or_else(|e| panic!("read {}: {e}", queue.display()));
  assert!(
    persisted.contains("secret-cache"),
    "the failed push must be queued for retry, got: {persisted}"
  );
  assert!(
    !persisted.contains(SECRET),
    "{} persisted the decrypted push URL: {persisted}",
    queue.display()
  );
}

/// The host is not a safe thing to keep. Measured on a SUCCESSFUL push at
/// default verbosity, which is the path an operator never asked to see.
#[test]
#[serial]
fn the_push_announcement_does_not_name_the_host_either() {
  let dir = tempfile::tempdir().expect("tempdir");
  let target = target_with_url_file(dir.path(), SECRET_HOST_URL);
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let logs = with_shim(dir.path(), "0", || {
    let (logs, _guard) = capture_logs();
    xi_core::cache::push_single_target(&target, &out_path)
      .expect("the shim exits 0, so the push succeeds");
    logs.contents()
  });

  assert!(
    // Properties, not punctuation. This asserted the exact sentence
    // `[cache] pushing 'secret-cache' to s3://`, which is this
    // branch's wording; `main` had meanwhile added the closure size to
    // the same line ("8 paths (47.8 MiB)"), which is what explains why
    // a push then takes minutes. Both are kept by asserting what the
    // requirement actually says - the target is named and the scheme
    // is said - rather than the prose around it. The security half of
    // this scenario, `!logs.contains(SECRET)` below, is untouched.
    logs.contains("secret-cache") && logs.contains("to s3://"),
    "the target and the scheme must still be said, got: {logs}"
  );
  assert!(
    !logs.contains(SECRET),
    "a successful push named the bucket at default verbosity: {logs}"
  );
}

/// A notification file too old to be JSON is replayed verbatim as prose, at
/// default verbosity, in the same loop whose sibling branch was already
/// redacted. The text is a child's stderr, so it carries whatever the child
/// echoed.
#[test]
#[serial]
fn a_legacy_notification_does_not_replay_the_url_it_carries() {
  let dir = tempfile::tempdir().expect("tempdir");
  let state_home = dir.path().join("state");
  let notif_dir = state_home.join("xi/cache");
  std::fs::create_dir_all(&notif_dir).expect("create notification dir");
  std::fs::write(
    notif_dir.join("notification-secret-cache"),
    format!("error: unable to upload to '{SECRET_URL}'\n"),
  )
  .expect("write legacy notification");

  let drained = with_shim(&state_home, "0", || {
    xi_core::cache::drain_notification()
      .expect("one notification file was there to drain")
  });

  assert!(
    drained.contains("unable to upload"),
    "the legacy text must still be reported, got: {drained}"
  );
  assert!(
    !drained.contains(SECRET),
    "a legacy notification replayed the decrypted push URL: {drained}"
  );
}

/// What this fix must not cost the operator who configured no secret at
/// all. A plaintext `push_url` is a `config.toml` line the operator wrote
/// themselves, world-readable in `/nix/store` already, so matching its
/// components in the child's prose protects nothing  -  and it costs the
/// diagnosis, because the components of a real one are words like `var`,
/// `lib` and `nix`. Measured on `file:///var/lib/nix/cache`: the child's
/// own first word was replaced along with them.
#[test]
#[serial]
fn a_plaintext_push_url_leaves_the_child_diagnosis_alone() {
  let dir = tempfile::tempdir().expect("tempdir");
  let target = CacheTarget {
    name: "local-cache".to_owned(),
    push_url: Some("file:///var/lib/nix/cache".to_owned()),
    ..CacheTarget::default()
  };
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let (logs, error) = with_shim(dir.path(), "1", || {
    let (logs, _guard) = capture_logs();
    let error = xi_core::cache::push_single_target(&target, &out_path)
      .expect_err("the shim exits 1, so the push fails");
    (logs.contents(), format!("{error}"))
  });

  assert!(
    error.contains("nix copy --to"),
    "the child's own words were scrubbed out of the diagnosis: {error}"
  );
  assert!(
    logs.contains("nix copy --to"),
    "the child's own words were scrubbed out of the log: {logs}"
  );
  // The whole destination, not just its short components. This is the
  // assertion the minimum fragment length cannot rescue, and so the one
  // that holds the gate in place: a `file://` push that failed on
  // permissions is unfixable without being told which directory.
  assert!(
    error.contains("/var/lib/nix/cache"),
    "the operator was not told which destination failed: {error}"
  );
}

/// And what it must still do for the target this file exists for. The
/// shim's second line is the scheme-less shape, which only the component
/// pass can see, so this is the test that fails if the gate above is
/// pointed the wrong way and closes the pass for a secret too.
#[test]
#[serial]
fn a_push_url_file_target_still_loses_its_components() {
  let dir = tempfile::tempdir().expect("tempdir");
  let target = target_with_url_file(dir.path(), SECRET_HOST_URL);
  let out_path = dir.path().join("result");
  std::fs::write(&out_path, "store path\n").expect("write out path");

  let (logs, error) = with_shim(dir.path(), "1", || {
    let (logs, _guard) = capture_logs();
    let error = xi_core::cache::push_single_target(&target, &out_path)
      .expect_err("the shim exits 1, so the push fails");
    (logs.contents(), format!("{error}"))
  });

  assert!(
    logs.contains("is not accessible"),
    "the child's scheme-less diagnosis must still be reported: {logs}"
  );
  assert!(
    !logs.contains(SECRET),
    "a scheme-less echo of the destination reached the log: {logs}"
  );
  assert!(
    !error.contains(SECRET),
    "a scheme-less echo of the destination reached every caller: {error}"
  );
}
