#![allow(dead_code)] // Some code is reserved for future features

mod activate;
pub mod args;
pub mod daemon;
mod diff;
pub mod dirs;
mod enter;
pub mod env_file;
mod exec;
pub mod flake_detect;
pub mod hook;
mod meta;
pub mod prompt;
pub mod shell;
mod store_path;
pub mod subshell;
mod switch;
pub mod timeouts;
mod trust;
mod ui;

/// Compute a flake ID from a path (public for integration tests).
/// Delegates to `dirs::flake_id`.
#[must_use]
pub fn compute_flake_id(path: &std::path::Path) -> String {
  dirs::flake_id(path)
}

use color_eyre::Result;
use xi_core::{
  glyph,
  sink::{Sink, Stream},
  style::Icon,
};

use crate::args::{DaemonAction, DevelopAction, DevelopArgs};

impl DevelopArgs {
  /// Run the develop command.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails.
  pub fn run(self) -> Result<()> {
    self.run_to(&Sink::stdio())
  }

  /// Run the develop command, writing every operator-facing line to
  /// `sink`.
  ///
  /// [`DevelopArgs::run`] is the one-line delegate that constructs
  /// [`Sink::stdio`], so `crates/xi` does not change and a test can still
  /// inject a [`Sink::capture`]. Task 15.3 is where the `run`/`run_to`
  /// pair collapses back into one function fed from the binary's entry
  /// point; until then this is the crate's single default-construction
  /// site, and the only one in it.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails.
  pub fn run_to(self, sink: &Sink) -> Result<()> {
    match self.action {
      Some(DevelopAction::Trust(ref a)) => {
        let flake = self.resolve_flake();
        let target = a.target.as_deref().unwrap_or("default");
        trust::trust_flake(&flake, target, sink)
      },
      Some(DevelopAction::Untrust(ref a)) => {
        let flake = self.resolve_flake();
        let target = a.target.as_deref().unwrap_or("default");
        trust::untrust_flake(&flake, target, sink)
      },
      Some(DevelopAction::Activate(ref a)) => {
        activate::generate_activation_script(&a.shell, sink)
      },
      Some(DevelopAction::Switch(ref a)) => switch::switch(a, sink),
      Some(DevelopAction::Exec(ref a)) => exec::exec(a),
      Some(DevelopAction::List(ref a)) => list(a, sink),
      Some(DevelopAction::Clean(ref a)) => clean(a, sink),
      Some(DevelopAction::Daemon(ref a)) => run_daemon(a, sink),
      Some(DevelopAction::Prompt(ref a)) => prompt::handle_prompt(a, sink),
      Some(DevelopAction::Status) => status(sink),
      None => enter::enter(&self, sink),
    }
  }

  fn resolve_flake(&self) -> String {
    self.flake.clone().unwrap_or_else(|| ".".to_string())
  }
}

fn run_daemon(args: &args::DaemonArgs, sink: &Sink) -> Result<()> {
  match &args.action {
    DaemonAction::Start(a) => {
      let flake_root = std::path::Path::new(&a.flake);
      let canonical = std::fs::canonicalize(flake_root)?;
      let fid = dirs::flake_id(&canonical);
      let state_dir = dirs::state_dir(&fid);
      let socket_path = dirs::daemon_socket_path(&fid);

      dirs::ensure_cache_version(&state_dir)?;

      let eval_cache_mode = daemon::server::EvalCacheMode::parse(&a.eval_cache);
      let state = std::sync::Arc::new(daemon::server::ServerState::new(
        canonical,
        state_dir,
        a.eval_interval,
        a.watch_extra.clone(),
        xi_core::cache_queue::QueueConfig::default(),
        eval_cache_mode,
      ));
      daemon::server::run(&socket_path, &state)
    },
    DaemonAction::Stop(a) => {
      let flake_ref = a.flake.as_deref().unwrap_or(".");
      daemon::lifecycle::stop(std::path::Path::new(flake_ref), sink)
    },
    DaemonAction::Status(a) => {
      let flake_ref = a.flake.as_deref().unwrap_or(".");
      let canonical = std::fs::canonicalize(flake_ref)?;
      let fid = dirs::flake_id(&canonical);
      let socket_path = dirs::daemon_socket_path(&fid);

      match daemon::client::status(&socket_path) {
        Ok(s) => {
          ui::info(sink, format!(
            "daemon {:?} | uptime {}s | target {} | {} packages | {} \
             consumers | v{}",
            s.state,
            s.uptime_secs,
            s.current_target,
            s.package_count,
            s.consumer_count,
            s.version
          ));
        },
        Err(_) => {
          ui::warn(sink, "daemon not running");
        },
      }
      Ok(())
    },
  }
}

