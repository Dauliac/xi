use std::path::PathBuf;

use clap::{Args, Subcommand};
use clap_complete::engine::ArgValueCompleter;
use xi_core::{
  args::{
    CacheArgs,
    DiffType,
    HasBuildArgs,
    HasCacheArgs,
    HasInstallableArgs,
    NixBuildPassthroughArgs,
  },
  checks::{
    FeatureRequirements,
    FlakeFeatures,
    LegacyFeatures,
    NoFeatures,
    ReplFeatures,
    ReplVariant,
  },
  complete,
  installable::{CommandContext, InstallableArgs},
};
use xi_remote::RemoteHost;

use crate::{
  // Result,
  //   checks::{
  //     DarwinReplFeatures,
  //     FeatureRequirements,
  //     FlakeFeatures,
  //     HomeReplFeatures,
  //     LegacyFeatures,
  //     NoFeatures,
  //     OsReplFeatures,
  //   },
  //   commands::ElevationStrategy,
  generations::Field,
  //   remote::RemoteHost,
};

#[derive(Args, Debug)]
#[clap(verbatim_doc_comment)]
/// `NixOS` builds, generations, and images
///
/// What `xi deploy` does not cover for this scope: building without
/// activating, the non-switch activation verbs (boot, test), generation
/// listing and rollback, VM and disk images, and the Nix REPL.
/// Activation itself lives on `xi deploy --mechanism nixos`.
pub struct OsArgs {
  #[command(subcommand)]
  pub subcommand: OsSubcommand,
}

impl OsArgs {
  #[must_use]
  pub fn get_feature_requirements(&self) -> Box<dyn FeatureRequirements> {
    match &self.subcommand {
      OsSubcommand::Repl(args) => {
        let is_flake = args.uses_flakes();
        Box::new(ReplFeatures {
          is_flake,
          variant: ReplVariant::Os,
        })
      },
      // `sources` only reads config and the state dir; it never
      // evaluates a flake, so it needs no Nix features, and critically
      // no working `nix` binary either.
      OsSubcommand::Sources(_) => Box::new(NoFeatures),
      OsSubcommand::Switch(args)
      | OsSubcommand::Boot(args)
      | OsSubcommand::Test(args) => {
        if args.rebuild.uses_flakes() {
          Box::new(FlakeFeatures)
        } else {
          Box::new(LegacyFeatures)
        }
      },
      OsSubcommand::Build(args) => {
        if args.uses_flakes() {
          Box::new(FlakeFeatures)
        } else {
          Box::new(LegacyFeatures)
        }
      },
      OsSubcommand::BuildVm(args) => {
        if args.common.uses_flakes() {
          Box::new(FlakeFeatures)
        } else {
          Box::new(LegacyFeatures)
        }
      },
      OsSubcommand::Info(_) | OsSubcommand::Rollback(_) => {
        Box::new(LegacyFeatures)
      },

      OsSubcommand::BuildImage(args) => {
        if args.common.uses_flakes() {
          Box::new(FlakeFeatures)
        } else {
          Box::new(LegacyFeatures)
        }
      },
    }
  }
}

#[derive(Debug, Subcommand)]
pub enum OsSubcommand {
  /// Build and activate the new configuration and make it the boot
  /// default. Not a CLI subcommand: `xi deploy`'s dispatch target for
  /// the NixOS mechanism.
  ///
  /// `xi os switch` was replaced by `xi deploy --mechanism nixos` and
  /// has no CLI spelling at all - `#[command(skip)]` keeps this variant
  /// out of clap's subcommand list *and* out of its parser, so there is
  /// no hidden back door that activates a configuration. The variant
  /// itself stays because `xi deploy`'s internal dispatch
  /// (`crates/xi/src/deploy.rs::os_args`) constructs it and calls
  /// `.run()` on it directly in Rust, never through CLI parsing.
  /// Deleting it outright would break that. `boot` and `test` below are
  /// the remaining CLI-reachable activation verbs for this scope.
  #[command(skip)]
  Switch(OsRebuildActivateArgs),

  /// Build the new configuration and make it the boot default
  Boot(OsRebuildActivateArgs),

  /// Build and activate the new configuration
  Test(OsRebuildActivateArgs),

  /// Build the new configuration
  Build(OsRebuildArgs),

  /// Load system in a repl
  Repl(OsReplArgs),

  /// List available generations from profile path
  Info(OsGenerationsArgs),

  /// Rollback to a previous generation
  Rollback(OsRollbackArgs),

  /// Build a `NixOS` VM image
  BuildVm(OsBuildVmArgs),

  /// Build a `NixOS` disk-image variant
  BuildImage(OsBuildImageArgs),

