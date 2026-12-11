pub mod args;
pub mod ci;
pub mod doctor;
pub mod doctor_view;
pub mod flake_lib;
pub mod flake_lib_view;
pub(crate) mod locate;
pub mod pipeline_view;
pub(crate) mod project_config;
pub mod show;
pub mod show_view;
pub mod submit;
pub(crate) mod test;

use std::path::{Path, PathBuf};

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
/// Strict `.xi.toml [sources]` loader, used by the `xi sources`
/// commands. The rest of `project_config` stays crate-private.
pub use project_config::load_sources_config;

/// The `[build] override_input` entries from this project's `.xi.toml` and
/// `.xi.local.toml`, each tagged with the file it was written in so a
/// relative value resolves against that file's own directory.
///
/// Exposed narrowly so the top-level config cascade can read project
/// overrides without `project_config` becoming public.
#[must_use]
pub fn project_override_input(
  flake_dir: Option<&Path>,
) -> Vec<xi_core::override_input::Entry> {
  project_config::load_project_config(flake_dir)
    .build
    .override_input
}
use tracing::{debug, info, warn};
use walkdir::WalkDir;
use xi_core::{
  flake_output::FlakeOutput,
  installable::Installable,
  sink::{Sink, Stream},
};
use xi_view::Renderer;

use crate::args::{
  BuildArgs,
  CheckArgs,
  FmtArgs,
  FmtBackend,
  InitArgs,
  RunArgs,
  ShowArgs,
  UpdateArgs,
};

/// Tell an operator their `--backend` or `XI_CI_BACKEND` did nothing.
///
/// Through the [`Sink`] rather than `warn!`: this is addressed to the
/// person who typed the flag, and a `tracing` line is off unless they
/// already knew to turn it on. The whole point of task 2.9 is that the
/// removal is noticed before the release that makes it an error.
pub(crate) fn warn_removed_backend(value: Option<&str>, sink: &Sink) {
  if let Some(value) = value {
    sink.line(Stream::Err, crate::args::removed_backend_warning(value));
  }
}

// ---------------------------------------------------------------------------
// Suggestion helpers
// ---------------------------------------------------------------------------

/// Extract the flake reference string from an installable, for suggestion
/// purposes. Returns `.` for unspecified or bare-name installables.
fn suggestion_flake_ref(
  installable: &xi_core::installable::InstallableArgs,
) -> String {
  match installable {
    xi_core::installable::InstallableArgs::Unspecified => ".".to_string(),
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        xi_core::installable::Installable::Flake { reference, .. } => {
          if is_flake_ref(reference) {
            reference.clone()
          } else {
            ".".to_string()
          }
        },
        _ => String::new(),
      }
    },
  }
}

/// Extract the leaf attribute the user was targeting from an installable.
fn suggestion_attr(
  installable: &xi_core::installable::InstallableArgs,
) -> Option<String> {
  match installable {
    xi_core::installable::InstallableArgs::Unspecified => None,
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        xi_core::installable::Installable::Flake {
          reference,
          attribute,
        } => {
          if attribute.is_empty() && !is_flake_ref(reference) {
            // Bare name treated as attribute
            Some(reference.clone())
          } else {
            attribute.last().cloned()
          }
        },
        _ => None,
      }
    },
  }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Return the current nix system string (e.g. `x86_64-linux`,
/// `aarch64-darwin`).
pub(crate) fn current_nix_system() -> String {
  xi_core::flake_output::current_nix_system()
}

/// Resolve installable args to a nix argument list.
///
/// Bare names like `xi` (no `/`, `.`, `:`) are treated as attributes of the
/// current flake (`.#xi`) rather than flake registry lookups. This matches
/// the xi philosophy of defaulting to the local flake.
fn installable_to_args(
  installable: &xi_core::installable::InstallableArgs,
) -> Vec<String> {
  match installable {
    xi_core::installable::InstallableArgs::Unspecified => vec![],
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        // Bare flake ref with no attribute that doesn't look like a path/URL
        // → treat as attribute of the current flake
        Installable::Flake {
          reference,
          attribute,
        } if attribute.is_empty() && !is_flake_ref(reference) => {
          let resolved = Installable::Flake {
            reference: ".".to_string(),
            attribute: vec![reference.clone()],
          };
          resolved.to_args()
        },
        _ => inst.to_args(),
      }
    },
  }
}

/// Execute a nix build command, reading the stream it starts, drawing
/// through the composition root's live region when it supplied one.
///
/// This is the shared build flow used by `build`, `check`, and `ci`.
///
/// Bead xi-w0ie: the body was `run_exec_streaming`, this crate's own copy
/// of "merge stderr into stdout and forward the bytes". It now goes through
/// `xi-core`'s one reader, so the three crates that used to carry a private
/// pipe each carry nothing.
///
/// `None` opens no region and the lines append through the sink. The
/// parameter is an `Option` rather than two call paths because the region
/// is a property of the *process*, decided once at the root, and a build
/// does not get to choose whether it is being watched.
///
/// Bead xi-amyk deleted the three-argument `execute_build` that stood
/// here, whose entire body was this call with a hardcoded `None`. Its four
/// callers had never typed that `None`, so four real nix builds were mute
/// by inheritance rather than by decision, and a fifth could have joined
/// them without anybody writing a word. There is no spelling of this left
/// that omits the monitor: declining to draw now costs a `None` and the
/// line of reason beside it.
pub(crate) fn execute_build_live(
  cmd: &NixCommand,
  dry: bool,
  sink: &Sink,
  monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
) -> Result<()> {
  let _ = dry;
  xi_core::nixlog::run_live(cmd.to_exec(), sink, monitor)?;
  Ok(())
}

// `execute_build_filtered` stood here. It was the aggregate build's one
// caller of `run_filtered`, and its own doc comment recorded the
// limitation that made it necessary: "`run_live` takes no predicate, so
// a monitor and a filter cannot be had at once today. The aggregate path
// has no monitor, so nothing is lost here; when it gains one, the filter
// has to travel into `xi-core`'s `run_live` with it".
//
// Task 2.5 is when it gained one, so the filter travelled:
// `xi_core::nixlog::run_live_filtered` now takes both, and `Spawn` calls
// it directly. This wrapper had nothing left to add.

/// Run a nix command interactively, inheriting stdio.
///
/// Used by `run`, `develop`, `fmt`, and other interactive commands.
/// Always inherits stdio so the child process sees the real TTY and
/// preserves colors/progress output from `nix`.
fn run_interactive(cmd: &NixCommand) -> Result<()> {
  use std::process::Stdio;

  debug!(argv = ?cmd.argv());

  let status = cmd
    .to_std_command()
    .stdin(Stdio::inherit())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .status()
    .map_err(|e| color_eyre::eyre::eyre!("nix command failed: {e}"))?;

  if !status.success() {
    bail!("nix command exited with status {status}");
  }

  Ok(())
}

// ---------------------------------------------------------------------------
// build
// ---------------------------------------------------------------------------

impl BuildArgs {
  /// Run the build command.
  ///
  /// # Errors
  ///
  /// Returns an error if the build fails.
  pub fn run(self, sink: &Sink) -> Result<()> {
    self.run_live(sink, None)
  }