fn clean(args: &args::CleanArgs, sink: &Sink) -> Result<()> {
  if args.all {
    let state_base = dirs::state_base();
    if state_base.exists() {
      ui::loading(
        sink,
        format!("removing all cached state: {}", state_base.display()),
      );
      std::fs::remove_dir_all(&state_base)?;
    }
    ui::success(sink, "all devshell caches cleared");
    return Ok(());
  }

  let flake_ref = args.flake.as_deref().unwrap_or(".");
  let fid = dirs::flake_id_from_ref(flake_ref)?;
  let state_dir = dirs::state_dir(&fid);

  if state_dir.exists() {
    ui::loading(
      sink,
      format!("removing cached state: {}", state_dir.display()),
    );
    std::fs::remove_dir_all(&state_dir)?;

    // Check if the flake is trusted and the hook is active
    let canonical = std::fs::canonicalize(flake_ref).ok();
    let is_trusted = canonical.as_deref().is_some_and(trust::is_trusted);
    let hook_active = std::env::var_os("__XI_BIN").is_some();

    // The advice after the aside differs by what is already set up; the
    // aside itself is `glyph::ASIDE` in all three, because a dash setting
    // one clause off from the one before it is a single meaning with a
    // single row, not three literals typed three times.
    let aside = glyph::ASIDE;
    if is_trusted && hook_active {
      ui::success(
        sink,
        format!(
          "devshell cache cleared {aside} will re-evaluate on next prompt"
        ),
      );
    } else if is_trusted {
      ui::success(
        sink,
        format!(
          "devshell cache cleared {aside} run eval \"$(xi develop activate \
           zsh)\" to enable auto-reload"
        ),
      );
    } else {
      ui::success(
        sink,
        format!(
          "devshell cache cleared {aside} run \"xi develop trust\" to \
           enable auto-activation"
        ),
      );
    }
  } else {
    ui::info(sink, "no cached state found for this flake");
  }

  Ok(())
}

/// Write the devshell package list to `sink`'s stdout.
///
/// # Section 14 in this function
///
/// This was the crate's densest styling site: a green glyph, a bold name,
/// a dim version and a dim store path, nine `yansi` and `style` builder
/// calls in all. Task 14.2 removed every one of them, so the list is
/// distinguished by column position alone. Two things survived the strip,
/// because they are vocabulary rather than ink:
///
/// * the leading glyph, `state-stated` out of [`xi_core::glyph`]: a
///   package is reported, with no verdict attached to it;
/// * the marker on an over-long name, `elision` out of the same table
///   rather than a character typed here.
///
/// Stdout, because this is the answer the invocation was asked for and a
/// pipe downstream reads it. `--json` goes there too, for the same reason.
fn list(args: &args::ListArgs, sink: &Sink) -> Result<()> {
  let flake_ref = args.flake.as_deref().unwrap_or(".");
  let fid = dirs::flake_id_from_ref(flake_ref)?;
  let state_dir = dirs::state_dir(&fid);

  let m = meta::load(&state_dir).map_err(|_| {
    color_eyre::eyre::eyre!(
      "No cached devshell. Run 'xi develop' or enter the flake directory \
       first."
    )
  })?;

  if m.packages.is_empty() {
    ui::info(sink, "devshell has no packages");
    return Ok(());
  }

  // JSON output
  if args.json {
    let json = serde_json::to_string_pretty(&m.packages)?;
    sink.line(Stream::Out, json);
    return Ok(());
  }

  // Sort packages by name
  let mut pkgs = m.packages.clone();
  pkgs.sort_by(|a, b| a.name.cmp(&b.name));

  // Header
  sink.line(
    Stream::Out,
    format_args!(
      "{} {} packages in devshell (target: {})",
      Icon::Info.glyph(),
      pkgs.len(),
      m.target
    ),
  );
  sink.blank(Stream::Out);

  // Column widths
  let max_name = pkgs.iter().map(|p| p.name.len()).max().unwrap_or(20);
  let name_width = max_name.min(30);

  for pkg in &pkgs {
    let ver = pkg.version.as_deref().unwrap_or("");
    let name_display = if pkg.name.len() > name_width {
      format!("{}{}", &pkg.name[..name_width - 1], glyph::ELISION)
    } else {
      pkg.name.clone()
    };

    if args.paths {
      sink.line(
        Stream::Out,
        format_args!(
          "  {} {:<width$}  {}  {}",
          glyph::STATE_STATED,
          name_display,
          ver,
          pkg.store_path,
          width = name_width,
        ),
      );
    } else {
      sink.line(
        Stream::Out,
        format_args!(
          "  {} {:<width$}  {ver}",
          glyph::STATE_STATED,
          name_display,
          width = name_width,
        ),
      );
    }
  }

  Ok(())
}

