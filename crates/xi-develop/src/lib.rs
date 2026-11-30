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
};
use xi_view::{
  Block,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Note,
  Outcome,
  Renderer,
  Report,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

use crate::args::{DaemonAction, DevelopAction, DevelopArgs};

impl DevelopArgs {
  /// Run the develop command.
  ///
  /// # Errors
  ///
  /// Returns an error if the command fails.
  ///
  /// `renderer` is the composition root's, and it goes to every arm that
  /// *says something* to an operator - which, now that a status line is a
  /// `Note` on a `Report` rather than a glyph and a format string, is most
  /// of them. The doc here used to claim the opposite, that only the two
  /// arms showing a package delta take one and that receiving one is a
  /// claim to render a view; that reading inverts. The rule `interface.rs`
  /// states of the sink still holds - "an arm that takes no `sink` writes
  /// nothing to a stream at all; giving it one anyway would say it does" -
  /// so it is now the three arms *without* a renderer that make the claim:
  /// `activate`, `exec` and `prompt` put bytes a shell consumes on stdout.
  /// `status` was a fourth until bead xi-nrwd.2.9. It owns its own view,
  /// which is a reason for the view model to live in `status.rs` and not
  /// a reason to pick the *renderer* there, so it takes this one too.
  ///
  /// `monitor` reaches exactly one arm, the bare verb's, because that is
  /// the only arm that submits a build. See [`DevelopArgs::builds`] for
  /// why the root must not open a region for the other ten.
  pub fn run(
    self,
    sink: &Sink,
    renderer: &dyn Renderer,
    monitor: Option<&mut dyn xi_core::nixlog::Monitor>,
  ) -> Result<()> {
    match self.action {
      Some(DevelopAction::Trust(ref a)) => {
        let flake = self.resolve_flake();
        let target = a.target.as_deref().unwrap_or("default");
        trust::trust_flake(&flake, target, sink, renderer)
      },
      Some(DevelopAction::Untrust(ref a)) => {
        let flake = self.resolve_flake();
        let target = a.target.as_deref().unwrap_or("default");
        trust::untrust_flake(&flake, target, sink, renderer)
      },
      Some(DevelopAction::Activate(ref a)) => {
        activate::generate_activation_script(&a.shell, sink)
      },
      Some(DevelopAction::Switch(ref a)) => switch::switch(a, sink, renderer),
      Some(DevelopAction::Exec(ref a)) => exec::exec(a),
      Some(DevelopAction::List(ref a)) => list(a, sink, renderer),
      Some(DevelopAction::Clean(ref a)) => clean(a, sink, renderer),
      Some(DevelopAction::Daemon(ref a)) => run_daemon(a, sink, renderer),
      Some(DevelopAction::Prompt(ref a)) => prompt::handle_prompt(a, sink),
      Some(DevelopAction::Status) => status::report(sink, renderer),
      None => enter::enter(&self, sink, renderer, monitor),
    }
  }

  /// Whether this invocation submits a `nix build`, and so has a
  /// dependency graph for a live region to draw.
  ///
  /// Only the bare verb does. Every subcommand of [`DevelopArgs::run`]
  /// either reports state or hands bytes to a shell; none spawns nix.
  ///
  /// The composition root asks this *before* opening a region, which
  /// matters because `xi::live::Driver` has no `Drop`: `Monitor::finish`
  /// is the only thing that gives the reserved rows and the displaced
  /// cursor back. A region opened for an arm that can never feed or
  /// finish one is not an error, it is simply blank rows left on the
  /// terminal, so nothing else would report it.
  #[must_use]
  pub const fn builds(&self) -> bool {
    self.action.is_none()
  }

  fn resolve_flake(&self) -> String {
    self.flake.clone().unwrap_or_else(|| ".".to_string())
  }
}

fn run_daemon(
  args: &args::DaemonArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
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
      daemon::lifecycle::stop(std::path::Path::new(flake_ref), sink, renderer)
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
            renderer,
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
          ui::warn(sink, renderer, "daemon not running");
        },
      }
      Ok(())
    },
  }
}

