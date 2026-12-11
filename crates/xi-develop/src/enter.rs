use std::os::unix::process::CommandExt;

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use subprocess::Exec;
use tracing::debug;
use xi_core::sink::{Sink, Stream};
use xi_view::Renderer;

use crate::{
  args::DevelopArgs,
  diff::PackageDiff,
  dirs,
  env_file,
  meta,
  shell::ShellType,
  ui,
};

/// Enter a development shell (blocking, sync mode).
///
/// Uses `nix print-dev-env --json` to extract the environment, then
/// spawns the user's shell as a subshell with the devshell env applied.
/// Uses the same `subshell.rs` init script generator as the async path,
/// ensuring consistent behavior between `xi develop` and the prompt hook.
///
/// # Errors
///
/// Returns an error if the build or shell entry fails.
///
/// `monitor` is the live region the devshell prebuild draws its
/// dependency graph on. It belongs to this arm and no other: the
/// subcommands of `xi develop` print a status line and never submit a
/// build, so `DevelopArgs::run` is where the distinction is made.
pub fn enter(
  args: &DevelopArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
  monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
) -> Result<()> {
  let t0 = std::time::Instant::now();
  let flake_ref = args.flake.as_deref().unwrap_or(".");
  let target = args.target.as_deref().unwrap_or("default");

  ensure_flake_locked(flake_ref, sink, renderer)?;
  debug!(elapsed_ms = t0.elapsed().as_millis(), "phase: lock check");

  // Warm fast path: if the eval inputs (flake.lock/flake.nix, per the
  // configured eval-cache mode) are unchanged since the last successful
  // eval, reuse the cached print-dev-env output  -  zero nix invocations,
  // no build tree, no package diff. Staleness is self-healing: the
  // subshell's prompt hook ensures the daemon, which re-evals on real
  // changes and re-sources the running shell via the generation counter.
  let dev_env = if let Some(cached) = load_cached_env(flake_ref, target) {
    debug!(
      elapsed_ms = t0.elapsed().as_millis(),
      "phase: warm entry (input hash match, cached env reused)"
    );
    cached
  } else {
    // The monitor goes to the COLD path only. A warm entry runs no nix
    // at all, so there is no parsed stream to draw and a region opened
    // here would close again having drawn nothing.
    let cold = cold_eval(flake_ref, target, sink, renderer, monitor);
    if cold.is_err() {
      xi_core::suggest::print_suggestions_on_failure(
        flake_ref,
        target,
        Some("devShells"),
        sink,
      );
    }
    let dev_env = cold?;
    debug!(
      elapsed_ms = t0.elapsed().as_millis(),
      "phase: cold build+eval done"
    );
    dev_env
  };

  // Determine user shell
  let shell_type = detect_shell(args.shell.as_deref())?;

  // If --command was passed, run it with env vars and exit
  if let Some(ref shell_cmd) = args.command {
    return run_command_in_env(&dev_env, shell_cmd, flake_ref);
  }

  // Apply nix env vars to the current process, then exec user's shell.
  // The shell inherits all env vars including the prepended PATH.
  ui::success(sink, renderer, "entering devshell");
  exec_with_env(&dev_env, shell_type, flake_ref)?;

  Ok(())
}

/// The configured eval-cache mode, shared with the daemon so the input
/// hashes the two sides write/compare stay in the same scheme.
fn eval_cache_mode() -> crate::daemon::server::EvalCacheMode {
  let (_, _, mode) = crate::daemon::lifecycle::read_develop_config();
  crate::daemon::server::EvalCacheMode::parse(&mode)
}

/// On-disk cache of the raw `nix print-dev-env --json` output.
fn devenv_cache_path(
  state_dir: &std::path::Path,
  target: &str,
) -> std::path::PathBuf {
  state_dir.join(format!("devenv-{target}.json"))
}

/// Try the warm path: inputs unchanged since the last successful eval
/// for this target → parse the cached print-dev-env JSON directly.
fn load_cached_env(flake_ref: &str, target: &str) -> Option<env_file::DevEnv> {
  let canonical = std::fs::canonicalize(flake_ref).ok()?;
  let fid = dirs::flake_id(&canonical);
  let state_dir = dirs::state_dir(&fid);

  let current_hash =
    crate::daemon::server::compute_input_hash(&canonical, eval_cache_mode())?;

  let meta = meta::load(&state_dir).ok()?;
  if meta.input_hash.as_deref() != Some(current_hash.as_str())
    || meta.target != target
  {
    return None;
  }

  let raw = std::fs::read(devenv_cache_path(&state_dir, target)).ok()?;
  env_file::DevEnv::from_nix_json(&raw).ok()
}

