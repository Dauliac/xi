pub mod args;

use std::path::PathBuf;

use args::{SystemArgs, SystemRebuildArgs, SystemSubcommand};
use color_eyre::{
  Result,
  eyre::{Context, bail},
};
use nix_command::find_real_nix_binary;
use tracing::{debug, warn};
use xi_core::{
  args::DiffType,
  command::{Command, ElevationStrategy},
  installable::{CommandContext, resolve_toplevel},
  prompt::Confirmation,
  sink::Sink,
  update::update,
  util::get_hostname,
};
use xi_diff::print_dix_diff;

/// Profile path used by system-manager for nix-env generations
const SYSTEM_PROFILE: &str =
  "/nix/var/nix/profiles/system-manager-profiles/system-manager";

impl SystemArgs {
  /// Run the `system` subcommand.
  ///
  /// # Errors
  ///
  /// Returns an error if build or activation operations fail.
  pub fn run(self, elevation: ElevationStrategy, sink: &Sink) -> Result<()> {
    use SystemRebuildVariant::{Build, Switch};
    match self.subcommand {
      SystemSubcommand::Switch(args) => args.rebuild(&Switch, elevation, sink),
      SystemSubcommand::Build(args) => {
        if args.common.ask || args.common.dry {
          warn!("`--ask` and `--dry` have no effect for `xi system build`");
        }
        args.rebuild(&Build, elevation, sink)
      },
      // Same drop as `crates/xi-nixos/src/nixos.rs` had, same fix:
      // `Self::scope()` is `System` on the system-manager head too, so
      // this head reaches a `/etc/nix` write and must pass the strategy
      // its siblings get. See `openspec/changes/xi-binary-cache-pull`.
      SystemSubcommand::Sources(proxy) => {
        proxy.run(Self::scope(), Some(&elevation), sink)
      },
      // `Status` stays without a strategy on purpose: it is a read path,
      // and no read path in this change may elevate.
      SystemSubcommand::Status(args) => args.run(Self::scope(), sink),
      SystemSubcommand::Uninstall => crate::bootstrap::run(Self::scope(), sink),
    }
  }
}

enum SystemRebuildVariant {
  Switch,
  Build,
}