  /// [`BuildArgs::run`], with the composition root's live region.
  ///
  /// # Errors
  ///
  /// Returns an error if the build fails.
  pub fn run_live(
    self,
    sink: &Sink,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
  ) -> Result<()> {
    if self.all {
      return self.run_build_all(sink, monitor);
    }

    let local_dir = resolve_local_flake_dir_from_installable(&self.installable);

    ensure_flake_locked(local_dir)?;

    // Capture suggestion info before moving installable
    let suggest_ref = suggestion_flake_ref(&self.installable);
    let suggest_attr = suggestion_attr(&self.installable);

    let installable_args = installable_to_args(&self.installable);

    let target_display = installable_args.first().cloned().unwrap_or_default();
    if target_display.is_empty() {
      info!("Building flake output");
    } else {
      info!("Building flake output \"{target_display}\"");
    }
    let passthrough_args = self.passthrough.to_nix_args();

    let mut cmd = NixCommand::new(CommandKind::Build)
      .print_build_logs(false)
      .args(&installable_args)
      .args(&passthrough_args);

    if self.no_link {
      cmd = cmd.arg("--no-link");
    }

    if let Some(ref out_link) = self.out_link {
      cmd = cmd
        .arg("--out-link")
        .arg(out_link.to_string_lossy().as_ref());
    }

    cmd = cmd.args(&self.extra_args);

    if self.dry {
      cmd = cmd.arg("--dry-run");
    }

    let result = execute_build_live(&cmd, self.dry, sink, monitor);

    if result.is_err()
      && let Some(ref attr) = suggest_attr
    {
      xi_core::suggest::print_suggestions_on_failure(
        &suggest_ref,
        attr,
        None,
        sink,
      );
    }

    result?;

    // Push to cache after successful build (best-effort)
    if let Some(ref out_link) = self.out_link
      && xi_core::cache::is_push_configured(&self.cache)
    {
      let pushed = xi_core::cache::push_to_cache(&self.cache, out_link);
      // A target marked `required = true` must block the operation: that
      // is the documented contract of `push_to_cache` and what
      // `enforce_required` exists for. Nothing called it until now, so
      // `required` silently behaved like best-effort.
      xi_core::cache::enforce_required(&pushed)?;
    }

    Ok(())
  }

  /// Build all flake outputs using the selected backend.
  fn run_build_all(
    self,
    sink: &Sink,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
  ) -> Result<()> {
    let flake_ref = extract_flake_ref(&self.installable)?;

    if self.recursive {
      return self.run_build_all_recursive(&flake_ref, sink);
    }

    warn_removed_backend(self.backend.as_deref(), sink);

    info!("Building all outputs through the flake mirror");
    // Bound to a local: `Run` borrows it, so the temporary would be
    // dropped at the end of the constructing expression.
    let cache_root = xi_core::dirs::xdg_cache_dir();
    build_all_for_flake_ref(
      &flake_ref,
      &self.passthrough.to_nix_args(),
      &self.extra_args,
      self.dry,
      crate::submit::Run {
        sink,
        submit: &crate::submit::Spawn,
        cache_root: &cache_root,
        // Reborrowed rather than moved. `&mut` is invariant, so passing
        // the parameter straight in forces its lifetime to equal the
        // sink's, and the two arrive from different parameters.
        monitor,
      },
    )
  }

  /// Discover all subflakes recursively and build each with devour-flake.
  fn run_build_all_recursive(self, root_ref: &str, sink: &Sink) -> Result<()> {
    let local_dir = resolve_local_flake_dir(Some(root_ref));
    let Some(ref base_dir) = local_dir else {
      bail!(
        "--recursive requires a local flake reference, got remote ref: \
         {root_ref}"
      );
    };

    let subflake_dirs = discover_subflakes(base_dir)?;
    if subflake_dirs.is_empty() {
      bail!("No flake.nix files found under {}", base_dir.display());
    }

    info!(
      "Found {} flake(s) under {}",
      subflake_dirs.len(),
      base_dir.display()
    );

    let passthrough_args = self.passthrough.to_nix_args();
    let mut errors = Vec::new();

    for dir in &subflake_dirs {
      let flake_ref = if dir == Path::new(".") || dir == base_dir {
        root_ref.to_string()
      } else {
        let relative =
          dir.strip_prefix(base_dir).unwrap_or(dir).to_string_lossy();
        format!("path:{root_ref}?dir={relative}")
      };

      info!("Building subflake: {flake_ref}");

      if let Err(e) = build_all_for_flake_ref(
        &flake_ref,
        &passthrough_args,
        &self.extra_args,
        self.dry,
        crate::submit::Run {
          sink,
          submit: &crate::submit::Spawn,
          cache_root: &xi_core::dirs::xdg_cache_dir(),
          // No region here. `--recursive` builds N flakes in sequence
          // and a `&mut` monitor cannot be handed to every turn of the
          // loop. One region spanning N builds is a different shape than
          // the one the composition root opened, so it is left out
          // rather than faked with a second region per subflake.
          monitor: None,
        },
      ) {
        errors.push((flake_ref, e));
      }
    }

    if errors.is_empty() {
      info!("All {} subflake(s) built successfully", subflake_dirs.len());
      Ok(())
    } else {
      for (ref_name, err) in &errors {
        tracing::error!("Failed to build {ref_name}: {err}");
      }
      bail!(
        "{} of {} subflake(s) failed to build",
        errors.len(),
        subflake_dirs.len()
      );
    }
  }
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------

impl CheckArgs {
  /// Run the check command.
  ///
  /// - No target: `nix flake check .` (check everything)
  /// - Bare name like `xi`: `nix build .#checks.<system>.xi`
  /// - Path like `../other`: `nix flake check ../other`
  /// - `ref#attr`: `nix build ref#checks.<system>.attr`
  ///
  /// All four spellings draw through `monitor` when the composition root
  /// opened a live region, and all four reach it through `submit`: the
  /// verb has three submitting sites and threading only some of them
  /// would make the region depend on how the operator spelled the
  /// target. `None` is byte-for-byte the append-only output of before.
  ///
  /// # Errors
  ///
  /// Returns an error if the check fails.
  pub fn run(
    self,
    sink: &Sink,
    submit: &dyn crate::submit::Submit,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
  ) -> Result<()> {
    let passthrough_args = self.passthrough.to_nix_args();

    let Some(ref target) = self.target else {
      // No target → check everything in current dir
      ensure_flake_locked(Some(PathBuf::from(".")))?;
      info!("Checking flake");

      let cmd = NixCommand::new(CommandKind::Flake)
        .print_build_logs(false)
        .arg("check")
        .args(&passthrough_args)
        .args(&self.extra_args);

      return execute_flake_check(&cmd, sink, submit, monitor);
    };

    // Split on '#' to separate flake ref from attribute
    let (flake_ref, attr) = if let Some((r, a)) = target.split_once('#') {
      (r.to_string(), Some(a.to_string()))
    } else if is_flake_ref(target) {
      // Looks like a path/URL → treat as flake reference, no attribute
      (target.clone(), None)
    } else {
      // Bare name → treat as check attribute in current flake
      (".".to_string(), Some(target.clone()))
    };

    ensure_flake_locked(resolve_local_flake_dir(Some(&flake_ref)))?;

    if let Some(ref attr_name) = attr {
      // Build specific check: .#checks.<system>.<attr>
      let system = current_nix_system();
      let suggest_ref = flake_ref.clone();
      let check_installable = Installable::Flake {
        reference: flake_ref,
        attribute: vec![
          FlakeOutput::Checks.to_string(),
          system,
          attr_name.clone(),
        ],
      };

      let check_display = check_installable
        .to_args()
        .first()
        .cloned()
        .unwrap_or_default();
      info!("Checking \"{check_display}\"");

      let cmd = NixCommand::new(CommandKind::Build)
        .print_build_logs(false)
        .args(check_installable.to_args())
        .args(&passthrough_args)
        .args(&self.extra_args);

      // Through the port, not `execute_build`: this is the one spelling
      // of the verb that builds rather than checks, and leaving it on a
      // direct spawn would leave `xi check <name>` the only spelling no
      // fixture can watch - which is exactly the shape of defect the
      // other two sites just closed. No predicate, because the flake
      // being locked here is the author's own and the lock warning is
      // theirs to read; see `submit`'s module documentation.
      let result = submit.submit(&cmd, sink, monitor, &|_| false);
      if result.is_err() {
        xi_core::suggest::print_suggestions_on_failure(
          &suggest_ref,
          attr_name,
          Some(FlakeOutput::Checks.as_str()),
          sink,
        );
      }
      result
    } else {
      // Check entire flake
      info!("Checking flake");

      let cmd = NixCommand::new(CommandKind::Flake)
        .print_build_logs(false)
        .arg("check")
        .arg(&flake_ref)
        .args(&passthrough_args)
        .args(&self.extra_args);

      execute_flake_check(&cmd, sink, submit, monitor)
    }
  }
}

/// Returns true if the string looks like a flake reference (path or URL),
/// not a bare attribute name.
fn is_flake_ref(s: &str) -> bool {
  s.starts_with('.')
    || s.starts_with('/')
    || s.starts_with("path:")
    || s.starts_with("github:")
    || s.starts_with("git+")
    || s.starts_with("sourcehut:")
    || s.starts_with("gitlab:")
    || s.contains('/')
}

// ---------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------

impl RunArgs {
  /// Run the run command.
  ///
  /// Routing chain for a bare-name argument (e.g. `xi run hello`):
  /// 1. `.#apps.<system>.<name>` or `.#packages.<system>.<name>` — the local
  ///    flake, if present.
  /// 2. The flake's locked `nixpkgs` input — reproducible, still
  ///    project-scoped.
  /// 3. System registry `nixpkgs` — rolling, comma-style fallback.
  ///
  /// An explicit `--locate` skips straight to tier 3. Explicit flake refs
  /// (containing `#`, `/`, `:` or `.`) bypass the chain entirely and hit
  /// `nix run` directly, matching prior behavior.
  ///
  /// # Errors
  ///
  /// Returns an error if all tiers fail.
  pub fn run(self, sink: &Sink) -> Result<()> {
    // Explicit override: tier 3 only
    if self.locate {
      return self.run_locate_via(&locate::LocateSource::SystemNixpkgs, sink);
    }

    // Explicit flake ref / file / expr / store path: traditional `nix run`
    let Some(name) = extract_bare_name(&self.installable) else {
      return self.run_traditional(sink);
    };

    // Locate a flake root (if any) and make sure it's locked.
    let flake_dir_candidate =
      resolve_local_flake_dir_from_installable(&self.installable);
    ensure_flake_locked(flake_dir_candidate.clone())?;
    let flake_dir =
      flake_dir_candidate.filter(|d| d.join("flake.nix").exists());
    let system = current_nix_system();

    // ---------------------------------------------------------------------
    // Tier 1: local flake apps/packages
    // ---------------------------------------------------------------------
    if let Some(ref dir) = flake_dir
      && (attr_exists_in_flake(dir, "apps", &system, &name)
        || attr_exists_in_flake(dir, "packages", &system, &name))
    {
      debug!("[run] tier 1 hit: flake apps/packages");
      return self.run_traditional(sink);
    }

    // ---------------------------------------------------------------------
    // Tier 2: flake's locked nixpkgs input
    // ---------------------------------------------------------------------
    if let Some(ref dir) = flake_dir
      && let Some(flakeref) = flake_nixpkgs_flakeref(dir)
    {
      debug!("[run] tier 2: flake's nixpkgs input ({flakeref})");
      return self.run_locate_via(
        &locate::LocateSource::FlakeNixpkgs { flakeref },
        sink,
      );
    }

    // ---------------------------------------------------------------------
    // Tier 3: system nixpkgs
    // ---------------------------------------------------------------------
    debug!("[run] tier 3: system nixpkgs");
    self.run_locate_via(&locate::LocateSource::SystemNixpkgs, sink)
  }