/// Cold path: realize + eval the devshell.
///
/// The build streams nix's own output through the sink (task 10.1
/// removed the pipe into nom, and the flag that suppressed it went with
/// the integration), then `nix print-dev-env` extracts the data we
/// actually need.
fn cold_eval(
  flake_ref: &str,
  target: &str,
  sink: &Sink,
  renderer: &dyn Renderer,
  monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
) -> Result<env_file::DevEnv> {
  let installable = format_installable(flake_ref, target);

  ui::loading(
    sink,
    renderer,
    format!("building devshell \"{installable}\""),
  );
  let build_cmd = NixCommand::new(CommandKind::Build)
    .print_build_logs(false)
    .arg(&installable);

  run_streaming(build_cmd.to_exec(), sink, monitor)?;

  // Eval and show diff, write env files
  let (dev_env, _state_dir) =
    eval_and_update(flake_ref, target, sink, renderer)?;
  Ok(dev_env)
}

/// Detect the shell type from --shell flag or $SHELL.
fn detect_shell(shell_arg: Option<&str>) -> Result<ShellType> {
  if let Some(s) = shell_arg {
    return ShellType::parse(s);
  }

  let shell_env = std::env::var("SHELL").unwrap_or_default();
  let shell_name = std::path::Path::new(&shell_env)
    .file_name()
    .and_then(|n| n.to_str())
    .unwrap_or("bash");

  ShellType::parse(shell_name)
}

/// Apply nix env vars and exec the user's shell.
/// Replaces the current process  -  does not return on success.
fn exec_with_env(
  dev_env: &env_file::DevEnv,
  shell: ShellType,
  flake_ref: &str,
) -> Result<()> {
  // Prepend nix paths to PATH
  if !dev_env.nix_paths.is_empty() {
    let orig_path = std::env::var("PATH").unwrap_or_default();
    let nix_path = dev_env.nix_paths.join(":");
    // SAFETY: single-threaded at this point, about to exec
    unsafe { std::env::set_var("PATH", format!("{nix_path}:{orig_path}")) };
  }

  // Set env vars
  for (key, value) in &dev_env.env_vars {
    unsafe { std::env::set_var(key, value) };
  }
  unsafe {
    std::env::set_var("IN_NIX_SHELL", "impure");
    std::env::set_var("__XI_IN_DEVSHELL", "1");
    // Let the subshell prompt hook know which flake owns this session,
    // so its nesting / cd-out logic and `xi develop status`'s session
    // line behave the same as an async-activated devshell.
    if let Ok(root) = std::fs::canonicalize(flake_ref) {
      std::env::set_var("__XI_FLAKE_ROOT", root.as_os_str());
    }
  }

  // Run shellHook if present (in a subshell so it doesn't affect exec)
  if let Some(ref hook) = dev_env.shell_hook
    && !hook.trim().is_empty()
  {
    let _ = std::process::Command::new("sh")
      .arg("-c")
      .arg(hook)
      .status();
  }

  // Exec the user's shell
  let shell_name = shell.name();
  let mut cmd = std::process::Command::new(shell_name);
  debug!(?cmd, "exec {shell_name}");
  let err = cmd.exec();
  bail!("exec {shell_name} failed: {err}");
}

/// Run a command with nix env vars applied (for --command mode).
fn run_command_in_env(
  dev_env: &env_file::DevEnv,
  shell_cmd: &str,
  flake_ref: &str,
) -> Result<()> {
  let mut path_parts = dev_env.nix_paths.clone();
  if let Ok(existing) = std::env::var("PATH") {
    path_parts.push(existing);
  }
  let new_path = path_parts.join(":");

  let mut cmd = std::process::Command::new("sh");
  cmd
    .arg("-c")
    .arg(shell_cmd)
    .current_dir(flake_ref)
    .env("PATH", &new_path)
    .env("IN_NIX_SHELL", "impure");

  for (key, value) in &dev_env.env_vars {
    cmd.env(key, value);
  }

  let status = cmd.status()?;
  if !status.success() {
    bail!("command exited with status {}", status.code().unwrap_or(-1));
  }
  Ok(())
}

