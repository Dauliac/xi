use clap::{Args, Subcommand};
use clap_complete::engine::ArgValueCompleter;
use xi_core::{
  args::{
    CacheArgs,
    CommonRebuildArgs,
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

#[derive(Debug, Subcommand)]
pub enum HomeSubcommand {
  /// Build and activate a home-manager configuration. Not a CLI
  /// subcommand: `xi deploy`'s dispatch target for the user scope.
  ///
  /// `xi home switch` was replaced by `xi deploy --scope user` and has
  /// no CLI spelling at all - `#[command(skip)]` keeps this variant out
  /// of clap's subcommand list *and* out of its parser, so there is no
  /// hidden back door that activates a configuration. The variant
  /// itself stays because `xi deploy`'s internal dispatch
  /// (`crates/xi/src/deploy.rs::home_args`) constructs it and calls
  /// `.run()` on it directly in Rust, never through CLI parsing.
  /// Deleting it outright would break that.
  #[command(skip)]
  Switch(HomeRebuildArgs),

  /// Build a home-manager configuration
  Build(HomeRebuildArgs),

  /// Load a home-manager configuration in a Nix REPL
  Repl(HomeReplArgs),

  /// Inspect and manage the config repo this scope deploys from
  Sources(xi_core::sources::args::SourcesProxy),

  /// Report this scope's deployment: xi's version, sources git hashes,
  /// and the active generation
  Status(xi_core::sources::deployment::DeploymentStatusArgs),
}

#[derive(Debug, Args)]
/// Home-manager builds, sources, and status
///
/// What `xi deploy` does not cover for the user scope: building without
/// activating, the Nix REPL, and inspecting this scope's sources and
/// deployment status. Activation itself lives on `xi deploy --scope
/// user`.
pub struct HomeArgs {
  #[command(subcommand)]
  pub subcommand: HomeSubcommand,
}

impl HomeArgs {
  #[must_use]
  pub fn get_feature_requirements(&self) -> Box<dyn FeatureRequirements> {
    match &self.subcommand {
      HomeSubcommand::Repl(args) => {
        let is_flake = args.uses_flakes();
        Box::new(ReplFeatures {
          is_flake,
          variant: ReplVariant::Home,
        })
      },
      HomeSubcommand::Switch(args) | HomeSubcommand::Build(args) => {
        if args.uses_flakes() {
          Box::new(FlakeFeatures)
        } else {
          Box::new(LegacyFeatures)
        }
      },
      // `sources` and `status` only read config and the state dir;
      // neither evaluates a flake, so they need no Nix features, and
      // critically no working `nix` binary either.
      HomeSubcommand::Sources(_) | HomeSubcommand::Status(_) => {
        Box::new(NoFeatures)
      },
    }
  }
}

#[derive(Debug, Args)]
pub struct HomeRebuildArgs {
  #[command(flatten)]
  pub common: CommonRebuildArgs,

  #[command(flatten)]
  pub update_args: xi_core::update::UpdateArgs,

  /// Name of the flake homeConfigurations attribute, like username@hostname
  ///
  /// If unspecified, will try `<username>@<hostname>` and `<username>`
  #[arg(long, short, add = ArgValueCompleter::new(complete::complete_home_configs))]
  pub configuration: Option<String>,

  /// Explicitly select some specialisation
  #[arg(long, short)]
  pub specialisation: Option<String>,

  /// Ignore specialisations
  #[arg(long, short = 'S')]
  pub no_specialisation: bool,

  /// Extra arguments passed to nix build
  #[arg(last = true)]
  pub extra_args: Vec<String>,

  /// Move existing files by backing up with this file extension
  #[arg(long, short = 'b')]
  pub backup_extension: Option<String>,

  /// Show activation logs
  #[arg(long, env = "XI_SHOW_ACTIVATION_LOGS", value_parser = clap::builder::BoolishValueParser::new())]
  pub show_activation_logs: bool,

  /// Build the configuration on a different host over SSH
  #[arg(long)]
  pub build_host: Option<RemoteHost>,
}

impl HomeRebuildArgs {
  #[must_use]
  pub fn uses_flakes(&self) -> bool {
    self.common.installable.uses_flakes(CommandContext::Home)
  }
}

#[derive(Debug, Args)]
pub struct HomeReplArgs {
  #[command(flatten)]
  pub installable: InstallableArgs,

  /// Name of the flake homeConfigurations attribute, like username@hostname
  ///
  /// If unspecified, will try `<username>@<hostname>` and `<username>`
  #[arg(long, short, add = ArgValueCompleter::new(complete::complete_home_configs))]
  pub configuration: Option<String>,

  /// Extra arguments passed to nix repl
  #[arg(last = true)]
  pub extra_args: Vec<String>,
}

impl HomeReplArgs {
  #[must_use]
  pub fn uses_flakes(&self) -> bool {
    self.installable.uses_flakes(CommandContext::Home)
  }
}

impl HasInstallableArgs for HomeArgs {
  fn installable(&self) -> Option<&InstallableArgs> {
    match &self.subcommand {
      HomeSubcommand::Switch(a) | HomeSubcommand::Build(a) => {
        Some(&a.common.installable)
      },
      HomeSubcommand::Repl(_)
      | HomeSubcommand::Sources(_)
      | HomeSubcommand::Status(_) => None,
    }
  }
}

impl HasCacheArgs for HomeArgs {
  fn cache_args_mut(&mut self) -> Option<&mut CacheArgs> {
    match &mut self.subcommand {
      HomeSubcommand::Switch(a) | HomeSubcommand::Build(a) => {
        Some(&mut a.common.cache)
      },
      HomeSubcommand::Repl(_)
      | HomeSubcommand::Sources(_)
      | HomeSubcommand::Status(_) => None,
    }
  }
}

impl HasBuildArgs for HomeArgs {
  fn build_passthrough_mut(&mut self) -> Option<&mut NixBuildPassthroughArgs> {
    match &mut self.subcommand {
      HomeSubcommand::Switch(a) | HomeSubcommand::Build(a) => {
        Some(&mut a.common.passthrough)
      },
      HomeSubcommand::Repl(_)
      | HomeSubcommand::Sources(_)
      | HomeSubcommand::Status(_) => None,
    }
  }

  fn no_nom_mut(&mut self) -> Option<&mut bool> {
    match &mut self.subcommand {
      HomeSubcommand::Switch(a) | HomeSubcommand::Build(a) => {
        Some(&mut a.common.no_nom)
      },
      HomeSubcommand::Repl(_)
      | HomeSubcommand::Sources(_)
      | HomeSubcommand::Status(_) => None,
    }
  }
}

impl HomeArgs {
  /// The sources scope `xi home switch` operates in.
  ///
  /// Declared at parse time so the sources resolver never has to
  /// infer scope from the installable or the CWD. The mapping is
  /// fixed by the xi-sources-model scope table.
  #[must_use]
  pub const fn scope() -> xi_core::sources::Scope {
    xi_core::sources::Scope::User
  }
}