  /// Delegate to `nix run` with the installable as-given. Used when the
  /// argument is an explicit flake ref, or when tier 1 has already
  /// confirmed the attribute exists in the local flake.
  fn run_traditional(self, sink: &Sink) -> Result<()> {
    let suggest_ref = suggestion_flake_ref(&self.installable);
    let suggest_attr = suggestion_attr(&self.installable);

    let installable_args = installable_to_args(&self.installable);
    let passthrough_args = self.passthrough.to_nix_args();

    let target_display = installable_args.first().cloned().unwrap_or_default();
    if target_display.is_empty() {
      info!("Running flake app");
    } else {
      info!("Running flake app \"{target_display}\"");
    }

    let mut cmd = NixCommand::new(CommandKind::Run)
      .args(&installable_args)
      .args(&passthrough_args);

    if !self.extra_args.is_empty() {
      cmd = cmd.arg("--").args(&self.extra_args);
    }

    let result = run_interactive(&cmd);
    if result.is_err()
      && let Some(ref attr) = suggest_attr
    {
      xi_core::suggest::print_suggestions_on_failure(
        &suggest_ref,
        attr,
        None,
        sink,
      );
    }
    result
  }

  /// Run via the locate machinery against a specific source (nixpkgs
  /// registry or a locked flake input).
  fn run_locate_via(
    self,
    source: &locate::LocateSource,
    sink: &Sink,
  ) -> Result<()> {
    let command = match &self.installable {
      xi_core::installable::InstallableArgs::Specified(inst) => {
        match inst {
          xi_core::installable::Installable::Flake {
            reference,
            attribute,
          } => {
            if attribute.is_empty() {
              reference.clone()
            } else {
              attribute
                .last()
                .cloned()
                .unwrap_or_else(|| reference.clone())
            }
          },
          _ => {
            bail!(
              "locate mode expects a bare command name, not a file/expr/store \
               path"
            );
          },
        }
      },
      xi_core::installable::InstallableArgs::Unspecified => {
        bail!("locate mode requires a command name: xi run <command>");
      },
    };

    let cache_level =
      locate::CacheLevel::from_u8(self.cache_level.unwrap_or(2));
    let passthrough_args = self.passthrough.to_nix_args();

    locate::locate_and_run(
      source,
      &command,
      &self.extra_args,
      &passthrough_args,
      cache_level,
      self.shell,
      self.install,
      sink,
    )
  }
}

// ---------------------------------------------------------------------------
// fmt
// ---------------------------------------------------------------------------

impl FmtArgs {
  /// Run the fmt command.
  ///
  /// Resolves the formatter backend from CLI flag, .xi.toml, or
  /// auto-detection, then dispatches accordingly.
  ///
  /// # Errors
  ///
  /// Returns an error if formatting fails.
  pub fn run(self, sink: &Sink) -> Result<()> {
    let local_dir = resolve_local_flake_dir(self.flake_ref.as_deref());
    ensure_flake_locked(local_dir.clone())?;

    let passthrough_args = self.passthrough.to_nix_args();
    let flake_ref_owned =
      self.flake_ref.clone().unwrap_or_else(|| ".".to_string());
    let flake_ref_str = flake_ref_owned.as_str();

    let project_config =
      project_config::load_project_config(local_dir.as_deref());

    let backend = resolve_fmt_backend(
      &self.backend,
      &project_config.fmt.backend,
      flake_ref_str,
    );

    if backend.is_flake() {
      self.run_with_flake_formatter(flake_ref_str, &passthrough_args, sink)
    } else {
      info!("Using {backend}");
      self.run_external_formatter(&backend.0, flake_ref_str)
    }
  }

  /// Run formatting via the flake's declared formatter.
  fn run_with_flake_formatter(
    self,
    flake_ref: &str,
    passthrough_args: &[String],
    sink: &Sink,
  ) -> Result<()> {
    // Phase 1: build the formatter with nom
    info!("Building formatter");

    let system = current_nix_system();

    let formatter_installable = Installable::Flake {
      reference: flake_ref.to_string(),
      attribute: vec![FlakeOutput::Formatter.to_string(), system],
    };

    let build_cmd = NixCommand::new(CommandKind::Build)
      .print_build_logs(false)
      .args(formatter_installable.to_args())
      .args(passthrough_args)
      .arg("--no-link");

    // `None`: bead xi-n8ci. `xi fmt` builds the flake's formatter
    // derivation here and `FmtArgs::run` has no monitor parameter to pass
    // on, so there is nothing to hand down yet.
    execute_build_live(&build_cmd, false, sink, None)?;

    // Phase 2: run fmt (instant, formatter is cached)
    info!("Formatting");

    let mut cmd = NixCommand::new(CommandKind::Fmt).args(passthrough_args);

    if let Some(ref flake_ref) = self.flake_ref {
      cmd = cmd.arg(flake_ref.as_str());
    }

    if !self.extra_args.is_empty() {
      cmd = cmd.arg("--").args(&self.extra_args);
    }

    run_interactive(&cmd)
  }