impl SystemRebuildArgs {
  fn rebuild(
    self,
    variant: &SystemRebuildVariant,
    elevation: ElevationStrategy,
    sink: &Sink,
  ) -> Result<()> {
    use SystemRebuildVariant::{Build, Switch};

    if nix::unistd::Uid::effective().is_root() {
      if !self.bypass_root_check && !xi_core::util::is_self_elevated() {
        bail!(
          "Don't run xi system as root. I will call sudo internally as needed"
        );
      }
    } else if !matches!(elevation, ElevationStrategy::None) {
      // Self-elevate the whole operation once instead of elevating the
      // build step and the set_profile+activate step separately: two
      // sudo prompts per deploy for what a human experiences as one
      // operation (xi-8e2q followup). Everything from here on,
      // including the dix diff and the optional `--ask` confirmation,
      // runs as this one already-root re-exec - the same shape as
      // running `nixos-rebuild switch` under `sudo` directly.
      xi_core::util::self_elevate_once(elevation);
    }

    // Already root by this point (directly, or via the self-elevate
    // above) - no further per-step elevation is needed or wanted.
    let elevate = if nix::unistd::Uid::effective().is_root() {
      None
    } else {
      Some(elevation)
    };

    let hostname = get_hostname(self.hostname)?;

    let (out_path, _tempdir_guard): (PathBuf, Option<tempfile::TempDir>) =
      if let Some(ref p) = self.common.out_link {
        (p.clone(), None)
      } else {
        let dir = tempfile::Builder::new().prefix("xi-system").tempdir()?;
        (dir.as_ref().join("result"), Some(dir))
      };

    debug!("Output path: {out_path:?}");

    // Switch pre-steps: installer check, then adopt a config repo if
    // the positional named one. Everything else passes through.
    // `prepared` holds the sources lock for the rest of this
    // function, which is what serialises this switch against a
    // daemon tick or an inbound push. Binding it rather than
    // chaining off it is load-bearing: a temporary would release
    // the lock before the build even starts.
    let prepared = xi_core::sources::switch::prepare(
      crate::system::args::SystemArgs::scope(),
      self.common.installable.clone(),
      &self.common.sources,
      sink,
    )?;
    let installable = prepared
      .installable()
      .clone()
      .resolve_or_default(CommandContext::System)?;

    if self.update_args.update_all || self.update_args.update_input.is_some() {
      update(
        &installable,
        self.update_args.update_input,
        self.common.passthrough.commit_lock_file,
      )?;
    }

    let toplevel = resolve_toplevel(
      &hostname,
      installable,
      xi_core::flake_output::FlakeOutput::SystemConfigs,
      &[],
    )?;

    // Elevated whenever not already root: the installable resolved
    // above almost always points at this scope's managed sources
    // clone (`/var/lib/xi/sources`, intentionally `0750
    // root:xi-status`), and Nix's `git+file` fetcher refuses to open a
    // repository it does not own (libgit2's dubious-ownership check)
    // regardless of read permission bits - an unprivileged build hits
    // that before it ever evaluates anything (xi-8e2q). When `elevate`
    // is `None` here, it is because the self-elevate-once above
    // already made this whole process root, so this and the
    // `set_profile`/`activate` batch below run unelevated as that one
    // already-root process instead of prompting again.
    xi_core::command::Build::new(toplevel)
      .extra_arg("--out-link")
      .extra_arg(&out_path)
      .extra_args(&self.extra_args)
      .passthrough(&self.common.passthrough)
      .message("Building system-manager configuration")
      .elevate(elevate.clone())
      // No monitor, because whenever `elevate` above is `Some`,
      // `Build::run` returns into its elevated path and never reaches
      // the parsed stream a region is fed from - a monitor handed here
      // would be closed again having drawn nothing. Bead xi-jyx8 owns
      // the elevated path; until it lands this scope has no graph to
      // draw. `elevate` and not `Some(elevation)`: the comment above
      // explains why it is conditional here.
      .run(sink, None)
      .wrap_err("Failed to build system-manager configuration")?;

    // Push to cache after successful build (best-effort)
    if xi_core::cache::is_push_configured(&self.common.cache) {
      let pushed = xi_core::cache::push_to_cache(&self.common.cache, &out_path);
      // A target marked `required = true` must block the operation: that
      // is the documented contract of `push_to_cache` and what
      // `enforce_required` exists for. Nothing called it until now, so
      // `required` silently behaved like best-effort.
      xi_core::cache::enforce_required(&pushed)?;
    }

    let target_profile = out_path.clone();

    target_profile.try_exists().context("Doesn't exist")?;

    // Compare changes between current and target generation
    if matches!(self.common.diff, DiffType::Never) {
      debug!("Not running dix as the --diff flag is set to never.");
    } else {
      debug!(
        "Comparing with target profile: {}",
        target_profile.display()
      );
      let _ =
        print_dix_diff(&PathBuf::from(SYSTEM_PROFILE), &target_profile, sink);
    }

    let asked =
      self.common.ask && !self.common.dry && !matches!(variant, Build);
    Confirmation::new("Apply the config?")
      .assume_yes_when(!asked)
      .ask_or_refuse("User rejected the new config")?;

    if matches!(variant, Switch) {
      // Register: set the system-manager nix profile to the new build
      // Resolve the symlink to the actual store path, otherwise nix
      // interprets the temp-dir path as a flake reference.
      let store_path = out_path
        .canonicalize()
        .context("Failed to resolve output path to store path")?;

      let set_profile = Command::new(find_real_nix_binary())
        .args(["build", "--no-link", "--profile", SYSTEM_PROFILE])
        .arg(&store_path)
        .elevate(elevate.clone())
        .dry(self.common.dry)
        .with_required_env();

      // Activate: run the activate script from the built store path
      let activate_script = out_path.join("bin/activate");

      let activate = Command::new(activate_script)
        .message("Activating system-manager configuration")
        .elevate(elevate)
        .dry(self.common.dry)
        .show_output(self.show_activation_logs)
        .with_required_env();

      // Both steps need root: join them into one elevation prompt
      // instead of sudo-ing twice in a row.
      Command::run_elevated_batch(&[set_profile, activate])
        .wrap_err("system-manager activation failed")?;

      if !self.common.dry {
        xi_core::sources::switch::record_activation(
          crate::system::args::SystemArgs::scope(),
          &store_path,
          prepared.dirty_source(),
        );
      }
    }

    debug!("Completed operation with output path: {out_path:?}");

    Ok(())
  }
}