fn eval_and_update(
  flake_ref: &str,
  target: &str,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<(env_file::DevEnv, std::path::PathBuf)> {
  let eval_start = std::time::Instant::now();

  let Ok(fid) = dirs::flake_id_from_ref(flake_ref) else {
    let (dev_env, _) = eval_devshell(flake_ref, target, None)?;
    return Ok((dev_env, std::env::temp_dir()));
  };
  let state_dir = dirs::state_dir(&fid);
  std::fs::create_dir_all(&state_dir)?;
  let profile_path = dirs::profile_path(&state_dir, target);

  // Hash inputs BEFORE the eval so edits racing with a long eval
  // invalidate the cache next time instead of being missed (same
  // semantics as the daemon's eval cache).
  let input_hash = std::fs::canonicalize(flake_ref).ok().and_then(|root| {
    crate::daemon::server::compute_input_hash(&root, eval_cache_mode())
  });

  let old_meta = meta::load(&state_dir).ok();
  let old_packages = old_meta
    .as_ref()
    .map(|m| m.packages.clone())
    .unwrap_or_default();

  let (new_env, raw_json) =
    eval_devshell(flake_ref, target, Some(&profile_path))?;

  let diff = PackageDiff::compute(&old_packages, &new_env.packages);
  if !diff.is_empty() {
    diff.show(sink, renderer);
  }

  meta::save(&state_dir, &meta::DevShellMeta {
    env_hash: new_env.env_hash.clone(),
    target: target.to_string(),
    flake_root: flake_ref.to_string(),
    store_path: None,
    packages: new_env.packages.clone(),
    timestamp: meta::now_secs(),
    eval_duration_ms: {
      #[allow(clippy::cast_possible_truncation)]
      {
        eval_start.elapsed().as_millis() as u64
      }
    },
    lock_hash: None,
    input_hash,
  })?;

  for shell in [ShellType::Bash, ShellType::Zsh, ShellType::Fish] {
    env_file::write_env_file(&state_dir, &new_env, shell, target)?;
  }

  // Cache the raw print-dev-env output for the warm fast path.
  let _ = std::fs::write(devenv_cache_path(&state_dir, target), &raw_json);

  Ok((new_env, state_dir))
}

fn eval_devshell(
  flake_ref: &str,
  target: &str,
  profile_path: Option<&std::path::Path>,
) -> Result<(env_file::DevEnv, Vec<u8>)> {
  use std::time::Duration;

  let installable = format_installable(flake_ref, target);

  let mut nix_cmd = NixCommand::new(CommandKind::PrintDevEnv)
    .arg(&installable)
    .arg("--json")
    .args(["--option", "connect-timeout", "5"])
    .args(["--option", "download-attempts", "2"])
    .with_timeout(Duration::from_mins(2));

  if let Some(profile) = profile_path {
    nix_cmd = nix_cmd
      .arg("--profile")
      .arg(profile.display().to_string().as_str());
  }

  debug!(argv = ?nix_cmd.argv(), "running nix print-dev-env (sync)");

  let mut std_cmd = nix_cmd.to_std_command();
  std_cmd
    .current_dir(flake_ref)
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());

  let output = std_cmd.output()?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    bail!("nix print-dev-env failed:\n{stderr}");
  }

  let dev_env = env_file::DevEnv::from_nix_json(&output.stdout)?;
  Ok((dev_env, output.stdout))
}

fn format_installable(flake_ref: &str, target: &str) -> String {
  let system = current_nix_system();
  format!("{flake_ref}#devShells.{system}.{target}")
}

fn current_nix_system() -> String {
  let arch = std::env::consts::ARCH;
  let os = match std::env::consts::OS {
    "macos" => "darwin",
    other => other,
  };
  format!("{arch}-{os}")
}

fn ensure_flake_locked(
  flake_ref: &str,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let dir = std::path::Path::new(flake_ref);
  let lock_path = dir.join("flake.lock");
  let flake_path = dir.join("flake.nix");

  if !flake_path.exists() || lock_path.exists() {
    return Ok(());
  }

  ui::loading(
    sink,
    renderer,
    format!(
      "flake.lock not found in {}, running nix flake lock",
      dir.display()
    ),
  );

  let cmd = NixCommand::new(CommandKind::Flake)
    .arg("lock")
    .arg(dir.to_string_lossy().as_ref());

  // This call site HAS a sink - `ui::loading` above uses it - so it hands
  // over the two writers the new signature asks for rather than inheriting
  // the terminal. That is the whole point of `run_with_logs` taking them:
  // the bytes now go wherever this process's sink goes, which a test can
  // capture.
  let mut out = sink.writer(Stream::Out);
  let mut err = sink.writer(Stream::Err);
  let status = cmd
    .run_with_logs(&mut out, &mut err)
    .map_err(|e| color_eyre::eyre::eyre!("nix flake lock failed: {e}"))?;

  if !status.success() {
    bail!("nix flake lock exited with status {status}");
  }

  Ok(())
}

/// Run a build command, reading nix's own output.
///
/// Was `run_with_nom`, which piped into nix-output-monitor. Task 10.1
/// removed that: nom owns the stream exclusively, so xi rendering
/// beside it printed the build twice. Bead xi-w0ie then replaced the
/// forwarding that was left behind - this crate's private copy of the
/// same four lines every other site carried - with `xi-core`'s one
/// reader, so the devshell prebuild is parsed like any other build.
///
/// `decision-nom.md` considered keeping nom for exactly this one build,
/// "the one build with no xi live region open around it", and rejected
/// it on consistency: it is the same stream and the same undocumented
/// glyph vocabulary. The same argument applied to the reading half, so
/// this site was not special there either - and bead xi-c9ch retired the
/// premise outright: a region does open around this build now, whenever
/// the composition root supplies one, so the exception the quote named no
/// longer exists.
///
/// `monitor` is `None` on a pipe, a file or a CI log, and that path is
/// byte-for-byte what this site did before.
fn run_streaming(
  base_command: Exec,
  sink: &Sink,
  monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
) -> Result<()> {
  xi_core::nixlog::run_live(base_command, sink, monitor)?;
  Ok(())
}