  /// Run an external formatter on discovered .nix files.
  fn run_external_formatter(
    self,
    command: &str,
    flake_ref: &str,
  ) -> Result<()> {
    let local_dir = resolve_local_flake_dir(Some(flake_ref));
    let dir = local_dir.as_deref().unwrap_or_else(|| Path::new("."));

    let nix_files = discover_nix_files(dir);

    if nix_files.is_empty() {
      info!("No .nix files found to format");
      return Ok(());
    }

    info!("Formatting {} .nix file(s) with {command}", nix_files.len());

    let mut cmd = std::process::Command::new(command);

    for arg in &self.extra_args {
      cmd.arg(arg);
    }

    for file in &nix_files {
      cmd.arg(file);
    }

    let status = cmd
      .stdin(std::process::Stdio::inherit())
      .stdout(std::process::Stdio::inherit())
      .stderr(std::process::Stdio::inherit())
      .status()
      .map_err(|e| {
        color_eyre::eyre::eyre!(
          "Failed to run {command} (is it installed?): {e}"
        )
      })?;

    if !status.success() {
      bail!("{command} exited with status {status}");
    }

    Ok(())
  }
}

/// Discover .nix files in a directory, skipping common build/cache dirs.
fn discover_nix_files(dir: &Path) -> Vec<PathBuf> {
  WalkDir::new(dir)
    .follow_links(false)
    .into_iter()
    .filter_entry(|e| {
      let name = e.file_name().to_string_lossy();
      !matches!(
        name.as_ref(),
        ".git" | ".direnv" | ".xi" | "node_modules" | "result" | ".devenv"
      )
    })
    .filter_map(std::result::Result::ok)
    .filter(|e| {
      e.file_type().is_file()
        && e.path().extension().is_some_and(|ext| ext == "nix")
    })
    .map(walkdir::DirEntry::into_path)
    .collect()
}

/// Check if the flake declares a formatter output for the current system.
fn has_flake_formatter(flake_ref: &str) -> bool {
  let system = current_nix_system();
  let output = NixCommand::new(CommandKind::Eval)
    .arg(format!("{flake_ref}#formatter.{system}"))
    .arg("--apply")
    .arg("_: true")
    .arg("--json")
    .output();

  match output {
    Ok(o) => o.status.success(),
    Err(_) => false,
  }
}

/// Resolve the effective fmt backend from CLI flag, config, and auto-detection.
///
/// Priority: CLI `--backend` > `.xi.toml` `[fmt] backend` > auto-detect.
fn resolve_fmt_backend(
  cli: &FmtBackend,
  config: &FmtBackend,
  flake_ref: &str,
) -> FmtBackend {
  if !cli.is_auto() {
    return cli.clone();
  }
  if !config.is_auto() {
    return config.clone();
  }
  // Auto-detect: flake formatter if present, else nixfmt
  if has_flake_formatter(flake_ref) {
    FmtBackend(FmtBackend::FLAKE.to_string())
  } else {
    FmtBackend("nixfmt".to_string())
  }
}

// ---------------------------------------------------------------------------
// show
// ---------------------------------------------------------------------------

impl ShowArgs {
  /// Run the show command.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails.
  pub fn run(self, sink: &Sink, renderer: &dyn Renderer) -> Result<()> {
    ensure_flake_locked(resolve_local_flake_dir(self.flake_ref.as_deref()))?;

    // Raw mode: pass through to nix flake show directly
    if self.raw {
      info!("Showing flake outputs (raw)");

      let mut cmd = NixCommand::new(CommandKind::Flake).arg("show");

      if self.json {
        cmd = cmd.arg("--json");
      }

      if self.show_trace {
        cmd = cmd.arg("--show-trace");
      }

      if let Some(ref flake_ref) = self.flake_ref {
        cmd = cmd.arg(flake_ref.as_str());
      }

      cmd = cmd.args(&self.extra_args);

      return run_interactive(&cmd);
    }

    // Compact mode: fetch JSON and render nicely
    if !self.json {
      info!("Showing flake outputs");
    }

    let mut cmd = NixCommand::new(CommandKind::Flake)
      .arg("show")
      .arg("--json");

    if self.show_trace {
      cmd = cmd.arg("--show-trace");
    }

    if let Some(ref flake_ref) = self.flake_ref {
      cmd = cmd.arg(flake_ref.as_str());
    }

    cmd = cmd.args(&self.extra_args);

    debug!(argv = ?cmd.argv());

    let output = cmd.output().map_err(|e| {
      color_eyre::eyre::eyre!("nix flake show --json failed: {e}")
    })?;

    if !output.status.success() {
      let stderr = String::from_utf8_lossy(&output.stderr);
      bail!("nix flake show failed:\n{stderr}");
    }

    if self.json {
      // `--json` is the answer the invocation was asked for, so it stays
      // on stdout and stays unmodified: no trailing newline is added,
      // exactly as the `print!` it replaces.
      sink.fragment(Stream::Out, String::from_utf8_lossy(&output.stdout));
      return Ok(());
    }

    let mut json: serde_json::Value = serde_json::from_slice(&output.stdout)
      .map_err(|e| {
        color_eyre::eyre::eyre!("Failed to parse flake show output: {e}")
      })?;

    // Discover children for leaf categories (type=unknown) using nix eval
    let leaf_cats = show::leaf_categories_to_discover(&json);
    if !leaf_cats.is_empty() {
      let flake_ref_str = self.flake_ref.as_deref().unwrap_or(".");
      let discovered = discover_leaf_categories(flake_ref_str, &leaf_cats);
      show::enrich_flake_json(&mut json, &discovered);
    }

    let flake_ref_str = self.flake_ref.as_deref().unwrap_or(".");
    show::render_flake_outputs(&json, flake_ref_str, self.all, sink, renderer);
    Ok(())
  }
}

// ---------------------------------------------------------------------------
// develop
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// init
// ---------------------------------------------------------------------------

impl InitArgs {
  /// Run the init command.
  ///
  /// # Errors
  ///
  /// Returns an error if initialization fails.
  pub fn run(self) -> Result<()> {
    info!("Initializing flake");

    let mut cmd = NixCommand::new(CommandKind::Flake).arg("init");

    if let Some(ref template) = self.template {
      cmd = cmd.arg("--template").arg(template.as_str());
    }

    cmd = cmd.args(&self.extra_args);

    run_interactive(&cmd)
  }
}

// ---------------------------------------------------------------------------
// update
// ---------------------------------------------------------------------------

impl UpdateArgs {
  /// Run the update command.
  ///
  /// - No inputs: `nix flake update` (updates all)
  /// - With inputs: `nix flake update <input1> <input2> ...`
  ///
  /// # Errors
  ///
  /// Returns an error if the update fails.
  pub fn run(self) -> Result<()> {
    let flake_ref = self.flake.as_deref().unwrap_or(".");

    // No ensure_flake_locked here — update creates/updates the lock itself

    if self.inputs.is_empty() {
      info!("Updating all flake inputs");
    } else {
      info!("Updating inputs: {}", self.inputs.join(", "));
    }

    let mut cmd = NixCommand::new(CommandKind::Flake).arg("update");

    // nix flake update takes input names as positional args
    for input in &self.inputs {
      cmd = cmd.arg(input.as_str());
    }

    // Flake ref via --flake flag (nix >= 2.19)
    cmd = cmd.arg("--flake").arg(flake_ref);

    if self.commit_lock_file {
      cmd = cmd.arg("--commit-lock-file");
    }

    // Forward curated nix flags (--refresh, --option, etc.)
    cmd = cmd.args(self.passthrough.to_nix_args());

    cmd = cmd.args(&self.extra_args);

    run_interactive(&cmd)
  }
}

// ---------------------------------------------------------------------------
// Flake directory & lock helpers
// ---------------------------------------------------------------------------

/// Resolve the local flake directory from an optional flake reference.
///
/// Returns `Some(path)` for local references (`.`, `./foo`, `/abs/path`,
/// `path:...`), `None` for remote references (`github:...`, `nixpkgs`, etc.)
/// or when no reference is given (defaults to current directory).
pub(crate) fn resolve_local_flake_dir(
  flake_ref: Option<&str>,
) -> Option<PathBuf> {
  let Some(reference) = flake_ref else {
    return Some(PathBuf::from("."));
  };

  if let Some(path) = reference.strip_prefix("path:") {
    let path = path.split_once('?').map_or(path, |(p, _)| p);
    return Some(PathBuf::from(path));
  }

  let path = Path::new(reference);

  if path.is_absolute()
    || matches!(reference, "." | "..")
    || reference.starts_with("./")
    || reference.starts_with("../")
  {
    return Some(path.to_path_buf());
  }

  None
}

/// If the installable is a bare name (not a path, URL, or explicit flake ref),
/// return that name. Used by `xi run` to decide whether to walk the tiered
/// resolution chain.
fn extract_bare_name(
  installable: &xi_core::installable::InstallableArgs,
) -> Option<String> {
  match installable {
    xi_core::installable::InstallableArgs::Unspecified => None,
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        xi_core::installable::Installable::Flake {
          reference,
          attribute,
        } => {
          if attribute.is_empty() && !is_flake_ref(reference) {
            Some(reference.clone())
          } else {
            None
          }
        },
        _ => None,
      }
    },
  }
}

