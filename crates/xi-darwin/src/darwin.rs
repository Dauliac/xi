pub mod args;

use std::{convert::Into, path::PathBuf};

use args::{DarwinArgs, DarwinRebuildArgs, DarwinReplArgs, DarwinSubcommand};
use color_eyre::{
  Result,
  eyre::{Context, bail},
};
use nix_command::{CommandKind, NixCommand, find_real_nix_binary};
use tracing::{debug, info, warn};
use xi_core::{
  args::DiffType,
  command::{Command, ElevationStrategy},
  installable::{CommandContext, Installable, resolve_toplevel},
  nixlog::Monitor,
  prompt::Confirmation,
  sink::Sink,
  update::update,
  util::get_hostname,
};
use xi_diff::print_dix_diff;
use xi_remote::{self, RemoteBuildConfig};

const SYSTEM_PROFILE: &str = "/nix/var/nix/profiles/system";
const CURRENT_PROFILE: &str = "/run/current-system";

impl DarwinArgs {
  /// Run the `darwin` subcommand.
  ///
  /// # Parameters
  ///
  /// * `self` - The Darwin operation arguments
  /// * `elevation` - The privilege elevation strategy (sudo/doas/none)
  /// * `sink` - Where every stream write of this subcommand goes
  /// * `monitor` - The composition root's live region, reached by the two arms
  ///   that submit a `nix build`. `None` is the pipe and the CI log, and `repl`
  ///   and `sources` build nothing, so neither takes it.
  ///
  /// # Returns
  ///
  /// Returns `Ok(())` if the operation succeeds.
  ///
  /// # Errors
  ///
  /// Returns an error if:
  ///
  /// - Build or activation operations fail
  /// - Remote operations encounter network or SSH issues
  /// - Nix evaluation or building fails
  /// - File system operations fail
  pub fn run(
    self,
    elevation: ElevationStrategy,
    sink: &Sink,
    monitor: Option<&mut dyn Monitor>,
  ) -> Result<()> {
    use DarwinRebuildVariant::{Build, Switch};
    match self.subcommand {
      DarwinSubcommand::Switch(args) => {
        args.rebuild(&Switch, elevation, sink, monitor)
      },
      DarwinSubcommand::Build(args) => {
        if args.common.ask || args.common.dry {
          warn!("`--ask` and `--dry` have no effect for `xi darwin build`");
        }
        args.rebuild(&Build, elevation, sink, monitor)
      },
      DarwinSubcommand::Repl(args) => args.run(),
      // Same drop as `crates/xi-nixos/src/nixos.rs` had, same fix:
      // `Self::scope()` is `System` on nix-darwin too, so this head
      // reaches a `/etc/nix` write and must pass the strategy its
      // siblings get. See `openspec/changes/xi-binary-cache-pull`.
      DarwinSubcommand::Sources(proxy) => {
        proxy.run(Self::scope(), Some(&elevation), sink)
      },
    }
  }
}

enum DarwinRebuildVariant {
  Switch,
  Build,
}

