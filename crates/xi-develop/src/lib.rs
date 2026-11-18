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
pub mod status;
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
use xi_view::Renderer;

use crate::args::{DaemonAction, DevelopAction, DevelopArgs};

impl DevelopArgs {
  /// Run the develop command.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails.
  /// `renderer` is the composition root's, and only the two arms that
  /// show a package delta take it. An arm that receives it would be
  /// saying it renders a view, exactly as `interface.rs` says of the
  /// sink: "an arm that takes no `sink` writes nothing to a stream at
  /// all; giving it one anyway would say it does".
  pub fn run(self, sink: &Sink, renderer: &dyn Renderer) -> Result<()> {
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
      Some(DevelopAction::Switch(ref a)) => switch::switch(a, sink, renderer),
      Some(DevelopAction::Exec(ref a)) => exec::exec(a),
      Some(DevelopAction::List(ref a)) => list(a, sink),
      Some(DevelopAction::Clean(ref a)) => clean(a, sink),
      Some(DevelopAction::Daemon(ref a)) => run_daemon(a, sink),
      Some(DevelopAction::Prompt(ref a)) => prompt::handle_prompt(a, sink),
      Some(DevelopAction::Status) => status::report(sink),
      None => enter::enter(&self, sink, renderer),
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
          ui::info(
            sink,
            format!(
              "daemon {:?} | uptime {}s | target {} | {} packages | {} \
               consumers | v{}",
              s.state,
              s.uptime_secs,
              s.current_target,
              s.package_count,
              s.consumer_count,
              s.version
            ),
          );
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
          "devshell cache cleared {aside} run \"xi develop trust\" to enable \
           auto-activation"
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
/// * the leading glyph, `state-stated` out of [`xi_core::glyph`]: a package is
///   reported, with no verdict attached to it;
/// * the marker on an over-long name, `elision` out of the same table rather
///   than a character typed here.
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