/// Fast preflight: does `.#<subpath>.<system>.<name>` exist in the flake?
///
/// Runs `nix eval` on a minimal attribute (`.name` for packages, `.type` for
/// apps) to force evaluation without triggering a build. Returns false on
/// any error (missing attr, eval failure, missing nix).
fn attr_exists_in_flake(
  flake_dir: &Path,
  subpath: &str,
  system: &str,
  name: &str,
) -> bool {
  // Pick a leaf attr that's cheap to evaluate for each output kind.
  let leaf = match subpath {
    "apps" => "type",
    _ => "name",
  };
  let attr =
    format!("{}#{subpath}.{system}.{name}.{leaf}", flake_dir.display());

  let status = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--raw")
    .print_build_logs(false)
    .to_std_command()
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .status();

  matches!(status, Ok(s) if s.success())
}

/// Extract a flake reference string for the flake's locked `nixpkgs` input
/// from `nix flake metadata --json`. Returns None if the flake has no
/// `nixpkgs` input, if metadata can't be read, or if the locked node type
/// isn't recognised.
///
/// The returned reference includes the locked revision/hash so builds
/// against it are reproducible.
fn flake_nixpkgs_flakeref(flake_dir: &Path) -> Option<String> {
  let output = std::process::Command::new(nix_command::find_real_nix_binary())
    .args(["flake", "metadata", "--json"])
    .arg(flake_dir)
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null())
    .output()
    .ok()?;

  if !output.status.success() {
    return None;
  }

  let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
  let locked = value.pointer("/locks/nodes/nixpkgs/locked")?;
  locked_node_to_flakeref(locked)
}

/// Convert a `locks.nodes.<name>.locked` JSON object into a flake reference
/// string suitable for use as the left side of `<ref>#<attr>`.
fn locked_node_to_flakeref(locked: &serde_json::Value) -> Option<String> {
  let typ = locked.get("type")?.as_str()?;
  match typ {
    "github" => {
      let owner = locked.get("owner")?.as_str()?;
      let repo = locked.get("repo")?.as_str()?;
      let rev = locked.get("rev")?.as_str()?;
      Some(format!("github:{owner}/{repo}/{rev}"))
    },
    "gitlab" => {
      let owner = locked.get("owner")?.as_str()?;
      let repo = locked.get("repo")?.as_str()?;
      let rev = locked.get("rev")?.as_str()?;
      Some(format!("gitlab:{owner}/{repo}/{rev}"))
    },
    "git" => {
      let url = locked.get("url")?.as_str()?;
      let rev = locked.get("rev")?.as_str()?;
      Some(format!("git+{url}?rev={rev}"))
    },
    "tarball" | "file" => {
      let url = locked.get("url")?.as_str()?;
      let hash = locked.get("narHash")?.as_str()?;
      Some(format!("{typ}+{url}?narHash={hash}"))
    },
    "path" => {
      let path = locked.get("path")?.as_str()?;
      Some(format!("path:{path}"))
    },
    _ => None,
  }
}

/// Resolve the local flake directory from an installable args reference.
///
/// Bare names (not paths/URLs) resolve to `.` (current directory) since
/// they're treated as attributes of the local flake.
fn resolve_local_flake_dir_from_installable(
  installable: &xi_core::installable::InstallableArgs,
) -> Option<PathBuf> {
  match installable {
    xi_core::installable::InstallableArgs::Unspecified => {
      Some(PathBuf::from("."))
    },
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        xi_core::installable::Installable::Flake { reference, .. } => {
          if is_flake_ref(reference) {
            resolve_local_flake_dir(Some(reference.as_str()))
          } else {
            // Bare name like "xi" → local flake attribute
            Some(PathBuf::from("."))
          }
        },
        xi_core::installable::Installable::File { path, .. } => {
          path.parent().map(Path::to_path_buf)
        },
        _ => None,
      }
    },
  }
}

/// If the flake directory is local and `flake.lock` is missing, run
/// `nix flake lock` to generate it automatically (like cargo/mise do).
pub(crate) fn ensure_flake_locked(flake_dir: Option<PathBuf>) -> Result<()> {
  let Some(dir) = flake_dir else {
    return Ok(());
  };

  let lock_path = dir.join("flake.lock");
  let flake_path = dir.join("flake.nix");

  if !flake_path.exists() || lock_path.exists() {
    return Ok(());
  }

  info!(
    "flake.lock not found in {}, running nix flake lock",
    dir.display()
  );

  let cmd = NixCommand::new(CommandKind::Flake)
    .arg("lock")
    .arg(dir.to_string_lossy().as_ref());

  // `run_inherited` rather than two writers: this function has no `Sink`
  // and neither does its caller. It preserves today's bytes exactly -
  // `run_with_logs` used to hold `io::stdout()`/`io::stderr()` in its own
  // body, so the destination was already the process's streams. Threading a
  // `Sink` down to here is the honest fix and is follow-up work; writing
  // `io::stdout()` here instead would only move the stream-write finding up
  // one crate.
  let status = cmd
    .run_inherited()
    .map_err(|e| color_eyre::eyre::eyre!("nix flake lock failed: {e}"))?;

  if !status.success() {
    bail!("nix flake lock exited with status {status}");
  }

  info!("flake.lock created successfully");
  Ok(())
}

// ---------------------------------------------------------------------------
// Streaming execution
// ---------------------------------------------------------------------------