/// Write the devshell status report to `sink`'s stdout.
///
/// # Section 14 in this function
///
/// This was the second styling site, and it styled through
/// `xi_core::style` rather than `yansi`: raw SGR constants interpolated
/// straight into a format string, which is on the inventory gate's own
/// list of things it cannot see. So the strip here was not driven by a
/// falling counter at all, it was driven by reading the file. Every
/// `color::*` interpolation and every `style::bold`/`dim`/`colored` call
/// is gone; the glyph in front of each daemon state stays, because an
/// [`Icon`] is vocabulary and resolves out of [`xi_core::glyph`].
///
/// Stdout, which is where every line of this report already went: the
/// report *is* the answer to `xi develop status`.
fn status(sink: &Sink) -> Result<()> {
  use crate::daemon::protocol::DaemonState;

  // Current flake context
  let cwd = std::env::current_dir()?;
  let flake_root = find_flake_root(&cwd);

  if let Some(ref root) = flake_root {
    let fid = dirs::flake_id(root);
    let state_dir = dirs::state_dir(&fid);
    let socket_path = dirs::daemon_socket_path(&fid);
    let trusted = trust::is_trusted(root);

    // Header
    sink.line(Stream::Out, root.display());
    sink.line(Stream::Out, format_args!("  flake id: {fid}"));

    // Trust
    if trusted {
      sink.line(
        Stream::Out,
        format_args!("  {} trusted", Icon::Success.render()),
      );
    } else {
      sink.line(
        Stream::Out,
        format_args!(
          "  {} untrusted {} run xi develop trust",
          Icon::Warn.render(),
          glyph::ASIDE
        ),
      );
    }

    // Session: detect if we're inside a sync devshell
    let in_devshell =
      std::env::var("IN_NIX_SHELL").ok().as_deref() == Some("impure");
    if in_devshell {
      sink.line(
        Stream::Out,
        format_args!("  session:  {} active (sync)", Icon::Success.glyph()),
      );
    }

    // Daemon
    //
    // Each arm used to interpolate a raw SGR constant from
    // `xi_core::style::color` on either side of its label. Those are the
    // escapes the inventory gate explicitly cannot see, so task 14.2 had
    // to remove them by reading the file rather than by watching a
    // counter. What is left is the `Icon`, which is vocabulary and comes
    // out of `xi_core::glyph`, and the label, which is prose.
    if let Ok(s) = daemon::client::status(&socket_path) {
      let state_str = match &s.state {
        DaemonState::Ready => format!("{} ready", Icon::Info.glyph()),
        DaemonState::Evaluating => {
          format!("{} building", Icon::Loading.glyph())
        },
        DaemonState::Starting => {
          format!("{} starting", Icon::Loading.glyph())
        },
        DaemonState::BuildFailed { .. } => {
          format!("{} error", Icon::Error.glyph())
        },
        DaemonState::WatcherDegraded => {
          format!("{} degraded (watcher)", Icon::Warn.glyph())
        },
        DaemonState::ConfigError { .. } => {
          format!("{} config error", Icon::Error.glyph())
        },
        DaemonState::ShuttingDown => {
          format!("{} shutting down", Icon::Loading.glyph())
        },
        // v3-only variants (Pending, Missing, Degraded, Stuck, SelfHealing):
        // the v3 protocol renderer lives in a sibling task. For now render
        // via the state catalog so this call site stays uniform.
        other => {
          use crate::daemon::state_meta;
          // Startup `assert_parity()` guarantees every DaemonState maps to a
          // catalog entry; None here would already have panicked at boot.
          #[allow(clippy::expect_used)]
          let meta =
            state_meta::meta_for_state(other).expect("state_meta parity");
          format!("{} {}", Icon::Info.glyph(), meta.display)
        },
      };
      sink.line(
        Stream::Out,
        format_args!(
          "  daemon:   {state_str} (uptime {}s, {} consumers)",
          s.uptime_secs, s.consumer_count
        ),
      );
      sink.line(
        Stream::Out,
        format_args!("  target:   {}", s.current_target),
      );
      sink.line(
        Stream::Out,
        format_args!("  packages: {}", s.package_count),
      );

      // Cache push state
      if !s.active_cache_pushes.is_empty() {
        let count = s.active_cache_pushes.len();
        sink.line(
          Stream::Out,
          format_args!(
            "  cache:    {} pushing {count} path{}",
            Icon::Loading.glyph(),
            if count == 1 { "" } else { "s" }
          ),
        );
        for path in &s.active_cache_pushes {
          tracing::debug!("  cache push: {path}");
        }
      }
    } else {
      let in_devshell = std::env::var_os("__XI_IN_DEVSHELL").is_some();
      let aside = glyph::ASIDE;
      let msg = if in_devshell {
        format!(
          "{} stopped (idle) {aside} will restart on next prompt",
          Icon::Info.glyph()
        )
      } else {
        format!(
          "{} not running {aside} will start when entering flake dir",
          Icon::Info.glyph()
        )
      };
      sink.line(Stream::Out, format_args!("  daemon:   {msg}"));
    }

    // Cached env
    if let Ok(m) = meta::load(&state_dir) {
      let age = meta::now_secs().saturating_sub(m.timestamp);
      let age_str = if age < 60 {
        format!("{age}s ago")
      } else if age < 3600 {
        format!("{}m ago", age / 60)
      } else {
        format!("{}h ago", age / 3600)
      };
      #[allow(clippy::cast_precision_loss)]
      let eval_secs = m.eval_duration_ms as f64 / 1000.0;
      sink.line(
        Stream::Out,
        format_args!(
          "  last eval: {} ({eval_secs:.1}s, {} packages)",
          age_str,
          m.packages.len()
        ),
      );

      // Store path (derivation output)
      if let Some(ref sp) = m.store_path {
        sink.line(Stream::Out, format_args!("  drv path: {sp}"));
      }

      // Show env file
      let env_link =
        dirs::current_link(&state_dir, &format!("env-{}", m.target), "sh");
      if env_link.exists() || std::fs::read_link(&env_link).is_ok() {
        sink.line(
          Stream::Out,
          format_args!("  env file: {}", env_link.display()),
        );
      }

      // Eval cache info
      if let Some(ref ih) = m.input_hash {
        sink.line(
          Stream::Out,
          format_args!("  eval cache: {ih} (lock mode)"),
        );
      }
    } else {
      sink.line(Stream::Out, "  last eval: none");
    }

    // Watched files count (only files matching default + extra patterns)
    if let Ok(repo) = git2::Repository::open(root)
      && let Ok(index) = repo.index()
    {
      let count = index
        .iter()
        .filter(|e| {
          let p = String::from_utf8_lossy(&e.path);
          let filename = p.rsplit('/').next().unwrap_or(&p);
          filename == "flake.nix" || filename == "flake.lock"
        })
        .count();
      sink.line(
        Stream::Out,
        format_args!("  watched:  {count} files (flake.nix + flake.lock)"),
      );
    }

    // Cache push queue
    let queue_count = xi_core::cache_queue::pending_count();
    if queue_count > 0 {
      sink.line(
        Stream::Out,
        format_args!(
          "  queue:    {} {queue_count} pending push{} {} run xi cache \
           retry to flush",
          Icon::Warn.glyph(),
          if queue_count == 1 { "" } else { "es" },
          glyph::ASIDE,
        ),
      );
    }

    // Error details
    if let Ok(s) = daemon::client::status(&socket_path)
      && matches!(s.state, DaemonState::BuildFailed { .. })
    {
      sink.blank(Stream::Out);
      sink.line(Stream::Out, "  Last error:");
      let cwd = root.display().to_string();
      if let Ok(prompt_resp) = daemon::client::prompt(
        &socket_path,
        0,
        &s.current_target,
        &cwd,
        false,
        None,
      ) {
        for notif in &prompt_resp.notifications {
          if notif.kind == crate::daemon::protocol::NotifKind::Error {
            for line in notif.message.lines() {
              sink.line(Stream::Out, format_args!("    {line}"));
            }
          }
        }
      }
    }
  } else {
    sink.line(Stream::Out, "Not in a flake directory");
  }

  Ok(())
}

/// Walk up to find flake.nix. Delegates to `flake_detect::find_flake_root`.
fn find_flake_root(start: &std::path::Path) -> Option<std::path::PathBuf> {
  flake_detect::find_flake_root(start)
}