  /// Inspect and manage the config repo this scope deploys from
  Sources(xi_core::sources::args::SourcesProxy),
}

#[derive(Debug, Args)]
pub struct OsBuildImageArgs {
  #[command(flatten)]
  pub common: OsRebuildArgs,

  /// Image variant
  #[arg(long)]
  pub image_variant: String,
}

#[derive(Debug, Args)]
pub struct OsBuildVmArgs {
  #[command(flatten)]
  pub common: OsRebuildArgs,

  /// Build with bootloader. Bootloader is bypassed by default.
  #[arg(long, short = 'B')]
  pub with_bootloader: bool,

  /// Run the VM immediately after building
  #[arg(long, short = 'r')]
  pub run: bool,
}

#[derive(Debug, Args)]
pub struct OsRebuildArgs {
  #[command(flatten)]
  pub common: CommonRebuildArgs,

  #[command(flatten)]
  pub update_args: xi_core::update::UpdateArgs,

  /// When using a flake installable, select this hostname from
  /// nixosConfigurations
  ///
  /// When unspecified, defaults to the local hostname for local
  /// deployments, and hostname of the target machine for remote
  /// deployments (see --target-host).
  #[arg(long, short = 'H', global = true, add = ArgValueCompleter::new(complete::complete_nixos_configs))]
  pub hostname: Option<String>,

  /// Explicitly select some specialisation
  #[arg(long, short)]
  pub specialisation: Option<String>,

  /// Ignore specialisations
  #[arg(long, short = 'S')]
  pub no_specialisation: bool,

  /// Install bootloader for switch and boot commands
  #[arg(long)]
  pub install_bootloader: bool,

  /// Extra arguments passed to nix build
  #[arg(last = true)]
  pub extra_args: Vec<String>,

  /// Don't panic if calling xi as root
  #[arg(short = 'R', long, env = "XI_BYPASS_ROOT_CHECK")]
  pub bypass_root_check: bool,

  /// Deploy the built configuration to a different host over SSH
  #[arg(long)]
  pub target_host: Option<RemoteHost>,

  /// Build the configuration on a different host over SSH
  #[arg(long)]
  pub build_host: Option<RemoteHost>,

  /// Skip pre-activation system validation checks
  #[arg(long, env = "XI_NO_VALIDATE")]
  pub no_validate: bool,
}

#[derive(Debug, Args)]
pub struct OsRebuildActivateArgs {
  #[command(flatten)]
  pub rebuild: OsRebuildArgs,

  /// Show activation logs
  #[arg(long, env = "XI_SHOW_ACTIVATION_LOGS", value_parser = clap::builder::BoolishValueParser::new())]
  pub show_activation_logs: bool,
}

impl OsRebuildArgs {
  #[must_use]
  pub fn uses_flakes(&self) -> bool {
    self.common.installable.uses_flakes(CommandContext::Os)
  }
}

impl HasInstallableArgs for OsArgs {
  fn installable(&self) -> Option<&xi_core::installable::InstallableArgs> {
    match &self.subcommand {
      OsSubcommand::Switch(a)
      | OsSubcommand::Boot(a)
      | OsSubcommand::Test(a) => Some(&a.rebuild.common.installable),
      OsSubcommand::Build(a) => Some(&a.common.installable),
      OsSubcommand::BuildVm(a) => Some(&a.common.common.installable),
      OsSubcommand::BuildImage(a) => Some(&a.common.common.installable),
      OsSubcommand::Sources(_)
      | OsSubcommand::Repl(_)
      | OsSubcommand::Info(_)
      | OsSubcommand::Rollback(_) => None,
    }
  }
}

impl HasCacheArgs for OsArgs {
  fn cache_args_mut(&mut self) -> Option<&mut CacheArgs> {
    match &mut self.subcommand {
      OsSubcommand::Switch(a)
      | OsSubcommand::Boot(a)
      | OsSubcommand::Test(a) => Some(&mut a.rebuild.common.cache),
      OsSubcommand::Build(a) => Some(&mut a.common.cache),
      OsSubcommand::BuildVm(a) => Some(&mut a.common.common.cache),
      OsSubcommand::BuildImage(a) => Some(&mut a.common.common.cache),
      OsSubcommand::Sources(_)
      | OsSubcommand::Repl(_)
      | OsSubcommand::Info(_)
      | OsSubcommand::Rollback(_) => None,
    }
  }
}