fn clean(
  args: &args::CleanArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  if args.all {
    let state_base = dirs::state_base();
    if state_base.exists() {
      ui::loading(
        sink,
        renderer,
        format!("removing all cached state: {}", state_base.display()),
      );
      std::fs::remove_dir_all(&state_base)?;
    }
    ui::success(sink, renderer, "all devshell caches cleared");
    return Ok(());
  }

  let flake_ref = args.flake.as_deref().unwrap_or(".");
  let fid = dirs::flake_id_from_ref(flake_ref)?;
  let state_dir = dirs::state_dir(&fid);

  if state_dir.exists() {
    ui::loading(
      sink,
      renderer,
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
        renderer,
        format!(
          "devshell cache cleared {aside} will re-evaluate on next prompt"
        ),
      );
    } else if is_trusted {
      ui::success(
        sink,
        renderer,
        format!(
          "devshell cache cleared {aside} run eval \"$(xi develop activate \
           zsh)\" to enable auto-reload"
        ),
      );
    } else {
      ui::success(
        sink,
        renderer,
        format!(
          "devshell cache cleared {aside} run \"xi develop trust\" to enable \
           auto-activation"
        ),
      );
    }
  } else {
    ui::info(sink, renderer, "no cached state found for this flake");
  }

  Ok(())
}

/// Write the devshell package list to `sink`'s stdout, as an
/// `inventory.list`.
///
/// # What this function used to draw, and why none of it was its to draw
///
/// This was the crate's densest styling site. Task 14.2 stripped nine
/// `yansi` and `style` builder calls off it and left the table drawn by
/// hand, which was the half that still should not have been here: an
/// `Icon::Info.glyph()` header, a `glyph::STATE_STATED` on every row, a
/// column width measured from the longest name and capped at thirty, a
/// `{:<width$}` pad, and `glyph::ELISION` spliced into any name that
/// overran it. Five layout decisions and two glyph decisions, in a
/// consumer.
///
/// All seven are properties of an [`Inventory`] of [`InventoryItem`]s, and
/// the item gained `version` in section 8.1 precisely so a caller could
/// state the version as a fact instead of joining it into a column. The
/// name's own elision is the renderer's: it is the only party that knows
/// how wide the surface is, which is why measuring it here produced a
/// table that was correct for eighty columns and nothing else.
///
/// [`InventoryGroup::capped`], never `new`: the component owns both the
/// threshold and the elision, and its documentation names `xi develop
/// list` as one of the surfaces that has to agree with `xi vm list` and
/// `xi test list`. A long devshell now collapses the way they do, with the
/// omitted count stated rather than silently dropped.
///
/// # Why an empty devshell is an inventory and not a message
///
/// It used to be `ui::info` plus an early return, which put the answer on
/// *stderr* and left stdout empty. `xi-output-state` requires the group to
/// appear with a count of zero instead, "because a dropped group and an
/// unsupported group are indistinguishable to a reader who does not
/// already know the schema" - the rule `xi vm list` is built on. So the
/// empty case takes the same path as every other and carries a note.
///
/// Stdout, because this is the answer the invocation was asked for and a
/// pipe downstream reads it. `--json` goes there too, for the same reason.
fn list(
  args: &args::ListArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let flake_ref = args.flake.as_deref().unwrap_or(".");
  let fid = dirs::flake_id_from_ref(flake_ref)?;
  let state_dir = dirs::state_dir(&fid);

  let m = meta::load(&state_dir).map_err(|_| {
    color_eyre::eyre::eyre!(
      "No cached devshell. Run 'xi develop' or enter the flake directory \
       first."
    )
  })?;

  // JSON output
  if args.json {
    let json = serde_json::to_string_pretty(&m.packages)?;
    sink.line(Stream::Out, json);
    return Ok(());
  }

  // Sorted by name, here rather than in a renderer: reading order is a
  // property of the answer, and a renderer that re-sorted would be
  // answering a question nobody asked.
  let mut pkgs = m.packages.clone();
  pkgs.sort_by(|a, b| a.name.cmp(&b.name));

  let members: Vec<InventoryItem> = pkgs
    .iter()
    .map(|pkg| {
      let mut item = InventoryItem::bare(pkg.name.clone());
      if let Some(version) = pkg.version.as_deref() {
        item = item.at_version(version);
      }
      // `--paths` asks for the one fact about a package that
      // `InventoryItem` has no field of its own for, so it goes in the
      // item's prose rather than becoming a third column measured here.
      if args.paths {
        item.description = Some(pkg.store_path.clone());
      }
      item
    })
    .collect();

  // `devShells.{target}` is the attribute name as it appears in the flake,
  // which is what an `InventoryGroup` name is; the header this replaces
  // said the same thing in prose, as `(target: {})`.
  let group = InventoryGroup::capped(
    format!("devShells.{}", m.target),
    "packages",
    members,
  );
  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flake_ref))
    .with(Block::Inventory(Inventory::new(vec![group])));
  if pkgs.is_empty() {
    report = report.noting(Note::new(
      Outcome::Info,
      "this devshell declares no packages",
    ));
  }

  let view = View::report(ViewName::InventoryList, report);
  for line in renderer.render_to_string(&view).lines() {
    sink.line(Stream::Out, line);
  }

  Ok(())
}