/// Execute `nix flake check`, reading the stream it starts.
///
/// Two things changed here in bead xi-w0ie, and the second is the reason
/// the first was safe. The stream is now parsed rather than read as text,
/// and the noise filter moved with it: it used to match whole raw stderr
/// lines, and it now matches a decoded message block, which is the same
/// text arriving as a value instead of as bytes.
///
/// The old body also held the last `writeln!(std::io::stderr(), ...)` on
/// this path - a direct handle outside the composition root, which is the
/// class `xtask arch` reports as `stream-write-outside-root`. It reaches
/// `sink`, or the live region when the root opened one, through a single
/// call now, so the suppression survives and the write does not.
///
/// Bead xi-524r is why `run_filtered` is gone from here. Append-only was
/// never a property of checking - it was all `run_filtered` could offer,
/// and `nix flake check` realises the same derivations `xi build` does,
/// so the verb always had the same stream to draw and no way to say so.
/// Submitting through [`crate::submit::Submit`] rather than spawning is
/// what lets a fixture observe that `monitor` arrived; the predicate
/// stays a parameter of the submission for the reason that module gives.
fn execute_flake_check(
  cmd: &NixCommand,
  sink: &Sink,
  submit: &dyn crate::submit::Submit,
  monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
) -> Result<()> {
  submit
    .submit(cmd, sink, monitor, &should_filter_check_line)
    .map_err(|e| {
      // `ExitError` names the status; this path has always said which
      // command it was, and a reader of `xi check` should not have to
      // know that `nix flake check` is what ran.
      color_eyre::eyre::eyre!("nix flake check failed: {e}")
    })?;
  Ok(())
}

/// Returns true if a stderr/output line from `nix flake check` should be
/// filtered out (noise that doesn't help the user).
fn should_filter_check_line(line: &str) -> bool {
  let trimmed = line.trim();
  // "warning: The check omitted these incompatible systems: ..."
  trimmed.starts_with("warning: The check omitted these incompatible systems")
    // "Use '--all-systems' to check all."
    || trimmed == "Use '--all-systems' to check all."
}

/// Returns true for the one warning an aggregate build cannot avoid and
/// cannot act on: nix saying it is not writing a lock file xi never
/// wanted written.
///
/// # What it is, measured rather than quoted
///
/// Reproduced on **Lix 2.95.2** and on **Nix 2.34.7**, by adding a
/// wrapper flake with `inputs.flake = { }` to the store and evaluating it
/// with `--override-input flake <local path>` - the same shape
/// [`build_all_for_flake_ref`] submits. Both print, on stderr:
///
/// ```text
/// warning: not writing modified lock file of flake 'path:/nix/store/<hash>-<name>':
/// • Added input 'flake':
///     'path:/tmp/...?lastModified=...&narHash=sha256-...' (2026-11-24)
/// ```
///
/// Two things the task text does not say, and both decide this function's
/// shape:
///
/// * **It is one message block, not one line.** On `--log-format internal-json`
///   the whole thing arrives as a single `{"action":"msg","level":1,...}` whose
///   `msg` carries two embedded `\n`s and the lock diff. So a predicate
///   matching the first sentence takes the diff with it, and there is nothing
///   left over to filter separately. Checked on both implementations.
/// * **`--no-write-lock-file` really does not suppress it.** Passing it
///   explicitly, byte-identical output. The task asserted this and it held.
///
/// # Why the prefix, and why it cannot swallow something an author needs
///
/// The match is `warning: not writing modified lock file of flake` and
/// stops before the quote, so neither the store hash nor the ref spelling
/// is in it - Lix names the wrapper `path:/nix/store/...` today and
/// `github:srid/devour-flake/<rev>` on the unvendored path, and the
/// prefix is blind to which.
///
/// It cannot false-positive on an author-relevant lock message, for a
/// reason stronger than the wording: nix's other lock sentences are
/// *different sentences* (`creating lock file '...'`,
/// `updating lock file '...'`), and this one is only reachable when a
/// lock would change and nix declines to persist it. On this path the
/// flake declining is always the wrapper, never the author's, because the
/// author's lock was already checked one scope up:
/// [`build_all_for_flake_ref`] runs [`verify_flake_lock_in_sync`], which
/// is `nix flake lock --no-update-lock-file`, before submitting anything,
/// and bails with "flake.lock is out of sync" rather than warning. The
/// drift an author must know about is therefore still an error, not a
/// filtered line.
///
/// # Why this is not [`should_filter_check_line`] widened
///
/// Widening it would be worse than risky, it would be inert:
/// `should_filter_check_line` is consulted from exactly one place,
/// [`execute_flake_check`], and `nix flake check` is not the invocation
/// that prints this. `xi check` with no target runs
/// `nix flake check .` against the author's own writable flake with no
/// `--override-input`, so there is no modified lock to decline. Adding
/// the clause there would suppress nothing, and the aggregate build -
/// which does not consult that predicate at all - would keep printing the
/// warning. Hence a second predicate, and a second call site.
///
/// `pub` so the guard in `tests/bdd_lock_warning_filter.rs` can drive the
/// real predicate through `xi-core`'s real reader, rather than restating
/// the string beside a copy of the rule.
#[must_use]
pub fn should_filter_lock_warning(line: &str) -> bool {
  line
    .trim_start()
    .starts_with("warning: not writing modified lock file of flake")
}

// ---------------------------------------------------------------------------
// Leaf category discovery (nix eval)
// ---------------------------------------------------------------------------

/// Discover children of leaf flake output categories using `nix eval`.
///
/// Fetch `nix flake show --json` for `flake_ref`, parsed as JSON.
///
/// Mirrors the same `nix flake show --json` invocation `ShowArgs::run`
/// builds for its own compact-mode rendering, but as a standalone helper
/// callable without the `--show-trace`/passthrough-extra-args handling
/// that command-line entry point also supports. Used by `doctor`'s
/// output-hygiene check group (`check_per_system_output_gaps`,
/// `check_checks_output_present`, `check_nonstandard_output_keys` -
/// xi-spmx.4.2-4.4), which fetches this once per `xi doctor` run and
/// shares the result across all three checks rather than shelling out
/// three times.
///
/// # Errors
///
/// Returns an error if `nix flake show --json` fails to start, exits
/// non-zero, or its stdout doesn't parse as JSON.
pub(crate) fn fetch_flake_show_json(
  flake_ref: &str,
) -> Result<serde_json::Value> {
  let cmd = NixCommand::new(CommandKind::Flake)
    .arg("show")
    .arg("--json")
    .arg(flake_ref);

  debug!(argv = ?cmd.argv(), "Fetching nix flake show --json");

  let output = cmd.output().map_err(|e| {
    color_eyre::eyre::eyre!("nix flake show --json failed: {e}")
  })?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    bail!("nix flake show failed:\n{stderr}");
  }

  serde_json::from_slice(&output.stdout).map_err(|e| {
    color_eyre::eyre::eyre!("Failed to parse flake show output: {e}")
  })
}

/// For each category name, runs `nix eval <flake>#<cat> --apply <expr> --json`
/// to recursively discover attribute names. Returns a list of
/// `(category_name, discovered_tree)` pairs.
fn discover_leaf_categories(
  flake_ref: &str,
  categories: &[String],
) -> Vec<(String, serde_json::Value)> {
  categories
    .iter()
    .filter_map(|cat_name| {
      let tree = discover_single_category(flake_ref, cat_name)?;
      Some((cat_name.clone(), tree))
    })
    .collect()
}

/// Discover children of a single leaf category using `nix eval`.
fn discover_single_category(
  flake_ref: &str,
  cat_name: &str,
) -> Option<serde_json::Value> {
  let attr = format!("{flake_ref}#{cat_name}");

  debug!(attr, "Discovering leaf category children");

  let cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg(show::DISCOVER_ATTRS_NIX)
    .arg("--json");

  let output = cmd.output().ok()?;
  if !output.status.success() {
    debug!(
      attr,
      stderr = %String::from_utf8_lossy(&output.stderr),
      "nix eval failed for leaf category, skipping"
    );
    return None;
  }

  let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;

  // null means the category itself is a leaf (function/derivation)
  if value.is_null() {
    return None;
  }

  Some(value)
}

// ---------------------------------------------------------------------------
// Package metadata discovery (nix eval, for `xi doctor`'s metadata checks)
// ---------------------------------------------------------------------------