impl HasBuildArgs for OsArgs {
  fn build_passthrough_mut(&mut self) -> Option<&mut NixBuildPassthroughArgs> {
    match &mut self.subcommand {
      OsSubcommand::Switch(a)
      | OsSubcommand::Boot(a)
      | OsSubcommand::Test(a) => Some(&mut a.rebuild.common.passthrough),
      OsSubcommand::Build(a) => Some(&mut a.common.passthrough),
      OsSubcommand::BuildVm(a) => Some(&mut a.common.common.passthrough),
      OsSubcommand::BuildImage(a) => Some(&mut a.common.common.passthrough),
      OsSubcommand::Sources(_)
      | OsSubcommand::Repl(_)
      | OsSubcommand::Info(_)
      | OsSubcommand::Rollback(_) => None,
    }
  }

  fn no_nom_mut(&mut self) -> Option<&mut bool> {
    match &mut self.subcommand {
      OsSubcommand::Switch(a)
      | OsSubcommand::Boot(a)
      | OsSubcommand::Test(a) => Some(&mut a.rebuild.common.no_nom),
      OsSubcommand::Build(a) => Some(&mut a.common.no_nom),
      OsSubcommand::BuildVm(a) => Some(&mut a.common.common.no_nom),
      OsSubcommand::BuildImage(a) => Some(&mut a.common.common.no_nom),
      OsSubcommand::Sources(_)
      | OsSubcommand::Repl(_)
      | OsSubcommand::Info(_)
      | OsSubcommand::Rollback(_) => None,
    }
  }
}

#[derive(Debug, Args)]
pub struct OsRollbackArgs {
  /// Only print actions, without performing them
  #[arg(long, short = 'n', alias = "dry-run")]
  pub dry: bool,

  /// Ask for confirmation
  #[arg(long, short)]
  pub ask: bool,

  /// Explicitly select some specialisation
  #[arg(long, short)]
  pub specialisation: Option<String>,

  /// Ignore specialisations
  #[arg(long, short = 'S')]
  pub no_specialisation: bool,

  /// Rollback to a specific generation number (defaults to previous
  /// generation)
  #[arg(long, short)]
  pub to: Option<u64>,

  /// Don't panic if calling xi as root
  #[arg(short = 'R', long, env = "XI_BYPASS_ROOT_CHECK")]
  pub bypass_root_check: bool,

  /// Whether to display a package diff
  #[arg(long, short, value_enum, default_value_t = DiffType::Auto, env = "XI_DIFF")]
  pub diff: DiffType,
}

#[derive(Debug, Args)]
pub struct CommonRebuildArgs {
  /// Only print actions, without performing them
  #[arg(long, short = 'n')]
  pub dry: bool,

  /// Ask for confirmation
  #[arg(long, short)]
  pub ask: bool,

  #[command(flatten)]
  pub installable: InstallableArgs,

  #[command(flatten)]
  pub sources: xi_core::sources::switch::SwitchSourcesArgs,

  /// Don't use nix-output-monitor for the build process
  #[arg(long, env = "XI_NO_NOM", value_parser = clap::builder::BoolishValueParser::new())]
  pub no_nom: bool,

  /// Path to save the result link, defaults to using a temporary directory
  #[arg(long, short)]
  pub out_link: Option<PathBuf>,

  /// Whether to display a package diff
  #[arg(long, short, value_enum, default_value_t = DiffType::Auto, env = "XI_DIFF")]
  pub diff: DiffType,

  #[command(flatten)]
  pub passthrough: NixBuildPassthroughArgs,

  #[command(flatten)]
  pub cache: xi_core::args::CacheArgs,
}

#[derive(Debug, Args)]
pub struct OsReplArgs {
  #[command(flatten)]
  pub installable: InstallableArgs,

  /// When using a flake installable, select this hostname from
  /// nixosConfigurations
  #[arg(long, short = 'H', global = true, add = ArgValueCompleter::new(complete::complete_nixos_configs))]
  pub hostname: Option<String>,
}

impl OsReplArgs {
  #[must_use]
  pub fn uses_flakes(&self) -> bool {
    self.installable.uses_flakes(CommandContext::Os)
  }
}

#[derive(Debug, Args)]
pub struct OsGenerationsArgs {
  /// Path to Nix' profiles directory
  #[arg(long, short = 'P', default_value = "/nix/var/nix/profiles/system")]
  pub profile: Option<String>,

  /// Comma-delimited list of field(s) to display
  #[arg(long, value_delimiter = ',')]
  pub fields: Option<Vec<Field>>,
}

impl OsArgs {
  /// The sources scope `xi os|nixos switch` operates in.
  ///
  /// Declared at parse time so the sources resolver never has to
  /// infer scope from the installable or the CWD. The mapping is
  /// fixed by the xi-sources-model scope table.
  #[must_use]
  pub const fn scope() -> xi_core::sources::Scope {
    xi_core::sources::Scope::System
  }
}