impl DarwinRebuildArgs {
  fn rebuild(
    self,
    variant: &DarwinRebuildVariant,
    elevation: ElevationStrategy,
    sink: &Sink,
    monitor: Option<&mut dyn Monitor>,
  ) -> Result<()> {
    use DarwinRebuildVariant::{Build, Switch};

    if nix::unistd::Uid::effective().is_root() && !self.bypass_root_check {
      bail!(
        "Don't run xi darwin as root. I will call sudo internally as needed"
      );
    }

    let hostname = get_hostname(self.hostname)?;

    let (out_path, _tempdir_guard): (PathBuf, Option<tempfile::TempDir>) =
      if let Some(ref p) = self.common.out_link {
        (p.clone(), None)
      } else {
        let dir = tempfile::Builder::new().prefix("xi-darwin").tempdir()?;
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
      crate::args::DarwinArgs::scope(),
      self.common.installable.clone(),
      &self.common.sources,
      sink,
    )?;
    let installable = prepared
      .installable()
      .clone()
      .resolve_or_default(CommandContext::Darwin)?;

    if self.update_args.update_all || self.update_args.update_input.is_some() {
      update(
        &installable,
        self.update_args.update_input,
        self.common.passthrough.commit_lock_file,
      )?;
    }

    let toplevel = toplevel_for(hostname, installable, "toplevel")?;

    // Extract suggestion info before build consumes the installable
    let (suggest_ref, suggest_hostname) = toplevel.suggestion_context();

    // If a build host is specified, use remote build semantics
    if let Some(build_host) = self.build_host.clone() {
      info!("Building Darwin configuration");

      // Not threaded: `xi-remote` drives `nix` over ssh and has no
      // parsed stream to feed a region with. The region is simply
      // dropped unfed, which costs nothing - see `Build::run`'s
      // elevated path for why.

      let config = RemoteBuildConfig {
        build_host,
        target_host: None,
        use_substitutes: self.common.passthrough.use_substitutes,
        extra_args: self
          .extra_args
          .iter()
          .map(Into::into)
          .chain(
            self
              .common
              .passthrough
              .generate_passthrough_args()
              .into_iter()
              .map(Into::into),
          )
          .collect(),
      };

      // Initialize SSH control - guard will cleanup connections on drop
      let _ssh_guard = xi_remote::init_ssh_control();

      let result =
        xi_remote::build_remote(&toplevel, &config, Some(&out_path), sink)
          .wrap_err("Failed to build Darwin configuration");
      if result.is_err()
        && !suggest_ref.is_empty()
        && !suggest_hostname.is_empty()
      {
        xi_core::suggest::print_suggestions_on_failure(
          &suggest_ref,
          &suggest_hostname,
          Some(
            xi_core::flake_output::FlakeOutput::DarwinConfigurations.as_str(),
          ),
          sink,
        );
      }
      result?;
    } else {
      let result = xi_core::command::Build::new(toplevel)
        .extra_arg("--out-link")
        .extra_arg(&out_path)
        .extra_args(&self.extra_args)
        .passthrough(&self.common.passthrough)
        .message("Building Darwin configuration")
        .run(sink, monitor)
        .wrap_err("Failed to build Darwin configuration");
      if result.is_err()
        && !suggest_ref.is_empty()
        && !suggest_hostname.is_empty()
      {
        xi_core::suggest::print_suggestions_on_failure(
          &suggest_ref,
          &suggest_hostname,
          Some(
            xi_core::flake_output::FlakeOutput::DarwinConfigurations.as_str(),
          ),
          sink,
        );
      }
      result?;
    }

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

    debug!(
      "Comparing with target profile: {}",
      target_profile.display()
    );

    // Compare changes between current and target generation
    if matches!(self.common.diff, DiffType::Never) {
      debug!("Not running dix as the --diff flag is set to never.");
    } else {
      debug!(
        "Comparing with target profile: {}",
        target_profile.display()
      );
      let _ =
        print_dix_diff(&PathBuf::from(CURRENT_PROFILE), &target_profile, sink);
    }

    let asked =
      self.common.ask && !self.common.dry && !matches!(variant, Build);
    Confirmation::new("Apply the config?")
      .assume_yes_when(!asked)
      .ask_or_refuse("User rejected the new config")?;

    if matches!(variant, Switch) {
      let set_profile = Command::new(find_real_nix_binary())
        .args(["build", "--no-link", "--profile", SYSTEM_PROFILE])
        .arg(&out_path)
        .elevate(Some(elevation.clone()))
        .dry(self.common.dry)
        .with_required_env();

      let darwin_rebuild = out_path.join("sw/bin/darwin-rebuild");
      let activate_user = out_path.join("activate-user");

      // Determine if we need to elevate privileges
      let needs_elevation = !activate_user
        .try_exists()
        .context("Failed to check if activate-user file exists")?
        || std::fs::read_to_string(&activate_user)
          .context("Failed to read activate-user file")?
          .contains("# nix-darwin: deprecated");

      let activate = Command::new(darwin_rebuild)
        .arg("activate")
        .message("Activating configuration")
        .elevate(needs_elevation.then_some(elevation))
        .dry(self.common.dry)
        .show_output(self.show_activation_logs)
        .with_required_env();

      if needs_elevation {
        // Both steps need root: join them into one elevation prompt
        // instead of sudo-ing twice in a row (visibly, a GUI askpass
        // or Touch ID popup shown twice for a single `switch`).
        Command::run_elevated_batch(&[set_profile, activate])
          .wrap_err("Darwin activation failed")?;
      } else {
        set_profile
          .run()
          .wrap_err("Failed to set Darwin system profile")?;
        activate.run().wrap_err("Darwin activation failed")?;
      }

      if !self.common.dry {
        xi_core::sources::switch::record_activation(
          crate::args::DarwinArgs::scope(),
          &out_path,
          prepared.dirty_source(),
        );
      }
    }

    debug!("Completed operation with output path: {out_path:?}");

    Ok(())
  }
}

impl DarwinReplArgs {
  fn run(self) -> Result<()> {
    let mut target_installable = self
      .installable
      .resolve_or_default(CommandContext::Darwin)?;

    if matches!(target_installable, Installable::Store { .. }) {
      bail!("Nix doesn't support nix store installables.");
    }

    let hostname = get_hostname(self.hostname)?;

    if let Installable::Flake {
      ref mut attribute, ..
    } = target_installable
      && attribute.is_empty()
    {
      attribute.push(
        xi_core::flake_output::FlakeOutput::DarwinConfigurations.to_string(),
      );
      attribute.push(hostname);
    }

    let status = NixCommand::new(CommandKind::Repl)
      .args(target_installable.to_args())
      .with_required_env()
      // `run_inherited`: a repl is interactive by kind, so
      // `run_with_logs` only ever short-circuited here and had no bytes
      // to relay. See `NixCommand::run_inherited`, which names this
      // call shape.
      .run_inherited()?;
    if !status.success() {
      bail!("nix repl failed ({status})");
    }

    Ok(())
  }
}

/// Resolve a nix-darwin installable to the requested system build attribute.
///
/// Delegates to [`resolve_toplevel`] with `darwinConfigurations` as the
/// config key and `["config", "system", "build", final_attr]` as the
/// build path.
///
/// # Errors
///
/// Returns an error if the installable is a store path or if the flake
/// attribute path is too specific to infer the requested build attribute.
pub fn toplevel_for<S: AsRef<str>>(
  hostname: S,
  installable: Installable,
  final_attr: &str,
) -> Result<Installable> {
  resolve_toplevel(
    hostname.as_ref(),
    installable,
    xi_core::flake_output::FlakeOutput::DarwinConfigurations,
    &["config", "system", "build", final_attr],
  )
}