/// Per-package `meta`/`pname`/`version` subset discovered from
/// `packages.<system>.*`, used by `doctor`'s metadata check group
/// (`check_package_meta_completeness`, `check_package_version`,
/// `check_app_main_program`, `check_package_insecure`).
///
/// Field names are `snake_case` on the Rust side and deserialize from the
/// `camelCase` JSON keys produced by [`show::PACKAGE_META_NIX`] via
/// `#[serde(rename_all = "camelCase")]`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageMetaInfo {
  pub has_description:             bool,
  pub has_license:                 bool,
  pub maintainers_count:           u64,
  pub has_platforms:               bool,
  pub version:                     Option<String>,
  pub pname:                       Option<String>,
  pub main_program:                Option<String>,
  pub insecure:                    bool,
  pub known_vulnerabilities_count: u64,
}

/// Discover per-package metadata for every package under
/// `packages.<system>.*` using one `nix eval --apply --json` call.
///
/// The apply expression is [`show::PACKAGE_META_NIX`] - see its doc comment
/// for the exact shape and why it deliberately avoids
/// import-from-derivation (it only reads `meta`/`pname`/`version`, never a
/// package's built output).
///
/// # Errors
///
/// Returns an error if `nix eval` fails to start, exits non-zero, or its
/// JSON output doesn't deserialize into the expected per-package shape.
pub(crate) fn discover_package_meta(
  flake_ref: &str,
  system: &str,
) -> Result<std::collections::HashMap<String, PackageMetaInfo>> {
  let attr = format!("{flake_ref}#packages.{system}");

  debug!(attr, "Discovering package meta");

  let cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg(show::PACKAGE_META_NIX)
    .arg("--json");

  let output = cmd.output()?;
  if !output.status.success() {
    bail!(
      "nix eval for package meta ({attr}) failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
  }

  let value = serde_json::from_slice(&output.stdout)?;
  Ok(value)
}

/// Discover the attribute names exposed via `apps.<system>.*` using one
/// `nix eval --apply builtins.attrNames --json` call.
///
/// `builtins.attrNames` only reads the attrset's keys, never forcing
/// evaluation of each app's `program`/`type` fields beyond their own
/// (eval-time-cheap) values - no import-from-derivation.
///
/// # Errors
///
/// Returns an error if `nix eval` fails to start, exits non-zero, or its
/// JSON output doesn't deserialize into a list of strings.
pub(crate) fn discover_app_names(
  flake_ref: &str,
  system: &str,
) -> Result<Vec<String>> {
  let attr = format!("{flake_ref}#apps.{system}");

  debug!(attr, "Discovering app names");

  let cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg("builtins.attrNames")
    .arg("--json");

  let output = cmd.output()?;
  if !output.status.success() {
    bail!(
      "nix eval for app names ({attr}) failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
  }

  let value = serde_json::from_slice(&output.stdout)?;
  Ok(value)
}

// ---------------------------------------------------------------------------
// devour-flake helpers
// ---------------------------------------------------------------------------

/// Extract the flake reference from an installable, warning if an attribute
/// path is present (ignored with `--all`).
fn extract_flake_ref(
  installable: &xi_core::installable::InstallableArgs,
) -> Result<String> {
  match installable {
    xi_core::installable::InstallableArgs::Specified(inst) => {
      match inst {
        xi_core::installable::Installable::Flake {
          reference,
          attribute,
        } => {
          if !attribute.is_empty() {
            warn!("Ignoring attribute path with --all (building all outputs)");
          }
          Ok(reference.clone())
        },
        _ => bail!("--all requires a flake reference"),
      }
    },
    xi_core::installable::InstallableArgs::Unspecified => Ok(".".to_string()),
  }
}

/// Whether `args` already asks nix to keep going past a failure.
///
/// Both spellings nix accepts, because the short one reaches this
/// function too: `xi build --all -k` emits `--keep-going` through
/// `NixPassthroughArgs::to_nix_args`, but a user writing
/// `-- --keep-going` or `-- -k` puts either into `extra_args` verbatim.
fn carries_keep_going(args: &[String]) -> bool {
  args.iter().any(|arg| arg == "--keep-going" || arg == "-k")
}

/// Build all outputs of a single flake ref through xi's own mirror.
///
/// `submit` is taken rather than constructed so the submission this
/// assembles can be asserted without a Nix: see [`crate::submit`] for why
/// that is the first thing phase 2 of `xi-single-build-backend` lands.
/// `pub` for the same reason `should_filter_lock_warning` is - the
/// scenarios that drive it live in `tests/`.
///
/// `cache_root` is where a non-packaged xi writes the mirror. It is a
/// parameter because `flake_mirror::Mirror::prepare` says the policy of
/// *where* xi keeps things belongs to the caller: `flake-mirror` may not
/// name an `xi-*` crate, so `xi_core::dirs::xdg_cache_dir` cannot be read
/// from inside it. A Nix-built xi resolves to a store path and never
/// writes here at all.
///
/// # Errors
///
/// Returns an error if the target flake's lock is missing or out of sync
/// with its inputs, if the mirror could not be placed under `cache_root`,
/// or if the submission fails.
pub fn build_all_for_flake_ref(
  flake_ref: &str,
  passthrough_args: &[String],
  extra_args: &[String],
  dry: bool,
  run: crate::submit::Run<'_, '_>,
) -> Result<()> {
  let local_dir = resolve_local_flake_dir(Some(flake_ref));
  ensure_flake_locked(local_dir.clone())?;

  if local_dir.is_some() {
    verify_flake_lock_in_sync(flake_ref)?;
  }

  // The user named inputs of THEIR flake; the build is aimed at the
  // mirror, whose only input is `flake`. `flake-mirror` owns both halves
  // of that namespacing so the two cannot disagree about the prefix.
  let (overrides, extra_args) = flake_mirror::overrides::split_argv(extra_args);
  let mirror = flake_mirror::Mirror::generated().prepare(run.cache_root)?;

  let mut cmd = NixCommand::new(CommandKind::Build)
    .print_build_logs(false)
    .args(mirror.invocation(flake_ref, &overrides).args())
    // Not emitted by `invocation`: it is submission policy rather than
    // aim, and dropping it would start leaving a `result` symlink in the
    // user's working directory on every `xi ci`.
    .arg("--no-link")
    .args(passthrough_args)
    .args(&extra_args);

  // Unconditional on THIS path, and it is a requirement rather than a
  // preference: `[BB-005]`'s first scenario ends "AND one failure does
  // not abort the remaining work". Without it nix stops at the first
  // failing leaf, so an operator who asked to build everything learns
  // about one broken output and has to re-run to find the second.
  //
  // It does mean the passthrough `-k` is redundant here, and that an
  // operator cannot turn keep-going OFF for `--all` through xi's
  // surface. That is the honest cost and it is the right way round: the
  // knob worth adding later is fail-fast, which is a new flag with a
  // new name, not the absence of this one. `xi build .#thing` is
  // unaffected - it builds one output, so there is no remaining work to
  // keep going with.
  //
  // Added once. The user may already have passed it, and two
  // `--keep-going` in one argv is something nix tolerates and a reader
  // does not.
  if !carries_keep_going(passthrough_args) && !carries_keep_going(&extra_args) {
    cmd = cmd.arg("--keep-going");
  }

  if dry {
    cmd = cmd.arg("--dry-run");
  }

  // The one invocation whose wrapper flake is read-only by construction,
  // and therefore the one that has to suppress the lock warning. See
  // [`should_filter_lock_warning`] for why that is scoped by call site
  // rather than by argv, and why the author's own lock drift still
  // reaches them - `verify_flake_lock_in_sync` above is what makes the
  // suppression safe here.
  run
    .submit
    .submit(&cmd, run.sink, run.monitor, &should_filter_lock_warning)
}

/// Discover all directories containing `flake.nix` under `base_dir`.
pub(crate) fn discover_subflakes(base_dir: &Path) -> Result<Vec<PathBuf>> {
  let mut dirs = Vec::new();

  for entry in WalkDir::new(base_dir)
    .follow_links(false)
    .into_iter()
    .filter_entry(|e| {
      let name = e.file_name().to_string_lossy();
      !matches!(
        name.as_ref(),
        ".git" | ".direnv" | ".xi" | "node_modules" | "result"
      )
    })
  {
    let entry = entry?;
    if entry.file_type().is_file()
      && entry.file_name() == "flake.nix"
      && let Some(parent) = entry.path().parent()
    {
      dirs.push(parent.to_path_buf());
    }
  }

  dirs.sort();
  Ok(dirs)
}

/// Verify that `flake.lock` is in sync with `flake.nix` inputs.
pub(crate) fn verify_flake_lock_in_sync(flake_ref: &str) -> Result<()> {
  debug!("Verifying flake.lock is in sync");

  let cmd = NixCommand::new(CommandKind::Flake)
    .arg("lock")
    .arg("--no-update-lock-file")
    .arg(flake_ref);

  // Same as `ensure_flake_locked` above: no `Sink` in scope or in the
  // caller, and `run_inherited` keeps the bytes where they already went.
  let status = cmd.run_inherited().map_err(|e| {
    color_eyre::eyre::eyre!("nix flake lock --no-update-lock-file failed: {e}")
  })?;

  if !status.success() {
    bail!(
      "flake.lock is out of sync with flake.nix inputs. Run `nix flake lock` \
       to update it."
    );
  }

  Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn resolve_none_defaults_to_current_dir() {
    assert_eq!(resolve_local_flake_dir(None), Some(PathBuf::from(".")));
  }

  #[test]
  fn resolve_dot_returns_current_dir() {
    assert_eq!(resolve_local_flake_dir(Some(".")), Some(PathBuf::from(".")));
  }

  #[test]
  fn resolve_dotdot_returns_parent() {
    assert_eq!(
      resolve_local_flake_dir(Some("..")),
      Some(PathBuf::from(".."))
    );
  }

  #[test]
  fn resolve_relative_path() {
    assert_eq!(
      resolve_local_flake_dir(Some("./my-flake")),
      Some(PathBuf::from("./my-flake"))
    );
  }

  #[test]
  fn resolve_parent_relative_path() {
    assert_eq!(
      resolve_local_flake_dir(Some("../other")),
      Some(PathBuf::from("../other"))
    );
  }

  #[test]
  fn resolve_absolute_path() {
    assert_eq!(
      resolve_local_flake_dir(Some("/home/user/flake")),
      Some(PathBuf::from("/home/user/flake"))
    );
  }

  #[test]
  fn resolve_path_scheme() {
    assert_eq!(
      resolve_local_flake_dir(Some("path:/home/user/flake")),
      Some(PathBuf::from("/home/user/flake"))
    );
  }

  #[test]
  fn resolve_path_scheme_strips_query() {
    assert_eq!(
      resolve_local_flake_dir(Some("path:./foo?dir=bar")),
      Some(PathBuf::from("./foo"))
    );
  }

  #[test]
  fn resolve_github_returns_none() {
    assert_eq!(resolve_local_flake_dir(Some("github:NixOS/nixpkgs")), None);
  }

  #[test]
  fn resolve_nixpkgs_returns_none() {
    assert_eq!(resolve_local_flake_dir(Some("nixpkgs")), None);
  }

  #[test]
  fn resolve_registry_with_attr_returns_none() {
    assert_eq!(resolve_local_flake_dir(Some("nixpkgs#hello")), None);
  }

  // The four `transform_override_inputs` scenarios that stood here are
  // gone with the function. `flake-mirror`'s `bdd_override_rewrite.rs`
  // covers the same rewrite and three divergences from it, each argued
  // against what nix actually does with the old spelling.

  #[test]
  fn current_system_is_valid() {
    let system = current_nix_system();
    assert!(system.contains('-'), "System should be arch-os: {system}");
    // Should be something like x86_64-linux or aarch64-darwin
    let parts: Vec<&str> = system.split('-').collect();
    assert_eq!(parts.len(), 2);
    assert!(!parts[0].is_empty());
    assert!(!parts[1].is_empty());
  }

  #[test]
  fn discover_subflakes_finds_nested_flakes() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let root = dir.path();

    std::fs::write(root.join("flake.nix"), "{}").expect("write root");

    std::fs::create_dir_all(root.join("backend")).expect("create backend");
    std::fs::write(root.join("backend/flake.nix"), "{}")
      .expect("write backend");

    std::fs::create_dir_all(root.join("frontend")).expect("create frontend");
    std::fs::write(root.join("frontend/flake.nix"), "{}")
      .expect("write frontend");

    std::fs::create_dir_all(root.join(".git")).expect("create .git");
    std::fs::write(root.join(".git/flake.nix"), "{}").expect("write .git");
    std::fs::create_dir_all(root.join("node_modules/pkg"))
      .expect("create node_modules");
    std::fs::write(root.join("node_modules/pkg/flake.nix"), "{}")
      .expect("write node_modules");

    let found = discover_subflakes(root).expect("discover");
    assert_eq!(found.len(), 3);
    assert!(found.contains(&root.to_path_buf()));
    assert!(found.contains(&root.join("backend")));
    assert!(found.contains(&root.join("frontend")));
  }

  #[test]
  fn discover_subflakes_empty_dir() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let found = discover_subflakes(dir.path()).expect("discover");
    assert!(found.is_empty());
  }

  // -----------------------------------------------------------------------
  // Run routing helpers
  // -----------------------------------------------------------------------

  #[test]
  fn extract_bare_name_recognises_plain_name() {
    let args = xi_core::installable::InstallableArgs::Specified(
      xi_core::installable::Installable::Flake {
        reference: "hello".to_string(),
        attribute: vec![],
      },
    );
    assert_eq!(extract_bare_name(&args).as_deref(), Some("hello"));
  }

  #[test]
  fn extract_bare_name_rejects_flake_ref() {
    let args = xi_core::installable::InstallableArgs::Specified(
      xi_core::installable::Installable::Flake {
        reference: "nixpkgs".to_string(),
        attribute: vec!["hello".to_string()],
      },
    );
    assert_eq!(extract_bare_name(&args), None);
  }

  #[test]
  fn extract_bare_name_rejects_unspecified() {
    assert_eq!(
      extract_bare_name(&xi_core::installable::InstallableArgs::Unspecified),
      None
    );
  }

  #[test]
  fn locked_github_node_to_flakeref() {
    let v = serde_json::json!({
      "type": "github",
      "owner": "NixOS",
      "repo": "nixpkgs",
      "rev": "abc123",
      "narHash": "sha256-xxx",
    });
    assert_eq!(
      locked_node_to_flakeref(&v).as_deref(),
      Some("github:NixOS/nixpkgs/abc123")
    );
  }

  #[test]
  fn locked_tarball_node_to_flakeref() {
    let v = serde_json::json!({
      "type": "tarball",
      "url": "https://example.com/x.tar.xz",
      "narHash": "sha256-yyy",
    });
    assert_eq!(
      locked_node_to_flakeref(&v).as_deref(),
      Some("tarball+https://example.com/x.tar.xz?narHash=sha256-yyy")
    );
  }

  #[test]
  fn locked_git_node_to_flakeref() {
    let v = serde_json::json!({
      "type": "git",
      "url": "https://example.com/repo.git",
      "rev": "deadbeef",
    });
    assert_eq!(
      locked_node_to_flakeref(&v).as_deref(),
      Some("git+https://example.com/repo.git?rev=deadbeef")
    );
  }

  #[test]
  fn locked_unknown_type_yields_none() {
    let v = serde_json::json!({ "type": "mercurial", "url": "..." });
    assert_eq!(locked_node_to_flakeref(&v), None);
  }
}
